//! Somebody who clicks, types and drags anywhere, at any time, while what is
//! shown changes under their hands. Nothing may panic, and every picture must
//! have real places in it. The same number brings the same run again:
//! `ISLERA_MONKEY=<number> cargo test -p hdx-settings --test monkey`.

use hdx_core::calendar::{Date, Moment};
use hdx_core::config::{Config, DockEdge, Pace, Screen, Style, Tab};
use hdx_core::corner::Id;
use hdx_core::dock::{Pin, Window};
use hdx_core::i18n::{Lang, Tr};
use hdx_core::lists::{Task, task_from};
use hdx_core::news::Brought;
use hdx_core::panel::{Net, Notice, Output, Switches};
use hdx_core::theme::{Found, ThemeId, resolve};
use hdx_core::wallpapers::Section;
use hdx_core::weather::{DAYS, DayAhead, Report, Sky};
use hdx_island::{
    Answer, Battery, CornerIcon, Dock, DockEffect, DockModel, Effect, Frames, Island, Key, Kind, Logo, Menu, MenuFacts, MenuOf, Model, Panel, PanelEffect, PanelKind, PanelModel,
    Peek, Process, Shelved, Start, StartEffect, StartModel, Status, Told, Volume, Wall, find_in,
};
use hdx_media::Track;
use hdx_settings::{Key as SettingsKey, Settings, WINDOW};
use hdx_system_monitor::Raw;

struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn of(&mut self, n: usize) -> usize {
        (self.next() >> 11) as usize % n.max(1)
    }
    fn one_in(&mut self, n: usize) -> bool {
        self.of(n) == 0
    }
    fn part(&mut self) -> f32 {
        self.of(1001) as f32 / 1000.0
    }
    fn pick<T: Clone>(&mut self, all: &[T]) -> T {
        all[self.of(all.len())].clone()
    }
    fn words(&mut self) -> String {
        self.pick(&[
            "",
            " ",
            "a",
            "İI",
            "Kirayı öde yarın 18:00",
            "10 dk sonra çay",
            "at 25 saat 99",
            "12,5*(3+4)",
            "2^-1",
            "((((",
            "https://example.com/a?b=c",
            "chat.example.com",
            "#ff8800",
            "👩‍👩‍👧‍👦🏳️‍🌈",
            "العربية עברית",
            "\u{202e}evil\u{0}",
            "satır\nsatır\n\nsatır",
            "e\u{301}e\u{301}e\u{301}",
            "日本語のとても長い名前",
        ])
        .to_string()
            + &"uzun metin ".repeat(if self.one_in(9) { 60 } else { 0 })
    }
    fn at(&mut self, size: (f32, f32)) -> (f32, f32) {
        (self.part() * (size.0 + 40.0) - 20.0, self.part() * (size.1 + 40.0) - 20.0)
    }
    fn logo(&mut self) -> Option<Logo> {
        self.one_in(2).then(|| Logo { id: self.of(9) as u64 + 1, full: self.one_in(2) })
    }
    fn answer(&mut self) -> Answer {
        let kind = self.pick(&[Kind::App, Kind::File, Kind::Folder, Kind::Setting]);
        Answer { kind, name: self.words(), detail: self.words(), target: self.words() }
    }
    fn answers(&mut self) -> Vec<Answer> {
        (0..self.pick(&[0, 0, 1, 3, 9, 60])).map(|_| self.answer()).collect()
    }
    fn key(&mut self) -> Key {
        self.pick(&[
            Key::Escape,
            Key::Left,
            Key::Right,
            Key::Next,
            Key::Next,
            Key::Previous,
            Key::Enter,
            Key::Enter,
            Key::Space,
            Key::Up,
            Key::Down,
            Key::Backspace,
            Key::Delete,
            Key::Home,
            Key::End,
            Key::SelectAll,
        ])
    }
    fn moment(&mut self) -> Moment {
        let month = self.of(12) as u32 + 1;
        Moment {
            date: Date::new(self.pick(&[1999, 2024, 2026, 2100]), month, self.of(28) as u32 + 1),
            hour: self.of(24) as u32,
            minute: self.of(60) as u32,
            second: self.of(60) as u32,
        }
    }
    fn battery(&mut self) -> Option<Battery> {
        (!self.one_in(4)).then(|| Battery { percent: self.of(101) as u8, plugged: self.one_in(2) })
    }
    fn volume(&mut self) -> Option<Volume> {
        (!self.one_in(5)).then(|| Volume { level: self.part(), muted: self.one_in(3) })
    }
}

