//! The real island and the real settings, drawn by a web page instead of by
//! Windows. Player, volume, battery and counters are samples kept in here;
//! everything that reacts to them is the code the app runs.
//!
//! The page calls plain functions with numbers and reads pictures as JSON.

use std::cell::RefCell;

use hdx_core::calendar::{Date, Moment};
use hdx_core::config::Appearance;
use hdx_core::config::Config;
use hdx_core::config::Tab;
use hdx_core::dock::{App as DockApp, Click, Window as DockWindow};
use hdx_core::geom::Anchor;
use hdx_core::i18n::Tr;
use hdx_core::lists::Task;
use hdx_core::theme::{Backdrop, Found, Theme, ThemeId, resolve};
use hdx_core::wallpapers::Pick;
use hdx_core::weather::{DayAhead, Report, Sky};
use hdx_core::{RectF, Rgba};
use hdx_island::{Answer, Battery, Effect, Frame, Island, Key as IslandKey, Kind, Lock, Logo, Lyrics, Model, Peek, Process, SHOULDER, Shelved, Told, Volume, find_in};
use hdx_island::{Dock, DockEffect, DockModel, Status};
use hdx_media::{Command, Track};
use hdx_renderer::lens::{self, Maps};
use hdx_renderer::path::{Seg, hanging};
use hdx_renderer::{Align, Cmd, Paint, Path, Scene};
use hdx_settings::{Change, Command as Ask, Key as SettingsKey, Settings, WINDOW};
use hdx_system_monitor::Raw;
use serde_json::{Value, json};

/// Title, length in seconds, and the colour its sample cover gives.
/// In the order of the page's `LOGOPICS`.
const LOGO_HOSTS: [&str; 6] = ["claude.ai", "chatgpt.com", "gemini.google.com", "grok.com", "www.perplexity.ai", "www.kimi.com"];

/// Words for the sample songs, written for this page.
const WORDS: [&[&str]; 3] = [
    &["Farlar yolu tek tek açıyor", "Şehir arkada uyuyor", "Radyoda bilmediğim bir şarkı", "Ben yine de söylüyorum"],
    &["Dalgalar ışığı topluyor", "İskele boş, rüzgâr serin", "Bir vapur daha geçiyor", "Ben burada bekliyorum"],
    &["Yol uzun, depo dolu", "Haritayı katlayıp attım", "Her tabela yeni bir ad", "Gideceğim yeri sonra bulurum"],
];

const SONGS: [(&str, u64, u32); 3] = [("Gece Sürüşü", 214, 0xF3A712), ("Kıyı Işıkları", 187, 0x2EC4B6), ("Uzun Yol", 251, 0xF25F8A)];

struct Demo {
    cfg: Config,
    island: Island,
    model: Model,
    settings: Settings,
    song: usize,
    screen: (f32, f32),
    fit: f32,
    inside: bool,
    at: (f32, f32),
    sampled: u64,
    samples: u64,
    levelled: u64,
    drawn: Option<(Frame, (f32, f32), f32)>,
    drawn_settings: Option<Scene>,
    settings_moving: bool,
    /// How many of the machine's news were shown.
    shown: usize,
    /// A wallpaper on its way, and when it is there.
    wall_at: u64,
    /// The page's wallpaper the island has just put up.
    wall_shown: Option<usize>,
    counted: u64,
    known: Vec<Answer>,
    /// What the page has to do: 1 open the settings, 2 say that a button
    /// needs Windows, 3 close the settings.
    /// Only for what is behind the island.
    seen: Found,
    wish: u32,
    dock: Dock,
    dock_model: DockModel,
    dock_at: (f32, f32),
    dock_k: f32,
    dock_body: RectF,
    dock_in: bool,
    dock_drawn: Option<(Scene, (f32, f32), f32)>,
}

/// The dock's sample apps: invented names, letter tiles, two of them open.
fn dock_apps() -> Vec<DockApp> {
    ["Dosyalar", "Tarayıcı", "Müzik", "Notlar", "Terminal", "Fotoğraflar", "Takvim"]
        .iter()
        .enumerate()
        .map(|(i, n)| DockApp {
            key: n.to_lowercase(),
            name: (*n).into(),
            shortcut: Some(format!("{n}.lnk")),
            icon_of: (*n).into(),
            windows: if i < 3 && i != 2 { vec![DockWindow { id: i as u64 + 1, title: (*n).into(), ..Default::default() }] } else { Vec::new() },
            pinned: true,
        })
        .collect()
}

thread_local! {
    static DEMO: RefCell<Demo> = RefCell::new(Demo::new());
    static LENS: RefCell<Maps> = RefCell::new(Maps::default());
    static OUT: RefCell<String> = const { RefCell::new(String::new()) };
}

fn with<T>(f: impl FnOnce(&mut Demo) -> T) -> T {
    DEMO.with_borrow_mut(f)
}

/// Leaves `v` for the page to read at `text()` and gives its length.
fn give(v: Value) -> usize {
    OUT.with_borrow_mut(|o| {
        *o = v.to_string();
        o.len()
    })
}

