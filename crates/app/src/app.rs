//! The program: one thread, one loop. Windows' messages, news from services
//! and the clock come in; pictures go out, and only when they differ from
//! the last one. With nothing going on it sleeps until the next minute.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use hdx_core::config::{AccentSource, Config, Loaded, Store, Tab, Updates};
use hdx_core::game::{self, Played};
use hdx_core::geom::Anchor;
use hdx_core::i18n::Tr;
use hdx_core::lists::Shelf;
use hdx_core::panel::Notice;
use hdx_core::theme::{Backdrop, Found, Theme, ThemeId, desktop_theme, resolve};
use hdx_core::update::{Release, State as Latest};
use hdx_core::wallpapers::Pick;
use hdx_core::{RectF, RectI};
use hdx_island::{
    Answer, Arrange, Battery, Do, Effect, Frame, Frames, Island, Key as IslandKey, Kind, Lock, Logo, Lyrics, Menu, MenuAt, MenuEffect, MenuFacts, MenuOf, Model, PanelEffect,
    PanelKind, Peek, Process, Shelved, StartEffect, Status, Switch, Told, Volume, Wall, find_in,
};
use hdx_platform_windows::audio::Audio;
use hdx_platform_windows::beat::{Beat, Beats};
use hdx_platform_windows::desktop::{self, Display};
use hdx_platform_windows::finder::{self, Thing, What};
use hdx_platform_windows::frames::Counter;
use hdx_platform_windows::graphics::{self, Canvas, Glass, Graphics, How};
use hdx_platform_windows::liquid::{self, Liquid};
use hdx_platform_windows::log::Work;
use hdx_platform_windows::media::MediaService;
use hdx_platform_windows::monitor::Sampler;
use hdx_platform_windows::programs::{Ender, Program};
use hdx_platform_windows::shelf::{self as drops, Drag};
use hdx_platform_windows::tray::Tray;
use hdx_platform_windows::update::{self, Waiting};
use hdx_platform_windows::wallpapers::{self, News as WallNews};
use hdx_platform_windows::watch::{Wanted, Watch};
use hdx_platform_windows::window::{self, DockKey, Event, IslandWindows, Key, Pump, SettingsWindow, VolumeKey};
use hdx_platform_windows::winkey;
use hdx_platform_windows::{
    Handle, News, Post, Result, clipboard, corner, dialogs, icons, jumps, log, logos, notices, online, osd, pictures, switches, system, system::Copies, taskbar, tools,
};
use std::collections::HashSet;

use crate::dock::{Asked, Bar, DockPart};
use crate::menu::MenuPart;
use crate::panel::PanelPart;
use crate::start::{ICON_PX, StartPart};
use hdx_renderer::path::Shape;
use hdx_renderer::{Images, Scene};
use hdx_settings::{Change, Command, Key as SettingsKey, Settings, WINDOW};

/// When memory nobody uses is let go of: so long after the start or after
/// something was open, and how often it is looked whether there is some again.
/// Less than that isn't worth it.
const TRIM_MS: (u64, u64) = (8_000, 3 * 60_000);
const TRIM_FROM: u64 = 40 << 20;
/// How long the island says how it comes back before game mode hides it.
const QUIET_MS: u64 = 3_200;
/// How long after a game has left the front its program is looked for, and
/// then again.
const PLAYED_MS: (u64, u64) = (3_000, 10_000);
/// When newer versions are first looked for and how often after that; how
/// often it is tried to put one in; and how long that one has to come up.
const UPDATE_MS: (u64, u64, u64, u64) = (90_000, 24 * 3_600_000, 60_000, 30_000);
/// So long without a key or the pointer nobody is at the machine.
const IDLE_MS: u32 = 5 * 60_000;
/// After an update: how long after the start that is told, how often it is
/// tried again, and how short ago somebody touched the machine for it.
const NEWS_MS: (u64, u64, u32) = (2_500, 2_000, 5_000);
/// A change is written this much later, so a dragged slider is one write.
const SAVE_AFTER_MS: u64 = 500;
/// What can be searched is read anew after this long.
const FIND_AGAIN_MS: u64 = 10 * 60_000;
/// After a save that failed.
const SAVE_AGAIN_MS: u64 = 5_000;
/// After a logo that couldn't be fetched.
const LOGO_AGAIN_MS: u64 = 300_000;
/// Between two looks at the weather, and after one that failed.
const WEATHER_MS: (u64, u64) = (30 * 60_000, 60_000);
/// From the start of the program to reading the list of programs, so that
/// the Start menu has it when it is first opened.
const PROGRAMS_MS: u64 = 6_000;
/// After something large was closed: what it needed is given back.
const REST_MS: u64 = 6_000;
/// From the island closing to the picture of the screen: it is gone by then.
const SHOT_AFTER_MS: u64 = 350;
/// While the window in front is dragged, looked at no more often than this.
const MOVED_MS: u64 = 120;
/// How often it is looked whether a game took the screen for itself.
const FULL_MS: u64 = 1_500;
/// How long after the start what programs have told is first read.
const READ_MS: u64 = 7_000;

/// Between two looks at the screen behind liquid glass.
const LIQUID_MS: u64 = 40;
/// Between two looks at the output level.
const METER_MS: u64 = 50;
/// The artwork's largest side, for the largest place it has at 150 %.
const ART_PX: u32 = 420;

struct SettingsPart {
    canvas: Canvas,
    ui: Settings,
    drawn: Option<Scene>,
    last: Instant,
    /// When something in it last looked different.
    changed: Instant,
    moving: bool,
    /// Last, so that the canvas goes before its window.
    window: SettingsWindow,
}

struct App {
    store: Store,
    cfg: Config,
    save_at: Option<u64>,
    locale: String,
    tr: Tr,
    found: Found,
    theme: Theme,
    /// The user and Windows both want animations.
    moves: bool,
    host_blur: bool,
    transparency: bool,

    graphics: Graphics,
    failures: u32,
    /// How often the dock alone couldn't be drawn, and whether it was given up.
    dock_failures: u32,
    no_dock: bool,
    last_failure: Option<Instant>,
    images: Images,
    canvas: Canvas,
    drawn: Option<Frame>,
    last_frame: Instant,
    beats: Beats,
    moving: bool,

    liquid: Liquid,
    /// When the icon next to the clock is tried again, and for which time.
    tray_at: Option<(u64, u32)>,
    /// When it is next seen whether what is new can be told.
    news_at: Option<u64>,
    /// Pictures kept for files on the shelf.
    shelf_images: Vec<u64>,
    shelf_pending: Vec<String>,
    next_screen: u64,

    island: Island,
    model: Model,
    shelf: Shelf,
    lists_at: Option<u64>,
    /// Everything the search knows, and when it was read.
    known: Vec<Answer>,
    known_at: Option<u64>,
    programs: Vec<Program>,
    /// Where logos are kept, and the hosts that were asked for.
    logo_dir: PathBuf,
    wall_dir: PathBuf,
    /// The section last asked for, and when.
    walls_asked: Option<(hdx_core::wallpapers::Section, u64)>,
    /// Where the shelf is kept.
    shelf_file: PathBuf,
    /// When to look at the weather again.
    weather_at: Option<u64>,
    start: Option<StartPart>,
    panel: Option<PanelPart>,
    /// Sets the machine's switches, while the quick settings are open.
    switches: Option<switches::Panel>,
    /// Reads what programs tell; `None` in `notices` is not knowing.
    reader: Option<notices::Reader>,
    notices: Option<Vec<Notice>>,
    denied: bool,
    /// When the newest of those already seen came, in seconds since 1970.
    told_seen: Option<i64>,
    reads_often: bool,
    began: u64,
    /// The menu of the right button, once it was first asked for.
    menu: Option<MenuPart>,
    /// When to read the list of programs before anybody asks.
    programs_at: Option<u64>,
    /// When to give back what the graphics kept for something now closed.
    rest_at: Option<u64>,
    /// The window in front moves: when to look where it stands now.
    moved_at: Option<u64>,
    /// A game is in front; it has the screen for itself; and when to look at
    /// that again.
    playing: bool,
    alone: bool,
    full_at: Option<u64>,
    /// Nothing of ours hides from pictures of the screen, see `settle`.
    clear: bool,
    /// Games that couldn't show the strip: each is spoken of once, after it.
    unseen: Vec<String>,
    say_unseen: bool,
    /// Explorer's taskbar window: another one means that it started anew.
    shell: isize,
    /// The keyboard's volume keys are ours, so that only the island shows
    /// the volume; `None` when another program has them.
    volume_keys: Option<bool>,
    /// The keys the dock has taken from Windows; `no_hook` once another
    /// program was found to have what they need.
    dock_keys: Option<winkey::Watch>,
    no_hook: bool,
    /// Wallpapers that were sent for before a click.
    walls_ahead: HashSet<String>,
    /// Liquid glass over something dark, and over something bright: the dock
    /// and the Start menu lie elsewhere than the island. The same twice in
    /// any other theme.
    themes: [Theme; 2],
    /// The screen may be looked at for liquid glass.
    bends: bool,
    /// When to take the picture of the screen.
    shot_at: Option<u64>,
    /// The day the picture of the day was last asked for.
    walls_daily: i64,
    /// When to try the picture of the day again, after it failed.
    walls_again: Option<u64>,
    logos_asked: Vec<String>,
    /// Programs whose icon was asked for by the search alone, and the pictures
    /// that are nobody else's.
    icons_asked: HashSet<String>,
    icons_own: HashSet<u64>,
    logos_again: u64,
    /// The last save of the settings failed.
    unsaved: bool,
    /// The graphics device is gone and couldn't be made anew yet.
    broken: bool,
    /// What was behind the glass last, and when that was looked at.
    sampling: hdx_core::sampling::Sampling,
    ender: Ender,
    display: Display,
    /// Where the canvas is on the screen.
    at: RectI,
    fullscreen: bool,
    keyboard_before: Option<Handle>,

    settings: Option<SettingsPart>,
    /// The dock, while it is on.
    dock: Option<DockPart>,
    /// The screen the dock is on, and whether something
    /// fullscreen covers it.
    dock_display: Display,
    dock_full: bool,
    sampler: Option<Sampler>,
    watch: (Wanted, Option<Watch>),
    counter: Option<Counter>,
    /// The screen is off, and the session locked.
    dark: (bool, bool),
    /// The screen's brightness as it was last told, in percent.
    brightness: Option<u8>,
    metered_at: u64,
    /// Something came in that the island may have to show.
    touched: bool,
    /// Without that, when it is worth another look.
    next_look: u64,
    art: Option<Arc<Vec<u8>>>,
    media: MediaService,
    audio: Option<Audio>,
    tray: Tray,
    post: Post,
    news: Receiver<News>,
    /// When to note what the program uses, and what its processor time was at
    /// which moment when that was done last.
    usage_at: Option<u64>,
    used: (u64, u64),
    /// The game under the strip, until its program ends; and when to look
    /// whether it has.
    played: Option<Played>,
    played_at: Option<u64>,
    /// When the island goes away for game mode, after it has said so.
    quiet_at: Option<u64>,
    /// When to do the next thing about newer versions.
    update_at: Option<u64>,
    /// One that lies beside this one; and one that is in its place already
    /// and should ask for this one to go.
    waiting: Option<Waiting>,
    going_in: Option<Waiting>,
    /// The user asked for it to go in, or asked whether there is one.
    update_now: bool,
    release: Option<Release>,
    /// The version that didn't start here: it goes in only if the user says so.
    refused: Option<String>,
    /// When what the version before left is taken away.
    tidy_at: Option<u64>,
    /// How often that was noted.
    notes: u32,
    /// When memory nobody uses is let go of.
    trim_at: u64,
    /// With `--trace` every growth of the program's memory is noted, with what
    /// was done just then: what it was at last.
    trace: Option<u64>,
    over: bool,
    /// Last, so that everything drawn on them goes before them.
    windows: IslandWindows,
}

pub fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // A watchdog of the run that put Windows' taskbar away, not a run.
    if let Some(pid) = taskbar::watchdog_of(&args) {
        log::open(&system::data_dir());
        taskbar::watchdog(pid);
        return;
    }
    if args.iter().any(|a| a == "--restore-taskbar") {
        log::open(&system::data_dir());
        log::write("taskbar: given back by hand (--restore-taskbar)");
        taskbar::give_back_now();
        return;
    }
    if args.first().is_some_and(|a| a == icons::READER) {
        return icons::reader();
    }
    icons::read_elsewhere(&[icons::READER]);
    let wants_settings = args.iter().any(|a| a == "--settings");
    // A newer version, put in by the one with that process, which waits for
    // it to ask for its place and takes everything back if it doesn't.
    let before = args.iter().position(|a| a == "--after").and_then(|i| args.get(i + 1)?.parse().ok());
    let (_only, after) = match system::only_one(wants_settings, before) {
        Ok(Copies::Alone(only, after)) => (only, after),
        Ok(Copies::Running) => return,
        Ok(Copies::InTheWay) if before.is_some() => return,
        Ok(Copies::InTheWay) => {
            let tr = Tr::new(Default::default(), &system::locale());
            return dialogs::warn(None, tr.get("err.other-copy"));
        }
        Err(_) => std::process::exit(1),
    };
    let started = Instant::now();
    graphics::ahead();
    let dir = system::data_dir();
    log::open(&dir);
    if after {
        log::write("another version ran; it has made room");
    }
    log::write(&format!("Islera {} on Windows build {}", env!("CARGO_PKG_VERSION"), system::windows_build()));
    if let Err(e) = run(dir, wants_settings, started) {
        // One left away by a run before must not stay so.
        taskbar::recover_at_startup();
        log::write(&format!("could not start: {e}"));
        let tr = Tr::new(Default::default(), &system::locale());
        dialogs::warn(None, &format!("{}\n\n{e}", tr.get("err.graphics")));
        std::process::exit(1);
    }
}

/// The first letters of what `n` is, for `App::trace`.
fn start_of(n: &News) -> String {
    use std::fmt::Write;
    struct Few(String);
    impl Write for Few {
        fn write_str(&mut self, s: &str) -> std::fmt::Result {
            self.0.extend(s.chars().take(28 - self.0.len().min(28)));
            if self.0.len() >= 28 { Err(std::fmt::Error) } else { Ok(()) }
        }
    }
    let mut f = Few(String::new());
    let _ = write!(f, "{n:?}");
    f.0
}

fn run(dir: PathBuf, wants_settings: bool, started: Instant) -> Result<()> {
    let _thread = system::main_thread()?;
    let pump = Pump::default();
    let mut app = App::new(dir)?;
    let made = started.elapsed().as_millis();
    let mut first = true;
    app.trace = std::env::args().any(|a| a == "--trace").then(|| system::own_usage().own);
    if !app.cfg.general.welcomed {
        app.welcome();
    } else if wants_settings {
        app.open_settings();
    }
    let own = env!("CARGO_PKG_VERSION");
    if app.cfg.general.version != own {
        let old = app.cfg.general.version.clone();
        // Without anything to tell of, as after the first start, it only
        // takes note.
        app.model.news = if app.cfg.general.welcomed { hdx_core::news::since(&old, app.tr) } else { Vec::new() };
        if app.model.news.is_empty() {
            app.change(|c| c.general.version = own.into());
        } else {
            app.news_at = Some(system::now() + NEWS_MS.0);
        }
    }
    while pump.run() && !app.over {
        while let Some((from, e)) = window::next_event() {
            app.event(from, e);
        }
        app.trace("events");
        while let Ok(n) = app.news.try_recv() {
            let name = app.trace.map(|_| start_of(&n));
            app.heard(n);
            app.trace(name.as_deref().unwrap_or_default());
        }
        if app.over {
            break;
        }
        app.tick();
        app.trace("tick");
        let next = app.draw();
        app.trace("draw");
        if std::mem::take(&mut first) {
            let seen = started.elapsed().as_millis();
            app.finish_start();
            let shell = system::signed_in_ms().map_or(String::new(), |ms| format!(", {:.1} s after Explorer", ms as f32 / 1000.0));
            log::write(&format!(
                "ready after {seen} ms ({made} to build), complete after {} ms{shell}, {} MB in use",
                started.elapsed().as_millis(),
                system::own_usage().memory >> 20
            ));
            continue;
        }
        match next {
            Some(Duration::ZERO) => pump.wait_frame(app.beats.wait()),
            Some(next) => pump.wait_frame((next.as_micros() as u64).min(app.wake_in().saturating_mul(1_000))),
            None => pump.wait(app.wake_in()),
        }
    }
    app.end();
    Ok(())
}