fn config(d: &mut Dice) -> Config {
    let mut c = Config::default();
    c.island.style = d.pick(&Style::ALL);
    c.island.width = 500.0 + d.part() * 300.0;
    c.island.height = 200.0 + d.part() * 200.0;
    c.island.beside = d.one_in(2);
    c.island.show_seconds = d.one_in(2);
    c.island.show_battery = d.one_in(2);
    c.island.tabs = Tab::ALL.into_iter().filter(|_| !d.one_in(4)).collect();
    c.appearance.theme = d.pick(&ThemeId::ALL);
    c.appearance.blur = d.one_in(2);
    c.motion.enabled = !d.one_in(4);
    d.pick(&Pace::ALL).apply(&mut c);
    c.media.lyrics = d.one_in(2);
    c.dock.enabled = true;
    c.dock.edge = d.pick(&[DockEdge::Bottom, DockEdge::Bottom, DockEdge::Left, DockEdge::Right]);
    c.dock.size = 20.0 + d.part() * 70.0;
    c.dock.magnify = d.one_in(2);
    c.dock.previews = !d.one_in(3);
    c.dock.auto_hide = d.one_in(3);
    c.dock.screen = d.pick(&[Screen::Primary, Screen::Cursor]);
    c.sanitize();
    c
}

/// Something about the machine is different from now on.
fn happens(d: &mut Dice, m: &mut Model, i: &mut Island, c: &Config) {
    match d.of(25) {
        0 => {
            m.track = (!d.one_in(3)).then(|| Track {
                title: d.words(),
                artist: d.words(),
                album: d.words(),
                playing: !d.one_in(3),
                position_ms: d.next() % 400_000,
                duration_ms: d.pick(&[0, 1, 200_000, u64::MAX]),
                updated_at_ms: m.now,
                rate: d.pick(&[1.0, 0.0, -1.0, f64::NAN, 1e9]),
                can_seek: d.one_in(2),
                ..Default::default()
            })
        }
        1 => m.battery = d.battery(),
        2 => m.volume = d.volume(),
        3 => m.online = d.one_in(2),
        4 => {
            let used = d.next() % 1000;
            m.monitor.push(Raw {
                at_ms: m.now,
                cpu: Some((d.next() % 1000, 1000)),
                memory: Some((used, d.pick(&[0, 1000]))),
                net: Some((d.next(), d.next())),
                ..Default::default()
            });
        }
        5 => (0..d.of(40)).for_each(|_| m.push_level(d.part())),
        6 => m.lists.tasks = (0..d.of(12)).map(|_| Task { done: d.one_in(3), ..task_from(&d.words(), &m.moment) }).collect(),
        7 => m.lists.notes = (0..d.of(8)).map(|_| d.words()).collect(),
        8 => m.lists.pins = (0..d.of(6)).map(|_| d.words()).collect(),
        9 => m.lists.ai.clear(),
        10 => {
            m.walls.pictures = (0..d.of(20)).map(|n| Wall { id: n.to_string(), title: d.words(), image: d.logo().map(|l| l.id) }).collect();
            m.walls.section = d.pick(&Section::ALL);
            m.walls.looking = d.one_in(3);
        }
        11 => {
            let date = m.moment.date;
            let days = (0..d.of(DAYS + 2)).map(|_| DayAhead { date, sky: Sky::Rain, high: 40.0 * d.part(), low: -40.0 * d.part() }).collect();
            m.weather =
                (!d.one_in(3)).then(|| Report { place: d.words(), country: "TR".into(), now: -3.4, feels: 0.0, sky: Sky::Snow, words: "wx.snow", is_day: d.one_in(2), days });
        }
        12 => m.shelf = (0..d.of(30)).map(|_| Shelved::new(d.pick(&["C:\\", "a", "C:\\a\\b.png", "C:\\a\\b.mp4", "", "\\\\srv\\x\\ğ.jpeg"]).to_string())).collect(),
        13 => m.shelf_over = d.one_in(2),
        14 => m.work = None,
        15 => m.frames = d.one_in(3).then(Frames::default),
        16 => m.found = d.answers(),
        17 => (0..d.of(9)).for_each(|_| m.push_copy(d.words())),
        18 => m.processes = (0..d.of(9)).map(|_| Process { name: d.words(), cpu: d.part() * 100.0, memory: d.next() % (1 << 40), fixed: d.one_in(3) }).collect(),
        19 => m.at_hand = (0..d.of(14)).map(|_| (d.answer(), d.logo())).collect(),
        20 => {
            let what = d.pick(&[Peek::Hello, Peek::Volume, Peek::Track, Peek::Power, Peek::Copied, Peek::TimerDone, Peek::Reminder]);
            i.peek(what, m.now);
        }
        21 => {
            let t = d.pick(&[Told::Brightness(0.4), Told::Drive('E', true), Told::Internet(false), Told::BatteryLow, Told::Quiet, Told::Unseen]);
            i.tell(t, m, c);
        }
        22 => i.tell(Told::Output(d.words()), m, c),
        23 => {
            m.news = (0..d.of(4)).map(|_| Brought { version: d.words(), things: (0..d.of(9)).map(|_| d.words()).collect() }).collect();
            i.tell(Told::Version(d.words()), m, c);
        }
        _ => m.moment = d.moment(),
    }
}