impl Demo {
    fn new() -> Self {
        let mut model = Model { battery: Some(Battery { percent: 82, plugged: false }), volume: Some(Volume { level: 0.46, muted: false }), ..Default::default() };
        // Quiet at first, so that a Hyper Island has a reason to hide.
        model.track = Some(Track { playing: false, ..track(0, 0) });
        // The page's own pictures stand in for the services'.
        model.walls.yours = Some(100);
        model.walls.pictures = ["Kâğıt", "Gökkuşağı", "Gün batımı", "Orman", "Gece"]
            .iter()
            .enumerate()
            .map(|(i, t)| hdx_island::Wall { id: format!("ps-{}", i + 1), title: (*t).into(), image: Some(101 + i as u64) })
            .collect();
        model.art = Some(1);
        model.art_color = Some(Rgba::rgb(SONGS[0].2));
        // Samples: the page asks no service for the weather.
        let day = |d, sky, high, low| DayAhead { date: Date::new(2026, 12, d), sky, high, low };
        model.weather = Some(Report {
            place: "Örnek şehir".into(),
            country: "TR".into(),
            now: 9.0,
            feels: 7.0,
            sky: Sky::Partly,
            words: "wx.partly",
            is_day: true,
            days: vec![day(19, Sky::Partly, 11.0, 4.0), day(20, Sky::Rain, 9.0, 5.0), day(21, Sky::Clear, 12.0, 3.0)],
        });
        // The same six logos as the program's; the page draws them (ids 200 on).
        for (i, h) in LOGO_HOSTS.iter().enumerate() {
            model.logos.insert((*h).into(), Logo { id: 200 + i as u64, full: true });
        }
        model.shelf = [
            r"C:\Users\Kaymak\Masaüstü\tatil.heic",
            r"C:\Users\Kaymak\Müzik\kayit.wav",
            r"C:\Users\Kaymak\Videolar\klip.mov",
            r"C:\Users\Kaymak\Belgeler\rapor.docx",
            r"C:\Users\Kaymak\Masaüstü\ekran.png",
        ]
        .into_iter()
        .map(|p| Shelved::new(p.into()))
        .collect();
        let task = |text: &str, due, done| Task { text: text.into(), due, done, told: false };
        model.lists.tasks = vec![task("Kirayı öde", None, false), task("Süt al", None, false), task("Faturayı gönder", None, true)];
        model.lists.notes = vec!["Alışveriş\n\nsüt, ekmek, kahve\nfiltre kâğıdı".into(), "Oyun fikri: ada savunması".into()];
        ["İzmir", "Yarın 18:00'de görüşelim", "https://github.com/LegendKaymak"].into_iter().for_each(|c| model.push_copy(c.into()));
        model.processes = [("Chrome", 6.4, 1_900, false), ("Discord", 1.2, 640, false), ("Spotify", 0.8, 410, false), ("explorer", 0.2, 180, true), ("Steam", 0.1, 300, false)]
            .map(|(n, cpu, mb, fixed)| Process { name: n.into(), cpu, memory: mb << 20, fixed })
            .to_vec();
        let mut d = Self {
            cfg: Config {
                appearance: Appearance { theme: ThemeId::LiquidGlass, ..Default::default() },
                // The page shows the dock too.
                dock: hdx_core::config::Dock { enabled: true, ..Default::default() },
                ..Default::default()
            },
            island: Island::default(),
            model,
            settings: Settings::default(),
            song: 0,
            screen: (1280.0, 720.0),
            fit: 1.0,
            inside: false,
            at: (0.0, 0.0),
            sampled: 0,
            samples: 0,
            levelled: 0,
            drawn: None,
            drawn_settings: None,
            settings_moving: false,
            shown: 0,
            wall_at: 0,
            wall_shown: None,
            counted: 0,
            seen: Found::default(),
            wish: 0,
            dock: Dock::default(),
            dock_model: DockModel { apps: dock_apps(), front: Some(1), ..Default::default() },
            dock_at: (0.0, 0.0),
            dock_k: 1.0,
            dock_body: RectF::default(),
            dock_in: false,
            dock_drawn: None,
            known: known(),
        };
        (0..60).for_each(|_| d.sample());
        d
    }

    fn found(&self) -> Found {
        Found { bright: self.seen.bright, system: Some(Rgba::rgb(0x4CA3E8)), wallpaper: Some(Rgba::rgb(0xF0A67C)), artwork: Some(Rgba::rgb(SONGS[self.song].2)) }
    }

    fn theme(&self) -> Theme {
        let mut a = self.cfg.appearance.clone();
        a.blur &= self.cfg.performance.allows_blur();
        resolve(&a, &self.found())
    }

    fn tr(&self) -> Tr {
        Tr::new(self.cfg.general.language, "tr-TR")
    }

    fn scale(&self) -> f32 {
        self.cfg.island.scale * self.fit
    }

    fn hidden(&self) -> bool {
        !self.cfg.island.enabled || self.cfg.performance.gaming_mode
    }