impl App {
    fn new(dir: PathBuf) -> Result<Self> {
        let store = Store::new(&dir);
        let shelf = Shelf::new(&dir);
        let (mut cfg, loaded) = store.load();
        // Game mode is for now, not for the next start as well.
        cfg.performance.gaming_mode = false;
        if cfg.dock.hide_taskbar && taskbar::asked_back() {
            cfg.dock.hide_taskbar = false;
            if let Err(e) = store.save(&cfg) {
                log::write(&format!("taskbar recovery: {e}"));
            }
        }
        let locale = system::locale();
        let tr = Tr::new(cfg.general.language, &locale);
        if let Loaded::Recovered(e) = &loaded {
            log::write(&format!("settings: {e}"));
        }

        let mut graphics = Graphics::new()?;
        graphics.set_font(&cfg.appearance.font);
        let windows = IslandWindows::new()?;
        let canvas = Canvas::new(&graphics, windows.seen, (1, 1), Work::Island)?;
        let (post, news) = Post::new(windows.felt);
        let found = Found { system: desktop::accent(), ..Default::default() };
        let display = desktop::display(false).unwrap_or(Display { rect: RectI { left: 0, top: 0, right: 1920, bottom: 1080 }, scale: 1.0 });
        let mut app = Self {
            theme: resolve(&cfg.appearance, &found),
            moves: true,
            host_blur: false,
            transparency: false,
            graphics,
            failures: 0,
            dock_failures: 0,
            no_dock: false,
            last_failure: None,
            images: Images::default(),
            canvas,
            drawn: None,
            last_frame: Instant::now(),
            beats: Beats::default(),
            moving: false,
            liquid: Liquid::default(),
            tray_at: None,
            news_at: None,
            shelf_images: Vec::new(),
            shelf_pending: Vec::new(),
            next_screen: 0,
            island: Island::default(),
            model: Model { lists: shelf.load(), ..Default::default() },
            shelf,
            lists_at: None,
            known: Vec::new(),
            known_at: None,
            programs: Vec::new(),
            logo_dir: dir.join("logos"),
            wall_dir: dir.join("wallpapers"),
            shelf_file: dir.join("shelf.json"),
            weather_at: Some(0),
            start: None,
            panel: None,
            switches: None,
            reader: None,
            notices: None,
            denied: false,
            told_seen: None,
            reads_often: false,
            began: system::now(),
            menu: None,
            programs_at: Some(system::now() + PROGRAMS_MS),
            rest_at: Some(system::now() + 2 * REST_MS),
            moved_at: None,
            playing: false,
            alone: false,
            full_at: None,
            clear: false,
            unseen: Vec::new(),
            say_unseen: false,
            shell: corner::shell(),
            volume_keys: Some(false),
            dock_keys: None,
            no_hook: false,
            walls_ahead: HashSet::new(),
            themes: [resolve(&cfg.appearance, &found); 2],
            bends: false,
            shot_at: None,
            walls_asked: None,
            walls_daily: 0,
            walls_again: None,
            logos_asked: Vec::new(),
            icons_asked: HashSet::new(),
            icons_own: HashSet::new(),
            logos_again: 0,
            unsaved: false,
            broken: false,
            sampling: Default::default(),
            ender: Ender::default(),
            display,
            at: RectI::default(),
            fullscreen: false,
            keyboard_before: None,
            settings: None,
            dock: None,
            dock_display: display,
            dock_full: false,
            sampler: None,
            watch: Default::default(),
            counter: None,
            dark: (false, false),
            brightness: None,
            metered_at: 0,
            touched: true,
            next_look: 0,
            art: None,
            media: MediaService::start(post.clone()),
            audio: None,
            tray: Tray::new(windows.felt),
            post,
            news,
            usage_at: Some(system::now() + 60_000),
            used: (0, system::now()),
            played: None,
            played_at: None,
            quiet_at: None,
            update_at: Some(system::now() + UPDATE_MS.0),
            waiting: None,
            going_in: None,
            update_now: false,
            release: None,
            refused: None,
            tidy_at: Some(system::now() + 60_000),
            notes: 0,
            trim_at: system::now() + TRIM_MS.0,
            trace: None,
            over: false,
            windows,
            store,
            cfg,
            save_at: None,
            locale,
            tr,
            found,
        };
        app.read_windows();
        app.model.battery = battery();
        app.model.walls.section = app.cfg.wallpapers.section;
        app.apply(None);
        window::watch_power(app.windows.felt);
        if !window::set_strip_key(app.windows.felt) {
            log::write("Ctrl+Alt+F is taken by another program");
        }
        if matches!(loaded, Loaded::Recovered(_)) {
            dialogs::warn(None, tr.get("err.config"));
        }
        Ok(app)
    }

    /// What can wait until the island and the dock are to be seen: right after
    /// signing in Explorer and the sound take their time to answer.
    fn finish_start(&mut self) {
        // Windows' taskbar, left away by a run before: the dock has taken it
        // over, or it comes back now.
        if self.dock.is_none() || !self.cfg.dock.hide_taskbar {
            taskbar::recover_at_startup();
        }
        self.show_in_tray(0);
        self.audio = Audio::new(self.post.clone()).inspect_err(|e| log::write(&format!("audio: {e}"))).ok();
        self.model.volume = self.volume();
        drops::accept(self.windows.felt, self.post.clone());
        self.load_shelf();
        self.touched = true;
    }

    /// "Islera was updated", as soon as somebody is there to read it: an
    /// update goes in while nobody is. Until then it isn't taken as said.
    fn tell_news(&mut self, now: u64) {
        let seen = !self.hidden() && !self.fullscreen && self.model.frames.is_none() && !self.island.is_open() && self.settings.is_none() && update::idle_ms() < NEWS_MS.2;
        if !seen {
            self.news_at = Some(now + NEWS_MS.1);
            return;
        }
        self.news_at = None;
        self.touched = true;
        let own = env!("CARGO_PKG_VERSION");
        self.tell(Told::Version(own.into()));
        self.change(|c| c.general.version = own.into());
    }

    /// The icon next to the clock; tried again while Explorer has no time.
    fn show_in_tray(&mut self, tried: u32) {
        let there = self.tray.add();
        self.tray_at = (!there && tried < 20).then(|| (system::now() + 3_000, tried + 1));
    }

    fn volume(&self) -> Option<Volume> {
        self.audio.as_ref()?.volume().map(|(level, muted)| Volume { level, muted })
    }

    /// Windows' own switches that count here.
    fn read_windows(&mut self) {
        self.host_blur = system::blurs();
        self.transparency = system::transparency_on();
        log::write(&format!("glass: host blur={}, transparency={}, build={}", self.host_blur, self.transparency, system::windows_build()));
        self.moves = system::animations_on();
        self.found.system = desktop::accent();
        if self.cfg.appearance.accent == AccentSource::Wallpaper {
            desktop::find_wallpaper_color(self.post.clone());
        }
    }

    /// Makes the program follow `self.cfg`; `before` is what it followed.
    fn apply(&mut self, before: Option<&Config>) {
        let changed = |f: fn(&Config) -> bool| before.is_none_or(|b| f(b) != f(&self.cfg));
        let startup = changed(|c| c.general.start_with_windows);
        let hotkey = changed(|c| c.general.hotkey);
        let mic_key = changed(|c| c.general.mic_key);
        self.tr = Tr::new(self.cfg.general.language, &self.locale);
        self.graphics.set_font(&self.cfg.appearance.font);
        if startup && let Err(e) = system::start_with_windows(self.cfg.general.start_with_windows) {
            log::write(&format!("start with Windows: {e}"));
        }
        if hotkey && !window::set_hotkey(self.windows.felt, self.cfg.general.hotkey) {
            log::write("Ctrl+Alt+H is taken by another program");
            self.cfg.general.hotkey = false;
            // At sign-in nobody wants a box for this; the switch shows it.
            if before.is_some() {
                dialogs::warn(self.settings.as_ref().map(|s| s.window.handle), self.tr.get("err.hotkey"));
            }
        }
        if mic_key && !window::set_mic_key(self.windows.felt, self.cfg.general.mic_key) {
            log::write("Ctrl+Alt+M is taken by another program");
        }
        if before.is_some_and(|b| b.weather != self.cfg.weather) {
            self.weather_at = Some(0);
            if self.cfg.weather.place.is_empty() {
                self.model.weather = None;
                self.model.weather_said = None;
            }
        }
        if before.is_some_and(|b| !b.media.lyrics && self.cfg.media.lyrics) {
            self.model.lyrics = Lyrics::default();
        }
        if before.is_some_and(|b| b.appearance.accent != self.cfg.appearance.accent) && self.cfg.appearance.accent == AccentSource::Wallpaper {
            desktop::find_wallpaper_color(self.post.clone());
        }
        if before.is_none_or(|b| b.performance.interval() != self.cfg.performance.interval()) {
            self.sampler = None;
        }
        if before.is_none_or(|b| b.copies.keep != self.cfg.copies.keep) {
            clipboard::watch(self.windows.felt, self.cfg.copies.keep);
            if !self.cfg.copies.keep {
                self.model.copies.clear();
            }
        }
        let a = &self.cfg.alerts;
        let every_ms = if self.cfg.performance.allows_meter() { 100 } else { 300 };
        let wanted = Wanted { language: a.language, microphone: a.microphone, internet: a.internet, every_ms };
        if self.watch.0 != wanted {
            self.watch = (wanted, Watch::start(self.post.clone(), wanted));
        }
        window::watch_locks(self.windows.felt, self.cfg.alerts.locks);
        if before.is_none_or(|b| b.alerts.only_ours != self.cfg.alerts.only_ours) {
            osd::watch(self.cfg.alerts.only_ours);
            self.volume_keys = Some(false);
            window::set_volume_keys(self.windows.felt, false);
        }
        self.apply_dock();
        // A game that opens is worth its strip in game mode too.
        if self.cfg.performance.gaming_mode && !self.cfg.strip.on {
            window::unwatch_front()
        } else {
            window::watch_front(self.windows.felt)
        }
        self.look();
        self.settle();
        if before.is_some_and(|b| b.island.style != self.cfg.island.style) {
            // It shows what it is now.
            self.island.close();
            self.island.peek(Peek::Hello, self.model.now);
        }
        if before.is_some() {
            self.save_at = Some(system::now() + SAVE_AFTER_MS);
        }
    }

    // Always visit every surface, including during rollback after a partial failure.
    fn exclude_windows(&mut self, on: bool) -> bool {
        let results = [
            liquid::hide_from_capture(self.windows.seen, on, "island"),
            self.dock.as_mut().is_none_or(|d| d.bend(on)),
            self.start.as_mut().is_none_or(|s| s.bend(on)),
            self.panel.as_mut().is_none_or(|p| p.bend(on)),
            self.menu.as_mut().is_none_or(|m| m.bend(on)),
        ];
        results.into_iter().all(|ok| ok)
    }

    /// The theme anew, from settings and found colours.
    fn look(&mut self) {
        let enabled = self.transparency && self.cfg.performance.allows_blur();
        // It is drawn here from start to end and was asked for by name: whether
        // Windows' own surfaces are transparent doesn't matter to it.
        let may = self.cfg.performance.allows_blur()
            && self.cfg.appearance.blur
            && self.cfg.appearance.theme == ThemeId::LiquidGlass
            && !self.clear
            && self.cfg.performance.allows_meter();
        let works = may && self.exclude_windows(true);
        if !works && (may || self.bends) {
            self.exclude_windows(false);
            self.liquid = Liquid::default();
            self.sampling = Default::default();
        }
        if works != self.bends || (may && !works) {
            log::write(if works { "Liquid Glass: capture exclusion verified" } else { "Liquid Glass: solid fallback" });
        }
        self.found.bright &= works;
        self.bends = works;
        self.themes = [false, true].map(|bright| desktop_theme(&self.cfg.appearance, &Found { bright, ..self.found }, enabled && self.host_blur, works));
        self.theme = self.themes[usize::from(self.found.bright)];
        self.drawn = None;
        if let Some(s) = &mut self.settings {
            s.drawn = None;
            let t = s.ui.theme(&self.cfg, &self.found);
            s.window.title_color(t.tint, !t.is_light());
            s.window.set_title(self.tr.get(if s.ui.in_welcome() { "wel.title" } else { "set.title" }));
        }
    }

    /// Finds the screen, and whether something fullscreen is on it.
    fn settle(&mut self) {
        // The island is anchored to the primary display.
        if !self.island.is_open()
            && let Some(d) = desktop::display(false)
        {
            self.display = d;
        }
        let full = desktop::fullscreen(self.display.rect);
        if self.dock.is_some() {
            if let Some(d) = desktop::display(self.cfg.dock.screen == hdx_core::config::Screen::Cursor) {
                self.dock_display = d;
            }
            self.dock_full = if self.dock_display.rect == self.display.rect { full } else { desktop::fullscreen(self.dock_display.rect) };
        }
        self.fullscreen = self.cfg.island.hide_in_fullscreen && full;
        // Game mode hides the island; what a game itself brings still comes.
        let strip = &self.cfg.strip;
        let wanted = full && self.cfg.island.enabled && strip.on && (strip.fps || strip.measures());
        let (pid, program, game) = if wanted { desktop::game_in_front(&strip.games) } else { Default::default() };
        let now = system::now();
        // Where Windows shows nobody else, nothing of ours may even try.
        let alone = full && desktop::alone();
        let guarded = program.as_deref().is_some_and(game::is_guarded);
        let counts = strip.fps && !guarded;
        let over = game && !alone && (counts || strip.measures());
        if alone != self.alone || over != self.model.frames.is_some() {
            if game {
                let how = if alone { "has the screen for itself, staying out of its way" } else { "under the strip" };
                log::write(&format!("game: {} {how}", game::name_of(program.as_deref().unwrap_or("?"))));
            }
            self.alone = alone;
            self.model.frames = over.then(|| Frames { uncounted: !counts, ..Default::default() });
            self.island.close();
        }
        if alone && game {
            let name = game::name_of(program.as_deref().unwrap_or_default());
            if !self.unseen.contains(&name) {
                self.unseen.push(name);
                self.say_unseen = true;
            }
        }
        if game != self.playing {
            self.playing = game;
            if let Some(p) = self.played.as_mut().filter(|_| !game) {
                p.rests(now);
                self.played_at = Some(now + PLAYED_MS.0);
            }
        }
        if game {
            // One after the other without anything between them is two games.
            if self.played.as_ref().is_none_or(|p| p.pid != pid) {
                self.played = Some(Played::new(pid, now));
            }
            if let Some(p) = &mut self.played {
                p.goes_on(now);
            }
        }
        let counts = over && counts;
        if counts != self.counter.is_some() {
            self.counter = counts.then(|| Counter::start(self.post.clone(), self.display.rect));
        }
        // A game changes how it holds the screen without a word to anyone.
        self.full_at = (game || alone).then_some(now + FULL_MS);
        if !full && std::mem::take(&mut self.say_unseen) {
            self.tell(Told::Unseen);
        }
        // Windows that hide from pictures of the screen are what a game's
        // guard looks for; nobody sees the glass now.
        let clear = game || alone || self.fullscreen;
        if clear != self.clear {
            self.clear = clear;
            self.look();
        }
    }

