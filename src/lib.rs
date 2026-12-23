pub mod folder;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use rand::{rngs::OsRng, RngCore};
use rustls::{pki_types::PrivatePkcs8KeyDer, ServerConfig, ServerConnection, StreamOwned};
use sha2::{Digest, Sha256};
use std::{
    collections::VecDeque,
    fs::{self, File},
    io::{self, Read, Seek, Write},
    net::{Ipv4Addr, Shutdown, SocketAddrV4, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

pub const MAX_FILE: u64 = 64 * 1024 * 1024 * 1024;
const MAX_QUEUE: usize = 100;
const BLOCK: usize = 128 * 1024;
const PORT: u16 = 43821;
const IDLE: Duration = Duration::from_secs(240);
type Channel = StreamOwned<ServerConnection, TcpStream>;
type Model = Arc<Mutex<State>>;
type Result<T> = io::Result<T>;

#[derive(Clone, Debug)]
pub struct Item {
    pub id: u64,
    pub name: String,
    pub size: u64,
    path: PathBuf,
    archive: Option<Arc<tempfile::TempPath>>,
    modified: Option<std::time::SystemTime>,
}
#[derive(Clone, Debug)]
pub struct Transfer {
    pub name: String,
    pub sent: bool,
    pub size: u64,
    pub done: u64,
    pub started: Instant,
    pub offset: u64,
}
#[derive(Clone, Debug)]
pub struct State {
    pub folder: PathBuf,
    pub queue: Vec<Item>,
    pub history: VecDeque<Transfer>,
    pub active: Option<Transfer>,
    pub peer: Option<String>,
    pub notice: Option<String>,
    next: u64,
    token: [u8; 24],
    since: Instant,
}
impl State {
    pub fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            queue: vec![],
            history: VecDeque::new(),
            active: None,
            peer: None,
            notice: None,
            next: 1,
            token: random_token(),
            since: Instant::now(),
        }
    }
    pub fn add(&mut self, path: PathBuf) -> Result<()> {
        if self.queue.iter().any(|f| f.path == path) {
            return Ok(());
        }
        if self.queue.len() >= MAX_QUEUE {
            return Err(io::Error::other("Limit kolejki to 100 plików."));
        }
        let metadata = fs::symlink_metadata(&path)?;
        if !metadata.is_file() || metadata.len() > MAX_FILE {
            return Err(io::Error::other("Wybierz zwykły plik do 64 GiB."));
        }
        let name = clean(&path.file_name().unwrap_or_default().to_string_lossy());
        self.queue.push(Item {
            id: self.next,
            name,
            size: metadata.len(),
            modified: metadata.modified().ok(),
            path,
            archive: None,
        });
        self.next += 1;
        Ok(())
    }
    pub fn remove(&mut self, id: u64) {
        self.queue.retain(|i| i.id != id);
    }
    fn rotate(&mut self) {
        self.token = random_token();
        self.since = Instant::now();
    }
}
fn random_token() -> [u8; 24] {
    let mut token = [0; 24];
    OsRng.fill_bytes(&mut token);
    token
}
fn clean(raw: &str) -> String {
    let mut name = String::new();
    for c in raw.chars() {
        if c.is_control()
            || "<>:\"/\\|?*".contains(c)
            || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        {
            name.push('_')
        } else {
            name.push(c)
        }
        if name.len() >= 190 {
            break;
        }
    }
    let name = name.trim_matches([' ', '.']);
    if name.is_empty() {
        return "plik".to_owned();
    }
    let stem = name.split('.').next().unwrap().trim().to_ascii_uppercase();
    if matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ((stem.starts_with("COM") || stem.starts_with("LPT"))
        && stem[3..].chars().count() == 1
        && stem[3..].chars().all(char::is_numeric))
    {
        format!("_{name}")
    } else {
        name.into()
    }
}
fn commit(mut temp: tempfile::NamedTempFile, dir: &Path, name: &str) -> Result<String> {
    let p = Path::new(name);
    let stem = p.file_stem().unwrap_or_default().to_string_lossy();
    let ext = p
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    for n in 0..10000 {
        let candidate = if n == 0 {
            name.to_owned()
        } else {
            format!("{stem} ({n}){ext}")
        };
        match temp.persist_noclobber(dir.join(&candidate)) {
            Ok(_) => return Ok(candidate),
            Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => temp = e.file,
            Err(e) => return Err(e.error),
        }
    }
    Err(io::Error::other("Zbyt wiele plików o tej samej nazwie"))
}
pub struct Hub {
    pub state: Model,
    pub addr: SocketAddrV4,
    pin: String,
    ctl: Arc<Control>,
}
struct Partial {
    id: [u8; 24],
    name: String,
    size: u64,
    dir: PathBuf,
    file: tempfile::NamedTempFile,
}
struct Control {
    partial: Mutex<Option<Partial>>,
    stopped: AtomicBool,
    workers: AtomicUsize,
    socket: Mutex<Option<TcpStream>>,
}
impl Hub {
    pub fn start(ip: Ipv4Addr, state: State) -> Result<Self> {
        let listener = TcpListener::bind((ip, PORT)).or_else(|_| TcpListener::bind((ip, 0)))?;
        let addr = SocketAddrV4::new(ip, listener.local_addr()?.port());
        let keys = rcgen::generate_simple_self_signed(vec!["lumo.local".into()])
            .map_err(io::Error::other)?;
        let pin = B64.encode(Sha256::digest(keys.cert.der()));
        let key = PrivatePkcs8KeyDer::from(keys.key_pair.serialize_der());
        // Keep the ring provider for the portable MinGW build. It uses classical TLS groups.
        #[allow(deprecated)]
        let tls = Arc::new(
            ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
                .with_safe_default_protocol_versions()
                .map_err(io::Error::other)?
                .with_no_client_auth()
                .with_single_cert(vec![keys.cert.der().clone()], key.into())
                .map_err(io::Error::other)?,
        );
        let state = Arc::new(Mutex::new(state));
        let ctl = Arc::new(Control {
            partial: Mutex::new(None),
            stopped: AtomicBool::new(false),
            workers: AtomicUsize::new(0),
            socket: Mutex::new(None),
        });
        let hub = Self {
            state: state.clone(),
            addr,
            pin,
            ctl: ctl.clone(),
        };
        thread::spawn(move || {
            while let Ok((sock, _)) = listener.accept() {
                if ctl.stopped.load(Ordering::Acquire) {
                    break;
                }
                if ctl.workers.load(Ordering::Relaxed) >= 4 {
                    continue;
                }
                ctl.workers.fetch_add(1, Ordering::Relaxed);
                let (tls, ctl, state) = (tls.clone(), ctl.clone(), state.clone());
                thread::spawn(move || {
                    let _ = connect(sock, tls, &state, &ctl);
                    ctl.workers.fetch_sub(1, Ordering::Relaxed);
                });
            }
        });
        Ok(hub)
    }
    pub fn ticket(&self) -> String {
        let mut s = self.state.lock().unwrap();
        if s.peer.is_none() && s.since.elapsed() > Duration::from_secs(300) {
            s.rotate()
        }
        format!(
            "LUMO2|{}|{}|{}|{}",
            self.addr.ip(),
            self.addr.port(),
            self.pin,
            B64.encode(s.token)
        )
    }
    pub fn has_partial(&self) -> bool {
        self.ctl.partial.lock().unwrap().is_some()
    }
    pub fn discard_partial(&self) {
        self.ctl.partial.lock().unwrap().take();
    }
    pub fn disconnect(&self) {
        let socket = self.ctl.socket.lock().unwrap();
        self.state.lock().unwrap().rotate();
        if let Some(sock) = socket.as_ref() {
            let _ = sock.shutdown(Shutdown::Both);
        }
    }
}
impl Drop for Hub {
    fn drop(&mut self) {
        self.ctl.stopped.store(true, Ordering::Release);
        self.disconnect();
        // Let the transfer thread close its partial file when the main window exits.
        for _ in 0..100 {
            if self.state.lock().unwrap().active.is_none() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let _ = TcpStream::connect_timeout(&self.addr.into(), Duration::from_millis(100));
    }
}
fn connect(sock: TcpStream, config: Arc<ServerConfig>, state: &Model, ctl: &Control) -> Result<()> {
    sock.set_nodelay(true)?;
    sock.set_read_timeout(Some(Duration::from_secs(8)))?;
    sock.set_write_timeout(Some(Duration::from_secs(25)))?;
    let conn = ServerConnection::new(config).map_err(io::Error::other)?;
    let mut ch = StreamOwned::new(conn, sock);
    let mut key = [0u8; 24];
    ch.read_exact(&mut key)?;
    let peer = clean(&read_str(&mut ch)?)
        .chars()
        .take(40)
        .collect::<String>();
    {
        let mut slot = ctl.socket.lock().unwrap();
        let mut s = state.lock().unwrap();
        if ctl.stopped.load(Ordering::Acquire)
            || s.peer.is_some()
            || s.since.elapsed() > Duration::from_secs(300)
            || Sha256::digest(key) != Sha256::digest(s.token)
        {
            return Err(io::Error::other("Nieprawidłowa sesja"));
        }
        *slot = Some(ch.sock.try_clone()?);
        s.peer = Some(peer);
        s.notice = None;
        s.rotate();
    }
    let result = (|| {
        ch.sock.set_read_timeout(Some(IDLE))?;
        ch.write_all(b"OK")?;
        ch.flush()?;
        serve(&mut ch, state, ctl)
    })();
    let mut slot = ctl.socket.lock().unwrap();
    *slot = None;
    let mut s = state.lock().unwrap();
    s.peer = None;
    s.rotate();
    if s.active.take().is_some() {
        s.notice = Some("Transfer przerwany. Połącz ponownie, żeby spróbować jeszcze raz.".into());
    }
    result
}
fn number(input: &mut impl Read) -> Result<u64> {
    let mut b = [0; 8];
    input.read_exact(&mut b)?;
    Ok(u64::from_be_bytes(b))
}
fn read_str(input: &mut impl Read) -> Result<String> {
    let mut len = [0; 2];
    input.read_exact(&mut len)?;
    let n = u16::from_be_bytes(len) as usize;
    if n > 1024 {
        return Err(io::Error::other("Za długa nazwa"));
    }
    let mut data = vec![0; n];
    input.read_exact(&mut data)?;
    String::from_utf8(data).map_err(io::Error::other)
}
fn write_str(out: &mut impl Write, s: &str) -> Result<()> {
    out.write_all(&(s.len() as u16).to_be_bytes())?;
    out.write_all(s.as_bytes())
}
fn error(out: &mut impl Write, msg: &str) -> Result<()> {
    out.write_all(b"E")?;
    write_str(out, msg)
}
fn serve(ch: &mut Channel, state: &Model, ctl: &Control) -> Result<()> {
    let mut buf = vec![0; BLOCK];
    loop {
        let mut op = [0];
        ch.read_exact(&mut op)?;
        match op[0] {
            b'L' => {
                let items = state.lock().unwrap().queue.clone();
                let mut out = vec![b'O', items.len() as u8];
                for item in items {
                    out.extend(item.id.to_be_bytes());
                    out.extend(item.size.to_be_bytes());
                    write_str(&mut out, &item.name)?;
                }
                ch.write_all(&out)?;
            }
            b'G' | b'D' => send(ch, state, &mut buf, op[0] == b'D')?,
            b'P' | b'U' => receive(ch, state, &mut buf, ctl, op[0] == b'U')?,
            b'Q' => return Ok(()),
            _ => return Err(io::Error::other("Błędna operacja")),
        }
        ch.flush()?;
    }
}
fn begin(s: &mut State, name: String, size: u64, sent: bool) {
    s.active = Some(Transfer {
        name,
        size,
        sent,
        started: Instant::now(),
        offset: 0,
        done: 0,
    });
    s.notice = None;
}
fn finish(s: &mut State, stored: Option<String>) {
    let mut transfer = s.active.take().unwrap();
    if let Some(name) = stored {
        transfer.name = name
    }
    transfer.done = transfer.size;
    s.history.push_front(transfer);
    s.history.truncate(50);
}
// Include the existing bytes in the end-to-end digest but never retransmit them.
fn prefix(
    reader: &mut impl Read,
    buf: &mut [u8],
    len: u64,
    state: &Model,
) -> Result<(Sha256, u64)> {
    let mut hash = Sha256::new();
    let mut remaining = len;
    while remaining > 0 {
        let n = remaining.min(buf.len() as u64) as usize;
        reader.read_exact(&mut buf[..n])?;
        hash.update(&buf[..n]);
        remaining -= n as u64;
    }
    if let Some(t) = state.lock().unwrap().active.as_mut() {
        t.offset = len;
        t.done = len;
        t.started = Instant::now();
    }
    Ok((hash, len))
}
fn stream(
    (mut hash, mut done): (Sha256, u64),
    input: &mut impl Read,
    output: &mut impl Write,
    buf: &mut [u8],
    len: u64,
    state: &Model,
) -> Result<[u8; 32]> {
    let mut last = Instant::now();
    while done < len {
        let n = (len - done).min(buf.len() as u64) as usize;
        input.read_exact(&mut buf[..n])?;
        hash.update(&buf[..n]);
        output.write_all(&buf[..n])?;
        done += n as u64;
        if last.elapsed() >= Duration::from_millis(80) || done == len {
            if let Some(t) = state.lock().unwrap().active.as_mut() {
                t.done = done
            }
            last = Instant::now();
        }
    }
    Ok(hash.finalize().into())
}
fn send(ch: &mut Channel, state: &Model, buf: &mut [u8], resume: bool) -> Result<()> {
    let id = number(ch)?;
    let offset = if resume { number(ch)? } else { 0 };
    let item = state
        .lock()
        .unwrap()
        .queue
        .iter()
        .find(|f| f.id == id)
        .cloned();
    let Some(item) = item else {
        return error(ch, "Plik usunięto z kolejki.");
    };
    if offset > item.size {
        return error(ch, "Nieprawidłowa długość części pliku.");
    }
    let open = || -> Result<File> {
        if !fs::symlink_metadata(&item.path)?.is_file() {
            return Err(io::Error::other("Plik zmieniony"));
        }
        let f = File::open(&item.path)?;
        let m = f.metadata()?;
        if !m.is_file() || m.len() != item.size || m.modified().ok() != item.modified {
            return Err(io::Error::other("Plik zmieniony"));
        }
        Ok(f)
    };
    let Ok(mut file) = open() else {
        let mut s = state.lock().unwrap();
        s.remove(id);
        s.notice = Some("Plik zmienił się lub zniknął. Dodaj go ponownie.".into());
        drop(s);
        return error(ch, "Plik zmienił się lub zniknął.");
    };
    {
        let mut s = state.lock().unwrap();
        if !s.queue.iter().any(|i| i.id == id) {
            drop(s);
            return error(ch, "Plik usunięto z kolejki.");
        }
        begin(&mut s, item.name, item.size, true);
    }
    ch.write_all(b"O")?;
    ch.flush()?;
    let start = prefix(&mut file, buf, offset, state)?;
    let hash = stream(start, &mut file, ch, buf, item.size, state)?;
    ch.write_all(&hash)?;
    ch.flush()?;
    let mut ack = [0];
    ch.read_exact(&mut ack)?;
    if ack != *b"O" {
        return Err(io::Error::other("Odbiór niepotwierdzony"));
    }
    let mut s = state.lock().unwrap();
    s.remove(id);
    finish(&mut s, None);
    Ok(())
}
fn receive(
    ch: &mut Channel,
    state: &Model,
    buf: &mut [u8],
    ctl: &Control,
    resume: bool,
) -> Result<()> {
    let mut id = [0; 24];
    if resume {
        ch.read_exact(&mut id)?;
    }
    let size = number(ch)?;
    let name = clean(&read_str(ch)?);
    if size > MAX_FILE {
        return error(ch, "Limit jednego pliku to 64 GiB.");
    }
    let dir = state.lock().unwrap().folder.clone();
    let previous = if resume {
        ctl.partial
            .lock()
            .unwrap()
            .take()
            .filter(|p| p.id == id && p.size == size && p.name == name && p.dir == dir)
    } else {
        None
    };
    let mut temp = if let Some(part) = previous {
        part.file
    } else {
        let file = fs::create_dir_all(&dir).and_then(|_| {
            tempfile::Builder::new()
                .prefix(".lumo-")
                .suffix(".part")
                .tempfile_in(&dir)
        });
        let Ok(file) = file else {
            return error(ch, "Nie można zapisać pliku w tym folderze.");
        };
        file
    };
    let offset = temp.as_file().metadata()?.len();
    if offset > size {
        return error(ch, "Usuń uszkodzony fragment i spróbuj ponownie.");
    }
    begin(&mut state.lock().unwrap(), name.clone(), size, false);
    let transfer = (|| -> Result<([u8; 32], [u8; 32])> {
        ch.write_all(b"O")?;
        if resume {
            ch.write_all(&offset.to_be_bytes())?;
        }
        ch.flush()?;
        temp.rewind()?;
        let initial = prefix(&mut temp, buf, offset, state)?;
        ch.sock.set_read_timeout(Some(if offset == 0 {
            Duration::from_secs(40)
        } else {
            IDLE
        }))?;
        let hash = stream(initial, ch, &mut temp, buf, size, state)?;
        let mut expected = [0; 32];
        ch.read_exact(&mut expected)?;
        ch.sock.set_read_timeout(Some(IDLE))?;
        Ok((hash, expected))
    })();
    let (hash, expected) = match transfer {
        Ok(v) => v,
        Err(e) => {
            // One interrupted upload per open listener, owned by a random client transfer ID.
            if resume && temp.as_file().metadata()?.len() > 0 {
                *ctl.partial.lock().unwrap() = Some(Partial {
                    id,
                    name,
                    size,
                    dir,
                    file: temp,
                });
            }
            return Err(e);
        }
    };
    if hash != expected {
        state.lock().unwrap().active = None;
        return error(ch, "Błąd sumy kontrolnej. Plik odrzucony.");
    }
    temp.as_file().sync_all()?;
    let stored = commit(temp, &dir, &name)?;
    finish(&mut state.lock().unwrap(), Some(stored.clone()));
    ch.write_all(b"O")?;
    write_str(ch, &stored)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn safe_names() {
        for n in [
            "../x",
            "..",
            "/etc/passwd",
            "C:\\bad.txt",
            "\u{202e}jpg.exe",
            "😄",
            "zażółć.txt",
        ] {
            let fixed = clean(n);
            assert_eq!(Path::new(&fixed).components().count(), 1);
            assert!(!fixed.contains(['/', '\\', ':', '\u{202e}']));
        }
        assert_eq!(clean("LPT1.exe"), "_LPT1.exe");
        assert_eq!(clean("con.txt"), "_con.txt");
        assert_eq!(clean("  żółć.txt "), "żółć.txt");
        assert!(clean(&"ą".repeat(300)).len() < 200);
    }
    #[test]
    fn collision() {
        let dir = tempfile::tempdir().unwrap();
        for n in ["ten.sam.zip", "ten.sam (1).zip", "ten.sam (2).zip"] {
            let f = tempfile::NamedTempFile::new_in(dir.path()).unwrap();
            assert_eq!(commit(f, dir.path(), "ten.sam.zip").unwrap(), n);
        }
    }
    #[test]
    fn queue() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = State::new(dir.path().into());
        assert!(s.add(dir.path().to_owned()).is_err());
        let f = tempfile::NamedTempFile::new().unwrap();
        s.add(f.path().to_owned()).unwrap();
        s.add(f.path().to_owned()).unwrap();
        assert_eq!(s.queue.len(), 1);
        s.remove(s.queue[0].id);
        assert!(s.queue.is_empty());
    }
    #[test]
    fn truncation() {
        let s = Arc::new(Mutex::new(State::new(".".into())));
        assert!(stream(
            (Sha256::new(), 0),
            &mut &b"a"[..],
            &mut vec![],
            &mut [0; 16],
            2,
            &s
        )
        .is_err());
    }
}