    fn sample(&mut self) {
        let i = self.samples;
        self.samples += 1;
        let x = i as f64;
        let busy = |j: u64| ((j as f64 * 0.31).sin() * 16.0 + 28.0 + (j as f64 * 1.7).cos() * 7.0) as u64;
        let idle = (0..=i).map(|j| 100 - busy(j)).sum();
        let net = (0..=i).map(|j| ((j as f64 * 0.23).sin() * 900_000.0 + 1_100_000.0) as u64).sum();
        self.model.monitor.push(Raw {
            at_ms: i * 1000,
            cpu: Some((idle, (i + 1) * 100)),
            memory: Some(((9 << 30) + ((x * 0.12).sin() * 3e8 + 3e8) as u64, 16 << 30)),
            net: Some((net, i * 61_000)),
            gpu: Some(((x * 0.22).sin() * 12.0 + 22.0) as f32),
            disk: Some((212 << 30, 476 << 30)),
            uptime_ms: 15_120_000 + i * 1000,
        });
    }

    fn play(&mut self, by: usize) {
        self.song = (self.song + by) % SONGS.len();
        self.model.track = Some(track(self.song, self.model.now));
        self.model.art = Some(self.song as u64 + 1);
        self.model.art_color = Some(Rgba::rgb(SONGS[self.song].2));
    }

    fn carry_out(&mut self, e: Option<Effect>) {
        let now = self.model.now;
        match e {
            Some(Effect::Media(c)) => match c {
                Command::Next => self.play(1),
                Command::Previous => self.play(SONGS.len() - 1),
                Command::PlayPause | Command::Seek(_) => {
                    if let Some(t) = &mut self.model.track {
                        t.position_ms = if let Command::Seek(p) = c { (p * t.duration_ms as f32) as u64 } else { t.position(now) };
                        t.updated_at_ms = now;
                        t.playing ^= c == Command::PlayPause;
                    }
                }
            },
            Some(Effect::SetVolume(v)) => {
                self.model.volume = Some(Volume { level: v, muted: v <= 0.0 });
                if self.cfg.island.volume_peek {
                    self.island.peek(Peek::Volume, now);
                }
            }
            Some(Effect::ToggleMute) => {
                if let Some(v) = &mut self.model.volume {
                    v.muted = !v.muted;
                }
            }
            Some(Effect::OpenSettings) => self.wish = 1,
            Some(Effect::SetTheme(id)) => self.cfg.appearance.theme = id,
            Some(Effect::GamingMode) => self.cfg.performance.gaming_mode = true,
            Some(Effect::Keyboard | Effect::Lists) => {}
            Some(Effect::Find(q)) => self.model.found = find_in(&q, &self.known),
            Some(Effect::Open(_) | Effect::Browse(_)) => self.wish = 2,
            Some(Effect::Copy(t)) => {
                self.model.push_copy(t);
                self.island.peek(Peek::Copied, now);
            }
            Some(Effect::End(n)) => self.model.processes.retain(|p| p.name != n),
            Some(Effect::Toggle(q)) => q.toggle(&mut self.cfg),
            Some(Effect::WallSection(s)) => self.model.walls.section = s,
            Some(Effect::SetWall(p)) => {
                self.model.walls.busy = Some(p);
                self.wall_at = now + 900;
            }
            Some(Effect::SetPlace(_) | Effect::Locate) => self.model.weather_said = Some("wx.demo"),
            // Files, the screen and the microphone are Windows' to give.
            Some(Effect::Shot(_) | Effect::Convert(..) | Effect::Reveal(_) | Effect::DragOut(_)) => {
                self.model.work = None;
                self.wish = 2;
            }
            Some(Effect::Shelf) => {}
            None => {}
        }
    }

    fn units(&self, x: f32, y: f32) -> (f32, f32) {
        ((x - self.at.0) / self.scale(), (y - self.at.1) / self.scale())
    }

    /// Whether the island takes the pointer at this place of the screen.
    fn feels(&self, x: f32, y: f32) -> bool {
        let b = self.island.resting_body(&self.model, &self.cfg);
        let k = self.scale();
        let mut r = RectF::new(self.at.0 + b.x * k, self.at.1 + b.y * k, b.w * k, b.h * k);
        if self.island.is_open() {
            // As in the app: open, it reaches to the screen's edge.
            let g = self.cfg.island.away() * k + 1.0;
            r = match self.cfg.island.place() {
                Anchor::TopCenter | Anchor::TopLeft | Anchor::TopRight => RectF { y: r.y - g, h: r.h + g, ..r },
                Anchor::BottomCenter => RectF { h: r.h + g, ..r },
                Anchor::LeftEdge => RectF { x: r.x - g, w: r.w + g, ..r },
                Anchor::RightEdge => RectF { w: r.w + g, ..r },
            };
        }
        !self.hidden() && r.contains(x, y)
    }

    /// Whether the dock takes the pointer here: on its body, and while the
    /// pointer is on it, over the room its grown buttons take too.
    fn dock_feels(&self, x: f32, y: f32) -> bool {
        let (b, k) = (self.dock_body, self.dock_k);
        use hdx_core::config::DockEdge;
        let extra = if self.dock_in { self.cfg.dock.size * 0.65 } else { 0.0 };
        let zone = match self.cfg.dock.edge {
            DockEdge::Bottom => RectF { y: b.y - extra, h: b.h + extra, ..b },
            DockEdge::Left => RectF { w: b.w + extra, ..b },
            DockEdge::Right => RectF { x: b.x - extra, w: b.w + extra, ..b },
        };
        self.cfg.dock.enabled && zone.contains((x - self.dock_at.0) / k, (y - self.dock_at.1) / k)
    }