    fn change(&mut self, f: impl FnOnce(&mut Config)) {
        let before = self.cfg.clone();
        f(&mut self.cfg);
        self.cfg.sanitize();
        if before != self.cfg {
            self.apply(Some(&before));
        }
    }

    fn save(&mut self) {
        // Tried again until it works; said once.
        let first = std::mem::replace(&mut self.unsaved, false);
        self.save_at = None;
        if let Err(e) = self.store.save(&self.cfg) {
            self.save_at = Some(system::now() + SAVE_AGAIN_MS);
            self.unsaved = true;
            if first {
                return;
            }
            log::write(&format!("settings not saved: {e}"));
            if let Some(s) = &self.settings {
                dialogs::warn(Some(s.window.handle), &format!("{}\n{e}", self.tr.get("err.save")));
            }
        }
    }

    fn hidden(&self) -> bool {
        self.dark.0 || self.dark.1 || self.alone || self.model.frames.is_none() && (!self.cfg.island.enabled || self.cfg.performance.gaming_mode || self.fullscreen)
    }

    // ---- What comes in ---------------------------------------------------

    fn event(&mut self, from: Handle, e: Event) {
        self.model.now = system::now();
        // The pointer on the dock is nothing to the island.
        self.touched |=
            !matches!(e, Event::Moved | Event::Windows | Event::Calls(_)) && !(matches!(e, Event::Move(..) | Event::Leave) && self.dock.as_ref().is_some_and(|d| d.owns(from)));
        if let Some(m) = self.menu.as_mut().filter(|m| m.is_open() || m.owns(from)) {
            if m.owns(from) {
                return self.menu_event(e);
            }
            // Our other windows don't take the keyboard, so it wouldn't know.
            if matches!(e, Event::Press(..) | Event::Context(..)) {
                m.close(true);
            }
            // The Start menu waits for the one that came out of it.
            if e == Event::Deactivated && matches!(m.of(), MenuOf::Listed(..)) && self.start.as_ref().is_some_and(|s| s.owns(from)) {
                return;
            }
        }
        if self.settings.as_ref().is_some_and(|s| s.window.handle == from) {
            return self.settings_event(e);
        }
        if let Some(d) = self.dock.as_mut().filter(|d| d.owns(from))
            && matches!(e, Event::Move(..) | Event::Leave | Event::Press(..) | Event::Release(..) | Event::Context(..) | Event::Middle(..) | Event::Wheel(_) | Event::Cancel)
        {
            match d.event(e, self.model.now, &self.cfg) {
                Some(Asked::Search) => self.search_from_dock(),
                Some(Asked::Start) => self.toggle_start(),
                Some(Asked::Panel(kind)) => self.toggle_panel(kind),
                Some(Asked::Weather) => self.weather_from_dock(),
                // As over the speaker on Windows' own taskbar.
                Some(Asked::Volume(up)) => self.volume_key(if up { VolumeKey::Up } else { VolumeKey::Down }),
                Some(Asked::Order(order)) => self.change(|c| c.dock.order = order),
                Some(Asked::Icon(id, right)) => {
                    if let Some(d) = &mut self.dock {
                        d.icon_clicked(id, right, self.model.now, &mut self.images);
                    }
                }
                Some(Asked::Menu(of, logo, item)) => {
                    let dock = self.dock.as_ref().map_or(item, |d| d.body);
                    self.open_menu(of, logo, MenuAt::Dock(item, dock, self.cfg.dock.edge));
                }
                None => {}
            }
            return;
        }
        if self.start.as_ref().is_some_and(|s| s.owns(from))
            && matches!(
                e,
                Event::Move(..)
                    | Event::Leave
                    | Event::Press(..)
                    | Event::Release(..)
                    | Event::Context(..)
                    | Event::Cancel
                    | Event::Wheel(_)
                    | Event::Key(_)
                    | Event::Char(_)
                    | Event::Deactivated
                    | Event::Close
            )
        {
            return self.start_event(e);
        }
        if self.panel.as_ref().is_some_and(|p| p.owns(from)) {
            let effect = match e {
                Event::Move(..) | Event::Leave | Event::Press(..) | Event::Release(..) | Event::Cancel | Event::Wheel(_) | Event::Deactivated | Event::Close => {
                    self.panel.as_mut().and_then(|p| p.event(e))
                }
                Event::Key(Key::Copy | Key::Paste) | Event::Char(_) | Event::Context(..) => None,
                Event::Key(k) => self.panel.as_mut().and_then(|p| p.key(island_key(k))),
                _ => None,
            };
            if let Some(effect) = effect {
                self.panel_does(effect);
            }
            return;
        }
        match e {
            Event::Move(x, y) => self.pointer(x, y),
            Event::Leave => self.island.pointer_left(self.model.now),
            Event::Press(x, y) => {
                let (u, v) = self.units(x, y);
                let effect = self.island.press(u, v, &self.model);
                self.carry_out(effect);
            }
            Event::Release(x, y) => {
                let (u, v) = self.units(x, y);
                let effect = self.island.release(u, v, &mut self.model, &self.cfg);
                self.carry_out(effect);
            }
            Event::Wheel(up) => {
                let effect = self.island.wheel(up, &self.model);
                self.carry_out(effect);
            }
            Event::Key(k) => {
                let k = match k {
                    Key::Paste => {
                        let text = clipboard::read(Some(self.windows.felt), false).unwrap_or_default();
                        let effect = self.island.typed(&text, &mut self.model);
                        return self.carry_out(effect);
                    }
                    Key::Copy => {
                        if let Some(t) = self.island.selected() {
                            let _ = clipboard::write(self.windows.felt, t);
                        }
                        return;
                    }
                    k => island_key(k),
                };
                let effect = self.island.key(k, &mut self.model, &self.cfg);
                self.carry_out(effect);
                if !self.island.is_open() {
                    self.return_keyboard();
                }
            }
            Event::Char(c) => {
                let effect = self.island.typed(c.encode_utf8(&mut [0; 4]), &mut self.model);
                self.carry_out(effect);
            }
            Event::Copied => {
                if self.cfg.copies.keep {
                    clipboard::read_later(self.post.clone());
                }
            }
            Event::Deactivated => {
                self.island.lost_keyboard();
                let (x, y) = desktop::pointer();
                let (u, v) = self.units(x, y);
                self.keyboard_before = None;
                if self.island.is_open() && !self.island.resting_body(&self.model, &self.cfg).contains(u, v) {
                    self.island.close();
                }
            }
            Event::Hotkey | Event::TrayClick => self.toggle_island(),
            Event::TrayMenu => {
                let (x, y) = desktop::pointer();
                self.open_menu(MenuOf::Tray, None, MenuAt::Pointer(x, y));
            }
            Event::Context(..) | Event::Middle(..) => {}
            Event::BarChanged => {
                if let Some(d) = &mut self.dock {
                    d.check_position();
                }
            }
            Event::TaskbarCreated if from != self.windows.felt => {}
            Event::TaskbarCreated => {
                self.show_in_tray(0);
                // It is also told when only the scale has changed, and by
                // ourselves, to have programs hand their icons in again.
                let shell = corner::shell();
                if std::mem::replace(&mut self.shell, shell) != shell {
                    osd::watch(self.cfg.alerts.only_ours);
                    if let Some(d) = &mut self.dock {
                        d.explorer_again();
                    }
                    self.windows.raise();
                }
            }
            Event::Front => {
                self.look_behind();
                if let Some(d) = &mut self.dock {
                    d.front(self.model.now);
                }
                // Something else is in front: as after a click there.
                if let Some(m) = self.menu.as_mut().filter(|m| !m.has_keyboard()) {
                    m.close(false);
                }
                self.stand_over();
            }
            Event::Windows => {
                if let Some(d) = &mut self.dock {
                    d.windows_changed(self.model.now);
                }
            }
            Event::Calls(id) => {
                if let Some(d) = &mut self.dock {
                    d.calls(id, self.model.now);
                }
            }
            // The rest waits: it may be dragged for a while.
            Event::Moved => {
                self.look_behind();
                self.moved_at.get_or_insert(self.model.now + MOVED_MS);
            }
            Event::Displays => {
                if let Some(d) = &mut self.dock {
                    d.check_position();
                }
                // The one it was on may be gone, also while it is open.
                if let Some(d) = desktop::display(false) {
                    self.display = d;
                }
                self.settle();
                self.drawn = None;
            }
            // All of our windows hear of it.
            Event::Settings if from != self.windows.felt => {}
            Event::Settings => {
                self.read_windows();
                self.look();
            }
            Event::Power => self.power(),
            Event::Lock(which, on) => {
                let lock = [Lock::Caps, Lock::Num, Lock::Scroll][usize::from(which.min(2))];
                self.tell(Told::Lock(lock, on));
            }
            // Nobody sees the screen: nothing is drawn or looked at.
            Event::Screen(on) => self.dark.0 = !on,
            Event::Locked(on) => self.dark.1 = on,
            Event::Brightness(v) => {
                // The first is how it is; small steps are the light sensor's.
                let far = self.brightness.map_or(0, |b| b.abs_diff(v));
                if self.brightness.is_none() || far >= 3 {
                    self.brightness = Some(v);
                }
                if far >= 3 && !self.panel.as_ref().is_some_and(|p| p.shows(PanelKind::Quick)) {
                    self.tell(Told::Brightness(f32::from(v) / 100.0));
                }
                if self.brightness.is_some() && self.cfg.alerts.brightness && self.shows_alone() && !self.island.is_open() {
                    osd::keep_away(osd::Sign::Level);
                }
            }
            // Both of the island's windows hear of it.
            Event::Drive(letter, came) => {
                if from == self.windows.felt {
                    self.tell(Told::Drive(letter, came));
                }
            }
            Event::Resumed => {
                self.power();
                self.settle();
                self.drawn = None;
            }
            Event::MicKey => match online::toggle_microphone() {
                Some(hears) => self.tell(Told::Microphone(hears)),
                None => log::write("no microphone to switch"),
            },
            Event::Volume(k) => self.volume_key(k),
            Event::StripKey => self.strip_key(),
            Event::Dock(k) => self.dock_key(k),
            Event::Show(true) => self.open_settings(),
            Event::Show(false) => {
                if !self.island.is_open() {
                    self.toggle_island();
                }
            }
            Event::End => {
                if let Some(d) = &mut self.dock {
                    d.end();
                }
                self.over = true;
            }
            // Alt+F4 closes the island, never the program.
            Event::Close => {
                self.island.close();
                self.return_keyboard();
            }
            Event::Cancel => {
                self.island.cancel();
            }
        }
    }

    /// The island is there to show what Windows would show as well, and the
    /// user wants to see it once.
    fn shows_alone(&self) -> bool {
        self.cfg.alerts.only_ours && !self.hidden() && self.model.frames.is_none()
    }

    /// Whose the volume keys are, right now: Windows' whenever the island
    /// can't show the volume, so that it is always seen once.
    fn share_volume_keys(&mut self) {
        let Some(ours) = self.volume_keys else { return };
        let want = self.shows_alone() && self.cfg.island.volume_peek && self.model.volume.is_some() && self.island.shows_volume();
        if want != ours {
            let done = window::set_volume_keys(self.windows.felt, want);
            self.volume_keys = done.then_some(want);
            if !done {
                log::write("the volume keys are taken by another program");
            }
        }
    }

    /// The Windows key, and those with it, are the dock's while it has what they
    /// open. Never over a game or anything else that has the whole screen: what
    /// guards a game looks at who listens to keys.
    fn share_dock_keys(&mut self) {
        let free = self.dock.is_some() && !self.no_hook && !self.dock_full && !self.alone && !self.playing && !self.dark.0 && !self.dark.1;
        let d = &self.cfg.dock;
        let wanted = if free {
            winkey::Wanted { start: d.own_start, search: d.own_start && self.cfg.island.enabled && self.cfg.island.tabs.contains(&Tab::Search), panels: d.own_panels && d.status }
        } else {
            winkey::Wanted::default()
        };
        if self.dock_keys.as_ref().map_or(winkey::Wanted::default(), |w| w.wanted) == wanted {
            return;
        }
        self.dock_keys = None;
        if !wanted.any() {
            return;
        }
        self.dock_keys = winkey::Watch::start(wanted, self.windows.felt);
        self.no_hook = self.dock_keys.is_none();
    }

    fn dock_key(&mut self, k: DockKey) {
        if self.dock.is_none() {
            return;
        }
        if let Some(m) = self.menu.as_mut().filter(|m| m.is_open()) {
            m.close(false);
        }
        match k {
            DockKey::Start => self.toggle_start(),
            // Once more, and it goes, as Windows' own does.
            DockKey::Search if self.island.is_open() && self.island.tab() == Tab::Search && self.windows.has_keyboard() => self.toggle_island(),
            DockKey::Search => self.search_from_dock(),
            DockKey::Quick => self.toggle_panel(PanelKind::Quick),
            DockKey::Notices => self.toggle_panel(PanelKind::Notices),
        }
    }

    /// They did nothing with us: Windows has them until another device plays.
    fn leave_volume_keys(&mut self, why: &str) {
        window::set_volume_keys(self.windows.felt, false);
        self.volume_keys = None;
        log::write(&format!("the volume keys go back to Windows: {why}"));
    }

    /// One of the keyboard's volume keys, which Windows leaves to us.
    fn volume_key(&mut self, k: VolumeKey) {
        let Some((now, audio)) = self.volume().zip(self.audio.as_ref()) else { return self.leave_volume_keys("no sound device") };
        let next = match k {
            VolumeKey::Up => now.stepped(true),
            VolumeKey::Down => now.stepped(false),
            VolumeKey::Mute => Volume { muted: !now.muted, ..now },
        };
        let r = if k == VolumeKey::Mute { audio.toggle_mute() } else { audio.set_volume(next.level) };
        if let Err(e) = r {
            return self.leave_volume_keys(&e.to_string());
        }
        self.model.volume = Some(next);
        if !self.island.is_open() {
            self.island.peek(Peek::Volume, self.model.now);
            if next == now {
                self.island.nudge();
            }
        }
    }

    /// Most likely there is something else behind the glass now.
    fn look_behind(&mut self) {
        self.sampling.soon();
        if let Some(d) = &mut self.dock {
            d.look_behind();
        }
    }

    /// The window in front is another one, or stands elsewhere: whether it
    /// covers the screen, and ours above it again.
    fn stand_over(&mut self) {
        self.moved_at = None;
        self.settle();
        if self.alone {
            return;
        }
        if let Some(d) = &self.dock {
            d.raise();
        }
        if let Some(s) = &self.start {
            s.raise();
        }
        if let Some(p) = &self.panel {
            p.raise();
        }
        if let Some(m) = &self.menu {
            m.raise();
        }
        if !self.hidden() {
            self.windows.raise();
        }
    }

    fn power(&mut self) {
        let now = battery();
        let plugged = |b: Option<Battery>| b.map(|b| b.plugged);
        let changed = plugged(now) != plugged(self.model.battery) && now.is_some();
        let told = self.model.battery.zip(now).and_then(|(a, b)| Told::of_battery(a, b));
        self.model.battery = now;
        if let Some(t) = told {
            self.tell(t);
        }
        if changed && self.cfg.island.power_peek {
            self.island.peek(Peek::Power, self.model.now);
        }
    }

    fn tell(&mut self, t: Told) {
        self.island.tell(t, &mut self.model, &self.cfg);
    }

    /// Screen pixels as units of the canvas.
    fn units(&self, x: i32, y: i32) -> (f32, f32) {
        let k = self.scale();
        ((x - self.at.left) as f32 / k, (y - self.at.top) as f32 / k)
    }

    fn scale(&self) -> f32 {
        self.display.scale * self.cfg.island.scale
    }

    fn pointer(&mut self, x: i32, y: i32) {
        let (u, v) = self.units(x, y);
        let effect = self.island.pointer_moved(u, v, &self.model);
        self.carry_out(effect);
        window::set_hand(self.island.over_button());
    }