fn sound(what: &impl std::fmt::Debug, of: &str, seed: u64) {
    let s = format!("{what:?}");
    assert!(!s.contains("NaN") && !s.contains(": inf") && !s.contains(": -inf") && !s.contains("(inf") && !s.contains(", inf"), "{of}, run {seed}: a place that is none");
}

fn runs() -> Vec<u64> {
    match std::env::var("ISLERA_MONKEY").ok().and_then(|s| s.parse().ok()) {
        Some(one) => vec![one],
        None => (1..=std::env::var("ISLERA_MONKEYS").ok().and_then(|s| s.parse().ok()).unwrap_or(12)).collect(),
    }
}

const STEPS: usize = 2_500;

fn each(what: &str, run: impl Fn(&mut Dice, u64) + std::panic::RefUnwindSafe) {
    for seed in runs() {
        let mut d = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        if let Err(e) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&mut d, seed))) {
            eprintln!("{what}: run {seed}");
            std::panic::resume_unwind(e);
        }
    }
}

#[test]
fn the_island_stands_everything() {
    each("island", |d, seed| {
        let mut c = config(d);
        let mut m = Model { now: 1_000_000, moment: d.moment(), ..Default::default() };
        let mut i = Island::default();
        let mut p = (0.0, 0.0);
        for n in 0..STEPS {
            m.now += d.pick(&[0, 7, 16, 16, 16, 300, 20_000]);
            let size = Island::canvas(&c);
            let e = match d.of(20) {
                0..=4 => {
                    p = d.at(size);
                    i.pointer_moved(p.0, p.1, &m)
                }
                5..=7 => i.press(p.0, p.1, &m),
                8..=10 => i.release(p.0, p.1, &mut m, &c),
                11 => {
                    i.pointer_left(m.now);
                    None
                }
                12 => i.wheel(d.one_in(2), &m),
                13 | 14 => i.key(d.key(), &mut m, &c),
                15 => i.typed(&d.words(), &mut m),
                16 => {
                    happens(d, &mut m, &mut i, &c);
                    None
                }
                17 => {
                    match d.of(12) {
                        0 => i.close(),
                        1 => i.cancel(),
                        2 => i.lost_keyboard(),
                        3 => i.ask_place(&c),
                        4 => c = config(d),
                        5 => i.nudge(),
                        _ => {
                            let t = d.pick(&Tab::ALL);
                            i.show_tab(t, &c);
                        }
                    }
                    None
                }
                18 => {
                    i.toggle(&m, &c);
                    None
                }
                _ => None,
            };
            match e {
                Some(Effect::Find(q)) => m.found = find_in(&q, &d.answers()),
                Some(Effect::SetTheme(t)) => c.appearance.theme = t,
                Some(Effect::Toggle(q)) => q.toggle(&mut c),
                Some(Effect::SetVolume(v)) => assert!((0.0..=1.0).contains(&v)),
                _ => {}
            }
            i.advance(&mut m, &c);
            let _ = (i.wake_in(&m, &c), i.wants_monitor(), i.wants_meter(&m, &c), i.walls_in_sight(), i.selected().map(str::len));
            let t = resolve(&c.appearance, &Found::default());
            i.step(d.pick(&[0.0, 0.004, 0.016, 0.016, 0.25]), &m, &c, &t, c.motion.enabled);
            let f = i.frame(&m, &c, &t, Tr::new(d.pick(&[Lang::Tr, Lang::En]), ""));
            if n % 40 == 0 {
                sound(&f.scene, "island", seed);
                sound(&i.resting_body(&m, &c), "island", seed);
            }
        }
    });
}