    fn dock_pointer(&mut self, kind: u32, x: f32, y: f32) -> bool {
        let (u, v) = ((x - self.dock_at.0) / self.dock_k, (y - self.dock_at.1) / self.dock_k);
        match kind {
            0 | 1 => {
                self.dock_in = true;
                self.dock.pointer_moved(u, v);
            }
            2 => self.dock.press(u, v),
            3 => {
                if let Some(e) = self.dock.release(u, v, &self.dock_model) {
                    self.dock_effect(e);
                }
            }
            _ => {
                self.dock_in = false;
                self.dock.pointer_left();
            }
        }
        true
    }

    /// What a click on the dock does here: windows open, come and go.
    fn dock_effect(&mut self, e: DockEffect) {
        let m = &mut self.dock_model;
        match e {
            DockEffect::Weather => self.island.show_tab(Tab::Home, &self.cfg),
            // Windows' own panels.
            DockEffect::Quick | DockEffect::Notices | DockEffect::Corner | DockEffect::Icon(_) => self.wish = 2,
            DockEffect::Reorder(from, to) => {
                let app = m.apps.remove(from);
                m.apps.insert(to, app);
            }
            DockEffect::Click(Click::Launch(s)) => {
                let id = 100 + m.now;
                if let Some(a) = m.apps.iter_mut().find(|a| a.shortcut.as_deref() == Some(s.as_str())) {
                    a.windows.push(DockWindow { id, title: a.name.clone(), ..Default::default() });
                    m.front = Some(id);
                }
            }
            DockEffect::Click(Click::Focus(id)) => {
                m.apps.iter_mut().flat_map(|a| a.windows.iter_mut()).filter(|w| w.id == id).for_each(|w| w.minimized = false);
                m.front = Some(id);
            }
            DockEffect::Click(Click::Minimize(id)) => {
                m.apps.iter_mut().flat_map(|a| a.windows.iter_mut()).filter(|w| w.id == id).for_each(|w| w.minimized = true);
                m.front = None;
            }
            DockEffect::Click(Click::Nothing) => {}
            DockEffect::Close(id) => {
                m.apps.iter_mut().for_each(|a| a.windows.retain(|w| w.id != id));
                m.front = m.front.filter(|f| *f != id);
                m.apps.retain(|a| a.pinned || !a.windows.is_empty());
            }
            DockEffect::Start => self.wish = 2,
            DockEffect::Lower => m.lowered = !m.lowered,
            DockEffect::Search => {
                if !self.hidden() {
                    self.island.show_tab(Tab::Search, &self.cfg);
                }
            }
        }
    }

    fn moved(&mut self, x: f32, y: f32, held: bool) -> bool {
        if held && self.inside || self.feels(x, y) {
            self.inside = true;
            let (u, v) = self.units(x, y);
            let e = self.island.pointer_moved(u, v, &self.model);
            self.carry_out(e);
        } else if self.inside {
            self.left();
        }
        self.inside
    }

    fn left(&mut self) {
        self.inside = false;
        self.island.pointer_left(self.model.now);
    }

    fn released(&mut self, x: f32, y: f32) {
        if self.inside {
            let (u, v) = self.units(x, y);
            let e = self.island.release(u, v, &mut self.model, &self.cfg);
            self.carry_out(e);
        }
    }