    /// Ctrl+Alt+F. Over a program that fills the screen and isn't known as a
    /// game it makes it one, and takes that back; else the strip as a whole
    /// goes on and off.
    fn strip_key(&mut self) {
        let front = (self.cfg.island.enabled && desktop::fullscreen(self.display.rect)).then(|| desktop::game_in_front(&self.cfg.strip.games));
        if let Some((_, Some(program), is)) = front {
            let name = game::name_of(&program);
            let named = self.cfg.strip.games.contains(&name);
            if named && self.cfg.strip.on {
                self.change(|c| c.strip.games.retain(|g| *g != name));
                return;
            }
            if !is {
                self.change(|c| {
                    c.strip.on = true;
                    c.strip.games.insert(0, name);
                });
                return;
            }
        }
        self.change(|c| c.strip.on = !c.strip.on);
        self.tell(Told::Strip(self.cfg.strip.on));
    }

    fn toggle_island(&mut self) {
        self.quiet_at = None;
        // Hidden by choice, this is the way back.
        if self.hidden() && !self.dark.0 && !self.dark.1 && (self.cfg.performance.gaming_mode || !self.cfg.island.enabled) {
            self.change(|c| {
                c.performance.gaming_mode = false;
                c.island.enabled = true;
            });
        }
        if self.hidden() {
            return;
        }
        self.settle();
        self.island.toggle(&self.model, &self.cfg);
        if self.island.is_open() {
            self.keyboard_before = Some(self.windows.take_keyboard()).filter(|h| *h != self.windows.felt);
        } else {
            self.return_keyboard();
        }
    }

    /// The dock on or off, and Windows' taskbar away or back, as set.
    fn apply_dock(&mut self) {
        // A new dock gets its own app bar registration.
        let on = self.cfg.dock.enabled && !self.no_dock;
        if on && self.dock.is_none() {
            match DockPart::new(&self.graphics) {
                Ok(d) => self.dock = Some(d),
                Err(e) => log::write(&format!("dock: {e}")),
            }
        } else if !on && let Some(mut d) = self.dock.take() {
            d.release_images(&mut self.images);
        }
        if let Some(d) = &mut self.dock {
            d.taskbar(self.cfg.dock.hide_taskbar);
            d.rebuild(&self.cfg, &self.post);
        }
    }

    // ---- The right button's menu -------------------------------------------

    fn open_menu(&mut self, of: MenuOf, logo: Option<Logo>, at: MenuAt) {
        if self.menu.is_none() {
            match MenuPart::new(&self.graphics) {
                Ok(m) => {
                    self.menu = Some(m);
                    if self.bends {
                        self.look();
                    }
                }
                Err(e) => log::write(&format!("menu: {e}")),
            }
        }
        let shown = self.cfg.island.enabled && !self.cfg.performance.gaming_mode;
        let facts = MenuFacts { battery: self.model.battery.is_some(), island: shown };
        // The icon next to the clock is on another screen, maybe, and there
        // without a dock too.
        let display = (of != MenuOf::Tray).then_some(self.dock_display).or_else(|| desktop::display(true)).unwrap_or(self.display);
        let Some(m) = &mut self.menu else { return self.plain_menu(of, facts) };
        let app = if let MenuOf::App(a) = &of { Some(a.clone()) } else { None };
        m.open(of, logo, at, display, facts, &self.cfg, self.tr, &mut self.images);
        if let Some(a) = app {
            jumps::read(self.post.clone(), a, m.ticket);
        }
    }

    /// Windows' own kind of menu, should ours fail to come up.
    fn plain_menu(&mut self, of: MenuOf, facts: MenuFacts) {
        let mut m = Menu::default();
        m.open(of.clone(), &self.cfg, facts, self.tr);
        let rows = m.plain();
        let words: Vec<&str> = rows.iter().map(|r| r.0.as_str()).collect();
        if let Some(d) = self.tray.menu(&words).and_then(|i| rows[i].1.clone()) {
            self.menu_does(of, d, None);
        }
    }

    fn menu_event(&mut self, e: Event) {
        let Some(m) = &mut self.menu else { return };
        let effect = match e {
            Event::Key(Key::Copy | Key::Paste) | Event::Char(_) => None,
            Event::Key(k) => m.key(island_key(k)),
            e => m.event(e),
        };
        // Clicked elsewhere: the Start menu it came from goes too.
        if e == Event::Deactivated
            && matches!(m.of(), MenuOf::Listed(..))
            && let Some(s) = self.start.as_mut().filter(|s| !s.has_keyboard())
        {
            s.close(false);
        }
        match effect {
            Some(MenuEffect::Close) => m.close(true),
            Some(MenuEffect::Do(d)) => {
                let of = m.of().clone();
                let how = if let Do::Jump(g, i) = d { m.jumps.get(g).and_then(|g| g.things.get(i)).map(|t| t.how.clone()) } else { None };
                if !d.stays() {
                    m.close(!d.leads_away());
                }
                self.menu_does(of, d, how);
            }
            None => {}
        }
    }

    fn menu_does(&mut self, of: MenuOf, d: Do, how: Option<hdx_core::jumps::How>) {
        use hdx_platform_windows::leave;
        if d.leads_away()
            && let Some(s) = &mut self.start
        {
            s.close(false);
        }
        let windows = if let MenuOf::App(a) = &of { a.windows.as_slice() } else { &[] };
        match d {
            Do::Open(t) => finder::open(&t),
            Do::Admin(t) => finder::open_as_admin(&t),
            Do::Reveal(t) => finder::reveal(&t),
            Do::Jump(..) => how.into_iter().for_each(jumps::open),
            Do::Focus(id) => taskbar::focus(id),
            Do::CloseAll => windows.iter().for_each(taskbar::request_close),
            Do::End => taskbar::end(windows),
            Do::Pin => self.pin(&of),
            Do::Search => self.search_from_dock(),
            Do::Quick => self.toggle_panel(PanelKind::Quick),
            Do::Notices => self.toggle_panel(PanelKind::Notices),
            Do::Weather => self.weather_from_dock(),
            Do::Refresh => self.weather_at = Some(0),
            Do::Place => {
                if self.hidden() {
                    return self.open_settings();
                }
                self.settle();
                self.island.ask_place(&self.cfg);
                self.keyboard_before = Some(self.windows.take_keyboard()).filter(|h| *h != self.windows.felt);
            }
            Do::Desktop => taskbar::desktop(),
            Do::Arrange(a) => taskbar::shell(match a {
                Arrange::Cascade => taskbar::Shell::Cascade,
                Arrange::SideBySide => taskbar::Shell::SideBySide,
                Arrange::Stacked => taskbar::Shell::Stacked,
                Arrange::AllDown => taskbar::Shell::AllDown,
                Arrange::AllBack => taskbar::Shell::AllBack,
            }),
            Do::Run => taskbar::shell(taskbar::Shell::Run),
            Do::Terminal(admin) => (if admin { finder::open_as_admin } else { finder::open })(finder::terminal()),
            Do::Leave(l) => self.leave(l),
            Do::SignOut => leave::sign_out(),
            Do::Edge(e) => self.change(|c| c.dock.edge = e),
            Do::Switch(s) => {
                self.change(|c| match s {
                    Switch::AutoHide => c.dock.auto_hide = !c.dock.auto_hide,
                    Switch::Magnify => c.dock.magnify = !c.dock.magnify,
                    Switch::Previews => c.dock.previews = !c.dock.previews,
                });
                if let Some(m) = &mut self.menu {
                    m.refill(&self.cfg, self.tr);
                }
            }
            Do::Theme(id) => {
                self.change(|c| c.appearance.theme = id);
                if let Some(m) = &mut self.menu {
                    m.refill(&self.cfg, self.tr);
                }
            }
            Do::Taskbar => self.change(|c| c.dock.hide_taskbar = false),
            Do::Island => {
                if !self.island.is_open() {
                    self.toggle_island();
                }
            }
            Do::Pause => {
                let shown = self.cfg.island.enabled && !self.cfg.performance.gaming_mode;
                self.change(|c| {
                    c.island.enabled = !shown;
                    c.performance.gaming_mode = false;
                });
            }
            Do::Quit => self.over = true,
            Do::Icon(id) => {
                if let Some(d) = &mut self.dock {
                    d.icon_clicked(id, false, self.model.now, &mut self.images);
                }
            }
            Do::IconMenu(id) => {
                if let Some(d) = &mut self.dock {
                    d.icon_clicked(id, true, self.model.now, &mut self.images);
                }
            }
            Do::Settings => {
                self.open_settings();
                if of != MenuOf::Tray
                    && let Some(s) = &mut self.settings
                {
                    s.ui.show_dock();
                    s.drawn = None;
                }
            }
        }
        // A window it opened or closed is looked for soon.
        if let Some(d) = &mut self.dock {
            d.started(self.model.now);
        }
    }

    fn pin(&mut self, of: &MenuOf) {
        match of {
            MenuOf::App(app) => self.change(|c| c.dock.toggle_pin(app)),
            MenuOf::Listed(a, pinned) => {
                let app = self.dock.as_ref().filter(|_| *pinned).and_then(|d| d.pinned_app(&a.target)).cloned();
                self.change(|c| match &app {
                    Some(app) => c.dock.toggle_pin(app),
                    None => c.dock.pin_known(&a.name, &a.target, !pinned),
                });
                if let (Some(d), Some(s)) = (&self.dock, &mut self.start) {
                    s.pinned(d.pinned());
                }
            }
            _ => {}
        }
    }

    fn leave(&self, l: hdx_island::Leave) {
        use hdx_platform_windows::leave;
        match l {
            hdx_island::Leave::Lock => leave::lock(),
            hdx_island::Leave::Sleep => leave::sleep(),
            hdx_island::Leave::Restart => leave::restart(),
            hdx_island::Leave::Off => leave::off(),
        }
    }

    /// The dock's search: the island's, or Windows' when the island has none.
    fn search_from_dock(&mut self) {
        let island = !self.hidden() && self.cfg.island.tabs.contains(&Tab::Search);
        if !island {
            return finder::open("ms-search:");
        }
        self.settle();
        self.island.show_tab(Tab::Search, &self.cfg);
        self.keyboard_before = Some(self.windows.take_keyboard()).filter(|h| *h != self.windows.felt);
    }

    /// The Overview, where the weather and the next days are.
    fn weather_from_dock(&mut self) {
        if self.hidden() {
            return finder::open("bingweather:");
        }
        self.settle();
        self.island.show_tab(Tab::Home, &self.cfg);
        self.keyboard_before = Some(self.windows.take_keyboard()).filter(|h| *h != self.windows.felt);
    }

    // ---- The Start menu ---------------------------------------------------

    fn toggle_start(&mut self) {
        if !self.cfg.dock.own_start {
            return taskbar::start();
        }
        if let Some(s) = self.start.as_mut().filter(|s| s.is_open()) {
            return s.close(true);
        }
        if !self.make_start() {
            return taskbar::start();
        }
        let Some(d) = &self.dock else { return };
        let (pinned, body) = (d.pinned(), d.body);
        if let Some(s) = &mut self.start {
            s.model.user = hdx_platform_windows::leave::user();
            s.pinned(pinned);
            s.model.found.clear();
            s.open(body, self.cfg.dock.edge, self.dock_display);
        }
        self.programs_at = None;
        self.know();
        self.start_programs();
    }

    // ---- The panels over the dock's end -----------------------------------

    fn panel_open(&self) -> bool {
        self.panel.as_ref().is_some_and(PanelPart::is_open)
    }

    fn toggle_panel(&mut self, kind: PanelKind) {
        let windows = || if kind == PanelKind::Quick { taskbar::quick_settings() } else { taskbar::notifications() };
        if !self.cfg.dock.own_panels {
            return windows();
        }
        if let Some(p) = self.panel.as_mut().filter(|p| p.shows(kind)) {
            return p.close(true);
        }
        let Some(d) = &self.dock else { return windows() };
        let (from, body) = (d.end_of(kind), d.body);
        if self.panel.is_none() {
            match PanelPart::new(&self.graphics) {
                Ok(p) => {
                    self.panel = Some(p);
                    if self.bends {
                        self.look();
                    }
                }
                Err(e) => {
                    log::write(&format!("panel: {e}"));
                    return windows();
                }
            }
        }
        let Some(p) = &mut self.panel else { return };
        (p.model.notices, p.model.denied) = (self.notices.clone(), self.denied);
        p.open(kind, from, body, self.cfg.dock.edge, self.dock_display);
        match kind {
            PanelKind::Quick => {
                self.switches.get_or_insert_with(|| switches::Panel::start(self.post.clone()));
            }
            PanelKind::Notices => {
                p.want_icons(&self.post);
                self.told_seen = Some(system::unix_time());
                self.reader.get_or_insert_with(|| notices::Reader::start(self.post.clone())).often(true);
            }
        }
    }

    /// What serves a panel goes with it; what programs tell is read now and
    /// then as long as there is a clock to show it on.
    fn look_after_panels(&mut self, now: u64) {
        let shows = |kind| self.panel.as_ref().is_some_and(|p| p.shows(kind));
        if self.switches.is_some() && !shows(PanelKind::Quick) {
            self.switches = None;
        }
        let wanted = self.dock.is_some() && self.cfg.dock.status && self.cfg.dock.own_panels && !self.dock_full;
        if wanted && self.reader.is_none() && now >= self.began + READ_MS {
            self.reader = Some(notices::Reader::start(self.post.clone()));
        } else if !wanted {
            self.reader = None;
        }
        let often = shows(PanelKind::Notices);
        if std::mem::replace(&mut self.reads_often, often) && !often {
            self.told_seen = Some(system::unix_time());
            if let Some(r) = &self.reader {
                r.often(false);
            }
        }
    }

    fn told_by_programs(&mut self, n: Option<Vec<Notice>>) {
        self.denied = n.is_none();
        // Those from before this start are no news.
        if let Some(all) = &n
            && self.told_seen.is_none()
        {
            self.told_seen = Some(all.first().map_or(0, |n| n.at));
        }
        self.notices = n;
        if let Some(p) = &mut self.panel {
            (p.model.notices, p.model.denied) = (self.notices.clone(), self.denied);
            if p.is_open() {
                p.want_icons(&self.post);
            }
            p.stir();
        }
    }