fn windows(d: &mut Dice) -> Vec<Window> {
    (0..d.pick(&[0, 1, 4, 12, 70]))
        .map(|n| {
            let program = d.pick(&["", r"C:\a\Notes.exe", r"C:\b\chrome.exe", r"C:\W\ApplicationFrameHost.exe", "x", r"C:\D\app-1.0.9\D.exe"]).to_string();
            let app = d.pick(&["", "", r"shell:AppsFolder\Helium.OKVN2SQU2AAZMVBXOM4D6TJ7KE", r"shell:AppsFolder\A_b!App", r"shell:AppsFolder\Chrome._crx_a"]).to_string();
            Window { id: n + 1, title: d.words(), program, app, name: d.words(), opens: String::new(), minimized: d.one_in(3) }
        })
        .collect()
}

#[test]
fn the_dock_stands_everything() {
    each("dock", |d, seed| {
        let mut c = config(d);
        let mut dock = Dock::default();
        let mut m = DockModel { now: 1_000, edge_long: 1920.0, ..Default::default() };
        let mut open = windows(d);
        let pins =
            [Pin { name: "Notes".into(), shortcut: "n.lnk".into(), program: r"C:\a\Notes.exe".into() }, Pin { name: "?".into(), shortcut: "q.lnk".into(), program: String::new() }];
        dock.enter(m.now);
        let mut p = (0.0, 0.0);
        for n in 0..STEPS {
            m.now += d.pick(&[0, 7, 16, 16, 16, 700]);
            let size = dock.canvas_now(&c, &m);
            match d.of(18) {
                0..=6 => {
                    p = if d.one_in(4) { d.at(size) } else { (p.0 + d.part() * 40.0 - 20.0, size.1 - 40.0 + d.part() * 20.0) };
                    dock.pointer_moved(p.0, p.1);
                }
                7..=9 => dock.press(p.0, p.1),
                10 | 11 => match dock.release(p.0, p.1, &m) {
                    Some(DockEffect::Reorder(a, b)) => c.dock.order = c.dock.reordered(&m.apps, a, b),
                    Some(DockEffect::Lower) => m.lowered = !m.lowered,
                    _ => {}
                },
                12 => dock.pointer_left(),
                13 => {
                    if let (MenuOf::App(a), _) = dock.menu_at(p.0, p.1, &m)
                        && d.one_in(2)
                    {
                        c.dock.toggle_pin(&a);
                    }
                    let _ = (dock.app_at(p.0, p.1), dock.card_at(p.0, p.1), dock.icon_at(p.0, p.1, &m), dock.corner_rect(), dock.end_rect(PanelKind::Quick), dock.due(m.now));
                }
                14 => open = windows(d),
                15 => match d.of(6) {
                    0 => c = config(d),
                    1 => m.edge_long = d.pick(&[0.0, 300.0, 800.0, 3840.0]),
                    2 => m.corner = (0..d.of(30)).map(|n| CornerIcon { id: Id::Window(1, n as u32), name: d.words(), logo: d.logo(), out: d.one_in(2) }).collect(),
                    3 => {
                        let full = Model { volume: d.volume(), battery: d.battery(), moment: d.moment(), ..Default::default() };
                        m.status = d.one_in(2).then(|| Status::of(&full, &c, Tr::new(Lang::Tr, "")));
                    }
                    4 => m.calls = open.iter().filter(|_| d.one_in(4)).map(|w| w.id).collect(),
                    _ => {
                        m.front = open.first().map(|w| w.id);
                        m.shapes = open.iter().map(|w| (w.id, (d.pick(&[1.0, 800.0, 9000.0]), d.pick(&[1.0, 600.0, 9000.0])))).collect();
                    }
                },
                _ => {}
            }
            m.apps = c.dock.buttons(&pins, &open);
            m.recent = open.iter().map(|w| w.id).collect();
            let t = resolve(&c.appearance, &Found::default());
            dock.step(d.pick(&[0.0, 0.004, 0.016, 0.016, 0.25]), &c, c.motion.enabled);
            let f = dock.frame(&m, &c, &t, Tr::new(Lang::Tr, ""));
            if n % 40 == 0 {
                sound(&(f.scene, f.body, f.canvas), "dock", seed);
            }
        }
    });
}

