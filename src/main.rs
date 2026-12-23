#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use eframe::egui::{self, *};
use lumo::{Hub, State};
use qrcode::{Color, QrCode};
use std::{
    io::Cursor,
    net::{IpAddr, Ipv4Addr},
    path::PathBuf,
    sync::{mpsc, Arc},
    thread,
    time::{Duration, Instant},
};

const BG: Color32 = Color32::from_rgb(16, 18, 24);
const CARD: Color32 = Color32::from_rgb(25, 28, 37);
const SOFT: Color32 = Color32::from_rgb(37, 41, 53);
const LINE: Color32 = Color32::from_rgb(48, 53, 66);
const TXT: Color32 = Color32::from_rgb(241, 244, 249);
const DIM: Color32 = Color32::from_rgb(162, 171, 192);
const MINT: Color32 = Color32::from_rgb(136, 243, 198);
const LILAC: Color32 = Color32::from_rgb(182, 168, 255);
const TEAL: Color32 = Color32::from_rgb(33, 62, 57);
const RED: Color32 = Color32::from_rgb(255, 168, 157);

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
fn font(size: f32, bold: bool) -> FontId {
    FontId::new(
        size,
        if bold {
            FontFamily::Name("Bold".into())
        } else {
            FontFamily::Proportional
        },
    )
}
fn txt(p: &Painter, pos: Pos2, s: &str, size: f32, c: Color32, bold: bool) {
    p.text(pos, Align2::LEFT_CENTER, s, font(size, bold), c);
}
fn mid(p: &Painter, pos: Pos2, s: &str, size: f32, c: Color32, bold: bool) {
    p.text(pos, Align2::CENTER_CENTER, s, font(size, bold), c);
}
fn fit(p: &Painter, pos: Pos2, width: f32, s: &str, size: f32, c: Color32, bold: bool) {
    let mut job = egui::text::LayoutJob::simple_singleline(s.into(), font(size, bold), c);
    job.wrap.max_width = width;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = p.layout_job(job);
    p.galley(pos - vec2(0., galley.size().y * 0.5), galley, c);
}
fn panel(p: &Painter, r: Rect) {
    p.rect(r, 20, CARD, Stroke::new(1., LINE), StrokeKind::Inside);
}
fn stroke(p: &Painter, pts: &[(f32, f32)], origin: Pos2, color: Color32, width: f32) {
    let points = pts
        .iter()
        .map(|(x, y)| origin + vec2(*x, *y))
        .collect::<Vec<_>>();
    for a in &points {
        p.circle_filled(*a, width / 2., color);
    }
    p.add(Shape::line(points, Stroke::new(width, color)));
}
fn mark(p: &Painter, at: Pos2, scale: f32) {
    for (m, c) in [(1., MINT), (-1., LILAC)] {
        let f = |x: f32, y: f32| (x * m * scale, y * m * scale);
        stroke(
            p,
            &[f(-20., -5.), f(-6., -19.), f(8., -5.)],
            at,
            c,
            6. * scale,
        );
        stroke(p, &[f(-6., -18.), f(-6., 8.)], at, c, 6. * scale);
    }
}
fn folder_icon(p: &Painter, a: Pos2, c: Color32) {
    stroke(
        p,
        &[
            (-10., -7.),
            (-3., -7.),
            (0., -4.),
            (10., -4.),
            (10., 7.),
            (-10., 7.),
            (-10., -7.),
        ],
        a,
        c,
        1.6,
    );
    stroke(p, &[(-9., -1.), (9., -1.)], a, c, 1.4);
}
fn button(ui: &mut Ui, r: Rect, key: &str, label: &str, fill: Color32, color: Color32) -> Response {
    let response = ui
        .interact(r, Id::new(key), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let bg = if response.is_pointer_button_down_on() {
        fill.gamma_multiply(0.78)
    } else if response.hovered() {
        if fill == Color32::TRANSPARENT {
            SOFT
        } else {
            fill.gamma_multiply(1.13)
        }
    } else {
        fill
    };
    ui.painter().rect_filled(r, 11, bg);
    mid(ui.painter(), r.center(), label, 14., color, true);
    response
}
fn papers(p: &Painter, at: Pos2) {
    for (x, y, angle, c) in [
        (-25., 4., -0.31f32, Color32::from_rgb(81, 76, 145)),
        (24., 4., 0.28, Color32::from_rgb(151, 133, 236)),
        (0., -4., 0., MINT),
    ] {
        let pt = |u: f32, v: f32| {
            at + vec2(
                u * angle.cos() - v * angle.sin() + x,
                v * angle.cos() + u * angle.sin() + y,
            )
        };
        let poly = |v: &[(f32, f32)]| v.iter().map(|(u, v)| pt(*u, *v)).collect::<Vec<_>>();
        let shape = poly(&[
            (-22., -28.),
            (-19., -31.),
            (8., -31.),
            (22., -17.),
            (22., 27.),
            (18., 31.),
            (-18., 31.),
            (-22., 27.),
        ]);
        p.add(Shape::convex_polygon(shape, c, Stroke::new(1.6, CARD)));
        p.add(Shape::convex_polygon(
            poly(&[(8., -31.), (22., -17.), (8., -17.)]),
            c.gamma_multiply(0.7),
            Stroke::NONE,
        ));
        if x != 0. {
            for y in [0., 7., 14.] {
                p.line_segment(
                    [pt(-15., y), pt(14., y)],
                    Stroke::new(2., c.gamma_multiply(0.72)),
                );
            }
        }
    }
    stroke(p, &[(-9., 2.), (0., -7.), (9., 2.)], at, BG, 3.);
    stroke(p, &[(0., -6.), (0., 13.)], at, BG, 3.);
    for (x, y, c) in [(-71., -16., LILAC), (67., -29., MINT), (75., 19., LILAC)] {
        let a = at + vec2(x, y);
        stroke(p, &[(-3., 0.), (3., 0.)], a, c, 1.5);
        stroke(p, &[(0., -3.), (0., 3.)], a, c, 1.5);
    }
}
fn qr(p: &Painter, at: Pos2, code: &QrCode) {
    let n = code.width();
    let k = p.ctx().pixels_per_point();
    let step = ((208. * k) / (n + 8) as f32).floor().max(1.);
    let side = step * (n + 8) as f32;
    let origin = pos2(
        (at.x * k - side / 2.).round(),
        (at.y * k - side / 2.).round(),
    );
    let size = side / k;
    p.rect_filled(
        Rect::from_center_size(at, vec2(size + 8., size + 8.)),
        16,
        Color32::WHITE,
    );
    let mut mesh = Mesh::default();
    for y in 0..n {
        for x in 0..n {
            if code[(x, y)] == Color::Dark {
                let start = origin + vec2((x + 4) as f32 * step, (y + 4) as f32 * step);
                mesh.add_colored_rect(rect(start.x / k, start.y / k, step / k, step / k), BG);
            }
        }
    }
    p.add(Shape::mesh(mesh));
}
fn bytes(n: u64) -> String {
    let mut val = n as f64;
    for unit in ["B", "KiB", "MiB", "GiB"] {
        if val < 1024. || unit == "GiB" {
            return if unit == "B" {
                format!("{n} B")
            } else {
                format!("{val:.1} {unit}")
            };
        }
        val /= 1024.;
    }
    String::new()
}
fn adapters(local: bool) -> Vec<(Ipv4Addr, String)> {
    if local {
        return vec![(Ipv4Addr::LOCALHOST, "Test lokalny".into())];
    }
    let mut result = Vec::new();
    for adapter in if_addrs::get_if_addrs().unwrap_or_default() {
        if let IpAddr::V4(ip) = adapter.ip() {
            if (ip.is_private() || ip.is_link_local()) && !result.iter().any(|(a, _)| *a == ip) {
                result.push((ip, adapter.name));
            }
        }
    }
    result.sort_by_key(|(ip, name)| {
        let s = name.to_lowercase();
        let virtual_net = [
            "docker",
            "veth",
            "virbr",
            "vbox",
            "vethernet",
            "vpn",
            "vmnet",
            "tailscale",
            "br-",
            "tun",
            "wg",
        ]
        .iter()
        .any(|prefix| s.contains(prefix));
        let wifi = ["wi-fi", "wifi", "wlan", "wlp"]
            .iter()
            .any(|prefix| s.contains(prefix));
        (virtual_net, ip.is_link_local(), !wifi)
    });
    result
}
fn likely_usb(name: &str) -> bool {
    let name = name.to_lowercase();
    ["usb", "rndis", "enx", "tether"]
        .iter()
        .any(|s| name.contains(s))
}

enum Picked {
    Files(Vec<PathBuf>),
    Folder(Option<PathBuf>),
}
struct Desktop {
    hub: Option<Hub>,
    offline: State,
    networks: Vec<(Ipv4Addr, String)>,
    local: bool,
    usb: bool,
    ticket: String,
    qr: Option<QrCode>,
    history: bool,
    menu: bool,
    last_refresh: Instant,
    toast: Option<(String, Instant)>,
    picker: Option<mpsc::Receiver<Picked>>,
    packing: Option<mpsc::Receiver<std::io::Result<lumo::folder::Archive>>>,
    folders: std::collections::VecDeque<PathBuf>,
    last_count: usize,
}
impl Desktop {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut fonts = FontDefinitions::default();
        for (name, data, family) in [
            (
                "OpenSans",
                include_bytes!("../assets/OpenSans-Regular.ttf").as_slice(),
                FontFamily::Proportional,
            ),
            (
                "OpenSansBold",
                include_bytes!("../assets/OpenSans-Bold.ttf").as_slice(),
                FontFamily::Name("Bold".into()),
            ),
        ] {
            fonts
                .font_data
                .insert(name.into(), Arc::new(FontData::from_static(data)));
            let fallback = fonts.families[&FontFamily::Proportional].clone();
            fonts
                .families
                .insert(family, [vec![name.into()], fallback].concat());
        }
        cc.egui_ctx.set_fonts(fonts);
        cc.egui_ctx.set_visuals(Visuals::dark());
        let local = std::env::args_os().any(|s| s == "--loopback");
        let default_folder = dirs::download_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(std::env::temp_dir)
            .join("Lumo");
        let folder = if local {
            default_folder
        } else {
            config_path()
                .and_then(|path| std::fs::read_to_string(path).ok())
                .map(PathBuf::from)
                .filter(|p| p.is_absolute() && p.is_dir())
                .unwrap_or(default_folder)
        };
        let mut app = Desktop {
            hub: None,
            offline: State::new(folder),
            networks: vec![],
            local,
            usb: false,
            ticket: String::new(),
            qr: None,
            history: false,
            menu: false,
            last_refresh: Instant::now(),
            toast: None,
            picker: None,
            packing: None,
            folders: Default::default(),
            last_count: 0,
        };
        app.refresh(true);
        app.add(
            std::env::args_os()
                .skip(1)
                .filter(|s| s != "--loopback")
                .map(PathBuf::from)
                .collect(),
        );
        app
    }
    fn edit<T>(&mut self, f: impl FnOnce(&mut State) -> T) -> T {
        if let Some(h) = self.hub.as_ref() {
            f(&mut h.state.lock().unwrap())
        } else {
            f(&mut self.offline)
        }
    }
    fn info(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }
    fn switch(&mut self, ip: Option<Ipv4Addr>) {
        self.menu = false;
        if let Some(h) = self.hub.take() {
            let mut s = h.state.lock().unwrap();
            if s.peer.is_some() {
                drop(s);
                self.hub = Some(h);
                return;
            }
            self.offline = s.clone();
            s.queue.clear();
            drop(s);
            drop(h);
        }
        self.qr = None;
        self.ticket.clear();
        if let Some(addr) = ip {
            match Hub::start(addr, self.offline.clone()) {
                Ok(h) => {
                    h.disconnect();
                    self.offline.queue.clear();
                    self.hub = Some(h);
                }
                Err(e) => self.info(format!("Nie można otworzyć portu. {e}")),
            }
        }
    }
    fn refresh(&mut self, select: bool) {
        self.last_refresh = Instant::now();
        let old = self.networks.clone();
        let current = self.hub.as_ref().map(|h| *h.addr.ip());
        self.networks = adapters(self.local);
        let new = self
            .networks
            .iter()
            .find(|(ip, _)| !old.iter().any(|(a, _)| ip == a));
        let usb = self.networks.iter().find(|(_, s)| likely_usb(s));
        let preferred = if self.usb {
            new.or(usb)
        } else {
            self.networks.iter().find(|(_, s)| !likely_usb(s))
        };
        let candidate = if self.usb && !self.local {
            preferred.map(|n| n.0)
        } else {
            preferred.or(self.networks.first()).map(|n| n.0)
        };
        let use_new = self.usb && new.is_some();
        if select || use_new || !self.networks.iter().any(|(ip, _)| Some(*ip) == current) {
            if candidate != current {
                self.switch(candidate);
            }
        }
    }
    fn pick(&mut self, folder: bool, archive: bool) {
        if self.picker.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.picker = Some(rx);
        thread::spawn(move || {
            let d = rfd::FileDialog::new();
            let result = if archive {
                Picked::Files(d.pick_folder().into_iter().collect())
            } else if folder {
                Picked::Folder(d.pick_folder())
            } else {
                Picked::Files(d.pick_files().unwrap_or_default())
            };
            let _ = tx.send(result);
        });
    }
    fn add(&mut self, paths: Vec<PathBuf>) {
        for path in paths {
            if path.is_dir() {
                if self.folders.len() < 100 {
                    self.folders.push_back(path);
                } else {
                    self.info("Limit to 100 folderów.");
                }
                continue;
            }
            if let Err(e) = self.edit(|s| s.add(path)) {
                self.info(e.to_string())
            } else {
                self.history = false;
            }
        }
    }
    fn poll(&mut self, ctx: &Context) {
        if let Some(rx) = &self.packing {
            match rx.try_recv() {
                Ok(result) => {
                    self.packing = None;
                    match result.and_then(|archive| self.edit(|s| s.enqueue_archive(archive))) {
                        Ok(()) => self.history = false,
                        Err(e) => self.info(format!("Pakowanie nieudane. {e}")),
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.packing = None;
                    self.info("Pakowanie przerwane.");
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if self.packing.is_none() {
            if let Some(folder) = self.folders.pop_front() {
                let (tx, rx) = mpsc::channel();
                self.packing = Some(rx);
                thread::spawn(move || {
                    let _ = tx.send(lumo::folder::pack(&folder));
                });
            }
        }
        if let Some(rx) = &self.picker {
            match rx.try_recv() {
                Ok(pick) => {
                    self.picker = None;
                    match pick {
                        Picked::Files(paths) => self.add(paths),
                        Picked::Folder(Some(path)) => {
                            if !self.local && save_folder(&path).is_err() {
                                self.info("Wybrano folder tylko na tę sesję.")
                            }
                            self.edit(|s| s.folder = path)
                        }
                        _ => {}
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.picker = None;
                    self.info("Nie udało się otworzyć okna wyboru plików.")
                }
                _ => {}
            }
        }
        let paths = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect::<Vec<_>>()
        });
        if !paths.is_empty() {
            self.add(paths)
        }
        if self.last_refresh.elapsed() > Duration::from_secs(4)
            && !self.menu
            && self.edit(|s| s.peer.is_none())
        {
            self.refresh(false)
        }
        if let Some(h) = &self.hub {
            let key = h.ticket();
            if key != self.ticket {
                self.qr = QrCode::new(key.as_bytes()).ok();
                self.ticket = key;
            }
        }
        if let Some(n) = self.edit(|s| s.notice.take()) {
            self.info(n)
        }
    }
    fn connect_panel(&mut self, ui: &mut Ui, r: Rect, s: &State) {
        let p = ui.painter().clone();
        let x = r.left();
        let y = r.top();
        let cx = r.center().x;
        panel(&p, r);
        if let Some(peer) = &s.peer {
            mid(
                &p,
                pos2(cx, y + 39.),
                "Połączone urządzenie",
                18.,
                TXT,
                true,
            );
            let at = pos2(cx, y + 168.);
            for n in [91., 72., 53.] {
                p.circle_stroke(at, n, Stroke::new(1.3, TEAL));
            }
            p.circle_filled(at, 52., TEAL);
            p.rect_stroke(
                Rect::from_center_size(at, vec2(37., 63.)),
                7,
                Stroke::new(3., MINT),
                StrokeKind::Middle,
            );
            p.line_segment(
                [at + vec2(-5., 24.), at + vec2(5., 24.)],
                Stroke::new(2., MINT),
            );
            fit(
                &p,
                pos2(x + 26., y + 300.),
                r.width() - 52.,
                peer,
                22.,
                TXT,
                true,
            );
            txt(
                &p,
                pos2(x + 26., y + 334.),
                "Połączenie szyfrowane · TLS",
                14.,
                MINT,
                false,
            );
            txt(
                &p,
                pos2(x + 26., y + 367.),
                "Pliki z PC odbierzesz w aplikacji",
                14.,
                DIM,
                false,
            );
            txt(
                &p,
                pos2(x + 26., y + 388.),
                "na telefonie.",
                14.,
                DIM,
                false,
            );
            if let Some(h) = &self.hub {
                txt(
                    &p,
                    pos2(x + 26., y + 430.),
                    &h.addr.to_string(),
                    14.,
                    DIM,
                    false,
                );
                if button(
                    ui,
                    rect(x + 24., r.bottom() - 69., r.width() - 48., 44.),
                    "disconnect",
                    "Rozłącz",
                    SOFT,
                    RED,
                )
                .clicked()
                {
                    h.disconnect()
                }
            }
            return;
        }
        let w = (r.width() - 52.) / 2.;
        p.rect_filled(rect(x + 21., y + 21., r.width() - 42., 47.), 13, BG);
        for (index, title) in ["Wi-Fi", "USB"].iter().enumerate() {
            let on = (index == 1) == self.usb;
            let response = button(
                ui,
                rect(x + 26. + index as f32 * w, y + 26., w, 37.),
                title,
                title,
                if on { SOFT } else { Color32::TRANSPARENT },
                if on { MINT } else { DIM },
            );
            if response.clicked() {
                let changed = self.usb != (index == 1);
                self.usb = index == 1;
                self.refresh(changed);
                self.menu = false;
            }
        }
        mid(&p, pos2(cx, y + 106.), "Połącz telefon", 22., TXT, true);
        let (one, two) = if self.usb {
            (
                "Włącz tethering USB na telefonie.",
                "Wybierz adres USB i zeskanuj kod.",
            )
        } else {
            (
                "Połącz urządzenia z tą samą siecią.",
                "Zeskanuj kod w Lumo na telefonie.",
            )
        };
        mid(&p, pos2(cx, y + 140.), one, 14., DIM, false);
        mid(&p, pos2(cx, y + 161.), two, 14., DIM, false);
        let center = pos2(cx, y + 289.);
        if let Some(code) = &self.qr {
            qr(&p, center, code);
            if button(
                ui,
                rect(cx - 91., y + 407., 182., 34.),
                "copy",
                "Kopiuj kod połączenia",
                Color32::TRANSPARENT,
                LILAC,
            )
            .clicked()
            {
                ui.ctx().copy_text(self.ticket.clone());
                self.info("Kod skopiowany. Wklej go w Lumo na telefonie.");
            }
        } else {
            p.circle_filled(center - vec2(0., 28.), 40., SOFT);
            mark(&p, center - vec2(0., 28.), 0.86);
            mid(
                &p,
                center + vec2(0., 44.),
                if self.usb {
                    "Wybierz połączenie USB"
                } else {
                    "Brak adresu lokalnego"
                },
                16.,
                TXT,
                true,
            );
            mid(
                &p,
                center + vec2(0., 70.),
                if self.usb {
                    "Czekam na nowy adres IP…"
                } else {
                    "Sprawdź połączenie z siecią."
                },
                14.,
                DIM,
                false,
            );
        }
        let net = rect(x + 21., r.bottom() - 65., r.width() - 42., 43.);
        let resp = button(ui, net, "adapters", "", SOFT, TXT);
        let label = self
            .hub
            .as_ref()
            .map(|h| {
                let name = self
                    .networks
                    .iter()
                    .find(|a| a.0 == *h.addr.ip())
                    .map(|a| a.1.as_str())
                    .unwrap_or("LAN");
                format!("{}   ·   {}", h.addr.ip(), name)
            })
            .unwrap_or_else(|| {
                if self.networks.is_empty() {
                    "Odśwież sieci".into()
                } else {
                    "Wybierz adres komputera".into()
                }
            });
        fit(
            &p,
            net.left_center() + vec2(14., 0.),
            net.width() - 48.,
            &label,
            13.5,
            TXT,
            false,
        );
        stroke(
            &p,
            &[(-4., -2.), (0., 2.), (4., -2.)],
            net.right_center() - vec2(20., 0.),
            DIM,
            1.6,
        );
        if resp.clicked() {
            self.menu = !self.menu;
            if self.networks.is_empty() {
                self.refresh(true);
            }
        }
        if self.menu {
            let rows = self.networks.clone();
            let size = vec2(net.width(), (rows.len() as f32 * 43. + 58.).min(348.));
            let bounds = Rect::from_min_size(pos2(net.left(), net.top() - size.y - 6.), size);
            let area = Area::new(Id::new("network-menu"))
                .order(Order::Foreground)
                .fixed_pos(bounds.min);
            area.show(ui.ctx(), |u| {
                u.set_min_size(size);
                u.set_max_size(size);
                u.painter()
                    .rect(bounds, 11, SOFT, Stroke::new(1., DIM), StrokeKind::Inside);
                ScrollArea::vertical().max_height(size.y).show(u, |u| {
                    u.set_width(size.x - 4.);
                    for (ip, name) in rows {
                        let (rr, hit) =
                            u.allocate_exact_size(vec2(size.x - 6., 40.), Sense::click());
                        let hit = hit.on_hover_cursor(CursorIcon::PointingHand);
                        if hit.hovered() {
                            u.painter().rect_filled(rr.shrink(2.), 8, BG);
                        }
                        fit(
                            u.painter(),
                            rr.left_center() + vec2(14., 0.),
                            rr.width() - 20.,
                            &format!("{ip}  ·  {name}"),
                            13.5,
                            TXT,
                            false,
                        );
                        if hit.clicked() {
                            self.switch(Some(ip));
                        }
                    }
                    if u.add_sized([size.x - 8., 40.], Button::new("Odśwież sieci"))
                        .clicked()
                    {
                        self.refresh(true);
                        self.menu = false;
                    }
                });
            });
            if ui.input(|i| {
                i.key_pressed(Key::Escape)
                    || i.pointer.any_click()
                        && i.pointer
                            .interact_pos()
                            .is_some_and(|pt| !bounds.contains(pt) && !net.contains(pt))
            }) {
                self.menu = false;
            }
        }
    }
    fn right(&mut self, ui: &mut Ui, r: Rect, s: &State) {
        let p = ui.painter().clone();
        let x = r.left();
        let y = r.top();
        let w = r.width();
        let cx = r.center().x;
        let dropzone = rect(x, y, w, 268.);
        let hovered = ui.input(|i| !i.raw.hovered_files.is_empty());
        p.rect(
            dropzone,
            20,
            if hovered { TEAL } else { CARD },
            Stroke::new(
                if hovered { 2. } else { 1. },
                if hovered { MINT } else { LINE },
            ),
            StrokeKind::Inside,
        );
        papers(&p, pos2(cx, y + 66.));
        mid(
            &p,
            pos2(cx, y + 133.),
            if hovered {
                "Upuść, aby dodać"
            } else {
                "Przeciągnij pliki tutaj"
            },
            23.,
            TXT,
            true,
        );
        mid(
            &p,
            pos2(cx, y + 164.),
            if self.packing.is_some() {
                "Pakuję folder do ZIP…"
            } else if s.peer.is_some() {
                "Na telefonie wybierz „Odbierz”."
            } else {
                "Odbierzesz je na telefonie po połączeniu."
            },
            14.,
            DIM,
            false,
        );
        let btn = rect(cx - 164., y + 193., 192., 48.);
        let folder = rect(cx + 40., y + 193., 124., 48.);
        if button(ui, folder, "folder-zip", "    Folder", SOFT, TXT)
            .on_hover_text("Zapakuj cały folder do ZIP")
            .clicked()
        {
            self.pick(false, true);
        }
        folder_icon(&p, folder.left_center() + vec2(28., 0.), LILAC);
        if button(ui, btn, "send", "    Wybierz pliki", MINT, BG).clicked() {
            self.pick(false, false)
        }
        stroke(
            &p,
            &[(-5., 0.), (5., 0.)],
            btn.left_center() + vec2(37., 0.),
            BG,
            2.,
        );
        stroke(
            &p,
            &[(0., -5.), (0., 5.)],
            btn.left_center() + vec2(37., 0.),
            BG,
            2.,
        );
        let list = Rect::from_min_max(pos2(x, y + 286.), r.max);
        panel(&p, list);
        let y = list.top();
        let tab1 = rect(x + 16., y + 14., 122., 36.);
        let tab2 = rect(x + 142., y + 14., 125., 36.);
        for (i, (bounds, title)) in [
            (tab1, format!("Kolejka ({})", s.queue.len())),
            (tab2, "Ukończone".into()),
        ]
        .iter()
        .enumerate()
        {
            let selected = (i == 1) == self.history;
            if button(
                ui,
                *bounds,
                &format!("tab{i}"),
                title,
                if selected { SOFT } else { Color32::TRANSPARENT },
                if selected { TXT } else { DIM },
            )
            .clicked()
            {
                self.history = i == 1;
            }
        }
        let count = if self.history {
            s.history.len()
        } else {
            s.queue.len()
        };
        if count > 0
            && s.active.is_none()
            && button(
                ui,
                rect(r.right() - 113., y + 14., 95., 36.),
                "clear",
                "Wyczyść",
                Color32::TRANSPARENT,
                DIM,
            )
            .clicked()
        {
            let hist = self.history;
            self.edit(|s| {
                if hist {
                    s.history.clear()
                } else {
                    s.queue.clear()
                }
            });
        }
        p.line_segment(
            [pos2(x + 20., y + 64.), pos2(r.right() - 20., y + 64.)],
            Stroke::new(1., LINE),
        );
        let mut top = y + 69.;
        if let Some(t) = &s.active {
            fit(
                &p,
                pos2(x + 24., top + 17.),
                w - 195.,
                &format!("{}  {}", if t.sent { "↑" } else { "↓" }, t.name),
                14.,
                TXT,
                true,
            );
            let ratio = t.done as f32 / t.size.max(1) as f32;
            let speed = t.done.saturating_sub(t.offset) as f64
                / (1024. * 1024.)
                / t.started.elapsed().as_secs_f64().max(0.01);
            p.text(
                pos2(r.right() - 24., top + 17.),
                Align2::RIGHT_CENTER,
                format!("{speed:.1} MiB/s   {:.0}%", 100. * ratio),
                font(13., true),
                MINT,
            );
            p.rect_filled(rect(x + 24., top + 36., w - 48., 5.), 2, SOFT);
            p.rect_filled(rect(x + 24., top + 36., (w - 48.) * ratio, 5.), 2, MINT);
            top += 53.;
        }
        let zone = Rect::from_min_max(pos2(x + 19., top), r.max - vec2(19., 11.));
        if count == 0 {
            if s.active.is_none() {
                let a = zone.center() - vec2(0., 20.);
                let c = Color32::from_rgb(116, 127, 153);
                if self.history {
                    p.circle_stroke(a, 13., Stroke::new(1.8, c));
                    stroke(&p, &[(0., -7.), (0., 0.), (6., 3.)], a, c, 1.8);
                } else {
                    stroke(
                        &p,
                        &[
                            (-15., 2.),
                            (-9., -10.),
                            (9., -10.),
                            (15., 2.),
                            (15., 10.),
                            (-15., 10.),
                            (-15., 2.),
                            (-6., 2.),
                            (-3., 6.),
                            (3., 6.),
                            (6., 2.),
                            (15., 2.),
                        ],
                        a,
                        c,
                        1.7,
                    );
                }
                mid(
                    &p,
                    a + vec2(0., 39.),
                    if self.history {
                        "Brak ukończonych transferów"
                    } else {
                        "Kolejka jest pusta"
                    },
                    15.,
                    DIM,
                    false,
                );
            }
            return;
        }
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(zone)
                .layout(Layout::top_down(Align::Min)),
        );
        ScrollArea::vertical()
            .id_salt(self.history)
            .auto_shrink([false, false])
            .max_height(zone.height())
            .show(&mut child, |u| {
                for i in 0..count {
                    let (name, size, sent, id) = if self.history {
                        let t = &s.history[i];
                        (&t.name, t.size, t.sent, 0)
                    } else {
                        let t = &s.queue[i];
                        (&t.name, t.size, true, t.id)
                    };
                    let (row, _) =
                        u.allocate_exact_size(vec2(zone.width() - 10., 48.), Sense::hover());
                    let p = u.painter().clone();
                    let a = row.left_center() + vec2(18., 0.);
                    p.circle_filled(a, 15., if sent { TEAL } else { SOFT });
                    let sign = if sent { 1. } else { -1. };
                    let color = if sent { MINT } else { LILAC };
                    stroke(&p, &[(-5., 0.), (0., -5. * sign), (5., 0.)], a, color, 1.7);
                    stroke(&p, &[(0., -5. * sign), (0., 6. * sign)], a, color, 1.7);
                    fit(
                        &p,
                        a + vec2(28., 0.),
                        row.width() - 190.,
                        name,
                        14.,
                        TXT,
                        false,
                    );
                    p.text(
                        row.right_center() - vec2(47., 0.),
                        Align2::RIGHT_CENTER,
                        bytes(size),
                        font(13., false),
                        DIM,
                    );
                    if !self.history && s.active.is_none() {
                        let rm = Rect::from_center_size(
                            row.right_center() - vec2(15., 0.),
                            vec2(30., 30.),
                        );
                        if button(u, rm, &format!("rm{id}"), "×", Color32::TRANSPARENT, DIM)
                            .on_hover_text("Usuń z kolejki")
                            .clicked()
                        {
                            self.edit(|s| s.remove(id));
                        }
                    }
                }
            });
    }
}
impl eframe::App for Desktop {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        let viewport = ctx.screen_rect();
        {
            let size = viewport.size() * ctx.zoom_factor();
            let zoom = (size.x / 880.).min(size.y / 694.).clamp(0.70, 1.0);
            if (zoom - ctx.zoom_factor()).abs() > 0.005 {
                ctx.set_zoom_factor(zoom);
            }
        }
        self.poll(ctx);
        let s = self.edit(|s| s.clone());
        if self.last_count < s.history.len() && s.queue.is_empty() {
            self.history = true
        }
        self.last_count = s.history.len();
        ctx.request_repaint_after(Duration::from_millis(if s.active.is_some() {
            100
        } else if s.peer.is_some() || self.picker.is_some() {
            300
        } else {
            750
        }));
        CentralPanel::default()
            .frame(Frame::NONE.fill(BG))
            .show(ctx, |ui| {
                let bounds = ui.max_rect();
                let width = (bounds.width() - 64.).clamp(800., 1120.);
                let height = (bounds.height() - 168.).clamp(526., 790.);
                let x = (bounds.width() - width) * 0.5;
                let y = 84. + ((bounds.height() - 168. - height) / 2.).max(0.);
                let p = ui.painter().clone();
                mark(&p, pos2(x + 19., y - 43.), 0.86);
                txt(&p, pos2(x + 51., y - 43.), "Lumo", 27., TXT, true);
                let peer = s.peer.is_some();
                let state = if peer {
                    "Połączono"
                } else if self.hub.is_some() {
                    "Czekam na telefon"
                } else {
                    if self.usb {
                        "Brak USB"
                    } else {
                        "Brak sieci"
                    }
                };
                let c = if peer {
                    MINT
                } else if self.hub.is_some() {
                    LILAC
                } else {
                    RED
                };
                let tw = if peer || self.hub.is_none() {
                    128.
                } else {
                    184.
                };
                let pill = rect(x + width - tw, y - 61., tw, 36.);
                p.rect_filled(pill, 18, if peer { TEAL } else { SOFT });
                p.circle_filled(pill.left_center() + vec2(20., 0.), 4., c);
                mid(&p, pill.center() + vec2(8., 0.), state, 13.5, c, true);
                let left = (width * 0.35).clamp(316., 375.);
                self.connect_panel(ui, rect(x, y, left, height), &s);
                self.right(ui, rect(x + left + 20., y, width - left - 20., height), &s);
                if let Some(h) = &self.hub {
                    if h.has_partial() {
                        let bar = rect(x + width - tw - 214., y - 61., 200., 36.);
                        if button(ui, bar, "discard", "Usuń przerwany zapis", SOFT, RED)
                            .on_hover_text(
                                "Zwolnij miejsce na dysku. Wznowienie nie będzie już możliwe.",
                            )
                            .clicked()
                        {
                            h.discard_partial();
                        }
                    }
                }
                let row = y + height + 40.;
                folder_icon(&p, pos2(x + 13., row), DIM);
                txt(&p, pos2(x + 36., row), "Zapisuj w", 14., DIM, false);
                let full_path = s.folder.display().to_string();
                let path = dirs::home_dir()
                    .and_then(|home| s.folder.strip_prefix(home).ok())
                    .map(|relative| PathBuf::from("~").join(relative).display().to_string())
                    .unwrap_or_else(|| full_path.clone());
                ui.interact(
                    rect(x + 110., row - 18., width - 386., 36.),
                    Id::new("destination-path"),
                    Sense::hover(),
                )
                .on_hover_text(full_path);
                fit(
                    &p,
                    pos2(x + 113., row),
                    width - 392.,
                    &path,
                    14.,
                    TXT,
                    false,
                );
                if button(
                    ui,
                    rect(x + width - 260., row - 19., 105., 38.),
                    "folder",
                    "Zmień",
                    Color32::TRANSPARENT,
                    LILAC,
                )
                .clicked()
                {
                    if s.active.is_none() {
                        self.pick(true, false)
                    } else {
                        self.info("Poczekaj do zakończenia transferu.")
                    }
                }
                if button(
                    ui,
                    rect(x + width - 151., row - 19., 151., 38.),
                    "open",
                    "Otwórz folder",
                    SOFT,
                    TXT,
                )
                .clicked()
                {
                    if let Err(e) = show_folder(&s.folder) {
                        self.info(format!("Nie można otworzyć folderu. {e}"))
                    }
                }
                if let Some((msg, start)) = &self.toast {
                    if start.elapsed() < Duration::from_secs(5) {
                        let r = Rect::from_center_size(
                            pos2(bounds.center().x, y + height - 29.),
                            vec2(width.min(650.), 46.),
                        );
                        let p = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("notice")));
                        p.rect(r, 12, SOFT, Stroke::new(1., LILAC), StrokeKind::Inside);
                        fit(
                            &p,
                            r.left_center() + vec2(18., 0.),
                            r.width() - 36.,
                            msg,
                            14.,
                            TXT,
                            true,
                        );
                    } else {
                        self.toast = None
                    }
                }
            });
    }
}
fn config_path() -> Option<PathBuf> {
    Some(dirs::config_local_dir()?.join("Lumo").join("inbox.txt"))
}
fn save_folder(path: &std::path::Path) -> std::io::Result<()> {
    use std::io::Write;
    let file = config_path().ok_or_else(|| std::io::Error::other("Brak katalogu ustawień"))?;
    let dir = file.parent().unwrap();
    std::fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(
        path.to_str()
            .ok_or_else(|| std::io::Error::other("Nazwa folderu nie jest w UTF-8"))?
            .as_bytes(),
    )?;
    tmp.persist(file)?;
    Ok(())
}
fn show_folder(path: &PathBuf) -> std::io::Result<()> {
    std::fs::create_dir_all(path)?;
    let dir = path.clone();
    let mut child = std::process::Command::new(if cfg!(windows) {
        "explorer.exe"
    } else {
        "xdg-open"
    })
    .arg(&dir)
    .spawn()?;
    thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}
fn main() -> eframe::Result {
    let mut dec = png::Decoder::new(Cursor::new(include_bytes!("../assets/lumo.png")))
        .read_info()
        .unwrap();
    let mut rgba = vec![0; dec.output_buffer_size()];
    let info = dec.next_frame(&mut rgba).unwrap();
    let viewport = ViewportBuilder::default()
        .with_title("Lumo")
        .with_inner_size([976., 710.])
        .with_min_inner_size([704., 555.])
        .with_drag_and_drop(true)
        .with_icon(IconData {
            rgba,
            width: info.width,
            height: info.height,
        });
    eframe::run_native(
        "Lumo",
        eframe::NativeOptions {
            viewport,
            centered: true,
            multisampling: 0,
            ..Default::default()
        },
        Box::new(|cc| Ok(Box::new(Desktop::new(cc)))),
    )
}