    fn panel_does(&mut self, e: PanelEffect) {
        let set = |s| {
            if let Some(p) = &self.switches {
                p.set(s);
            }
        };
        let Some(p) = &mut self.panel else { return };
        // Shown as done at once; what came of it is told a moment later.
        let mut shown = p.model.switches.clone().unwrap_or_default();
        match e {
            PanelEffect::Close => p.close(true),
            PanelEffect::Open(uri) => {
                p.close(false);
                finder::open(uri);
            }
            PanelEffect::Shot => {
                p.close(true);
                finder::open("ms-screenclip:");
            }
            PanelEffect::Project => {
                p.close(true);
                taskbar::project();
            }
            PanelEffect::Game => {
                if self.cfg.performance.gaming_mode {
                    self.change(|c| c.performance.gaming_mode = false);
                } else {
                    p.close(true);
                    self.island.close();
                    self.tell(Told::Quiet);
                    self.quiet_at = Some(self.model.now + QUIET_MS);
                }
            }
            PanelEffect::Volume(v) => {
                if let Some(Err(e)) = self.audio.as_ref().map(|a| a.set_volume(v)) {
                    log::write(&format!("audio: {e}"));
                }
                self.model.volume = self.audio.as_ref().and_then(Audio::volume).map(|(level, muted)| Volume { level, muted });
            }
            PanelEffect::Mute => {
                if let Some(Err(e)) = self.audio.as_ref().map(Audio::toggle_mute) {
                    log::write(&format!("audio: {e}"));
                }
            }
            PanelEffect::Wifi(on) => {
                shown.wifi = Some(on);
                set(switches::Set::Wifi(on));
            }
            PanelEffect::Bluetooth(on) => {
                shown.bluetooth = Some(on);
                set(switches::Set::Bluetooth(on));
            }
            PanelEffect::Connect(profile) => set(switches::Set::Connect(profile)),
            PanelEffect::Disconnect => set(switches::Set::Disconnect),
            PanelEffect::Output(id) => {
                shown.outputs.iter_mut().for_each(|o| o.on = o.id == id);
                set(switches::Set::Output(id));
            }
            PanelEffect::Dark(on) => {
                shown.dark = on;
                set(switches::Set::Dark(on));
            }
            PanelEffect::Microphone => {
                shown.hears = shown.hears.map(|h| !h);
                set(switches::Set::Microphone);
            }
            PanelEffect::Light(v) => {
                shown.light = Some(v);
                set(switches::Set::Light(v));
            }
            PanelEffect::Take(id) => {
                let target = self.notices.iter().flatten().find(|n| n.id == id).map(|n| n.target.clone()).filter(|t| !t.is_empty());
                if let Some(t) = target {
                    p.close(false);
                    finder::open(&t);
                }
                self.drop_notices(|n| n.id == id);
                if let Some(r) = &self.reader {
                    r.remove(id);
                }
            }
            PanelEffect::Drop(id) => {
                self.drop_notices(|n| n.id == id);
                if let Some(r) = &self.reader {
                    r.remove(id);
                }
            }
            PanelEffect::Clear => {
                self.drop_notices(|_| true);
                if let Some(r) = &self.reader {
                    r.clear();
                }
            }
        }
        if let Some(p) = &mut self.panel {
            if p.model.switches.is_some() {
                p.model.switches = Some(shown);
            }
            p.stir();
        }
    }

    fn drop_notices(&mut self, which: impl Fn(&Notice) -> bool) {
        if let Some(all) = &mut self.notices {
            all.retain(|n| !which(n));
        }
        if let Some(p) = &mut self.panel {
            p.model.notices = self.notices.clone();
        }
    }

    /// The menu's window, hidden. False when it can't be had.
    fn make_start(&mut self) -> bool {
        if self.start.is_none() {
            match StartPart::new(&self.graphics) {
                Ok(s) => {
                    self.start = Some(s);
                    if self.bends {
                        self.look();
                    }
                }
                Err(e) => log::write(&format!("start menu: {e}")),
            }
        }
        self.start.is_some()
    }

    /// Hands the programs over to the Start menu, by name.
    fn start_programs(&mut self) {
        let Some(s) = &mut self.start else { return };
        let mut all: Vec<(String, Answer)> = self
            .known
            .iter()
            .filter(|a| a.kind == Kind::App)
            .map(|a| (hdx_core::find::plain(&a.name), a.clone()))
            // Nobody opens Start to take a program away.
            .filter(|(p, _)| !p.starts_with("uninstall") && !p.ends_with(" kaldir") && !p.ends_with(" uninstall"))
            .collect();
        all.sort_by(|a, b| a.0.cmp(&b.0));
        all.dedup_by(|a, b| a.1.target == b.1.target);
        s.programs(all.into_iter().map(|(_, a)| a).collect(), &self.post);
    }

    fn start_event(&mut self, e: Event) {
        let Some(s) = &mut self.start else { return };
        if let Event::Context(x, y) = e {
            if let Some((a, logo)) = s.item_at(x, y) {
                let pinned = self.dock.as_ref().is_some_and(|d| d.pinned_app(&a.target).is_some());
                self.open_menu(MenuOf::Listed(a, pinned), logo, MenuAt::Pointer(x, y));
            }
            return;
        }
        let effect = match e {
            Event::Key(Key::Paste) => {
                let text = clipboard::read(Some(self.windows.felt), false).unwrap_or_default();
                s.typed(&text)
            }
            Event::Key(Key::Copy) => None,
            Event::Key(k) => s.key(island_key(k)),
            Event::Char(c) => s.typed(c.encode_utf8(&mut [0; 4])),
            e => s.event(e),
        };
        let Some(effect) = effect else { return };
        match effect {
            StartEffect::Find(q) => {
                self.find(&q);
                let found = self.model.found.clone();
                if let Some(s) = &mut self.start {
                    s.found(found);
                }
            }
            StartEffect::Open(a) => {
                // What is opened comes to the front by itself; a sum is only
                // copied, and one goes on where one was.
                s.close(a.kind == Kind::Sum);
                self.carry_out(Some(if a.kind == Kind::Sum { Effect::Copy(a.name) } else { Effect::Open(a) }));
                if let Some(d) = &mut self.dock {
                    d.started(self.model.now);
                }
            }
            StartEffect::Close => s.close(true),
            StartEffect::Settings => {
                s.close(false);
                self.open_settings();
            }
            StartEffect::Leave(l) => {
                s.close(true);
                self.leave(l);
            }
        }
    }

    /// To the window that had it before the island took it.
    fn return_keyboard(&mut self) {
        if let Some(h) = self.keyboard_before.take().filter(|_| self.windows.has_keyboard()) {
            window::give_keyboard(h);
        }
    }

    fn carry_out(&mut self, e: Option<Effect>) {
        let Some(e) = e else { return };
        let said = |r: Option<Result<()>>| {
            if let Some(Err(e)) = r {
                log::write(&format!("audio: {e}"));
            }
        };
        match e {
            Effect::Media(c) => self.media.act(c),
            Effect::SetVolume(v) => {
                said(self.audio.as_ref().map(|a| a.set_volume(v)));
                self.model.volume = self.volume();
                if !self.island.is_open() && self.cfg.island.volume_peek {
                    self.island.peek(Peek::Volume, self.model.now);
                }
            }
            Effect::ToggleMute => said(self.audio.as_ref().map(Audio::toggle_mute)),
            Effect::OpenSettings => {
                self.keyboard_before = None;
                self.open_settings();
            }
            Effect::SetTheme(id) => self.change(|c| c.appearance.theme = id),
            Effect::WallSection(s) => {
                self.change(|c| c.wallpapers.section = s);
                self.forget_walls();
                self.model.walls.section = s;
            }
            Effect::SetWall(p) => {
                self.model.walls.busy = Some(p.clone());
                self.model.walls.said = None;
                wallpapers::choose(self.post.clone(), self.wall_dir.clone(), p, self.screen_size());
            }
            Effect::GamingMode => {
                self.return_keyboard();
                // It says how it comes back, and goes.
                self.island.close();
                self.tell(Told::Quiet);
                self.quiet_at = Some(self.model.now + QUIET_MS);
            }
            Effect::Keyboard => {
                if !self.windows.has_keyboard() {
                    self.keyboard_before = Some(self.windows.take_keyboard()).filter(|h| *h != self.windows.felt);
                }
            }
            Effect::Find(q) => self.find(&q),
            Effect::Open(a) => {
                // What is opened comes to the front by itself.
                self.keyboard_before = None;
                finder::open(&a.target);
            }
            Effect::Browse(page) => {
                self.keyboard_before = None;
                // The list is a file that anybody could have written to.
                if page.is_safe() {
                    finder::open(&page.url);
                }
            }
            Effect::Copy(t) => {
                self.return_keyboard();
                match clipboard::write(self.windows.felt, &t) {
                    Ok(()) => {
                        self.model.push_copy(t);
                        self.island.peek(Peek::Copied, self.model.now);
                    }
                    Err(e) => log::write(&format!("clipboard: {e}")),
                }
            }
            Effect::Lists => {
                self.lists_at = Some(system::now() + SAVE_AFTER_MS);
                self.forget_logos();
            }
            Effect::End(name) => {
                if let Some(p) = self.programs.iter().find(|p| shown(&p.name) == name) {
                    self.ender.end(&p.name);
                }
            }
            Effect::Toggle(q) => self.change(|c| q.toggle(c)),
            Effect::SetPlace(p) => self.set_place(p),
            Effect::Locate => self.locate(),
            Effect::Shot(false) => self.shot_at = Some(self.model.now + SHOT_AFTER_MS),
            Effect::Shot(true) => finder::open("ms-screenclip:"),
            Effect::Convert(file, to) => tools::convert(self.post.clone(), file, to),
            Effect::Reveal(path) => finder::reveal(&path),
            Effect::DragOut(path) => {
                if let Err(e) = drops::drag_out(&[path]) {
                    log::write(&format!("drag out: {e}"));
                }
            }
            Effect::Shelf => {
                self.forget_shelved();
                self.save_shelf();
            }
        }
    }

    /// Looks for `q` in what is known, and has that read when it is old.
    fn find(&mut self, q: &str) {
        self.know();
        self.model.found = find_in(q, &self.known);
    }

    /// Has everything read that can be found, when that was long ago.
    fn know(&mut self) {
        let now = system::now();
        if self.known_at.is_none_or(|at| now.saturating_sub(at) > FIND_AGAIN_MS) {
            self.known_at = Some(now);
            finder::read(self.post.clone(), self.tr.is_turkish());
        }
    }

    /// Lets go of the logos of pages that were removed.
    fn forget_logos(&mut self) {
        let ai = &self.model.lists.ai;
        let more = hdx_core::links::suggested(ai);
        let needed = |h: &str| ai.iter().chain(&more).any(|l| l.host() == h);
        self.logos_asked.retain(|h| needed(h));
        let images = &mut self.images;
        self.model.logos.retain(|h, l| {
            needed(h) || {
                images.remove(l.id);
                false
            }
        });
    }

    /// Has logos fetched that the AI tab needs, each once.
    /// The dock's apps, for the search tab while it is open.
    fn put_at_hand(&mut self) {
        if !self.island.is_open() || self.island.tab() != Tab::Search {
            return;
        }
        let now = self.dock.as_ref().map(DockPart::pinned).unwrap_or_default();
        if now != self.model.at_hand {
            self.model.at_hand = now;
            self.drawn = None;
        }
    }

    /// The icons of the programs the search has found. A Start menu of ours has
    /// asked for all of them already.
    fn want_icons(&mut self) {
        if self.start.is_some() || !self.island.is_open() || self.island.tab() != Tab::Search {
            return;
        }
        let new: Vec<String> = self.model.found.iter().filter(|a| a.kind == Kind::App).take(12).map(|a| a.target.clone()).filter(|t| !self.icons_asked.contains(t)).collect();
        if !new.is_empty() {
            self.icons_asked.extend(new.iter().cloned());
            icons::for_start(self.post.clone(), new, ICON_PX);
        }
    }

    fn want_logos(&mut self) {
        if !self.cfg.general.logos || !self.island.is_open() || self.island.tab() != Tab::Ai || self.model.now < self.logos_again {
            return;
        }
        let ai = &self.model.lists.ai;
        // The suggested ones only once they are to be seen.
        let more = if self.island.adding() { hdx_core::links::suggested(ai) } else { Vec::new() };
        let new: Vec<String> = ai.iter().chain(&more).filter(|l| l.is_public() && l.is_safe()).map(|l| l.host().to_string()).filter(|h| !self.logos_asked.contains(h)).collect();
        if !new.is_empty() {
            self.logos_asked.extend(new.iter().cloned());
            logos::read(self.post.clone(), self.logo_dir.clone(), new);
        }
    }

    /// The physical size of the screen the pictures are cut to.
    fn screen_size(&self) -> (u32, u32) {
        let r = self.display.rect;
        (r.width().max(640) as u32, r.height().max(480) as u32)
    }

    fn today(&self) -> i64 {
        self.model.moment.date.days()
    }

    /// The cards of the section shown go; the user's own stays.
    fn forget_walls(&mut self) {
        for p in self.model.walls.pictures.drain(..) {
            if let Some(id) = p.image {
                self.images.remove(id);
            }
        }
        self.model.walls.said = None;
        self.walls_asked = None;
    }

    /// The Wallpapers tab's pictures while it is open, asked for afresh now
    /// and then; and the picture of the day, once a day.
    fn want_walls(&mut self) {
        let now = self.model.now;
        let section = self.model.walls.section;
        let stale = self.walls_asked.is_none_or(|(s, at)| s != section || now > at + 30 * 60_000);
        if self.island.is_open() && self.island.tab() == Tab::Wallpapers && stale {
            self.walls_asked = Some((section, now));
            self.model.walls.looking = true;
            wallpapers::look(self.post.clone(), self.wall_dir.clone(), section, self.today(), self.screen_size());
        }
        self.fetch_walls_ahead();
        let day = self.today();
        let again = self.walls_again.is_some_and(|t| now >= t);
        if self.cfg.wallpapers.daily && (day != self.walls_daily || again) && self.model.walls.busy.is_none() {
            self.walls_daily = day;
            self.walls_again = None;
            wallpapers::daily(self.post.clone(), self.wall_dir.clone(), self.cfg.wallpapers.section, day, self.screen_size());
        }
    }

    /// Those in sight are fetched before one is clicked: a click then puts it
    /// up at once. On a very large screen, where each is a large file, only
    /// the one under the pointer.
    fn fetch_walls_ahead(&mut self) {
        let w = &self.model.walls;
        if w.looking || w.busy.is_some() || w.pictures.is_empty() {
            return;
        }
        let size = self.screen_size();
        let mut sight = self.island.walls_in_sight();
        if size.0 > 2600 {
            sight.truncate(usize::from(self.island.over_wall()));
        }
        let ids: Vec<String> = sight.into_iter().filter_map(|i| w.pictures.get(i)).map(|p| p.id.clone()).filter(|id| !self.walls_ahead.contains(id)).collect();
        if !ids.is_empty() {
            self.walls_ahead.extend(ids.iter().cloned());
            wallpapers::ahead(self.wall_dir.clone(), ids, size);
        }
    }

    fn heard_walls(&mut self, n: WallNews) {
        let w = &mut self.model.walls;
        match n {
            WallNews::Pictures(s, list) if s == w.section => {
                // Cards already there stay with their pictures.
                let old = std::mem::take(&mut w.pictures);
                w.pictures = list.into_iter().map(|p| Wall { image: old.iter().find(|o| o.id == p.id).and_then(|o| o.image), id: p.id, title: p.title }).collect();
                for o in old.into_iter().filter(|o| !w.pictures.iter().any(|p| p.id == o.id)) {
                    if let Some(id) = o.image {
                        self.images.remove(id);
                    }
                }
            }
            WallNews::Pictures(..) => {}
            WallNews::Current(p) => w.current = p,
            WallNews::Card(pick, picture) => {
                let place = match &pick {
                    Pick::Yours => Some(&mut w.yours),
                    Pick::Picture(id) => w.pictures.iter_mut().find(|p| p.id == *id).map(|p| &mut p.image),
                };
                if let Some(place) = place {
                    if let Some(old) = place.take() {
                        self.images.remove(old);
                    }
                    *place = Some(self.images.keep(picture));
                }
            }
            WallNews::Looked(s, r) => {
                if s == w.section {
                    w.looking = false;
                    w.said = r.err();
                }
            }
            WallNews::Changed(r) => {
                w.busy = None;
                w.said = r.err();
            }
            WallNews::Daily(r) => {
                // Perhaps there is no connection now: again in an hour.
                if r.is_err() {
                    self.walls_again = Some(self.model.now + 3_600_000);
                }
                if r == Ok(true) {
                    self.walls_asked = None;
                }
            }
        }
    }

    fn save_lists(&mut self) {
        self.lists_at = None;
        if let Err(e) = self.shelf.save(&self.model.lists) {
            self.lists_at = Some(system::now() + SAVE_AGAIN_MS);
            log::write(&format!("lists not saved: {e}"));
        }
    }

