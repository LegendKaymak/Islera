//! What moves, picture by picture: `cargo run -p hdx-island --example films --
//! <out> <Inter font folder> [film]`. Each film is a folder of PNG files, 60
//! of them a second.
//!
//! The data is made up for the pictures; the app itself never does that.

use std::path::Path;

use hdx_core::band::{Goes, Progress};
use hdx_core::calendar::{Date, Moment};
use hdx_core::config::{Config, DockEdge, Tab};
use hdx_core::dock::{App, Window};
use hdx_core::i18n::{Lang, Tr};
use hdx_core::theme::{Found, Theme, ThemeId, resolve};
use hdx_island::{Answer, Battery, Dock, DockModel, Island, Kind, Lock, Logo, Model, Says, Start, StartModel, Status, Told, Volume};
use hdx_renderer::path::Shape;
use hdx_renderer::preview::Fonts;
use hdx_renderer::{Icon, Images, Picture};

mod shared;
use shared::{artwork, show, wallpaper};

const K: f32 = 1.5;
const FRAME: f32 = 1.0 / 60.0;

struct Film<'a> {
    out: std::path::PathBuf,
    n: usize,
    fonts: &'a Fonts,
    images: &'a Images,
}

impl Film<'_> {
    fn save(&mut self, m: &tiny_skia::Pixmap) {
        std::fs::create_dir_all(&self.out).unwrap();
        self.n += 1;
        m.save_png(self.out.join(format!("{:04}.png", self.n))).unwrap();
    }
}

/// A round red sign, as programs put on their buttons for unread news.
fn unread() -> Picture {
    let mut p = tiny_skia::Pixmap::new(32, 32).unwrap();
    let mut paint = tiny_skia::Paint { anti_alias: true, ..Default::default() };
    for (r, c) in [(16.0, [255, 255, 255]), (14.0, [226, 52, 62])] {
        paint.set_color_rgba8(c[0], c[1], c[2], 255);
        let circle = tiny_skia::PathBuilder::from_circle(16.0, 16.0, r).unwrap();
        p.fill_path(&circle, &paint, tiny_skia::FillRule::Winding, tiny_skia::Transform::identity(), None);
    }
    let bgra = p.data().as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0], p[3]]).collect();
    Picture { width: 32, height: 32, bgra }
}

fn app(name: &str, ids: &[u64]) -> App {
    App {
        key: name.to_lowercase(),
        name: name.into(),
        shortcut: Some(format!("{name}.lnk")),
        icon_of: name.into(),
        windows: ids.iter().map(|id| Window { id: *id, title: name.into(), program: name.into(), ..Default::default() }).collect(),
        pinned: true,
    }
}

struct Stage<'a> {
    film: Film<'a>,
    dock: Dock,
    m: DockModel,
    cfg: Config,
    t: Theme,
}

impl Stage<'_> {
    fn play(&mut self, frames: usize) {
        for _ in 0..frames {
            self.m.now += 16;
            self.dock.step(FRAME, &self.cfg, true);
            let f = self.dock.frame(&self.m, &self.cfg, &self.t, Tr::new(Lang::Tr, ""));
            // The room stays the same while the dock's canvas changes.
            let (w, h) = (1000.0, 118.0);
            let mut m = wallpaper((w * K) as u32, (h * K) as u32);
            let mut s = hdx_renderer::Scene::default();
            let (dx, dy) = ((w - f.canvas.0) / 2.0, h - f.canvas.1);
            s.place(&f.scene, 1.0, dx, dy);
            let shape = Shape { rect: f.body.offset(dx, dy), radius: f.radius, shoulder: None, drop: None };
            show(&mut m, &s, f.pane, shape, &f.beads, &self.t, self.film.images, self.film.fonts, K);
            self.film.save(&m);
        }
    }

    /// The pointer goes there in `frames` pictures.
    fn go(&mut self, from: (f32, f32), to: (f32, f32), frames: usize) {
        for i in 1..=frames {
            let k = i as f32 / frames as f32;
            let k = k * k * (3.0 - 2.0 * k);
            self.dock.pointer_moved(from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * k);
            self.play(1);
        }
    }

    fn at(&self, i: usize) -> (f32, f32) {
        let r = self.dock.app_rect(i).unwrap();
        (r.cx(), r.bottom() - 22.0)
    }
}