#[test]
fn start_panels_and_menus_stand_everything() {
    each("start, panel, menu", |d, seed| {
        let mut c = config(d);
        let tr = Tr::new(Lang::Tr, "");
        let (mut start, mut panel, mut menu) = (Start::default(), Panel::default(), Menu::default());
        let mut sm = StartModel { all: d.answers(), pinned: d.answers(), user: d.words(), ..Default::default() };
        let mut pm = PanelModel { moment: d.moment(), now: 1_800_000_000, ..Default::default() };
        start.open(c.dock.edge);
        panel.open(PanelKind::Quick);
        menu.open(MenuOf::Dock, &c, MenuFacts::default(), tr);
        for n in 0..STEPS {
            let (dt, t) = (d.pick(&[0.0, 0.016, 0.016, 0.25]), resolve(&c.appearance, &Found::default()));
            match d.of(3) {
                0 => {
                    let (x, y) = d.at(Start::canvas());
                    let e = match d.of(9) {
                        0 | 1 => {
                            start.pointer_moved(x, y);
                            None
                        }
                        2 => {
                            start.press(x, y);
                            start.release(x, y, &sm)
                        }
                        3 => {
                            start.wheel(d.one_in(2), &sm);
                            None
                        }
                        4 => start.typed(&d.words()),
                        5 | 6 => start.key(d.key(), &sm),
                        7 => {
                            let _ = start.item_at(x, y, &sm);
                            match d.of(5) {
                                0 => sm.all = d.answers(),
                                1 => sm.pinned = d.answers(),
                                2 => sm.found = d.answers(),
                                3 => start.open(c.dock.edge),
                                _ => start.pointer_left(),
                            }
                            None
                        }
                        _ => None,
                    };
                    if let Some(StartEffect::Find(q)) = e {
                        sm.found = find_in(&q, &sm.all);
                    }
                    start.step(dt, &c, true);
                    let f = start.frame(&sm, &c, &t, tr);
                    if n % 20 == 0 {
                        sound(&f.scene, "start", seed);
                    }
                }
                1 => {
                    let (x, y) = d.at(Panel::canvas());
                    let e = match d.of(9) {
                        0 | 1 => panel.pointer_moved(x, y),
                        2 => panel.press(x, y).or_else(|| panel.release(x, y)),
                        3 => panel.wheel(d.one_in(2), &pm),
                        4 | 5 => panel.key(d.key(), &pm),
                        6 => {
                            match d.of(6) {
                                0 => panel.open(d.pick(&[PanelKind::Quick, PanelKind::Notices])),
                                1 => {
                                    let nets =
                                        (0..d.of(20)).map(|_| Net { name: d.words(), profile: d.words(), bars: d.of(6) as u8, on: d.one_in(5), ..Default::default() }).collect();
                                    let outputs = (0..d.of(9)).map(|n| Output { id: n.to_string(), name: d.words(), on: d.one_in(3) }).collect();
                                    pm.switches = (!d.one_in(4)).then(|| Switches {
                                        wifi: Some(d.one_in(2)),
                                        nets: d.one_in(2).then_some(nets),
                                        outputs,
                                        light: d.one_in(2).then(|| d.part()),
                                        ..Default::default()
                                    });
                                }
                                2 => {
                                    pm.notices = (!d.one_in(4)).then(|| {
                                        (0..d.of(25))
                                            .map(|n| Notice {
                                                id: n as u32,
                                                app: d.words(),
                                                title: d.words(),
                                                body: d.words(),
                                                at: pm.now - d.of(900_000) as i64 + 60,
                                                ..Default::default()
                                            })
                                            .collect()
                                    })
                                }
                                3 => pm.denied = d.one_in(2),
                                4 => (pm.volume, pm.battery) = (d.volume(), d.battery()),
                                _ => panel.pointer_left(),
                            }
                            None
                        }
                        _ => None,
                    };
                    match e {
                        Some(PanelEffect::Volume(v) | PanelEffect::Light(v)) => assert!((0.0..=1.0).contains(&v)),
                        Some(PanelEffect::Drop(id)) => pm.notices.iter_mut().for_each(|n| n.retain(|n| n.id != id)),
                        _ => {}
                    }
                    panel.step(dt, &c, true, &pm);
                    let f = panel.frame(&pm, &c, &t, tr);
                    if n % 20 == 0 {
                        sound(&f.scene, "panel", seed);
                    }
                }
                _ => {
                    let (x, y) = d.at(menu.canvas());
                    match d.of(9) {
                        0 | 1 => menu.pointer_moved(x, y),
                        2 => {
                            menu.press(x, y);
                            menu.release(x, y);
                        }
                        3 => menu.wheel(d.one_in(2)),
                        4 | 5 => {
                            menu.key(d.key());
                        }
                        6 => {
                            menu.context(x, y);
                        }
                        7 => {
                            let app = hdx_core::dock::apps(&[], &windows(d), true).into_iter().next().unwrap_or_default();
                            let listed = MenuOf::Listed(d.answer(), d.one_in(2));
                            let of = d.pick(&[
                                MenuOf::Dock,
                                MenuOf::Start,
                                MenuOf::Search,
                                MenuOf::Desktop,
                                MenuOf::Weather,
                                MenuOf::Quick,
                                MenuOf::Clock,
                                MenuOf::App(app),
                                listed,
                                MenuOf::Tray,
                            ]);
                            menu.open(of, &c, MenuFacts { battery: d.one_in(2), island: d.one_in(2) }, tr);
                            menu.room(d.pick(&[60.0, 300.0, 2000.0]), d.one_in(2));
                        }
                        _ => c = config(d),
                    }
                    menu.step(dt, &c, true);
                    let f = menu.frame(&t, tr);
                    let _ = menu.plain();
                    if n % 20 == 0 {
                        sound(&f.scene, "menu", seed);
                    }
                }
            }
        }
    });
}