    fn heard(&mut self, n: News) {
        self.model.now = system::now();
        // What is only for the dock and its menus changes nothing here.
        self.touched |= !matches!(
            n,
            News::Dock(..) | News::DockPicture(..) | News::NoDockPicture(_) | News::StartPicture(..) | News::Jumps(..) | News::JumpPicture(..) | News::Corner | News::Buttons(_)
        );
        match n {
            News::Media(track) => {
                let art = track.as_ref().and_then(|t| t.art.clone());
                if art != self.art {
                    let picture = art.as_ref().and_then(|b| pictures::decode(b, ART_PX).ok());
                    self.found.artwork = picture.as_ref().and_then(|p| hdx_core::color::accent_from_pixels(&p.bgra));
                    self.model.art_color = self.found.artwork;
                    self.model.art = picture.map(|p| self.images.add(p));
                    self.art = art;
                    if self.cfg.appearance.accent == AccentSource::Artwork {
                        self.look();
                    }
                }
                let new = match (&self.model.track, &track) {
                    (Some(a), Some(b)) => b.playing && !a.same_song(b) && !b.title.is_empty(),
                    _ => false,
                };
                if !track.as_ref().is_some_and(|t| t.playing) {
                    self.model.levels.clear();
                }
                self.model.track = track;
                if new && self.cfg.media.track_peek {
                    self.island.peek(Peek::Track, self.model.now);
                }
            }
            News::Volume(level, muted) => {
                let v = Volume { level, muted };
                let differs = self.model.volume.is_none_or(|o| (o.level - level).abs() > 0.004 || o.muted != muted);
                self.model.volume = Some(v);
                if self.cfg.island.volume_peek && self.shows_alone() && self.island.shows_volume() {
                    osd::keep_away(osd::Sign::Level);
                }
                if let Some(p) = &mut self.panel {
                    p.stir();
                }
                // Where it is turned it is seen as well.
                if differs && self.cfg.island.volume_peek && !self.panel.as_ref().is_some_and(|p| p.shows(PanelKind::Quick)) {
                    self.island.peek(Peek::Volume, self.model.now);
                }
            }
            News::AudioDevice => {
                let name = |a: &Option<Audio>| a.as_ref().and_then(|a| a.name().map(str::to_string));
                let before = name(&self.audio);
                if let Some(a) = &mut self.audio {
                    a.rebind();
                }
                self.model.volume = self.volume();
                self.volume_keys = self.volume_keys.or(Some(false));
                if let Some(n) = name(&self.audio).filter(|n| before.as_ref() != Some(n)) {
                    self.tell(Told::Output(n));
                }
            }
            News::Walls(n) => self.heard_walls(n),
            News::Dock(pins, open, names) => {
                if !names.is_empty() && self.cfg.dock.clone().name_pins(&names) {
                    self.change(|c| {
                        c.dock.name_pins(&names);
                    });
                }
                if let Some(d) = &mut self.dock {
                    d.heard(pins, open, &self.cfg, &self.post, &mut self.images);
                }
            }
            News::DockPicture(of, p) => {
                if let Some(d) = &mut self.dock {
                    d.picture(of, p, &mut self.images);
                }
            }
            News::NoDockPicture(_) => {}
            News::Frames(n) => {
                if let Some(f) = &mut self.model.frames {
                    f.push(n);
                    if let (Some(p), Some(n)) = (&mut self.played, n) {
                        p.count(n);
                    }
                }
            }
            News::Language(sign, name) => {
                if self.cfg.alerts.language && self.shows_alone() && !self.island.is_open() {
                    osd::keep_away(osd::Sign::Language);
                }
                self.tell(Told::Language(sign, name));
            }
            News::Microphone(hears) => self.tell(Told::Microphone(hears)),
            News::Online(on) => self.model.online = on,
            News::Latest(r) => self.heard_latest(r),
            News::Fetched(r) => self.heard_fetched(r),
            News::Internet(on) => {
                self.model.online = on;
                if on && (self.model.weather.is_none() || self.model.weather_said.is_some()) {
                    self.weather_at = Some(0);
                }
                self.tell(Told::Internet(on));
            }
            News::Located(r) => match r {
                Ok((lat, lon)) => self.set_place(hdx_core::weather::here(lat, lon)),
                Err(k) => {
                    self.model.weather_said = Some(k);
                    if k == "wx.err.denied" {
                        // The switch for it is there.
                        finder::open("ms-settings:privacy-location");
                    }
                }
            },
            News::Jumps(ticket, groups) => {
                if let Some(m) = self.menu.as_mut().filter(|m| m.is_open() && m.ticket == ticket) {
                    m.listed(groups, &self.cfg, self.tr);
                }
            }
            News::JumpPicture(ticket, at, p) => {
                if let Some(m) = self.menu.as_mut().filter(|m| m.is_open() && m.ticket == ticket) {
                    m.picture(at, p, &mut self.images);
                }
            }
            News::Corner => {
                if let Some(d) = &mut self.dock {
                    d.icons_changed(&mut self.images);
                    if let Some(m) = self.menu.as_mut().filter(|m| m.is_open()) {
                        m.icons(d.more_icons(), &self.cfg, self.tr);
                    }
                }
            }
            News::Buttons(windows) => {
                if let Some(d) = &mut self.dock {
                    d.buttons_changed(&mut self.images);
                    if windows {
                        d.windows_changed(self.model.now);
                    }
                }
            }
            News::Copied(t) => {
                if self.cfg.copies.keep {
                    self.model.push_copy(t);
                }
            }
            News::Switches(s) => {
                if let Some(p) = &mut self.panel {
                    p.model.switches = Some(s);
                    p.stir();
                }
            }
            News::Notices(n) => self.told_by_programs(n),
            News::StartPicture(of, p) => {
                if let Some(panel) = self.panel.as_mut().filter(|p| p.wants(&of)) {
                    panel.picture(of.clone(), p.clone(), &mut self.images);
                }
                let icon = match &mut self.start {
                    // It lets go of them itself.
                    Some(s) => s.picture(of.clone(), p, &mut self.images),
                    None => {
                        let full = p.fills_its_square();
                        let id = self.images.keep(p);
                        self.icons_own.insert(id);
                        Logo { id, full }
                    }
                };
                if let Some(old) = self.model.icons.insert(of, icon).filter(|l| self.icons_own.remove(&l.id)) {
                    self.images.remove(old.id);
                }
                self.touched |= self.island.is_open() && self.island.tab() == Tab::Search;
            }
            News::Monitor(raw) => {
                if self.sampler.is_some() {
                    self.model.monitor.push(raw);
                }
            }
            News::Programs(list) => {
                if self.sampler.is_some() {
                    self.model.processes = list.iter().map(|p| Process { name: shown(&p.name).into(), cpu: p.cpu, memory: p.memory, fixed: p.fixed }).collect();
                    self.programs = list;
                }
            }
            News::Found(things) => {
                self.known = things.into_iter().map(answer).collect();
                self.model.found = find_in(self.island.query(), &self.known);
                // Its icons are read before it is first opened, too.
                if self.dock.is_some() && self.cfg.dock.own_start {
                    self.make_start();
                }
                self.start_programs();
                if let Some(s) = &mut self.start
                    && !s.query().is_empty()
                {
                    let found = find_in(s.query(), &self.known);
                    s.found(found);
                }
            }
            News::Logo(host, p) => {
                let full = p.fills_its_square();
                let id = self.images.keep(p);
                self.model.logos.insert(host, Logo { id, full });
            }
            News::NoLogo(host) => {
                // Perhaps there is no connection now.
                self.logos_again = self.model.now + LOGO_AGAIN_MS;
                self.logos_asked.retain(|h| *h != host);
            }
            News::Wallpaper(c) => {
                self.found.wallpaper = c;
                self.look();
            }
            News::Weather(place, r) => {
                if place != self.cfg.weather.place {
                    return;
                }
                let failed = r.is_err();
                self.weather_at = Some(self.model.now + if failed { WEATHER_MS.1 } else { WEATHER_MS.0 });
                match r {
                    Ok(w) => {
                        self.model.weather = Some(w);
                        self.model.weather_said = None;
                    }
                    // What was known stays a while; a wrong place goes.
                    Err(k) => {
                        if k == "wx.err.nowhere" {
                            self.model.weather = None;
                        }
                        self.model.weather_said = Some(k);
                    }
                }
            }
            News::Lyrics(title, artist, lines) => {
                let l = &mut self.model.lyrics;
                if l.song == (title.clone(), artist.clone()) {
                    l.lines = lines;
                    l.looking = false;
                }
            }
            News::Shelf(d) => self.heard_drop(d),
            News::ShelfPicture(path, p) => {
                if let Some(f) = self.model.shelf.iter_mut().find(|f| f.path == path) {
                    if let Some(old) = f.image.take() {
                        self.images.remove(old);
                    }
                    let id = self.images.keep(p);
                    f.image = Some(id);
                    f.gone = false;
                    self.shelf_images.push(id);
                }
            }
            News::ShelfGone(path) => {
                if let Some(f) = self.model.shelf.iter_mut().find(|f| f.path == path) {
                    f.gone = true;
                }
            }
            News::Shot(r) => match r {
                Ok(path) => {
                    let name = path.rsplit(['\\', '/']).next().unwrap_or(&path).to_string();
                    self.add_to_shelf(vec![path]);
                    self.tell(Told::Shot(name));
                }
                Err(k) => {
                    self.model.shelf_said = Some(k);
                    log::write("screenshot failed");
                }
            },
            News::Progress(p) => {
                if let Some(w) = &mut self.model.work {
                    w.2 = p.clamp(0.0, 1.0);
                }
            }
            News::Converted(_, r) => {
                self.model.work = None;
                match r {
                    Ok(path) => {
                        let name = path.rsplit(['\\', '/']).next().unwrap_or(&path).to_string();
                        self.add_to_shelf(vec![path]);
                        self.model.shelf_said = None;
                        self.tell(Told::Made(name));
                    }
                    Err((key, detail)) => {
                        self.model.shelf_said = Some(key);
                        let msg = format!("{}\n\n{}", self.tr.get(key), detail);
                        dialogs::warn(None, msg.trim());
                    }
                }
            }
        }
    }

    // ---- The shelf, the weather and the song's words ---------------------

    fn load_shelf(&mut self) {
        let Ok(text) = std::fs::read_to_string(&self.shelf_file) else { return };
        let kept = hdx_core::shelf::Shelf::from_json(&text);
        let paths: Vec<String> = kept.items.into_iter().map(|i| i.path).collect();
        self.model.shelf = paths.iter().cloned().map(Shelved::new).collect();
        self.shelf_pending = paths;
    }

    /// Lets go of the pictures of files that were taken off the shelf.
    fn forget_shelved(&mut self) {
        let (shelf, images) = (&self.model.shelf, &mut self.images);
        self.shelf_images.retain(|id| {
            let keep = shelf.iter().any(|f| f.image == Some(*id));
            if !keep {
                images.remove(*id);
            }
            keep
        });
    }

    fn save_shelf(&mut self) {
        let mut kept = hdx_core::shelf::Shelf::default();
        kept.add(&self.model.shelf.iter().map(|f| f.path.clone()).collect::<Vec<_>>());
        if let Err(e) = hdx_core::config::write_whole(&self.shelf_file, &kept.to_json()) {
            log::write(&format!("shelf not saved: {e}"));
        }
    }

    /// Files at the shelf's end; those already there stay where they are.
    fn add_to_shelf(&mut self, paths: Vec<String>) {
        let mut kept = hdx_core::shelf::Shelf { items: self.model.shelf.iter().map(|f| hdx_core::shelf::Item { path: f.path.clone() }).collect() };
        if !kept.add(&paths) {
            self.model.shelf_said = Some("shelf.full");
        }
        let old = std::mem::take(&mut self.model.shelf);
        let mut fresh = Vec::new();
        for i in kept.items {
            match old.iter().find(|f| f.path == i.path) {
                Some(f) => self.model.shelf.push(f.clone()),
                None => {
                    fresh.push(i.path.clone());
                    self.model.shelf.push(Shelved::new(i.path));
                }
            }
        }
        self.forget_shelved();
        if !fresh.is_empty() {
            drops::look(self.post.clone(), fresh);
        }
        self.save_shelf();
    }

    fn heard_drop(&mut self, d: Drag) {
        match d {
            Drag::Over => {
                self.model.shelf_over = true;
                if !self.hidden() && self.cfg.island.tabs.contains(&Tab::Shelf) {
                    self.settle();
                    self.island.show_tab(Tab::Shelf, &self.cfg);
                }
            }
            Drag::Left => {
                self.model.shelf_over = false;
                self.island.pointer_left(self.model.now);
            }
            Drag::Dropped(files) => {
                self.model.shelf_over = false;
                self.add_to_shelf(files);
            }
        }
    }

    /// Another place for the weather, or the same once more.
    fn set_place(&mut self, place: String) {
        self.model.weather = None;
        self.model.weather_said = None;
        self.weather_at = Some(0);
        self.change(|c| c.weather.place = place);
    }

    /// Asks Windows where the machine is; only ever after a click.
    fn locate(&mut self) {
        self.model.weather_said = Some("wx.locating");
        online::locate(self.post.clone());
    }

    fn want_weather(&mut self) {
        let unseen = self.dark.0 || self.dark.1 || self.hidden() && self.dock.is_none();
        if self.weather_at.is_none_or(|at| self.model.now < at) || unseen {
            return;
        }
        let place = self.cfg.weather.place.trim().to_string();
        self.weather_at = None;
        if !place.is_empty() {
            online::weather(self.post.clone(), place, if self.tr.is_turkish() { "tr" } else { "en" });
        }
    }

    /// The song's words, asked for once a song and only when wanted.
    fn want_lyrics(&mut self) {
        if !self.cfg.media.lyrics || !self.island.is_open() || self.island.tab() != Tab::Media {
            return;
        }
        let Some(t) = &self.model.track else { return };
        if t.title.is_empty() || self.model.lyrics.are_for(t) {
            return;
        }
        self.model.lyrics = Lyrics { song: (t.title.clone(), t.artist.clone()), lines: Vec::new(), looking: true };
        online::lyrics(self.post.clone(), t.title.clone(), t.artist.clone(), t.album.clone(), t.duration_ms);
    }

    // ---- The settings window ---------------------------------------------

    fn open_settings(&mut self) {
        if let Some(s) = &self.settings {
            return s.window.show(None);
        }
        let open = || -> Result<SettingsPart> {
            let window = SettingsWindow::new(self.tr.get("set.title"), WINDOW)?;
            window.show(Some(self.display.rect));
            let canvas = Canvas::new(&self.graphics, window.handle, window.pixels(), Work::Settings)?;
            Ok(SettingsPart { canvas, ui: Settings::default(), drawn: None, last: Instant::now(), changed: Instant::now(), moving: false, window })
        };
        match open() {
            Ok(s) => {
                self.settings = Some(s);
                self.look();
            }
            Err(e) => log::write(&format!("settings window: {e}")),
        }
    }

    /// The steps of the first start, in the settings' window. They come once
    /// by themselves, also when somebody closes them halfway.
    fn welcome(&mut self) {
        self.open_settings();
        if let Some(s) = &mut self.settings {
            s.ui.start_welcome();
            self.look();
            self.change(|c| c.general.welcomed = true);
        }
    }