/// The island and what it knows.
struct Isle<'a> {
    film: Film<'a>,
    island: Island,
    m: Model,
    cfg: Config,
    t: Theme,
}

impl Isle<'_> {
    fn play(&mut self, frames: usize) {
        for _ in 0..frames {
            self.m.now += 16;
            self.island.step(FRAME, &self.m, &self.cfg, &self.t, true);
            let f = self.island.frame(&self.m, &self.cfg, &self.t, Tr::new(Lang::Tr, ""));
            let (w, h) = Island::canvas(&self.cfg);
            let mut m = wallpaper((w * K) as u32, (h * K) as u32);
            show(&mut m, &f.scene, 0, f.shape(), &[], &self.t, self.film.images, self.film.fonts, K);
            self.film.save(&m);
        }
    }

    fn click(&mut self, a: &hdx_island::Action) {
        let r = self.island.place_of(a).unwrap();
        self.island.press(r.cx(), r.cy(), &self.m);
        self.play(3);
        self.island.release(r.cx(), r.cy(), &mut self.m, &self.cfg);
    }
}

fn known() -> Model {
    let mut m = Model {
        now: 1_000_000,
        moment: Moment { date: Date::new(2026, 12, 23), hour: 21, minute: 47, second: 12 },
        battery: Some(Battery { percent: 82, plugged: false }),
        volume: Some(Volume { level: 0.46, muted: false }),
        ..Default::default()
    };
    for i in 0..61u64 {
        let wave = |f: f64, a: f64| ((i as f64 * f).sin() * a + a + 8.0) as u64;
        let cpu = (0..=i).map(|j| 100 - ((j as f64 * 0.31).sin() * 18.0 + 30.0 + (j as f64 * 1.7).cos() * 8.0) as u64).sum();
        m.monitor.push(hdx_system_monitor::Raw {
            at_ms: i * 1000,
            cpu: Some((cpu, (i + 1) * 100)),
            memory: Some(((9 << 30) + wave(0.2, 600.0) * (1 << 20), 16 << 30)),
            net: Some((i * i * 22_000 + wave(0.5, 900_000.0), i * 61_000)),
            gpu: Some(wave(0.22, 14.0) as f32),
            disk: Some((210 << 30, 476 << 30)),
            uptime_ms: i * 1000,
        });
    }
    let day = |n: u32, sky| hdx_core::weather::DayAhead { date: Date::new(2026, 12, 23 + n), sky, high: 9.0 - n as f32, low: 3.0 - n as f32 };
    use hdx_core::weather::Sky;
    m.weather = Some(hdx_core::weather::Report {
        place: "İzmir".into(),
        country: "TR".into(),
        now: 9.0,
        feels: 7.0,
        sky: Sky::Rain,
        words: "wx.rain",
        is_day: true,
        days: vec![day(0, Sky::Rain), day(1, Sky::Clear), day(2, Sky::Snow), day(3, Sky::Storm)],
    });
    m
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = Path::new(args.get(1).map_or("/tmp/films", String::as_str));
    let dir = Path::new(args.get(2).map_or("/usr/share/fonts/opentype/inter", String::as_str));
    let only = args.get(3);
    let files =
        [(300, "Inter-Light.otf"), (400, "Inter-Regular.otf"), (500, "Inter-Medium.otf"), (600, "Inter-SemiBold.otf"), (700, "Inter-Bold.otf")].map(|(w, f)| (w, dir.join(f)));
    let fonts = Fonts::load(&files.iter().map(|(w, p)| (*w, p.as_path())).collect::<Vec<_>>()).unwrap();
    let mut images = Images::default();
    let art = images.add(artwork());
    let news = images.add(unread());
    let mut m = DockModel { front: Some(1), now: 50_000, ..Default::default() };
    m.apps = vec![app("Dosyalar", &[1]), app("Tarayıcı", &[2, 3]), app("Müzik", &[4]), app("Notlar", &[]), app("Terminal", &[5]), app("Fotoğraflar", &[])];
    m.images.insert("Müzik".into(), Logo { id: art, full: true });
    m.status = Some(Status {
        news: true,
        clock: "21:47".into(),
        date: "23 Ara".into(),
        weather: Some((Icon::Rain, "9°".into(), "Yağmurlu".into())),
        volume: Some(Volume { level: 0.6, muted: false }),
        online: true,
        battery: Some(Battery { percent: 82, plugged: false }),
    });
    for (name, id) in [("glass", ThemeId::HyperGlass), ("liquid", ThemeId::LiquidGlass), ("m3", ThemeId::Expressive)] {
        for part in ["enter", "life", "drag", "work"] {
            let film = format!("dock-{part}-{name}");
            if only.is_some_and(|o| !film.contains(o.as_str())) {
                continue;
            }
            let mut cfg = Config::default();
            cfg.appearance.theme = id;
            let t = resolve(&cfg.appearance, &Found::default());
            let mut st = Stage { film: Film { out: out.join(film), n: 0, fonts: &fonts, images: &images }, dock: Dock::default(), m: m.clone(), cfg, t };
            match part {
                "enter" => {
                    st.dock.enter(st.m.now);
                    st.play(80);
                }
                "life" => {
                    st.play(4);
                    // Another window comes to the front, then a new app.
                    st.m.front = Some(5);
                    st.play(26);
                    st.m.apps.push(App { pinned: false, ..app("Hesap", &[9]) });
                    st.m.front = Some(9);
                    st.play(34);
                    st.m.status.as_mut().unwrap().clock = "21:48".into();
                    st.m.status.as_mut().unwrap().volume = Some(Volume { level: 0.6, muted: true });
                    st.m.calls = vec![2];
                    st.play(60);
                    // One leaves from the middle.
                    st.m.apps.remove(3);
                    st.play(30);
                }
                "work" => {
                    st.play(2);
                    let says = |st: &mut Stage, w, goes: Option<Goes>, part, sign| {
                        st.m.says.insert(w, Says { progress: goes.map(|goes| Progress { goes, part }), sign });
                    };
                    // A browser downloads, another app copies and waits, a
                    // third has news.
                    says(&mut st, 5, Some(Goes::Busy), 0.0, None);
                    for i in 0..70 {
                        says(&mut st, 2, Some(Goes::On), 0.2 + 0.8 * i as f32 / 69.0, None);
                        if i == 24 {
                            says(&mut st, 1, Some(Goes::Paused), 0.6, None);
                            says(&mut st, 4, None, 0.0, Some(Logo { id: news, full: false }));
                        }
                        if i == 46 {
                            says(&mut st, 1, Some(Goes::Failed), 0.6, None);
                        }
                        if i == 12 {
                            let a = st.at(1);
                            st.dock.pointer_moved(a.0, a.1);
                        }
                        st.play(1);
                    }
                    st.dock.pointer_left();
                    st.m.says.remove(&2);
                    st.play(70);
                }
                _ => {
                    st.play(2);
                    let (a, b) = (st.at(1), st.at(4));
                    st.go((a.0 - 60.0, a.1 - 30.0), a, 14);
                    st.play(8);
                    st.dock.press(a.0, a.1);
                    st.go(a, (b.0, b.1 - 4.0), 40);
                    st.play(6);
                    if let Some(hdx_island::DockEffect::Reorder(from, to)) = st.dock.release(b.0, b.1 - 4.0, &st.m) {
                        let app = st.m.apps.remove(from);
                        st.m.apps.insert(to, app);
                    }
                    st.play(12);
                    st.dock.pointer_left();
                    st.play(24);
                }
            }
        }
    }

    let base = Config::default();
    let isle = |name: &str, id: ThemeId| {
        let mut cfg = base.clone();
        cfg.appearance.theme = id;
        let t = resolve(&cfg.appearance, &Found::default());
        let mut i = Isle { film: Film { out: out.join(name), n: 0, fonts: &fonts, images: &images }, island: Island::default(), m: known(), cfg, t };
        for _ in 0..40 {
            i.island.step(FRAME, &i.m, &i.cfg, &i.t, true);
            i.island.frame(&i.m, &i.cfg, &i.t, Tr::new(Lang::Tr, ""));
        }
        i
    };
    let wanted = |name: &str| only.is_none_or(|o| name.contains(o.as_str()));
    for (name, id) in [("isle-open-glass", ThemeId::HyperGlass), ("isle-open-liquid", ThemeId::LiquidGlass)] {
        if wanted(name) {
            let mut i = isle(name, id);
            i.play(4);
            i.island.show_tab(Tab::Home, &i.cfg);
            i.play(100);
            i.click(&hdx_island::Action::Tab(Tab::System));
            i.play(40);
            i.click(&hdx_island::Action::Tab(Tab::Timers));
            i.play(36);
            i.click(&hdx_island::Action::CountdownSet(25));
            i.play(12);
            i.click(&hdx_island::Action::TimerToggle);
            i.play(60);
            i.island.close();
            i.play(40);
        }
    }
    if wanted("isle-alerts") {
        let mut i = isle("isle-alerts", ThemeId::HyperGlass);
        for told in [Told::Lock(Lock::Caps, true), Told::Microphone(false), Told::Drive('E', true), Told::Internet(true), Told::Version("2.4.0".into())] {
            i.island.tell(told, &mut i.m, &i.cfg);
            i.play(44);
        }
    }
    for (name, id) in [("isle-beside-glass", ThemeId::HyperGlass), ("isle-beside-liquid", ThemeId::LiquidGlass), ("isle-beside-light", ThemeId::Light)] {
        if wanted(name) {
            let mut i = isle(name, id);
            i.m.track = Some(hdx_media::Track {
                title: "Gece Sürüşü".into(),
                artist: "Kaymak".into(),
                playing: true,
                duration_ms: 214_000,
                updated_at_ms: i.m.now,
                rate: 1.0,
                ..Default::default()
            });
            i.m.art = Some(art);
            i.play(40);
            i.m.timers.countdown.toggle(i.m.now);
            i.play(70);
            i.m.timers.countdown.reset();
            i.play(50);
            // It opens and closes with the drop outside.
            i.m.timers.countdown.toggle(i.m.now);
            i.play(60);
            i.island.show_tab(Tab::Timers, &i.cfg);
            i.play(40);
            i.island.close();
            i.play(80);
        }
    }
    if wanted("isle-todo") {
        let mut i = isle("isle-todo", ThemeId::HyperGlass);
        i.m.lists.tasks = ["Kirayı öde", "Süt al", "Toplantıyı ara"].map(|t| hdx_core::lists::Task { text: t.into(), ..Default::default() }).to_vec();
        i.island.show_tab(Tab::Todo, &i.cfg);
        i.play(40);
        i.click(&hdx_island::Action::TaskDone(1));
        i.play(50);
    }
    for (name, id) in [("start-open-glass", ThemeId::HyperGlass), ("start-open-liquid", ThemeId::LiquidGlass)] {
        if wanted(name) {
            let mut cfg = base.clone();
            cfg.appearance.theme = id;
            let t = resolve(&cfg.appearance, &Found::default());
            let mut film = Film { out: out.join(name), n: 0, fonts: &fonts, images: &images };
            let a = |n: &str| Answer { kind: Kind::App, name: n.into(), detail: String::new(), target: n.into() };
            let names = ["Dosyalar", "Tarayıcı", "Müzik", "Notlar", "Terminal", "Fotoğraflar", "Ayarlar", "Hesap", "Takvim", "Kamera", "Harita", "Posta", "Saat", "Oyunlar"];
            let mut sm = StartModel { pinned: names[..6].iter().map(|n| a(n)).collect(), all: names.iter().map(|n| a(n)).collect(), user: "Kaymak".into(), ..Default::default() };
            sm.images.insert("Müzik".into(), Logo { id: art, full: true });
            let mut st = Start::default();
            st.open(DockEdge::Bottom);
            for _ in 0..50 {
                st.step(FRAME, &cfg, true);
                let f = st.frame(&sm, &cfg, &t, Tr::new(Lang::Tr, ""));
                let mut m = wallpaper((f.canvas.0 * K) as u32, (f.canvas.1 * K) as u32);
                show(&mut m, &f.scene, f.pane, Shape { rect: f.body, radius: f.radius, shoulder: None, drop: None }, &f.beads, &t, &images, &fonts, K);
                film.save(&m);
            }
        }
    }
}