    fn tick(&mut self, dt: f32) -> Value {
        let now = self.model.now;
        self.island.advance(&mut self.model, &self.cfg);
        // The samples' own words, written for this page.
        if self.cfg.media.lyrics
            && let Some(t) = &self.model.track
            && !self.model.lyrics.are_for(t)
        {
            let lines = WORDS[self.song % WORDS.len()].iter().cycle().take(40).enumerate();
            let lines = lines.map(|(i, w)| hdx_core::lyrics::Line { at_ms: 4_000 + i as u32 * 5_500, text: (*w).into() }).collect();
            self.model.lyrics = Lyrics { song: (t.title.clone(), t.artist.clone()), lines, looking: false };
        }
        // The song ends: the next one starts and shows itself.
        if self.model.track.as_ref().is_some_and(|t| t.playing && t.position(now) >= t.duration_ms) {
            self.play(1);
            self.island.peek(Peek::Track, now);
        }
        if self.model.walls.busy.is_some() && now >= self.wall_at {
            let w = &mut self.model.walls;
            w.current = w.busy.take().unwrap_or_default();
            self.wall_shown = Some(match &w.current {
                Pick::Yours => 0,
                Pick::Picture(id) => w.pictures.iter().position(|p| p.id == *id).map_or(0, |i| i + 1),
            });
            self.wish = 4;
        }
        if let Some(f) = self.model.frames.as_mut().filter(|_| now >= self.counted + 1000) {
            self.counted = now;
            let x = now as f32 / 1000.0;
            f.push(Some(128.0 + (x * 0.9).sin() * 11.0 + (x * 2.3).cos() * 6.0));
        }
        if !self.hidden() && (self.island.wants_monitor() || self.model.frames.is_some()) && now >= self.sampled + u64::from(self.cfg.performance.interval()) {
            self.sampled = now;
            self.sample();
        }
        let meter = !self.hidden() && self.island.wants_meter(&self.model, &self.cfg);
        if meter && now >= self.levelled + 50 {
            self.levelled = now;
            let x = now as f32 / 1000.0;
            let beat = 1.0 - (x * 2.0).fract();
            self.model.push_level(beat * beat * 0.6 + (x * 7.3).sin().abs() * 0.22 + 0.05);
        }

        let t = self.theme();
        let motion = self.cfg.motion.enabled;
        let mut moving = self.island.step(dt, &self.model, &self.cfg, &t, motion);
        let frame = self.island.frame(&self.model, &self.cfg, &t, self.tr());
        moving |= self.island.restless();
        let (w, h) = Island::canvas(&self.cfg);
        let k = self.scale();
        let r = self.cfg.island.place().place(self.screen.0, self.screen.1, w * k, h * k, 0.0);
        self.at = (r.x, r.y);
        let dock = self.cfg.dock.enabled.then(|| {
            self.dock_model.now = now;
            let still = !self.dock.step(dt, &self.cfg, motion);
            self.dock_model.status = self.cfg.dock.status.then(|| Status::of(&self.model, &self.cfg, self.tr()));
            let mut f = self.dock.frame(&self.dock_model, &self.cfg, &t, self.tr());
            // The page's lens knows one piece of glass; the rims of the
            // buttons on it are drawn instead.
            let mut rims = Scene::default();
            for b in &f.beads {
                rims.drop(b.rect.offset(f.body.x, f.body.y), b.radius, &t, 0.0);
            }
            f.scene.cmds.splice(f.pane..f.pane, rims.cmds);
            (f, still && !self.dock.restless(now))
        });
        if let Some((_, still)) = &dock {
            moving |= !still;
        }
        let wait = if moving { 0 } else { self.island.wake_in(&self.model, &self.cfg).min(if meter { 50 } else { 1000 }) };
        let mut out = json!({ "hidden": self.hidden(), "open": self.island.is_open(), "hand": self.inside && self.island.over_button() || self.dock_in && self.dock.over_button(), "dockon": self.cfg.dock.enabled, "wait": wait, "wish": std::mem::take(&mut self.wish), "font": self.cfg.appearance.font, "wall": self.wall_shown.take() });
        let picture = (frame, self.at, k);
        if self.drawn.as_ref() != Some(&picture) {
            let f = &picture.0;
            // A notch's outline, in units and in the page's pixels.
            let shape = f.hangs.then(|| {
                let p = hanging(RectF { x: SHOULDER, y: 0.0, ..f.body }, f.radius, SHOULDER);
                [svg(&p), svg(&p.placed(k, 0.0, 0.0))]
            });
            out["frame"] = json!({
                "at": [self.at.0, self.at.1], "k": k, "size": [w, h],
                "body": [f.body.x, f.body.y, f.body.w, f.body.h], "r": f.radius,
                "blur": matches!(f.backdrop, Backdrop::Blur | Backdrop::Liquid), "liquid": f.backdrop == Backdrop::Liquid, "hangs": f.hangs, "shape": shape, "soft": f.soft, "shoulder": if f.hangs { SHOULDER } else { 0.0 }, "cmds": scene(&f.scene),
            });
            self.drawn = Some(picture);
        }
        if let Some((f, _)) = dock {
            let (w, h) = f.canvas;
            let k = (self.screen.0 / w).min(self.screen.1 / h).min(1.0);
            self.dock_k = k;
            self.dock_body = f.body;
            use hdx_core::config::DockEdge;
            let gap = self.cfg.dock.gap * k;
            self.dock_at = match self.cfg.dock.edge {
                DockEdge::Bottom => ((self.screen.0 - w * k) / 2.0, self.screen.1 - gap - f.body.bottom() * k),
                DockEdge::Left => (gap - f.body.x * k, (self.screen.1 - h * k) / 2.0),
                DockEdge::Right => (self.screen.0 - gap - f.body.right() * k, (self.screen.1 - h * k) / 2.0),
            };
            let picture = (f.scene, self.dock_at, k);
            if self.dock_drawn.as_ref() != Some(&picture) {
                let b = f.body;
                out["dock"] = json!({
                    "at": [self.dock_at.0, self.dock_at.1], "k": k, "size": [w, h], "body": [b.x, b.y, b.w, b.h], "r": f.radius,
                    "blur": matches!(t.backdrop, Backdrop::Blur | Backdrop::Liquid), "liquid": t.backdrop == Backdrop::Liquid, "soft": t.soft, "cmds": scene(&picture.0),
                });
                self.dock_drawn = Some(picture);
            }
        }
        out
    }