    fn settings_event(&mut self, e: Event) {
        let Some(s) = &mut self.settings else { return };
        let mut cfg = self.cfg.clone();
        let k = s.window.scale();
        let at = |x: i32, y: i32| {
            let (x, y) = window::inside(s.window.handle, x, y);
            (x as f32 / k, y as f32 / k)
        };
        let change = match e {
            Event::Move(x, y) => {
                let (x, y) = at(x, y);
                let c = s.ui.pointer_moved(x, y, &mut cfg);
                window::set_hand(s.ui.over_button());
                c
            }
            Event::Leave => s.ui.pointer_left(),
            Event::Cancel => {
                s.ui.cancel();
                Some(Change::Look)
            }
            Event::Press(x, y) => {
                let (x, y) = at(x, y);
                s.ui.press(x, y, &mut cfg)
            }
            Event::Release(x, y) => {
                let (x, y) = at(x, y);
                s.ui.release(x, y, &mut cfg)
            }
            Event::Wheel(up) => s.ui.wheel(up),
            Event::Key(Key::Escape) | Event::Close => {
                self.settings = None;
                return;
            }
            Event::Key(key) => {
                let key = match key {
                    Key::Left => SettingsKey::Left,
                    Key::Right => SettingsKey::Right,
                    Key::Up => SettingsKey::Up,
                    Key::Down => SettingsKey::Down,
                    Key::BackTab => SettingsKey::Previous,
                    Key::Enter | Key::Space => SettingsKey::Enter,
                    Key::Tab => SettingsKey::Next,
                    // Nothing is written there.
                    _ => return,
                };
                s.ui.key(key, &mut cfg)
            }
            Event::Displays => {
                let size = s.window.pixels();
                s.drawn = None;
                if let Err(e) = s.canvas.resize(&self.graphics, size) {
                    log::write(&format!("settings window: {e}"));
                }
                None
            }
            _ => None,
        };
        match change {
            Some(Change::Config) => self.change(|c| *c = cfg),
            Some(Change::Run(c)) => self.command(c),
            Some(Change::Look) | None => {}
        }
    }

    fn command(&mut self, c: Command) {
        let Some(owner) = self.settings.as_ref().map(|s| s.window.handle) else { return };
        match c {
            Command::Export => {
                let mut shared = self.cfg.clone();
                shared.dock = shared.dock.for_transfer(&Default::default());
                if let Some(p) = dialogs::settings_file(owner, true)
                    && let Err(e) = std::fs::write(p, shared.to_json())
                {
                    dialogs::warn(Some(owner), &format!("{}\n{e}", self.tr.get("err.save")));
                }
            }
            Command::Import => {
                let Some(p) = dialogs::settings_file(owner, false) else { return };
                let read = std::fs::read_to_string(p).map_err(|e| e.to_string()).and_then(|t| {
                    // Any JSON object would do, as every key is optional.
                    if t.contains("\"island\"") && t.contains("\"appearance\"") {
                        Config::from_json(&t).map(|mut c| {
                            c.dock = c.dock.for_transfer(&self.cfg.dock);
                            c.general.version = self.cfg.general.version.clone();
                            c
                        })
                    } else {
                        Err("no settings in it".into())
                    }
                });
                match read {
                    Ok(new) => self.change(|c| *c = new),
                    Err(e) => {
                        log::write(&format!("import: {e}"));
                        dialogs::warn(Some(owner), self.tr.get("err.import"));
                    }
                }
            }
            Command::Defaults => {
                // The file is written first, so the backup is what is there now.
                self.save();
                self.change(|c| *c = Config { general: c.general.clone(), ..Config::default() });
            }
            Command::Quit => self.over = true,
            Command::LookForUpdate => self.look_for_update(),
            Command::Update => {
                self.update_now = true;
                if self.waiting.is_some() {
                    self.put_update(system::now());
                } else {
                    self.fetch_update();
                }
            }
            Command::Welcome => self.welcome(),
            Command::Done => {
                self.settings = None;
                self.island.peek(Peek::Hello, self.model.now);
            }
            Command::ForgetPlace => self.change(|c| c.weather.place.clear()),
            Command::Locate => self.locate(),
            Command::TypePlace => {
                if self.hidden() {
                    return;
                }
                self.settings = None;
                self.settle();
                self.island.ask_place(&self.cfg);
                self.keyboard_before = None;
                self.windows.take_keyboard();
            }
            Command::OpenFolder => {
                if let Some(d) = self.store.path().parent() {
                    let _ = std::fs::create_dir_all(d);
                    system::open_folder(d);
                }
            }
        }
    }

    // ---- Time and pictures -----------------------------------------------

    fn tick(&mut self) {
        let now = system::now();
        self.model.now = now;
        self.model.moment = system::local_time();
        let was_open = self.island.is_open();
        if self.island.advance(&mut self.model, &self.cfg) {
            window::chime();
            self.save_lists();
        }
        if was_open && !self.island.is_open() {
            self.return_keyboard();
        }

        if !self.hidden() && self.island.is_open() && self.island.tab() == Tab::Shelf && !self.shelf_pending.is_empty() {
            let mut paths = std::mem::take(&mut self.shelf_pending);
            paths.retain(|path| self.model.shelf.iter().any(|f| f.path == *path));
            if !paths.is_empty() {
                drops::look(self.post.clone(), paths);
            }
        }
        let awake = !self.dark.0 && !self.dark.1;
        if awake && self.dock.is_some() && self.cfg.dock.screen == hdx_core::config::Screen::Cursor && now >= self.next_screen {
            self.next_screen = now + 200;
            if let Some(screen) = desktop::display(true)
                && screen != self.dock_display
            {
                self.dock_display = screen;
                self.dock_full = desktop::fullscreen(screen.rect);
            }
        }
        if let Some(d) = &mut self.dock {
            let bar = d.taskbar_ok(&self.cfg, &self.post, now);
            if bar != Bar::Kept {
                self.cfg.dock.hide_taskbar = false;
                self.save_at = Some(now + SAVE_AFTER_MS);
            }
            if bar == Bar::GivenUp {
                // Also one that a run before had left away.
                taskbar::recover_at_startup();
                dialogs::warn(None, self.tr.get("dock.failure"));
            }
            // Nobody sees which windows are open while something covers it.
            if awake && !self.dock_full {
                d.tick(&self.cfg, now, &self.post);
            }
        }
        if self.programs_at.is_some_and(|at| now >= at) {
            self.programs_at = None;
            if self.dock.is_some() && self.cfg.dock.own_start && self.known.is_empty() {
                finder::read_programs(self.post.clone());
            }
        }
        if self.island.is_open() || self.panel_open() || self.start.as_ref().is_some_and(StartPart::is_open) || self.menu.as_ref().is_some_and(MenuPart::is_open) {
            self.rest_at = Some(now + REST_MS);
        } else if self.rest_at.is_some_and(|at| now >= at) {
            self.rest_at = None;
            let g = &self.graphics;
            let start = self.start.as_mut().map_or(Ok(()), |s| s.rest(g)).and_then(|()| self.panel.as_mut().map_or(Ok(()), |p| p.rest(g)));
            if let Err(e) = start.and_then(|()| self.menu.as_mut().map_or(Ok(()), |m| m.rest(g))) {
                log::write(&format!("rest: {e}"));
            }
            g.rest();
        }
        // Settings may stay open behind other windows for hours.
        let changing = self.settings.as_ref().is_some_and(|s| s.changed.elapsed().as_millis() < u128::from(TRIM_MS.0));
        if self.island.is_open() || changing || self.rest_at.is_some() {
            self.trim_at = now + TRIM_MS.0;
        } else if now >= self.trim_at {
            self.trim_at = now + TRIM_MS.1;
            let before = system::own_usage().shown;
            if before > TRIM_FROM {
                system::let_go_of_memory();
                if self.trace.is_some() {
                    log::write(&format!("trace: let go, {} -> {} MB shown", before >> 20, system::own_usage().shown >> 20));
                }
            }
        }
        if self.moved_at.is_some_and(|at| now >= at) {
            self.stand_over();
        }
        if self.full_at.is_some_and(|at| now >= at) {
            self.full_at = Some(now + FULL_MS);
            if desktop::alone() != self.alone {
                self.stand_over();
            }
        }
        self.look_after_panels(now);
        self.share_volume_keys();
        self.share_dock_keys();
        osd::look();
        self.want_logos();
        self.want_icons();
        self.put_at_hand();
        self.want_walls();
        self.want_weather();
        self.want_lyrics();
        if self.shot_at.is_some_and(|at| now >= at) {
            self.shot_at = None;
            tools::shot(self.post.clone(), self.display.rect);
        }
        let shown = !self.hidden();
        let measure = shown && (self.island.wants_monitor() || self.model.frames.is_some() && self.cfg.strip.measures());
        if measure && self.sampler.is_none() {
            self.sampler = Some(Sampler::start(self.post.clone(), self.cfg.performance.interval()));
        } else if !measure && self.sampler.take().is_some() {
            self.model.monitor.pause();
            self.model.processes.clear();
        }
        if shown && self.island.wants_meter(&self.model, &self.cfg) {
            if now >= self.metered_at + METER_MS {
                self.metered_at = now;
                self.touched |= self.island.is_open();
                if let Some(v) = self.audio.as_ref().and_then(Audio::level) {
                    self.model.push_level(v);
                }
            }
        } else if !self.model.levels.is_empty() && !self.island.is_open() {
            self.model.levels.clear();
            self.touched = true;
        }

        if self.save_at.is_some_and(|at| now >= at) {
            self.save();
        }
        if self.lists_at.is_some_and(|at| now >= at) {
            self.save_lists();
        }
        if self.news_at.is_some_and(|at| now >= at) {
            self.tell_news(now);
        }
        if let Some((_, tried)) = self.tray_at.filter(|t| now >= t.0) {
            self.show_in_tray(tried);
        }
        if self.usage_at.is_some_and(|at| now >= at) {
            self.note_usage(now);
        }
        if self.quiet_at.is_some_and(|at| now >= at) {
            self.quiet_at = None;
            self.change(|c| c.performance.gaming_mode = true);
        }
        if self.played_at.is_some_and(|at| now >= at) {
            self.look_after_game(now);
        }
        if self.tidy_at.is_some_and(|at| now >= at) {
            self.tidy_at = None;
            update::tidy();
        }
        if self.update_at.is_some_and(|at| now >= at) {
            self.update_step(now);
        }
    }

    fn trace(&mut self, what: &str) {
        let Some(last) = self.trace else { return };
        let u = system::own_usage();
        if u.own.abs_diff(last) >= 2 << 20 {
            log::write(&format!("trace {:+.1} MB: {what} -> {} own, {} shown", (u.own as f64 - last as f64) / f64::from(1 << 20), u.own >> 20, u.shown >> 20));
            self.trace = Some(u.own);
        }
    }

    /// Notes what the program has used since the last time: often in the
    /// first hour, then once an hour.
    fn note_usage(&mut self, now: u64) {
        let u = system::own_usage();
        let (cpu, at) = std::mem::replace(&mut self.used, (u.cpu, now));
        let span = now.saturating_sub(at).max(1);
        let card = self.graphics.held().map_or(String::new(), |(own, shared)| format!(", graphics {} + {} MB", own >> 20, shared >> 20));
        let share = (u.cpu.saturating_sub(cpu)) as f32 * 100.0 / span as f32;
        let tally = log::tally();
        log::write(&format!(
            "in {} min: {} MB shown, {} in memory, {} own{card}; {share:.1}% of one processor; {tally}",
            span.div_ceil(60_000),
            u.shown >> 20,
            u.memory >> 20,
            u.own >> 20
        ));
        self.notes += 1;
        self.usage_at = Some(now + if self.notes <= 6 { 10 * 60_000 } else { 60 * 60_000 });
    }

    // ---- Newer versions ----------------------------------------------------

    fn update_step(&mut self, now: u64) {
        self.update_at = None;
        if let Some(w) = self.going_in.take() {
            // It should have asked for its place long ago.
            log::write("update: the new version didn't start; this one stays");
            w.go_back();
            self.refused = self.release.take().map(|r| r.version);
            self.update_failed("up.place", now);
        } else if self.waiting.is_some() {
            if self.cfg.general.updates == Updates::Auto && self.undisturbed() {
                self.put_update(now);
            } else {
                self.update_at = Some(now + UPDATE_MS.2);
            }
        } else if self.cfg.general.updates != Updates::Off {
            self.look_for_update();
        }
    }

    fn look_for_update(&mut self) {
        if !self.model.update.busy() {
            self.model.update = Latest::Looking;
            update::look(self.post.clone());
        }
    }

    fn update_failed(&mut self, why: &'static str, now: u64) {
        self.update_now = false;
        self.model.update = Latest::Failed(why);
        // Without a connection it is worth asking again sooner.
        self.update_at = Some(now + if why == "up.net" { 3_600_000 } else { UPDATE_MS.1 });
    }

    fn heard_latest(&mut self, r: std::result::Result<Option<Release>, &'static str>) {
        let now = self.model.now;
        let r = match r {
            Err(why) => return self.update_failed(why, now),
            Ok(r) => r.filter(|r| hdx_core::update::newer(&r.version, env!("CARGO_PKG_VERSION"))),
        };
        self.update_at = Some(now + UPDATE_MS.1);
        let Some(r) = r else {
            self.model.update = Latest::Newest;
            return;
        };
        log::write(&format!("update: {} is out", r.version));
        let known = self.release.as_ref() == Some(&r);
        self.model.update = Latest::Found(r.version.clone());
        self.release = Some(r);
        let refused = self.refused.is_some() && self.refused == self.release.as_ref().map(|r| r.version.clone());
        if self.cfg.general.updates == Updates::Auto && !refused {
            self.fetch_update();
        } else if !known && self.settings.is_none() {
            self.tell(Told::Newer(self.release.as_ref().map(|r| r.version.clone()).unwrap_or_default()));
        }
    }

    fn fetch_update(&mut self) {
        if let Some(r) = self.release.clone() {
            self.model.update = Latest::Fetching(r.version.clone());
            update::fetch(self.post.clone(), r);
        }
    }

    fn heard_fetched(&mut self, r: std::result::Result<Waiting, &'static str>) {
        let now = self.model.now;
        match r {
            Err(why) => self.update_failed(why, now),
            Ok(w) => {
                self.waiting = Some(w);
                self.model.update = Latest::Ready(self.release.as_ref().map(|r| r.version.clone()).unwrap_or_default());
                self.update_at = Some(now + UPDATE_MS.2);
                if self.update_now {
                    self.put_update(now);
                }
            }
        }
    }

    /// Nobody is at the machine, and nothing goes on that would end with us
    /// or be cut short.
    fn undisturbed(&self) -> bool {
        let quiet = !self.island.is_open() && self.settings.is_none() && self.model.frames.is_none() && !self.model.timers.running() && self.model.work.is_none();
        quiet && !self.dark.0 && !self.dark.1 && !self.dock_full && !self.fullscreen && !self.model.track.as_ref().is_some_and(|t| t.playing) && update::idle_ms() >= IDLE_MS
    }

    /// The new version takes this one's name and starts; it asks us to go as
    /// soon as it runs.
    fn put_update(&mut self, now: u64) {
        let Some(w) = self.waiting.take() else { return };
        self.save_lists();
        self.save();
        let done = w.go_in().and_then(|()| w.start().inspect_err(|_| w.go_back()));
        match done {
            Ok(()) => {
                log::write("update: the new version is in place and starts");
                self.going_in = Some(w);
                self.update_at = Some(now + UPDATE_MS.3);
            }
            Err(e) => {
                log::write(&format!("update: {e}"));
                self.update_failed("up.place", now);
            }
        }
    }

    /// The game is no longer in front: once its program has ended, how it
    /// went is told.
    fn look_after_game(&mut self, now: u64) {
        self.played_at = None;
        let Some(p) = &self.played else { return };
        if self.playing {
            return;
        }
        if p.pid != 0 && desktop::runs(p.pid) {
            self.played_at = Some(now + PLAYED_MS.1);
            return;
        }
        let told = p.told();
        self.played = None;
        if let Some((minutes, fps)) = told {
            self.tell(Told::Played(minutes, fps));
        }
    }

