//! Draws every face of the island to PNG files, without Windows:
//! `cargo run -p hdx-island --example preview -- <out> <Inter font folder>`
//!
//! The data is made up for the pictures; the app itself never does that.

use std::path::Path;

use hdx_core::calendar::{Date, Moment};
use hdx_core::config::{Config, Meter, Style, Tab};
use hdx_core::i18n::{Lang, Tr};
use hdx_core::theme::{Backdrop, Found, ThemeId, resolve};
use hdx_island::{Battery, Island, Model, Peek, TimerMode, Volume};
use hdx_media::Track;
use hdx_renderer::preview::{Fonts, cut_words, draw, frost, refract, rim_light};
use hdx_renderer::{Images, Picture};
use hdx_system_monitor::Raw;

mod shared;
use shared::{artwork, wallpaper};

const K: f32 = 2.0;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = Path::new(args.get(1).map_or("docs/pictures", String::as_str));
    let dir = Path::new(args.get(2).map_or("/usr/share/fonts/opentype/inter", String::as_str));
    std::fs::create_dir_all(out).unwrap();
    let files =
        [(300, "Inter-Light.otf"), (400, "Inter-Regular.otf"), (500, "Inter-Medium.otf"), (600, "Inter-SemiBold.otf"), (700, "Inter-Bold.otf")].map(|(w, f)| (w, dir.join(f)));
    let fonts = Fonts::load(&files.iter().map(|(w, p)| (*w, p.as_path())).collect::<Vec<_>>()).unwrap();
    let mut images = Images::default();
    let art = images.add(artwork());
    // The Wallpapers tab, as it may be.
    let card = |k: u32| {
        let (w, h) = (320u32, 180u32);
        let mut bgra = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let t = (x + y) as f32 / (w + h) as f32;
                let hill = (y as f32) > 110.0 + 25.0 * ((x as f32 / 40.0 + k as f32).sin());
                let (r, g, b) = if hill { (20 + k * 9, 60 + k * 7, 70) } else { ((60.0 + 180.0 * t) as u32, (90 + k * 20) % 255, (200.0 - 90.0 * t) as u32) };
                bgra.extend([b.min(255) as u8, g.min(255) as u8, r.min(255) as u8, 255]);
            }
        }
        Picture { width: w, height: h, bgra }
    };
    let cards: Vec<u64> = (0..=14).map(|k| images.keep(card(k))).collect();
    let color = hdx_core::color::accent_from_pixels(&artwork().bgra);

    let mut model = Model {
        now: 1_000_000,
        moment: Moment { date: Date::new(2026, 12, 16), hour: 21, minute: 47, second: 12 },
        battery: Some(Battery { percent: 82, plugged: false }),
        volume: Some(Volume { level: 0.46, muted: false }),
        ..Default::default()
    };
    let track = Track {
        app_id: "Spotify.exe".into(),
        title: "Gece Sürüşü".into(),
        artist: "Kaymak".into(),
        album: "Hyper".into(),
        playing: true,
        position_ms: 92_000,
        duration_ms: 214_000,
        updated_at_ms: model.now,
        rate: 1.0,
        can_seek: true,
        art: None,
    };
    for i in 0..61u64 {
        let wave = |f: f64, a: f64| ((i as f64 * f).sin() * a + a + 8.0) as u64;
        let cpu = (0..=i).map(|j| 100 - ((j as f64 * 0.31).sin() * 18.0 + 30.0 + (j as f64 * 1.7).cos() * 8.0) as u64).sum();
        model.monitor.push(Raw {
            at_ms: i * 1000,
            cpu: Some((cpu, (i + 1) * 100)),
            memory: Some(((9 << 30) + wave(0.2, 600.0) * (1 << 20), 16 << 30)),
            net: Some((i * i * 22_000 + wave(0.5, 900_000.0), i * 61_000)),
            gpu: Some(wave(0.22, 14.0) as f32),
            disk: Some((212 << 30, 476 << 30)),
            uptime_ms: 15_120_000,
        });
    }
    (0..Model::LEVELS).for_each(|i| model.push_level(((i as f32 * 0.9).sin() * 0.3 + 0.45 + (i as f32 * 2.3).cos() * 0.2).clamp(0.02, 1.0)));

    // A named theme runs every state, including the small and English variants.
    let audit = args.get(3).map(|name| ThemeId::ALL.into_iter().find(|id| &id.key()[6..] == name).expect("unknown theme"));
    let mut cut = Vec::new();
    let mut shot = |name: &str, island: &mut Island, model: &Model, cfg: &Config, tr: Tr| {
        let mut forced = cfg.clone();
        if let Some(id) = audit {
            if name.starts_with("theme-") || name.starts_with("music-") {
                return;
            }
            forced.appearance.theme = id;
        }
        let cfg = &forced;
        let t = resolve(&cfg.appearance, &Found::default());
        for _ in 0..110 {
            let on = island.step(1.0 / 60.0, model, cfg, &t, true);
            island.frame(model, cfg, &t, tr);
            if !on && !island.restless() {
                break;
            }
        }
        let f = island.frame(model, cfg, &t, tr);
        cut.extend(cut_words(&f.scene, &fonts).into_iter().map(|w| format!("{name}: {w}")));
        let (w, h) = Island::canvas(cfg);
        let scale = if audit.is_some() { 1.0 } else { K };
        let mut m = wallpaper((w * scale) as u32, (h * scale) as u32);
        if f.backdrop == Backdrop::Liquid {
            refract(&mut m, f.shape(), &[], f.soft, scale);
        } else if f.backdrop == Backdrop::Blur {
            frost(&mut m, f.shape(), scale, 22);
        }
        draw(&f.scene, &images, &fonts, &mut m, scale);
        if f.backdrop == Backdrop::Liquid {
            rim_light(&mut m, f.shape(), &[], scale);
        }
        m.save_png(out.join(format!("{name}.png"))).unwrap();
    };

    let tr = Tr::new(Lang::Tr, "");
    let mut cfg = Config::default();
    shot("closed-clock", &mut Island::default(), &model, &cfg, tr);
    model.track = Some(track);
    model.art = Some(art);
    model.art_color = color;
    cfg.island.show_battery = true;
    cfg.media.meter = Meter::Always;
    shot("closed-media", &mut Island::default(), &model, &cfg, tr);
    for (name, p) in [("peek-volume", Peek::Volume), ("peek-track", Peek::Track), ("peek-timer", Peek::TimerDone)] {
        let mut i = Island::default();
        i.peek(p, model.now);
        shot(name, &mut i, &model, &cfg, tr);
    }
    for (name, level, muted) in [("volume-full", 1.0, false), ("volume-low", 0.08, false), ("volume-muted", 0.46, true)] {
        let mut m = model.clone();
        m.volume = Some(hdx_island::Volume { level, muted });
        let mut i = Island::default();
        i.peek(Peek::Volume, m.now);
        shot(name, &mut i, &m, &cfg, tr);
    }
    use hdx_core::timers::Phase;
    use hdx_island::{Lock, Told};
    model.reminder = "Toplantı".into();
    for (name, peek) in [
        ("power", Peek::Power),
        ("copied", Peek::Copied),
        ("reminder", Peek::Reminder),
        ("focus", Peek::PhaseDone(Phase::Focus)),
        ("break", Peek::PhaseDone(Phase::Break)),
        ("long-break", Peek::PhaseDone(Phase::LongBreak)),
        ("hello", Peek::Hello),
    ] {
        let mut island = Island::default();
        island.peek(peek, model.now);
        shot(&format!("peek-{name}"), &mut island, &model, &cfg, tr);
    }
    for (name, told) in [
        ("lock", Told::Lock(Lock::Caps, true)),
        ("language", Told::Language("TR".into(), "Türkçe".into())),
        ("mic", Told::Microphone(true)),
        ("output", Told::Output("Kulaklık".into())),
        ("light", Told::Brightness(0.58)),
        ("low", Told::BatteryLow),
        ("full", Told::BatteryFull),
        ("drive", Told::Drive('D', true)),
        ("net", Told::Internet(false)),
        ("strip", Told::Strip(true)),
        ("made", Told::Made("görüntü 1.jpg".into())),
        ("quiet", Told::Quiet),
        ("played", Told::Played(72, Some(141))),
        ("unseen", Told::Unseen),
        ("newer", Told::Newer("2.7.0".into())),
        ("updated", Told::Version(env!("CARGO_PKG_VERSION").into())),
    ] {
        let mut m = model.clone();
        m.told = told;
        let mut island = Island::default();
        island.peek(Peek::Told, m.now);
        shot(&format!("alert-{name}"), &mut island, &m, &cfg, tr);
    }
    // What an update brought, on a dark and on a light theme.
    let mut m = model.clone();
    for (name, old, theme, lang) in [("news", "2.13.1", cfg.appearance.theme, Lang::Tr), ("news-long", "2.11.0", ThemeId::Light, Lang::En)] {
        m.news = hdx_core::news::since(old, Tr::new(lang, ""));
        let mut c = cfg.clone();
        c.appearance.theme = theme;
        let mut island = Island::default();
        island.open_news(&c, false);
        shot(name, &mut island, &m, &c, Tr::new(lang, ""));
        (0..9).for_each(|_| drop(island.wheel(false, &m)));
        shot(&format!("{name}-further"), &mut island, &m, &c, Tr::new(lang, ""));
    }
    let mut game = model.clone();
    game.frames = Some(hdx_island::Frames { now: Some(92.0), ..Default::default() });
    let mut guarded = game.clone();
    guarded.frames = Some(hdx_island::Frames { uncounted: true, ..Default::default() });
    shot("game-strip-uncounted", &mut Island::default(), &guarded, &cfg, tr);
    shot("game-strip", &mut Island::default(), &game, &cfg, tr);
    let at = hdx_core::lists::minute(&model.moment);
    let task = |text: &str, due: Option<i64>, done| hdx_core::lists::Task { text: text.into(), due, done, told: false };
    model.lists.tasks =
        vec![task("Kirayı öde", Some(at - 47), false), task("Toplantıyı ara", Some(at + 823), false), task("Süt al", None, false), task("Faturayı gönder", None, true)];
    model.lists.notes = vec!["Alışveriş\n\nsüt, ekmek, kahve\nfiltre kâğıdı".into(), "Oyun fikri: ada savunması".into()];
    model.lists.pins = vec!["https://github.com/LegendKaymak".into()];
    ["cargo test --workspace", "İzmir", "Yarın 18:00'de görüşelim"].into_iter().for_each(|c| model.push_copy(c.into()));
    model.processes = [("Chrome", 6.4, 1_900), ("Discord", 1.2, 640), ("Spotify", 0.8, 410), ("Gezgin", 0.2, 180), ("Steam", 0.1, 300)]
        .map(|(n, cpu, mb)| hdx_island::Process { name: n.into(), cpu, memory: mb << 20, fixed: n == "Gezgin" })
        .to_vec();
    let app = |name: &str| hdx_island::Answer { kind: hdx_island::Kind::App, name: name.into(), detail: String::new(), target: String::new() };
    let mut all = vec![app("Steam"), app("Spotify"), app("Visual Studio Code")];
    all.push(hdx_island::Answer { kind: hdx_island::Kind::Setting, name: "Ses ayarları".into(), ..app("") });
    all.push(hdx_island::Answer { kind: hdx_island::Kind::File, name: "soru.txt".into(), detail: "Masaüstü".into(), ..app("") });
    let open = |tab: Tab| {
        let mut i = Island::default();
        i.open(&Config::default(), true);
        i.set_tab(tab);
        i
    };
    for tab in Tab::ALL {
        shot(&format!("open-{}", &tab.key()[4..]), &mut open(tab), &model, &cfg, tr);
        shot(&format!("en-{}", &tab.key()[4..]), &mut open(tab), &model, &cfg, Tr::new(Lang::En, ""));
    }
    let mut playing = open(Tab::Media);
    shot("media-rest", &mut playing, &model, &cfg, tr);
    let button = playing.place_of(&hdx_island::Action::Media(hdx_media::Command::PlayPause)).unwrap();
    playing.pointer_moved(button.cx(), button.cy(), &model);
    shot("media-hover", &mut playing, &model, &cfg, tr);
    playing.press(button.cx(), button.cy(), &model);
    shot("media-pressed", &mut playing, &model, &cfg, tr);
    let mut typed = open(Tab::Search);
    typed.typed("s", &mut model);
    model.found = hdx_island::find_in("s", &all);
    shot("typed-search", &mut typed, &model, &cfg, tr);
    for (name, tab, style) in [("liquid-media", Tab::Media, Style::Island), ("liquid-home", Tab::Home, Style::Notch), ("liquid-controls", Tab::Controls, Style::Island)] {
        let mut c = cfg.clone();
        c.appearance.theme = ThemeId::LiquidGlass;
        c.island.style = style;
        shot(name, &mut open(tab), &model, &c, tr);
        shot(&format!("{name}-closed"), &mut Island::default(), &model, &c, tr);
    }
    for style in [Style::Notch, Style::Hyper] {
        let mut c = cfg.clone();
        c.island.style = style;
        let name = &style.key()[6..];
        let quiet = Model { track: None, art: None, ..model.clone() };
        c.island.show_battery = false;
        shot(&format!("{name}-quiet"), &mut Island::default(), &quiet, &c, tr);
        shot(&format!("{name}-music"), &mut Island::default(), &model, &c, tr);
        let mut i = Island::default();
        i.peek(Peek::Hello, model.now);
        shot(&format!("{name}-hello"), &mut i, &model, &c, tr);
        shot(&format!("{name}-open"), &mut open(Tab::Media), &model, &c, tr);
    }
    for id in ThemeId::ALL {
        let mut c = cfg.clone();
        c.appearance.theme = id;
        shot(&format!("music-{}", &id.key()[6..]), &mut open(Tab::Media), &model, &c, tr);
        shot(&format!("theme-{}", &id.key()[6..]), &mut open(Tab::Home), &model, &c, tr);
    }
    let mut hand = model.clone();
    hand.at_hand = ["Dosyalar", "Tarayıcı", "Müzik", "Notlar", "Terminal", "Fotoğraflar", "Ayarlar"]
        .into_iter()
        .map(|n| {
            let a = hdx_island::Answer { kind: hdx_island::Kind::App, name: n.into(), detail: String::new(), target: n.into() };
            (a, (n == "Müzik").then_some(hdx_island::Logo { id: art, full: true }))
        })
        .collect();
    shot("search-hand", &mut open(Tab::Search), &hand, &cfg, tr);
    let mut kinds = model.clone();
    ["Yarın 18:00'de görüşelim", "#FF7A1A", "kaymak@example.org", r"C:\Users\Kaymak\foto.png", "1.234,50", "https://github.com/LegendKaymak"]
        .into_iter()
        .for_each(|c| kinds.push_copy(c.into()));
    kinds.lists.pins.clear();
    shot("clip-kinds", &mut open(Tab::Clipboard), &kinds, &cfg, tr);
    let mut busy = model.clone();
    busy.timers.mode = TimerMode::Pomodoro;
    busy.timers.pomodoro.count.toggle(busy.now - 600_000);
    shot("open-pomodoro", &mut open(Tab::Timers), &busy, &cfg, tr);
    let mut runs = model.clone();
    runs.timers.countdown.set(300_000);
    runs.timers.countdown.toggle(runs.now - 128_000);
    shot("open-countdown", &mut open(Tab::Timers), &runs, &cfg, tr);
    let mut swim = model.clone();
    swim.timers.mode = TimerMode::Stopwatch;
    swim.timers.stopwatch.toggle(swim.now - 97_400);
    shot("open-stopwatch", &mut open(Tab::Timers), &swim, &cfg, tr);
    swim.timers.stopwatch.toggle(swim.now);
    let mut light = cfg.clone();
    light.appearance.theme = ThemeId::ExpressiveLight;
    shot("open-stopwatch-light", &mut open(Tab::Timers), &swim, &light, tr);
    light.appearance.theme = ThemeId::LiquidGlass;
    shot("open-countdown-liquid", &mut open(Tab::Timers), &runs, &light, tr);
    shot("closed-timer", &mut Island::default(), &busy, &cfg, tr);
    let mut bare = Model { moment: model.moment, now: model.now, ..Default::default() };
    bare.timers.mode = TimerMode::Stopwatch;
    for tab in [Tab::Home, Tab::System, Tab::Controls] {
        shot(&format!("bare-{}", &tab.key()[4..]), &mut open(tab), &bare, &cfg, tr);
    }
    let mut small = cfg.clone();
    (small.island.width, small.island.height) = (520.0, 250.0);
    for tab in Tab::ALL {
        shot(&format!("small-{}", &tab.key()[4..]), &mut open(tab), &model, &small, tr);
    }
    let mut walls = model.clone();
    walls.walls.yours = Some(cards[0]);
    walls.walls.pictures = (1..=14).map(|i| hdx_island::Wall { id: format!("ps-{i}"), title: String::new(), image: (i % 5 != 0).then_some(cards[i as usize]) }).collect();
    walls.walls.current = hdx_core::wallpapers::Pick::Picture("ps-2".into());
    let mut c = cfg.clone();
    shot("wall-normal", &mut open(Tab::Wallpapers), &walls, &c, tr);
    walls.walls.current = hdx_core::wallpapers::Pick::Yours;
    shot("wall-en", &mut open(Tab::Wallpapers), &walls, &c, Tr::new(Lang::En, ""));
    let mut sc = open(Tab::Wallpapers);
    for _ in 0..9 {
        sc.wheel(false, &walls);
    }
    shot("wall-scrolled", &mut sc, &walls, &c, tr);
    let mut busy = walls.clone();
    busy.walls.busy = Some(hdx_core::wallpapers::Pick::Picture("ps-3".into()));
    busy.walls.said = Some("wall.err.offline");
    shot("wall-busy-said", &mut open(Tab::Wallpapers), &busy, &c, tr);
    let mut empty = model.clone();
    empty.walls.looking = true;
    shot("wall-looking", &mut open(Tab::Wallpapers), &empty, &c, tr);
    empty.walls.looking = false;
    empty.walls.said = Some("wall.err.not-kept");
    shot("wall-error", &mut open(Tab::Wallpapers), &empty, &c, tr);
    c.wallpapers.daily = true;
    (c.island.width, c.island.height) = (520.0, 250.0);
    shot("wall-small", &mut open(Tab::Wallpapers), &walls, &c, tr);
    shot("wall-small-en", &mut open(Tab::Wallpapers), &walls, &c, Tr::new(Lang::En, ""));
    (c.island.width, c.island.height) = (760.0, 380.0);
    shot("wall-large", &mut open(Tab::Wallpapers), &walls, &c, tr);
    let mut c = cfg.clone();
    c.appearance.theme = ThemeId::Light;
    shot("wall-light", &mut open(Tab::Wallpapers), &walls, &c, tr);
    c.appearance.theme = ThemeId::LiquidGlass;
    c.island.style = Style::Notch;
    shot("wall-liquid-notch", &mut open(Tab::Wallpapers), &walls, &c, tr);
    // 1.4: the weather, the song's words and the shelf.
    let mut more = model.clone();
    let day = |d, sky, high, low| hdx_core::weather::DayAhead { date: hdx_core::calendar::Date::new(2026, 12, d), sky, high, low };
    more.weather = Some(hdx_core::weather::Report {
        place: "İzmir".into(),
        country: "TR".into(),
        now: 9.4,
        feels: 7.0,
        sky: hdx_core::weather::Sky::Rain,
        words: "wx.rain",
        is_day: true,
        days: {
            use hdx_core::weather::Sky;
            vec![day(16, Sky::Rain, 11.0, 4.0), day(17, Sky::Partly, 12.0, 5.0), day(18, Sky::Snow, 3.0, -2.0), day(19, Sky::Clear, 8.0, -1.0)]
        },
    });
    shot("wx-home", &mut open(Tab::Home), &more, &cfg, tr);
    let mut placing = open(Tab::Home);
    let unknown = Model { weather: None, ..more.clone() };
    shot("wx-add", &mut placing, &unknown, &cfg, tr);
    if let Some(r) = placing.place_of(&hdx_island::Action::Place) {
        placing.press(r.cx(), r.cy(), &unknown);
        placing.release(r.cx(), r.cy(), &mut unknown.clone(), &cfg);
    }
    placing.typed("Zongul", &mut unknown.clone());
    shot("wx-typing", &mut placing, &unknown, &cfg, tr);
    shot("wx-none", &mut open(Tab::Home), &Model { weather: None, weather_said: Some("wx.err.nowhere"), ..more.clone() }, &cfg, tr);
    let mut sung = cfg.clone();
    sung.media.lyrics = true;
    if let Some(t) = &more.track {
        let lines = ["Farlar yolu tek tek açıyor", "Şehir arkada uyuyor", "Radyoda bilmediğim bir şarkı", "Ben yine de söylüyorum"];
        more.lyrics = hdx_island::Lyrics {
            song: (t.title.clone(), t.artist.clone()),
            lines: lines.iter().enumerate().map(|(i, w)| hdx_core::lyrics::Line { at_ms: i as u32 * 30_000, text: (*w).into() }).collect(),
            looking: false,
        };
    }
    shot("lyrics", &mut open(Tab::Media), &more, &sung, tr);
    shot("lyrics-looking", &mut open(Tab::Media), &Model { lyrics: hdx_island::Lyrics::default(), ..more.clone() }, &sung, tr);
    more.shelf = [
        "C:\\Users\\Kaymak\\tatil.heic",
        "C:\\Users\\Kaymak\\kayit.wav",
        "C:\\Users\\Kaymak\\klip.mov",
        "C:\\Users\\Kaymak\\rapor.docx",
        "C:\\Users\\Kaymak\\Belgeler",
        "C:\\Users\\Kaymak\\ekran görüntüsü uzun adı.png",
    ]
    .into_iter()
    .enumerate()
    .map(|(i, p)| hdx_island::Shelved { image: (i == 0).then_some(cards[1]), gone: i == 3, ..hdx_island::Shelved::new(p.into()) })
    .collect();
    shot("shelf", &mut open(Tab::Shelf), &more, &cfg, tr);
    let mut scrolled = open(Tab::Shelf);
    scrolled.wheel(false, &more);
    shot("shelf-scrolled", &mut scrolled, &more, &cfg, tr);
    let mut pick = open(Tab::Shelf);
    shot("shelf-x", &mut pick, &more, &cfg, tr);
    let r = pick.place_of(&hdx_island::Action::ShelfPick(0));
    if let Some(r) = r {
        pick.press(r.cx(), r.cy(), &more);
        pick.release(r.cx(), r.cy(), &mut more, &cfg);
    }
    shot("shelf-picked", &mut pick, &more, &cfg, tr);
    shot("shelf-picked-en", &mut pick, &more, &cfg, Tr::new(Lang::En, ""));
    more.work = Some((more.shelf[1].path.clone(), hdx_core::shelf::To::Mp3, 0.42));
    shot("shelf-working", &mut pick, &more, &cfg, tr);
    more.work = None;
    shot("shelf-over", &mut open(Tab::Shelf), &Model { shelf: Vec::new(), shelf_over: true, ..more.clone() }, &cfg, tr);
    shot("shelf-empty", &mut open(Tab::Shelf), &Model { shelf: Vec::new(), ..more.clone() }, &cfg, tr);
    shot("shelf-small", &mut open(Tab::Shelf), &more, &small, tr);
    let mut told = Island::default();
    told.tell(hdx_island::Told::Shot("Islera 2026-12-19 14.02.11.png".into()), &mut more, &cfg);
    shot("told-shot", &mut told, &more, &cfg, tr);
    // Material 3 Expressive, dark and light.
    for (name, id) in [("ex", ThemeId::Expressive), ("exl", ThemeId::ExpressiveLight)] {
        let mut ex = cfg.clone();
        ex.appearance.theme = id;
        shot(&format!("{name}-media"), &mut open(Tab::Media), &Model { lyrics: hdx_island::Lyrics::default(), ..more.clone() }, &ex, tr);
        shot(&format!("{name}-controls"), &mut open(Tab::Controls), &more, &ex, tr);
        shot(&format!("{name}-home"), &mut open(Tab::Home), &more, &ex, tr);
        let mut w = more.clone();
        w.work = Some((w.shelf[1].path.clone(), hdx_core::shelf::To::Mp3, 0.42));
        let mut pk = open(Tab::Shelf);
        shot(&format!("{name}-x"), &mut pk, &w, &ex, tr);
        if let Some(r) = pk.place_of(&hdx_island::Action::ShelfPick(1)) {
            pk.press(r.cx(), r.cy(), &w);
            pk.release(r.cx(), r.cy(), &mut w.clone(), &ex);
        }
        shot(&format!("{name}-shelf"), &mut pk, &w, &ex, tr);
        let mut sung = ex.clone();
        sung.media.lyrics = true;
        shot(&format!("{name}-lyrics"), &mut open(Tab::Media), &Model { lyrics: hdx_island::Lyrics::default(), ..more.clone() }, &sung, tr);
    }
    // The cover on its way from the closed island to the open one: a still
    // picture shows only the end, so its steps are drawn by hand.
    for (name, id) in [("flight", ThemeId::LiquidGlass), ("flight-dark", ThemeId::HyperGlass)] {
        let mut c = cfg.clone();
        c.appearance.theme = id;
        let t = resolve(&c.appearance, &Found::default());
        let mut i = Island::default();
        let m = Model { lyrics: hdx_island::Lyrics::default(), ..more.clone() };
        for _ in 0..60 {
            i.step(1.0 / 60.0, &m, &c, &t, true);
            i.frame(&m, &c, &t, tr);
        }
        i.show_tab(Tab::Media, &c);
        for n in 1..=16 {
            i.step(1.0 / 60.0, &m, &c, &t, true);
            let f = i.frame(&m, &c, &t, tr);
            if n % 4 == 0 {
                let (w, h) = Island::canvas(&c);
                let mut map = wallpaper((w * K) as u32, (h * K) as u32);
                draw(&f.scene, &images, &fonts, &mut map, K);
                map.save_png(out.join(format!("{name}-{n}.png"))).unwrap();
            }
        }
    }
    println!("cut words: {cut:#?}");
    let mut cut = Vec::new();
    if audit.is_some() {
        return;
    }
    // The dock, in a few themes, at rest and with the pointer on an app.
    let mut dm = hdx_island::DockModel { front: Some(1), now: 5000, ..Default::default() };
    let app = |name: &str, ids: &[u64]| hdx_core::dock::App {
        key: name.to_lowercase(),
        name: name.into(),
        shortcut: Some(format!("{name}.lnk")),
        icon_of: name.into(),
        windows: ids.iter().map(|id| hdx_core::dock::Window { id: *id, title: name.into(), program: name.into(), ..Default::default() }).collect(),
        pinned: true,
    };
    dm.apps = vec![app("Dosyalar", &[1]), app("Tarayıcı", &[2, 3]), app("Müzik", &[4]), app("Notlar", &[]), app("Terminal", &[5]), app("Fotoğraflar", &[]), app("Ayarlar", &[])];
    dm.images.insert("Müzik".into(), hdx_island::Logo { id: art, full: true });
    dm.status = Some(hdx_island::Status::of(&more, &cfg, tr));
    let guest = |n: u32, name: &str, out: bool| hdx_island::CornerIcon { id: hdx_core::corner::Id::Window(1, n), name: name.into(), logo: None, out };
    dm.corner = vec![guest(1, "Oyun mağazası", false), guest(2, "Sohbet", true), guest(3, "Bulut", true), guest(4, "Ekran kartı", false)];
    let examples = [
        ("dock-glass", ThemeId::HyperGlass, None),
        ("dock-glass-hover", ThemeId::HyperGlass, Some(3usize)),
        ("dock-liquid", ThemeId::LiquidGlass, Some(1)),
        ("dock-m3", ThemeId::Expressive, Some(4)),
        ("dock-m3-light", ThemeId::ExpressiveLight, None),
        ("dock-light", ThemeId::Light, Some(2)),
        ("tab-m3", ThemeId::Expressive, None),
        ("tab-liquid", ThemeId::LiquidGlass, None),
    ];
    let all = ThemeId::ALL.map(|id| (format!("compact-{}", &id.key()[6..]), id, None));
    let sides = [("side-left", ThemeId::Expressive, Some(1)), ("side-right", ThemeId::Light, Some(1))];
    for (name, id, hover) in sides.into_iter().chain(examples).chain(all.iter().map(|(name, id, hover)| (name.as_str(), *id, *hover))) {
        let mut c = Config::default();
        c.appearance.theme = id;
        let t = resolve(&c.appearance, &Found::default());
        use hdx_core::config::DockEdge;
        c.dock.edge = match name {
            "side-left" => DockEdge::Left,
            "side-right" => DockEdge::Right,
            _ => DockEdge::Bottom,
        };
        c.dock.previews = false;
        let mut d = hdx_island::Dock::default();
        let tr = Tr::new(Lang::Tr, "");
        let dm = hdx_island::DockModel { edge_long: 1400.0, lowered: name.starts_with("tab"), ..dm.clone() };
        let mut f = d.frame(&dm, &c, &t, tr);
        if let Some(i) = hover {
            let r = d.app_rect(i).expect("an app");
            d.pointer_moved(r.cx(), r.cy());
        }
        for _ in 0..90 {
            d.step(1.0 / 60.0, &c, true);
            f = d.frame(&dm, &c, &t, tr);
        }
        let (w, h) = f.canvas;
        let mut m = wallpaper((w * K) as u32, (h * K) as u32);
        let shape = hdx_renderer::path::Shape { rect: f.body, radius: f.radius, shoulder: None, drop: None };
        if t.backdrop == Backdrop::Liquid {
            refract(&mut m, shape, &f.beads, t.soft, K);
        } else if t.backdrop == Backdrop::Blur {
            frost(&mut m, shape, K, 22);
        }
        // As on Windows: the pane, the light on it, and what lies on it.
        let (pane, on) = f.scene.cmds.split_at(f.pane);
        draw(&hdx_renderer::Scene { cmds: pane.to_vec() }, &images, &fonts, &mut m, K);
        if t.backdrop == Backdrop::Liquid {
            rim_light(&mut m, shape, &f.beads, K);
        }
        draw(&hdx_renderer::Scene { cmds: on.to_vec() }, &images, &fonts, &mut m, K);
        m.save_png(out.join(format!("{name}.png"))).unwrap();
    }

    // The windows of an app as cards, with something in place of what is live.
    for (name, id, edge, windows) in [
        ("cards-liquid", ThemeId::LiquidGlass, hdx_core::config::DockEdge::Bottom, 3u64),
        ("cards-glass", ThemeId::HyperGlass, hdx_core::config::DockEdge::Bottom, 2),
        ("cards-m3-light", ThemeId::ExpressiveLight, hdx_core::config::DockEdge::Bottom, 1),
        ("cards-many", ThemeId::LiquidGlass, hdx_core::config::DockEdge::Bottom, 9),
        ("cards-left", ThemeId::Expressive, hdx_core::config::DockEdge::Left, 3),
    ] {
        let mut c = Config::default();
        c.appearance.theme = id;
        c.dock.edge = edge;
        let t = resolve(&c.appearance, &Found::default());
        let mut dm = dm.clone();
        let titles = ["Hava durumu ve sonraki üç gün", "Oyun fikirleri", "Boş sayfa"];
        dm.apps[1].windows = (0..windows).map(|i| hdx_core::dock::Window { id: 50 + i, title: titles[i as usize % 3].into(), minimized: i == 2, ..Default::default() }).collect();
        dm.front = Some(51);
        dm.shapes = (0..windows).map(|i| (50 + i, if i == 1 { (1200.0, 900.0) } else { (1920.0, 1040.0) })).collect();
        let mut d = hdx_island::Dock::default();
        d.frame(&dm, &c, &t, tr);
        let r = d.app_rect(1).expect("an app");
        d.pointer_moved(r.cx(), r.bottom() - 20.0);
        d.frame(&dm, &c, &t, tr);
        dm.now += 400;
        let mut f = d.frame(&dm, &c, &t, tr);
        for n in 0..120 {
            if n == 40 {
                let (_, on) = f.cards[0];
                d.pointer_moved(on.right() - 4.0, on.y - 12.0);
            }
            d.step(1.0 / 60.0, &c, true);
            f = d.frame(&dm, &c, &t, tr);
        }
        cut.extend(cut_words(&f.scene, &fonts).into_iter().map(|w| format!("{name}: {w}")));
        let (w, h) = f.canvas;
        let mut m = wallpaper((w * K) as u32, (h * K) as u32);
        let shape = hdx_renderer::path::Shape { rect: f.body, radius: f.radius, shoulder: None, drop: None };
        if t.backdrop == Backdrop::Liquid {
            refract(&mut m, shape, &f.beads, t.soft, K);
        } else if t.backdrop == Backdrop::Blur {
            frost(&mut m, shape, K, 22);
        }
        if let Some((pane, _)) = &f.cards_glass {
            refract(&mut m, *pane, &[], t.soft, K);
        }
        let mut live = hdx_renderer::Scene::default();
        for (id, r) in &f.cards {
            live.fill(*r, 0.0, hdx_core::Rgba::from_hsl((id * 70 % 360) as f32, 0.35, 0.82));
            live.fill(hdx_core::RectF { h: r.h * 0.12, ..*r }, 0.0, hdx_core::Rgba::from_hsl((id * 70 % 360) as f32, 0.4, 0.45));
        }
        draw(&live, &images, &fonts, &mut m, K);
        let (pane, on) = f.scene.cmds.split_at(f.pane);
        draw(&hdx_renderer::Scene { cmds: pane.to_vec() }, &images, &fonts, &mut m, K);
        if t.backdrop == Backdrop::Liquid {
            rim_light(&mut m, shape, &f.beads, K);
        }
        if let Some((pane, _)) = &f.cards_glass {
            rim_light(&mut m, *pane, &[], K);
        }
        draw(&hdx_renderer::Scene { cmds: on.to_vec() }, &images, &fonts, &mut m, K);
        m.save_png(out.join(format!("{name}.png"))).unwrap();
    }

    // The Start menu.
    use hdx_island::{Answer, Kind, Start, StartModel};
    let one = |kind, n: &str| Answer { kind, name: n.into(), detail: String::new(), target: n.into() };
    let names = ["Ayarlar", "Dosyalar", "Fotoğraflar", "Hava Durumu", "Hesap Makinesi", "Kamera", "Müzik", "Notlar", "Oyunlar", "Posta", "Saat", "Tarayıcı", "Terminal", "Video"];
    let mut sm = StartModel {
        pinned: ["Dosyalar", "Tarayıcı", "Müzik", "Notlar", "Terminal", "Fotoğraflar", "Ayarlar"].map(|n| one(Kind::App, n)).to_vec(),
        user: "Kaymak".into(),
        ..Default::default()
    };
    sm.all = names.iter().flat_map(|n| [one(Kind::App, n), one(Kind::App, &format!("{n} Pro"))]).collect();
    sm.found = vec![
        one(Kind::App, "Notlar"),
        one(Kind::App, "Notlar Pro"),
        Answer { detail: "Belgeler".into(), ..one(Kind::File, "not listesi.docx") },
        one(Kind::Setting, "Bildirim ayarları"),
        one(Kind::Web, "not"),
    ];
    sm.images.insert("Müzik".into(), hdx_island::Logo { id: art, full: true });
    for (name, id, query) in [
        ("start-liquid", ThemeId::LiquidGlass, ""),
        ("start-glass", ThemeId::HyperGlass, ""),
        ("start-m3-light", ThemeId::ExpressiveLight, ""),
        ("start-search", ThemeId::LiquidGlass, "not"),
    ] {
        let mut c = Config::default();
        c.appearance.theme = id;
        let t = resolve(&c.appearance, &Found::default());
        let mut st = Start::default();
        if !query.is_empty() {
            st.typed(query);
        }
        st.pointer_moved(330.0, 190.0);
        let mut f = st.frame(&sm, &c, &t, tr);
        for _ in 0..60 {
            st.step(1.0 / 60.0, &c, true);
            f = st.frame(&sm, &c, &t, tr);
        }
        cut.extend(cut_words(&f.scene, &fonts).into_iter().map(|w| format!("{name}: {w}")));
        let mut m = wallpaper((f.canvas.0 * K) as u32, (f.canvas.1 * K) as u32);
        let shape = hdx_renderer::path::Shape { rect: f.body, radius: f.radius, shoulder: None, drop: None };
        if t.backdrop == Backdrop::Liquid {
            refract(&mut m, shape, &f.beads, t.soft, K);
        } else if t.backdrop == Backdrop::Blur {
            frost(&mut m, shape, K, 22);
        }
        let (pane, on) = f.scene.cmds.split_at(f.pane);
        draw(&hdx_renderer::Scene { cmds: pane.to_vec() }, &images, &fonts, &mut m, K);
        if t.backdrop == Backdrop::Liquid {
            rim_light(&mut m, shape, &f.beads, K);
        }
        draw(&hdx_renderer::Scene { cmds: on.to_vec() }, &images, &fonts, &mut m, K);
        m.save_png(out.join(format!("{name}.png"))).unwrap();
    }
    println!("cut words of the start menu: {cut:#?}");

    // The panels over the end of the dock.
    use hdx_core::panel::{Net, Notice, Output, Switches};
    use hdx_island::{Panel, PanelEffect, PanelKind, PanelModel};
    let net = |name: &str, bars, on, known: bool| Net { name: name.into(), profile: if known { name.into() } else { String::new() }, bars, locked: true, on };
    let told = |id, app: &str, title: &str, body: &str, ago: i64| Notice { id, app: app.into(), target: app.into(), title: title.into(), body: body.into(), at: 1_000_000 - ago };
    let mut pm = PanelModel {
        switches: Some(Switches {
            wifi: Some(true),
            bluetooth: Some(false),
            net: "Ev Ağı".into(),
            nets: Some(vec![net("Ev Ağı", 4, true, true), net("Ev Ağı 5G", 3, false, true), net("Kafe", 3, false, false), net("Komşu", 1, false, false)]),
            outputs: vec![Output { id: "a".into(), name: "Hoparlör (Realtek Audio)".into(), on: true }, Output { id: "b".into(), name: "Kulaklık (Bluetooth)".into(), on: false }],
            light: Some(0.7),
            dark: true,
            hears: Some(true),
        }),
        volume: model.volume,
        battery: model.battery,
        moment: model.moment,
        now: 1_000_000,
        notices: Some(vec![
            told(1, "Posta", "Yeni e-posta", "Proje dosyaları eklendi. Yarına kadar bakabilir misin?", 20),
            told(2, "Takvim", "Toplantı 15 dakika sonra", "", 600),
            told(3, "Müzik", "Yeni albüm çıktı", "Takip ettiğin sanatçının yeni albümü bu gece yarısından beri dinlenebiliyor; ilk üç şarkı listene eklendi.", 7_200),
        ]),
        ..Default::default()
    };
    pm.images.insert("Müzik".into(), hdx_island::Logo { id: art, full: true });
    let mut cut = Vec::new();
    for (name, id, kind, page) in [
        ("quick-liquid", ThemeId::LiquidGlass, PanelKind::Quick, 0),
        ("quick-m3-light", ThemeId::ExpressiveLight, PanelKind::Quick, 0),
        ("quick-nets", ThemeId::HyperGlass, PanelKind::Quick, 1),
        ("quick-outputs", ThemeId::LiquidGlass, PanelKind::Quick, 2),
        ("notices-liquid", ThemeId::LiquidGlass, PanelKind::Notices, 0),
        ("notices-m3-light", ThemeId::ExpressiveLight, PanelKind::Notices, 0),
        ("notices-denied", ThemeId::HyperGlass, PanelKind::Notices, 9),
    ] {
        let mut c = Config::default();
        c.appearance.theme = id;
        let t = resolve(&c.appearance, &Found::default());
        let mut pm = pm.clone();
        if page == 9 {
            (pm.denied, pm.notices) = (true, None);
        }
        let mut p = Panel::default();
        p.open(kind);
        let mut f = p.frame(&pm, &c, &t, tr);
        for i in 0..160 {
            if i == 60 && (page == 1 || page == 2) {
                // The arrow of the first tile, or the one after the sound.
                let (x, y) = if page == 1 { (f.body.x + 171.0, f.body.y + 47.0) } else { (f.body.right() - 32.0, f.body.bottom() - 79.0) };
                p.press(x, y);
                assert_eq!(p.release(x, y), None::<PanelEffect>);
            }
            p.step(1.0 / 60.0, &c, true, &pm);
            f = p.frame(&pm, &c, &t, tr);
        }
        cut.extend(cut_words(&f.scene, &fonts).into_iter().map(|w| format!("{name}: {w}")));
        let mut m = wallpaper((f.canvas.0 * K) as u32, (f.canvas.1 * K) as u32);
        let shape = hdx_renderer::path::Shape { rect: f.body, radius: f.radius, shoulder: None, drop: None };
        if t.backdrop == Backdrop::Liquid {
            refract(&mut m, shape, &f.beads, t.soft, K);
        } else if t.backdrop == Backdrop::Blur {
            frost(&mut m, shape, K, 22);
        }
        let (pane, on) = f.scene.cmds.split_at(f.pane);
        draw(&hdx_renderer::Scene { cmds: pane.to_vec() }, &images, &fonts, &mut m, K);
        if t.backdrop == Backdrop::Liquid {
            rim_light(&mut m, shape, &f.beads, K);
        }
        draw(&hdx_renderer::Scene { cmds: on.to_vec() }, &images, &fonts, &mut m, K);
        m.save_png(out.join(format!("{name}.png"))).unwrap();
    }
    println!("cut words of the panels: {cut:#?}");

    // The menus of the right mouse button.
    use hdx_core::dock::{App, Window};
    use hdx_core::jumps::{Group, How, Thing, Title};
    use hdx_island::{MENU_WIDTH, Menu, MenuFacts, MenuOf};
    let mut cut = Vec::new();
    let win = |id, title: &str| Window { id, title: title.into(), program: r"C:\Program Files\Notlar\notlar.exe".into(), ..Default::default() };
    let notes = App {
        key: "notlar".into(),
        name: "Notlar".into(),
        shortcut: Some("Notlar.lnk".into()),
        icon_of: r"C:\Program Files\Notlar\notlar.exe".into(),
        windows: vec![win(1, "Alışveriş"), win(2, "Oyun fikri")],
        pinned: true,
    };
    let thing = |n: &str| Thing { name: n.into(), icon: None, file: None, item: None, how: How::Item(Vec::new()) };
    let jumps = [
        Group { title: Title::Recent, things: ["Alışveriş.txt", "Ada savunması taslağı.docx", "Bütçe 2027.xlsx"].map(thing).to_vec() },
        Group { title: Title::Tasks, things: ["Yeni not", "Yeni pencere"].map(thing).to_vec() },
    ];
    let facts = MenuFacts { battery: true, island: true };
    for (name, id, of, at, page) in [
        ("menu-app-liquid", ThemeId::LiquidGlass, MenuOf::App(notes.clone()), 0.5, false),
        ("menu-app-glass", ThemeId::HyperGlass, MenuOf::App(notes.clone()), 0.3, false),
        ("menu-app-m3-light", ThemeId::ExpressiveLight, MenuOf::App(notes.clone()), 0.95, false),
        ("menu-start-liquid", ThemeId::LiquidGlass, MenuOf::Start, 0.8, false),
        ("menu-start-glass", ThemeId::HyperGlass, MenuOf::Start, 0.35, false),
        ("menu-leave-liquid", ThemeId::LiquidGlass, MenuOf::Start, 0.93, true),
        ("menu-dock-liquid", ThemeId::LiquidGlass, MenuOf::Dock, 0.6, false),
        ("menu-dock-m3-light", ThemeId::ExpressiveLight, MenuOf::Dock, 0.5, false),
        ("menu-quick-liquid", ThemeId::LiquidGlass, MenuOf::Quick, 0.4, false),
        ("menu-clock-glass", ThemeId::HyperGlass, MenuOf::Clock, 0.4, false),
        ("menu-tray-glass", ThemeId::HyperGlass, MenuOf::Tray, 0.25, false),
        ("menu-tray-liquid", ThemeId::LiquidGlass, MenuOf::Tray, 0.8, false),
        ("menu-themes-glass", ThemeId::HyperGlass, MenuOf::Tray, 0.5, true),
        ("menu-themes-m3-light", ThemeId::ExpressiveLight, MenuOf::Tray, 0.5, true),
    ] {
        let mut c = Config::default();
        c.appearance.theme = id;
        let t = resolve(&c.appearance, &Found::default());
        let mut menu = Menu::default();
        menu.open(of, &c, facts, tr);
        menu.refill(&jumps, &c, facts, tr);
        menu.room(if page { 720.0 } else { menu.high().min(700.0) }, true);
        menu.logo = Some(hdx_island::Logo { id: art, full: true });
        let settle = |menu: &mut Menu, at: f32| {
            let mut f = menu.frame(&t, tr);
            for _ in 0..80 {
                menu.pointer_moved(f.body.x + MENU_WIDTH * 0.4, f.body.y + f.body.h * at);
                menu.step(1.0 / 60.0, &c, true);
                f = menu.frame(&t, tr);
            }
            f
        };
        let mut f = settle(&mut menu, at);
        if page {
            let (x, y) = (f.body.x + 60.0, f.body.bottom() - 100.0);
            menu.press(x, y);
            menu.release(x, y);
            f = settle(&mut menu, 0.7);
        }
        cut.extend(cut_words(&f.scene, &fonts).into_iter().map(|w| format!("{name}: {w}")));
        let (w, h) = menu.canvas();
        let mut m = wallpaper((w * K) as u32, (h * K) as u32);
        let shape = hdx_renderer::path::Shape { rect: f.body, radius: f.radius, shoulder: None, drop: None };
        if t.backdrop == Backdrop::Liquid {
            refract(&mut m, shape, &[], t.soft, K);
        } else if t.backdrop == Backdrop::Blur {
            frost(&mut m, shape, K, 22);
        }
        let (pane, on) = f.scene.cmds.split_at(f.pane);
        draw(&hdx_renderer::Scene { cmds: pane.to_vec() }, &images, &fonts, &mut m, K);
        if t.backdrop == Backdrop::Liquid {
            rim_light(&mut m, shape, &[], K);
        }
        draw(&hdx_renderer::Scene { cmds: on.to_vec() }, &images, &fonts, &mut m, K);
        m.save_png(out.join(format!("{name}.png"))).unwrap();
    }
    println!("cut words of the menus: {cut:#?}");
}