    fn set(&mut self, c: Option<Change>, cfg: Config) {
        if matches!(c, Some(Change::Config | Change::Run(_))) {
            // The font isn't part of a scene.
            self.drawn = None;
            self.drawn_settings = None;
        }
        match c {
            Some(Change::Config) => {
                let other = cfg.island.style != self.cfg.island.style;
                self.cfg = cfg;
                if other {
                    self.island.close();
                    self.island.peek(Peek::Hello, self.model.now);
                }
            }
            Some(Change::Run(Ask::Welcome)) => self.settings.start_welcome(),
            Some(Change::Run(Ask::Done)) => {
                self.wish = 3;
                self.island.peek(Peek::Hello, self.model.now);
            }
            Some(Change::Run(Ask::Defaults)) => self.cfg = Config { general: self.cfg.general.clone(), ..Config::default() },
            Some(Change::Run(_)) => self.wish = 2,
            Some(Change::Look) | None => {}
        }
    }
}

fn known() -> Vec<Answer> {
    let of = |kind, name: &str, detail: &str| Answer { kind, name: name.into(), detail: detail.into(), target: String::new() };
    let apps = ["Spotify", "Steam", "Discord", "Google Chrome", "Visual Studio Code", "Roblox Studio", "Blender", "Not Defteri", "Hesap Makinesi", "Ayarlar", "Paint", "Terminal"];
    let settings = ["Ekran ayarları", "Gece ışığı", "Ses ayarları", "Bluetooth ve cihazlar", "Wi-Fi", "Görev çubuğu ayarları", "Windows Update", "Oyun modu"];
    let files = [("soru.txt", "Masaüstü"), ("Proje Raporu.docx", "Belgeler"), ("wallpaper.png", "Resimler"), ("sunum.pptx", "Belgeler")];
    let files = files.map(|(n, d)| of(Kind::File, n, d));
    apps.map(|n| of(Kind::App, n, "")).into_iter().chain(settings.map(|n| of(Kind::Setting, n, ""))).chain(files).collect()
}

fn track(i: usize, now: u64) -> Track {
    let (title, seconds, _) = SONGS[i];
    Track {
        app_id: "Spotify.exe".into(),
        title: title.into(),
        artist: "Kaymak".into(),
        album: "Hyper".into(),
        playing: true,
        position_ms: if now == 0 { 92_000 } else { 0 },
        duration_ms: seconds * 1000,
        updated_at_ms: now,
        rate: 1.0,
        can_seek: true,
        art: None,
    }
}

// ---- Scenes as JSON ---------------------------------------------------------

fn color(c: Rgba) -> String {
    format!("#{:02x}{:02x}{:02x}{:02x}", c.0, c.1, c.2, c.3)
}

fn paint(p: &Paint) -> Value {
    match *p {
        Paint::Solid(c) => json!(color(c)),
        Paint::Linear { from, to, a, b } => json!([from.0, from.1, to.0, to.1, color(a), color(b)]),
        Paint::Glow { at, r, color: c } => json!([at.0, at.1, r, color(c), color(c.alpha(0.0))]),
    }
}

fn svg(p: &Path) -> String {
    p.0.iter()
        .map(|s| match *s {
            Seg::Move(a) => format!("M{:.2} {:.2}", a.0, a.1),
            Seg::Line(a) => format!("L{:.2} {:.2}", a.0, a.1),
            Seg::Cubic(a, b, c) => format!("C{:.2} {:.2} {:.2} {:.2} {:.2} {:.2}", a.0, a.1, b.0, b.1, c.0, c.1),
            Seg::Close => "Z".into(),
        })
        .collect()
}

fn scene(s: &Scene) -> Value {
    Value::Array(list(&s.cmds))
}

fn list(cmds: &[Cmd]) -> Vec<Value> {
    // The browser draws a soft layer like everything else.
    let one = |c: &Cmd| if let Cmd::Soft { cmds, .. } = c { list(cmds) } else { vec![command(c)] };
    cmds.iter().flat_map(one).collect()
}

fn command(c: &Cmd) -> Value {
    match c {
        Cmd::Fill { rect: r, radius, paint: p } => json!(["f", r.x, r.y, r.w, r.h, radius, paint(p)]),
        Cmd::Stroke { rect: r, radius, width, paint: p } => json!(["s", r.x, r.y, r.w, r.h, radius, width, paint(p)]),
        Cmd::FillPath { path, paint: p } => json!(["F", svg(path), paint(p)]),
        Cmd::StrokePath { path, width, paint: p } => json!(["S", svg(path), width, paint(p)]),
        Cmd::Text { text, rect: r, style, color: c } => {
            let align = match style.align {
                Align::Left => 0,
                Align::Center => 1,
                Align::Right => 2,
            };
            json!(["t", text, r.x, r.y, r.w, r.h, style.size, style.weight, align, style.wrap, color(*c)])
        }
        Cmd::Field { text, caret, rect: r, style, color: c, caret_color } => {
            let at = caret.map(|c| text[..c].encode_utf16().count());
            json!(["e", text, at, r.x, r.y, r.w, r.h, style.size, style.weight, style.wrap, color(*c), color(*caret_color)])
        }
        Cmd::Image { id, rect: r, radius } => json!(["i", id, r.x, r.y, r.w, r.h, radius]),
        Cmd::Push { rect: r, radius, opacity } => json!(["(", r.x, r.y, r.w, r.h, radius, opacity]),
        Cmd::Pop | Cmd::Soft { .. } => json!([")"]),
    }
}

