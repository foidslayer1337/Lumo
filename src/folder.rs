//! A folder is transferred as one uncompressed ZIP. Only the queue and
//! active reader own the temporary file. No archive is extracted on receipt.
use super::{clean, Result, State, MAX_FILE};
use std::{
    fs,
    io::{self, Seek, Write},
    path::{Path, PathBuf},
    sync::Arc,
};
use tempfile::TempPath;
use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

pub struct Archive {
    name: String,
    path: TempPath,
}
impl State {
    pub fn enqueue_archive(&mut self, archive: Archive) -> Result<()> {
        self.add(archive.path.to_path_buf())?;
        let item = self.queue.last_mut().unwrap();
        item.name = archive.name;
        item.archive = Some(Arc::new(archive.path));
        Ok(())
    }
}

fn bad() -> io::Error {
    io::Error::other("Folder zawiera niedozwoloną nazwę, dowiązanie lub plik specjalny.")
}
fn segment(path: &Path) -> Result<String> {
    let s = path.file_name().and_then(|n| n.to_str()).ok_or_else(bad)?;
    if s.contains(['\\', ':', '/']) || s.chars().any(char::is_control) || s == "." || s == ".." {
        return Err(bad());
    }
    Ok(s.into())
}
fn check(path: &Path) -> Result<fs::Metadata> {
    let m = fs::symlink_metadata(path)?;
    if !m.is_file() && !m.is_dir() {
        return Err(bad());
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return Err(bad());
        }
    }
    Ok(m)
}
struct Tree {
    entries: Vec<(PathBuf, String, u64)>,
    bytes: u64,
}
impl Tree {
    fn visit(&mut self, path: &Path, prefix: &str, depth: usize) -> Result<()> {
        if self.entries.len() >= 50000 || depth > 64 {
            return Err(io::Error::other(
                "Limit folderu to 50 000 elementów i 64 poziomy.",
            ));
        }
        let meta = check(path)?;
        let key = format!("{prefix}{}", segment(path)?);
        if meta.is_dir() {
            let name = format!("{key}/");
            self.entries.push((path.into(), name.clone(), 0));
            for sub in fs::read_dir(path)? {
                self.visit(&sub?.path(), &name, depth + 1)?
            }
        } else {
            self.bytes = self.bytes.saturating_add(meta.len());
            if self.bytes > MAX_FILE {
                return Err(io::Error::other("Archiwum przekracza 64 GiB."));
            }
            self.entries.push((path.into(), key, meta.len()));
        }
        Ok(())
    }
    fn write(&self, file: impl Write + Seek) -> Result<()> {
        let mut zip = ZipWriter::new(file);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for (path, name, len) in &self.entries {
            if name.ends_with('/') {
                zip.add_directory(name.as_str(), options)?;
                continue;
            }
            let meta = check(path)?;
            if !meta.is_file() || meta.len() != *len {
                return Err(io::Error::other(
                    "Zawartość folderu zmieniła się podczas pakowania.",
                ));
            }
            zip.start_file(name.as_str(), options.large_file(*len >= u32::MAX as u64))?;
            if io::copy(&mut fs::File::open(path)?, &mut zip)? != *len {
                return Err(io::Error::other("Zmienił się rozmiar pliku."));
            }
        }
        zip.finish()?.flush()
    }
}
pub fn pack(path: &Path) -> Result<Archive> {
    let name = segment(path)?;
    if !check(path)?.is_dir() {
        return Err(bad());
    }
    let mut tree = Tree {
        entries: vec![],
        bytes: 0,
    };
    tree.visit(path, "", 0)?;
    let mut file = tempfile::Builder::new()
        .prefix("lumo-folder-")
        .suffix(".zip")
        .tempfile()?;
    tree.write(io::BufWriter::with_capacity(256 * 1024, file.as_file_mut()))?;
    Ok(Archive {
        name: format!("{}.zip", clean(&name)),
        path: file.into_temp_path(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_folder_lifetime() {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path().join("Zażółć");
        fs::create_dir_all(top.join("pusty")).unwrap();
        fs::write(top.join("test.txt"), b"123").unwrap();
        let archive = pack(&top).unwrap();
        let path = archive.path.to_path_buf();
        let mut s = State::new(dir.path().into());
        s.enqueue_archive(archive).unwrap();
        assert_eq!(s.queue[0].name, "Zażółć.zip");
        let mut zip = zip::ZipArchive::new(fs::File::open(&path).unwrap()).unwrap();
        assert!(zip.by_name("Zażółć/pusty/").unwrap().is_dir());
        assert_eq!(zip.by_name("Zażółć/test.txt").unwrap().size(), 3);
        drop(zip);
        let reader = s.queue[0].clone();
        s.queue.clear();
        assert!(path.exists());
        drop(reader);
        assert!(!path.exists());
    }
    #[cfg(unix)]
    #[test]
    fn symlink_refused() {
        let dir = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(dir.path(), dir.path().join("loop")).unwrap();
        assert!(pack(dir.path()).is_err());
    }
}