    fn wake_in(&self) -> u64 {
        let now = system::now();
        let mut ms = if self.hidden() {
            // Only timers go on, so that they ring on time.
            let due = self.model.lists.next_due(hdx_core::lists::minute(&self.model.moment)).map_or(3_600_000, |m| (m.max(0) as u64 * 60_000).clamp(1_000, 3_600_000));
            if self.model.timers.running() { 1_000 } else { due }
        } else {
            self.next_look.saturating_sub(now)
        };
        if let Some(d) = &self.dock {
            ms = ms.min(d.wake_in(now, !self.dark.0 && !self.dark.1 && !self.dock_full));
            if self.cfg.dock.screen == hdx_core::config::Screen::Cursor && !self.dark.0 && !self.dark.1 {
                ms = ms.min(250);
            }
        }
        for at in [
            self.moved_at,
            self.full_at,
            self.update_at,
            self.tidy_at,
            self.quiet_at,
            self.played_at,
            self.save_at,
            self.usage_at,
            self.tray_at.map(|t| t.0),
            self.news_at,
            self.lists_at,
            self.shot_at,
            self.weather_at.filter(|_| !self.hidden()),
            self.programs_at,
            self.rest_at,
            Some(self.trim_at),
        ]
        .into_iter()
        .flatten()
        {
            ms = ms.min(at.saturating_sub(now));
        }
        ms.min(osd::wake_in().unwrap_or(u64::MAX)).max(1)
    }

    /// How long the island can be left alone when nothing happens: its clock,
    /// its music, and the glass each have their time, and are done together.
    fn island_rests(&self, now: u64) -> u64 {
        let mut ms = self.island.wake_in(&self.model, &self.cfg);
        if self.island.wants_meter(&self.model, &self.cfg) {
            ms = ms.min(METER_MS);
        }
        if self.theme.backdrop == Backdrop::Liquid && self.model.frames.is_none() {
            ms = ms.min(self.sampling.remaining(now).max(LIQUID_MS));
        }
        ms
    }

    /// Draws what has changed. How long until there is more to draw; zero is
    /// the screen's next picture, while something moves.
    fn draw(&mut self) -> Option<Duration> {
        let beat = self.beats.look(self.cfg.performance.fps());
        if self.broken {
            self.start_over(&hdx_platform_windows::Error::empty());
            if self.broken {
                return Some(Duration::from_millis(200));
            }
        }
        let mut busy = self.draw_settings(beat).unwrap_or_else(|e| {
            self.start_over(&e);
            None
        });
        if let Some(d) = &mut self.dock {
            let hide = self.dark.0 || self.dark.1 || self.dock_full;
            let menu = self.menu.as_ref().is_some_and(MenuPart::is_open);
            let start = self.start.as_ref().is_some_and(StartPart::is_open);
            let panel = self.panel.as_ref().is_some_and(PanelPart::is_open);
            d.stay(menu || start || panel, menu || start || panel, start);
            let news = self.told_seen.zip(self.notices.as_ref().and_then(|n| n.first())).is_some_and(|(seen, n)| n.at > seen);
            d.status(self.cfg.dock.status.then(|| Status { news, ..Status::of(&self.model, &self.cfg, self.tr) }));
            match d.draw(&mut self.graphics, &self.images, &self.cfg, &self.themes, self.tr, self.dock_display, hide, beat, system::now()) {
                Ok(next) => busy = busy.into_iter().chain(next).min(),
                // It must not take the island along: what fails again and again
                // stands aside, and Windows' taskbar comes back.
                Err(e) if self.dock_failures >= 2 => {
                    log::write(&format!("the dock can't be drawn and stays away: {e}"));
                    self.no_dock = true;
                    self.apply_dock();
                    dialogs::warn(None, self.tr.get("err.dock"));
                }
                Err(e) => {
                    self.dock_failures += 1;
                    self.start_over(&e);
                }
            }
        }
        if let Some(s) = &mut self.start {
            if self.dark.0 || self.dark.1 || self.dock.is_none() {
                s.close(false);
            }
            let theme = self.themes[usize::from(s.bright())];
            match s.draw(&mut self.graphics, &self.images, &self.cfg, &theme, self.tr, beat, system::now()) {
                Ok(next) => busy = busy.into_iter().chain(next).min(),
                Err(e) => self.start_over(&e),
            }
        }
        if let Some(p) = &mut self.panel {
            if self.dark.0 || self.dark.1 || self.dock.is_none() || self.dock_full {
                p.close(false);
            }
            if p.is_open() {
                let m = &mut p.model;
                (m.volume, m.battery, m.moment, m.game) = (self.model.volume, self.model.battery, self.model.moment, self.cfg.performance.gaming_mode);
                m.now = system::unix_time();
            }
            let theme = self.themes[usize::from(p.bright())];
            match p.draw(&mut self.graphics, &self.images, &self.cfg, &theme, self.tr, beat, system::now()) {
                Ok(next) => busy = busy.into_iter().chain(next).min(),
                Err(e) => self.start_over(&e),
            }
        }
        if let Some(m) = &mut self.menu {
            if self.dark.0 || self.dark.1 || self.dock.is_none() && *m.of() != MenuOf::Tray {
                m.close(false);
            }
            let theme = self.themes[usize::from(m.bright())];
            match m.draw(&mut self.graphics, &self.images, &self.cfg, &theme, self.tr, beat, system::now()) {
                Ok(next) => busy = busy.into_iter().chain(next).min(),
                Err(e) => self.start_over(&e),
            }
        }
        if self.hidden() {
            if self.island.is_open() {
                self.island.close();
                self.return_keyboard();
            }
            self.windows.show(false);
            self.moving = false;
            self.drawn = None;
            return busy;
        }
        let now = system::now();
        // What was read of the screen meanwhile shows at once.
        let seen = self.theme.backdrop == Backdrop::Liquid && self.liquid.heard();
        if !self.moving && !self.touched && !seen && self.drawn.is_some() && now < self.next_look {
            return busy;
        }
        // A wave that never ends is smooth at 60, whatever the screen does.
        let beat = if self.island.only_flows() { beat.at_most(60) } else { beat };
        let since = self.last_frame.elapsed();
        // Messages wake the loop between frames; that is no reason to draw.
        if self.moving {
            if !beat.due(since) {
                return Some(Duration::ZERO);
            }
            log::pace(since, beat.frame);
        }
        let dt = if self.moving { beat.step(since) } else { beat.period.as_secs_f32() };
        self.last_frame = Instant::now();
        let moves = self.moves && self.cfg.motion.enabled;
        self.moving = self.island.step(dt, &self.model, &self.cfg, &self.theme, moves);
        if let Err(e) = self.draw_island() {
            self.start_over(&e);
        }
        // What the picture itself has set going.
        self.moving |= self.island.restless();
        self.touched = false;
        self.next_look = now + self.island_rests(now);
        let next = self.moving.then_some(Duration::ZERO);
        next.into_iter().chain(busy).min()
    }

    fn draw_island(&mut self) -> Result<()> {
        let k = self.scale();
        let (w, h) = Island::canvas(&self.cfg);
        let size = ((w * k).ceil() as i32, (h * k).ceil() as i32);
        let s = self.display.rect;
        self.at = {
            let r = self.cfg.island.place().place(s.width() as f32, s.height() as f32, size.0 as f32, size.1 as f32, 0.0);
            let (x, y) = (s.left + r.x.round() as i32, s.top + r.y.round() as i32);
            RectI { left: x, top: y, right: x + size.0, bottom: y + size.1 }
        };

        let frame = self.island.frame(&self.model, &self.cfg, &self.theme, self.tr);
        if self.canvas.resize(&self.graphics, size)? {
            self.drawn = None;
        }
        let bent = frame.backdrop == Backdrop::Liquid;
        let behind = bent && {
            let b = frame.shape().bounds();
            let px = |v: f32| (v * k).round() as i32;
            let (x, y) = (self.at.left + px(b.x), self.at.top + px(b.y));
            let r = RectI { left: x, top: y, right: x + px(b.w), bottom: y + px(b.h) };
            self.liquid.follow(&mut self.sampling, r, s, system::now(), LIQUID_MS)
        };
        if behind || self.drawn.as_ref() != Some(&frame) {
            let glass = matches!(frame.backdrop, Backdrop::Blur | Backdrop::Liquid).then_some(Glass {
                shape: frame.shape(),
                how: if bent { How::Liquid { soft: frame.soft, fallback: self.theme.tint } } else { How::Blurred },
                pane: usize::MAX,
            });
            self.canvas.draw(&mut self.graphics, &frame.scene, &self.images, k, glass, &mut self.liquid)?;
            self.drawn = Some(frame);
        }
        // Dark signs over a bright page, white ones over a dark: from the
        // next look on.
        if bent && self.found.see(self.liquid.light) {
            self.look();
            self.sampling = Default::default();
        }

        let b = self.island.resting_body(&self.model, &self.cfg);
        let px = |v: f32| (v * k).round() as i32;
        let mut felt = RectI { left: self.at.left + px(b.x), top: self.at.top + px(b.y), right: self.at.left + px(b.right()), bottom: self.at.top + px(b.bottom()) };
        // Open, it reaches to the screen's edge: resting the pointer there
        // doesn't close it.
        if self.island.is_open() {
            match self.cfg.island.place() {
                Anchor::TopCenter | Anchor::TopLeft | Anchor::TopRight => felt.top = s.top,
                Anchor::BottomCenter => felt.bottom = s.bottom,
                Anchor::LeftEdge => felt.left = s.left,
                Anchor::RightEdge => felt.right = s.right,
            }
        }
        // Over a game every click is the game's.
        if self.model.frames.is_some() && !self.island.is_open() {
            felt = RectI { right: felt.left, bottom: felt.top, ..felt };
        }
        if self.moving && !self.island.only_flows() {
            self.windows.place_ahead(self.at, felt);
        } else {
            self.windows.place(self.at, felt);
        }
        self.windows.show(true);
        Ok(())
    }

    /// Draws the settings window when it has changed. While something moves in
    /// it, zero: with the screen's next picture there is another.
    fn draw_settings(&mut self, beat: Beat) -> Result<Option<Duration>> {
        let moves = self.moves;
        let Some(s) = &mut self.settings else { return Ok(None) };
        // The whole window moves there, and slowly.
        let beat = if s.ui.in_welcome() { beat.at_most(60) } else { beat };
        let since = s.last.elapsed();
        if s.moving {
            if !beat.due(since) {
                return Ok(Some(Duration::ZERO));
            }
            log::pace(since, beat.frame);
        }
        let dt = if s.moving { beat.step(since) } else { beat.period.as_secs_f32() };
        s.last = Instant::now();
        s.moving = s.ui.step(dt, &self.cfg, moves);
        let mut t = s.ui.theme(&self.cfg, &self.found);
        if !self.host_blur || !self.cfg.performance.allows_blur() {
            // Nothing would show through but black.
            t.backdrop = Backdrop::Solid;
        }
        let scene = s.ui.frame(&self.cfg, &t, &self.found, &self.model, self.tr);
        s.moving |= s.ui.restless();
        if s.drawn.as_ref() != Some(&scene) {
            let all = RectF::new(-1.0, -1.0, WINDOW.0 + 2.0, WINDOW.1 + 2.0);
            let shape = Shape { rect: all, radius: 0.0, shoulder: None, drop: None };
            let glass = (t.backdrop == Backdrop::Blur).then_some(Glass { shape, how: How::Blurred, pane: usize::MAX });
            s.canvas.draw(&mut self.graphics, &scene, &self.images, s.window.scale(), glass, &mut self.liquid)?;
            s.drawn = Some(scene);
            s.changed = Instant::now();
        }
        Ok(s.moving.then_some(Duration::ZERO))
    }

    /// The graphics device can go away: a driver update, a card switched off,
    /// a remote session. Everything on it is made anew.
    fn start_over(&mut self, e: &hdx_platform_windows::Error) {
        // One now and then, days apart, is no reason to give up.
        if self.last_failure.is_none_or(|t| t.elapsed() > Duration::from_secs(60)) {
            self.failures = 0;
        }
        self.last_failure = Some(Instant::now());
        self.failures += 1;
        log::write(&format!("drawing failed ({}): {e}", self.failures));
        if self.failures > 5 {
            dialogs::warn(None, self.tr.get("err.graphics"));
            self.over = true;
            return;
        }
        std::thread::sleep(Duration::from_millis(100 * u64::from(self.failures)));
        // A window takes no second canvas while it has one.
        self.canvas.let_go();
        // The menus are made anew when they are asked for.
        if let Some(mut m) = self.menu.take() {
            m.release_images(&mut self.images);
        }
        if let Some(mut p) = self.panel.take() {
            p.release_images(&mut self.images);
        }
        if let Some(mut s) = self.start.take() {
            s.release_images(&mut self.images);
            let own = &self.icons_own;
            self.model.icons.retain(|_, l| own.contains(&l.id));
        }
        if let Some(s) = &mut self.settings {
            s.canvas.let_go();
        }
        if let Some(d) = &mut self.dock {
            d.let_go();
        }
        let again = || -> Result<_> {
            let mut g = Graphics::new()?;
            g.set_font(&self.cfg.appearance.font);
            let island = Canvas::new(&g, self.windows.seen, (1, 1), Work::Island)?;
            let settings = self.settings.as_ref().map(|s| Canvas::new(&g, s.window.handle, s.window.pixels(), Work::Settings)).transpose()?;
            Ok((g, island, settings))
        };
        // All of it or nothing: things of two devices don't go together.
        match again() {
            Ok((g, island, settings)) => {
                self.canvas = island;
                if let (Some(s), Some(c)) = (&mut self.settings, settings) {
                    s.canvas = c;
                    s.drawn = None;
                }
                self.graphics = g;
                self.liquid.forget();
                self.drawn = None;
                self.broken = false;
                if let Some(Err(e)) = self.dock.as_mut().map(|d| d.renew(&self.graphics)) {
                    log::write(&format!("graphics, dock: {e}"));
                    self.broken = true;
                }
            }
            Err(e) => {
                log::write(&format!("graphics: {e}"));
                self.broken = true;
            }
        }
    }

    fn end(&mut self) {
        if self.save_at.is_some() {
            self.save();
        }
        if self.lists_at.is_some() {
            self.save_lists();
        }
        self.dock_keys = None;
        clipboard::watch(self.windows.felt, false);
        osd::watch(false);
        window::set_volume_keys(self.windows.felt, false);
        // Windows' taskbar and the dock's strip go back before anything else.
        self.menu = None;
        self.start = None;
        self.panel = None;
        self.reader = None;
        self.dock = None;
        self.windows.show(false);
        window::unwatch_front();
        window::set_hotkey(self.windows.felt, false);
        // While we go, nobody is disturbed.
        if self.cfg.general.updates == Updates::Auto
            && let Some(w) = self.waiting.take()
        {
            log::write(&w.go_in().map_or_else(|e| format!("update: {e}"), |()| "update: the new version is in place for the next start".into()));
        }
        let u = system::own_usage();
        log::write(&format!("ended: {} MB, {} ms of processor time; {}", u.memory >> 20, u.cpu, log::tally()));
    }
}

/// A window's key as the island and the Start menu know it.
fn island_key(k: Key) -> IslandKey {
    match k {
        Key::Escape | Key::Paste | Key::Copy => IslandKey::Escape,
        Key::Left => IslandKey::Left,
        Key::Right => IslandKey::Right,
        Key::Tab => IslandKey::Next,
        Key::BackTab => IslandKey::Previous,
        Key::Up => IslandKey::Up,
        Key::Down => IslandKey::Down,
        Key::Backspace => IslandKey::Backspace,
        Key::Delete => IslandKey::Delete,
        Key::Home => IslandKey::Home,
        Key::End => IslandKey::End,
        Key::SelectAll => IslandKey::SelectAll,
        Key::Enter => IslandKey::Enter,
        Key::Space => IslandKey::Space,
    }
}

/// A program's name without its ending.
fn shown(image: &str) -> &str {
    image.strip_suffix(".exe").unwrap_or(image)
}

fn answer(t: Thing) -> Answer {
    let kind = match t.what {
        What::App => Kind::App,
        What::File => Kind::File,
        What::Folder => Kind::Folder,
        What::Setting => Kind::Setting,
    };
    Answer { kind, name: t.name, detail: t.place, target: t.target }
}

fn battery() -> Option<Battery> {
    system::battery().map(|(percent, plugged)| Battery { percent, plugged })
}