// ---- What the page calls ----------------------------------------------------
// SAFETY, for every `no_mangle`: the names are this module's own and the page
// is the only one to call them, on one thread.

/// Where the last JSON is.
#[unsafe(no_mangle)]
pub extern "C" fn text() -> *const u8 {
    OUT.with_borrow(|o| o.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn screen(w: f32, h: f32, fit: f32) {
    with(|d| {
        d.screen = (w, h);
        d.fit = fit;
    });
}

/// The time: milliseconds on a steady clock, then the local date and time.
#[unsafe(no_mangle)]
pub extern "C" fn clock(now: f64, year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32) {
    with(|d| {
        let first = d.model.now == 0;
        d.model.now = now as u64;
        d.model.moment = Moment { date: Date::new(year, month, day), hour, minute, second };
        if first {
            // Due in an hour and a half from now, whenever that is.
            d.model.lists.tasks[0].due = Some(hdx_core::lists::minute(&d.model.moment) + 90);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn tick(dt: f32) -> usize {
    give(with(|d| d.tick(dt)))
}

/// 0 move, 1 move with the button held, 2 press, 3 release, 4 leave.
/// Whether the island took it.
#[unsafe(no_mangle)]
pub extern "C" fn pointer(kind: u32, x: f32, y: f32) -> bool {
    with(|d| {
        // The island lies above the dock; the dock keeps a pointer it holds.
        let held = d.dock_in && matches!(kind, 1 | 3);
        if held || !d.inside && kind != 4 && d.dock_feels(x, y) {
            return d.dock_pointer(kind, x, y);
        }
        if d.dock_in {
            d.dock_pointer(4, 0.0, 0.0);
        }
        island_pointer(d, kind, x, y)
    })
}

fn island_pointer(d: &mut Demo, kind: u32, x: f32, y: f32) -> bool {
    match kind {
        0 | 1 => d.moved(x, y, kind == 1),
        2 => {
            let took = d.moved(x, y, false);
            if took {
                let (u, v) = d.units(x, y);
                let e = d.island.press(u, v, &d.model);
                d.carry_out(e);
            }
            took
        }
        3 => {
            d.released(x, y);
            d.inside
        }
        _ => {
            if d.inside {
                d.left();
            }
            false
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn wheel(up: bool) -> bool {
    with(|d| {
        if d.inside {
            let e = d.island.wheel(up, &d.model);
            d.carry_out(e);
        }
        d.inside
    })
}

/// A letter was typed.
#[unsafe(no_mangle)]
pub extern "C" fn letter(c: u32) {
    with(|d| {
        if let Some(c) = char::from_u32(c) {
            let e = d.island.typed(c.encode_utf8(&mut [0; 4]), &mut d.model);
            d.carry_out(e);
        }
    });
}

/// Makes the maps of liquid glass for a body of `w` by `h` pixels.
#[unsafe(no_mangle)]
pub extern "C" fn lens(w: u32, h: u32, scale: f32, radius: f32, shoulder: f32) {
    LENS.set(lens::maps(w, h, scale, radius, (shoulder > 0.0).then_some(shoulder)));
}

/// One of them, as BGRA bytes: 0 the bend, 1 what is diffused, 2 the light.
#[unsafe(no_mangle)]
pub extern "C" fn lens_map(which: u32) -> *const u8 {
    LENS.with_borrow(|l| [&l.bend, &l.soft, &l.light][which.min(2) as usize].as_ptr())
}

/// How bright the desktop is behind the island, 0 to 1.
#[unsafe(no_mangle)]
pub extern "C" fn behind(light: f32) -> bool {
    with(|d| d.seen.see(light))
}

/// 0 the hotkey, 1 Escape, 2 left, 3 right, 4 next, 5 previous, 6 Enter,
/// 7 Space, 8 up, 9 down, 10 Backspace, 11 Delete, 12 Home, 13 End, 14
/// select all. Whether the island took it.
#[unsafe(no_mangle)]
pub extern "C" fn key(k: u32) -> bool {
    with(|d| {
        if k == 0 {
            if !d.hidden() {
                d.island.toggle(&d.model, &d.cfg);
            }
            return true;
        }
        if !d.island.is_open() {
            return false;
        }
        let k = match k {
            1 => IslandKey::Escape,
            2 => IslandKey::Left,
            3 => IslandKey::Right,
            4 => IslandKey::Next,
            5 => IslandKey::Previous,
            6 => IslandKey::Enter,
            8 => IslandKey::Up,
            9 => IslandKey::Down,
            10 => IslandKey::Backspace,
            11 => IslandKey::Delete,
            12 => IslandKey::Home,
            13 => IslandKey::End,
            14 => IslandKey::SelectAll,
            _ => IslandKey::Space,
        };
        let e = d.island.key(k, &mut d.model, &d.cfg);
        d.carry_out(e);
        true
    })
}

/// Things that happen to a PC: 0 the next song, 1 a volume key, 2 the
/// charger, 3 a ten-second timer, 4 bring a hidden island back, 5 play or
/// pause.
#[unsafe(no_mangle)]
pub extern "C" fn happen(what: u32) {
    with(|d| {
        let now = d.model.now;
        match what {
            0 => {
                d.play(1);
                d.island.peek(Peek::Track, now);
            }
            1 => {
                let level = d.model.volume.map_or(0.5, |v| if v.level > 0.9 { 0.2 } else { v.level + 0.08 });
                d.carry_out(Some(Effect::SetVolume(level)));
            }
            2 => {
                if let Some(b) = &mut d.model.battery {
                    b.plugged = !b.plugged;
                }
                d.island.peek(Peek::Power, now);
            }
            3 => {
                d.model.timers.countdown.set(10_000);
                d.model.timers.countdown.toggle(now);
                d.island.close();
            }
            5 => d.carry_out(Some(Effect::Media(Command::PlayPause))),
            9 => {
                d.cfg.strip.on = true;
                d.island.close();
                d.model.frames = if d.model.frames.is_some() { None } else { Some(Default::default()) };
            }
            6 | 7 => d.island.tell(Told::Lock(Lock::Caps, what == 6), &mut d.model, &d.cfg),
            // One thing after the other, each time it is asked for.
            8 => {
                let all = [
                    Told::Lock(Lock::Caps, true),
                    Told::Language("EN".into(), "English".into()),
                    Told::Microphone(false),
                    Told::Output("Kulaklık (Bluetooth)".into()),
                    Told::Brightness(0.8),
                    Told::BatteryLow,
                    Told::BatteryFull,
                    Told::Drive('E', true),
                    Told::Internet(false),
                    Told::Internet(true),
                ];
                let t = all[d.shown % all.len()].clone();
                d.shown += 1;
                d.model.battery = match t {
                    Told::BatteryLow => Some(Battery { percent: 20, plugged: false }),
                    Told::BatteryFull => Some(Battery { percent: 100, plugged: true }),
                    _ => d.model.battery,
                };
                d.island.tell(t, &mut d.model, &d.cfg);
            }
            _ => {
                d.cfg.island.enabled = true;
                d.cfg.performance.gaming_mode = false;
            }
        }
    });
}

/// The settings from their first page, or the steps of the first start.
#[unsafe(no_mangle)]
pub extern "C" fn settings_open(welcome: bool) {
    with(|d| {
        d.settings = Settings::default();
        if welcome {
            d.settings.start_welcome();
        }
    });
}

/// The settings' size in units: width, then height.
#[unsafe(no_mangle)]
pub extern "C" fn settings_size(height: bool) -> f32 {
    if height { WINDOW.1 } else { WINDOW.0 }
}

/// As `pointer`, in the settings window's units; 5 and 6 are the wheel up
/// and down.
#[unsafe(no_mangle)]
pub extern "C" fn settings_pointer(kind: u32, x: f32, y: f32) -> bool {
    with(|d| {
        let mut cfg = d.cfg.clone();
        let c = match kind {
            0 | 1 => d.settings.pointer_moved(x, y, &mut cfg),
            2 => {
                d.settings.pointer_moved(x, y, &mut cfg);
                d.settings.press(x, y, &mut cfg)
            }
            3 => d.settings.release(x, y, &mut cfg),
            5 | 6 => d.settings.wheel(kind == 5),
            _ => d.settings.pointer_left(),
        };
        d.set(c, cfg);
        d.settings.over_button()
    })
}

/// 2 left, 3 right, 4 next, 5 previous, 6 Enter, 8 up, 9 down.
#[unsafe(no_mangle)]
pub extern "C" fn settings_key(k: u32) {
    with(|d| {
        let k = match k {
            2 => SettingsKey::Left,
            3 => SettingsKey::Right,
            4 => SettingsKey::Next,
            5 => SettingsKey::Previous,
            8 => SettingsKey::Up,
            9 => SettingsKey::Down,
            _ => SettingsKey::Enter,
        };
        let mut cfg = d.cfg.clone();
        let c = d.settings.key(k, &mut cfg);
        d.set(c, cfg);
    });
}

/// Whether something in the settings window still moves.
#[unsafe(no_mangle)]
pub extern "C" fn settings_moving() -> bool {
    with(|d| d.settings_moving)
}

/// The settings window's picture after `dt` seconds, or 0 when it is the
/// same. `again` draws it anyway.
#[unsafe(no_mangle)]
pub extern "C" fn settings_frame(again: bool, dt: f32) -> usize {
    with(|d| {
        d.settings_moving = d.settings.step(dt, &d.cfg, true);
        let (found, tr) = (d.found(), d.tr());
        let mut t = d.settings.theme(&d.cfg, &found);
        if !d.cfg.performance.allows_blur() {
            t.backdrop = Backdrop::Solid;
        }
        let s = d.settings.frame(&d.cfg, &t, &found, &d.model, tr);
        d.settings_moving |= d.settings.restless();
        if !again && d.drawn_settings.as_ref() == Some(&s) {
            return 0;
        }
        let n = give(
            json!({ "bar": color(t.tint), "ink": color(t.ink), "blur": t.backdrop == Backdrop::Blur, "title": tr.get(if d.settings.in_welcome() { "wel.title" } else { "set.title" }), "cmds": scene(&s) }),
        );
        d.drawn_settings = Some(s);
        n
    })
}