#[test]
fn the_settings_stand_everything_and_can_be_read_again() {
    each("settings", |d, seed| {
        let mut c = config(d);
        let m = Model { moment: d.moment(), ..Default::default() };
        let mut s = Settings::default();
        if d.one_in(2) {
            s.start_welcome();
        }
        let mut p = (0.0, 0.0);
        for n in 0..STEPS {
            match d.of(12) {
                0..=3 => {
                    p = d.at(WINDOW);
                    s.pointer_moved(p.0, p.1, &mut c);
                }
                4 | 5 => {
                    s.press(p.0, p.1, &mut c);
                }
                6 | 7 => {
                    s.release(p.0, p.1, &mut c);
                }
                8 => {
                    s.wheel(d.one_in(2));
                }
                9 => {
                    let k = d.pick(&[
                        SettingsKey::Next,
                        SettingsKey::Next,
                        SettingsKey::Previous,
                        SettingsKey::Left,
                        SettingsKey::Right,
                        SettingsKey::Up,
                        SettingsKey::Down,
                        SettingsKey::Enter,
                    ]);
                    s.key(k, &mut c);
                }
                10 => match d.of(20) {
                    0 => s.start_welcome(),
                    1 => s.show_dock(),
                    2 => s.cancel(),
                    _ => {
                        s.pointer_left();
                    }
                },
                _ => {}
            }
            c.sanitize();
            s.step(d.pick(&[0.0, 0.016, 0.25]), &c, c.motion.enabled);
            let t = s.theme(&c, &Found::default());
            let scene = s.frame(&c, &t, &Found::default(), &m, Tr::new(Lang::Tr, ""));
            if n % 40 == 0 {
                sound(&scene, "settings", seed);
                assert_eq!(Config::from_json(&c.to_json()).as_ref(), Ok(&c), "run {seed}");
            }
        }
    });
}
