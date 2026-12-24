//! The menus of the right mouse button on the dock, in the Start menu and on
//! the icon next to the clock: everything Windows' own taskbar offers there,
//! in the island's theme. What
//! they hold is put together here too; what is chosen goes out as a `Do`.

use std::collections::HashMap;

use hdx_animation::{Eases, Feel, Spring, key};
use hdx_core::config::{AccentSource, Appearance, Config, DockEdge};
use hdx_core::corner::Id;
use hdx_core::dock::App;
use hdx_core::i18n::Tr;
use hdx_core::jumps::{Group, Title};
use hdx_core::theme::{Backdrop, DANGER, Found, Theme, ThemeId, resolve};
use hdx_core::{RectF, RectI, Rgba};
use hdx_renderer::{Icon, Scene, TextStyle};

use crate::behaviour::Key;
use crate::dock::CornerIcon;
use crate::model::{Answer, Kind, Logo};
use crate::motion::{eager, smooth};
use crate::start::Leave;

/// As wide as this, in units; the room around it is for its shadow.
pub const WIDTH: f32 = 284.0;
pub const ROOM: f32 = 26.0;
const PAD: f32 = 7.0;
const ROW: f32 = 33.0;
const HEAD: f32 = 25.0;
const LINE: f32 = 9.0;
const STEP: f32 = 66.0;
/// Between the dock and the menu, and between it and the screen's edge.
const GAP: f32 = 8.0;
/// Higher than this it scrolls, whatever the screen's height.
const MOST: f32 = 760.0;
/// Beside a dock at the side it has at least so much room.
const LEAST: f32 = 460.0;

/// Where it opens, in pixels.
#[derive(Clone, Copy, Debug)]
pub enum MenuAt {
    /// Next to a button of the dock, whose body is the second one.
    Dock(RectI, RectI, DockEdge),
    /// At the pointer.
    Pointer(i32, i32),
}

/// Where the canvas goes, in pixels, for a body `high` units high; how high
/// that may get, in units, and whether it grows up.
pub fn place(at: MenuAt, high: f32, s: RectI, k: f32) -> (RectI, f32, bool) {
    let px = |v: f32| (v * k).round() as i32;
    let (gap, room, w) = (px(GAP), px(ROOM), px(WIDTH));
    let tall = (s.height() - 2 * gap) as f32 / k;
    let (left, foot, up) = match at {
        MenuAt::Dock(item, dock, DockEdge::Bottom) => ((item.left + item.right - w) / 2, dock.top - gap, true),
        MenuAt::Dock(item, dock, edge) => {
            let left = if edge == DockEdge::Left { dock.right + gap } else { dock.left - gap - w };
            (left, item.bottom.max(s.top + gap + px(LEAST.min(tall))), true)
        }
        MenuAt::Pointer(x, y) => {
            let h = px(high.min(tall));
            let down = y + h <= s.bottom - gap;
            let foot = if y - h >= s.top + gap { y } else { s.bottom - gap };
            (if x + w <= s.right - gap { x } else { x - w }, if down { y } else { foot }, !down)
        }
    };
    let left = left.clamp(s.left + gap, (s.right - gap - w).max(s.left + gap));
    let foot = foot.clamp(s.top + gap, s.bottom - gap);
    let most = (if up { foot - s.top - gap } else { s.bottom - gap - foot } as f32 / k).clamp(60.0, MOST);
    let top = if up { foot - px(most) } else { foot };
    (RectI { left: left - room, top: top - room, right: left + w + room, bottom: top + px(most) + room }, most, up)
}

/// What the button was pressed on.
#[derive(Clone, Debug, PartialEq)]
pub enum MenuOf {
    /// The dock itself, between its buttons.
    Dock,
    Start,
    Search,
    Desktop,
    Weather,
    Quick,
    Clock,
    App(App),
    /// In the Start menu; whether the dock has it pinned.
    Listed(Answer, bool),
    /// The program's own icon, next to the clock.
    Tray,
    /// Other programs' icons there that aren't on the dock.
    Corner(Vec<CornerIcon>),
}

/// How windows are laid out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrange {
    Cascade,
    SideBySide,
    Stacked,
    AllDown,
    AllBack,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switch {
    AutoHide,
    Magnify,
    Previews,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    /// A program, a file, a page of Windows' settings.
    Open(String),
    /// With an administrator's rights; Windows asks first.
    Admin(String),
    /// Its folder, with it chosen.
    Reveal(String),
    /// Of the app's own list: which group, which thing.
    Jump(usize, usize),
    Focus(u64),
    /// Every window of the app; it asks about unsaved work itself.
    CloseAll,
    /// The app, without asking.
    End,
    Pin,
    Search,
    Quick,
    Notices,
    Weather,
    Refresh,
    Place,
    Desktop,
    Arrange(Arrange),
    Run,
    Terminal(bool),
    Leave(Leave),
    SignOut,
    Edge(DockEdge),
    Switch(Switch),
    /// Windows' own taskbar comes back.
    Taskbar,
    Settings,
    Theme(ThemeId),
    /// The island opens.
    Island,
    /// The island goes, or comes back.
    Pause,
    Quit,
    /// A program's icon next to the clock: a click on it, or its own menu.
    Icon(Id),
    IconMenu(Id),
}

impl Do {
    /// The menu stays, to show how it stands now. A program's icon may want a
    /// second click; what it opens takes the keyboard, and the menu goes.
    pub fn stays(&self) -> bool {
        matches!(self, Do::Switch(_) | Do::Theme(_) | Do::Icon(_) | Do::IconMenu(_))
    }

    /// Something else comes to the front for it: the keyboard doesn't go
    /// back to where it was.
    pub fn leads_away(&self) -> bool {
        matches!(self, Do::Open(_) | Do::Admin(_) | Do::Reveal(_) | Do::Jump(..) | Do::Focus(_) | Do::Run | Do::Terminal(_) | Do::Settings)
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Mark {
    Icon(Icon),
    /// The app's own picture.
    App,
    /// The picture of a thing in its list.
    Jump(usize, usize),
    /// On or off.
    Tick(bool),
    /// A theme's own colours; whether it is the one chosen.
    Theme(Rgba, Rgba, bool),
    /// A picture that is known already.
    Own(Logo),
}

#[derive(Clone, Debug, PartialEq)]
enum What {
    Do(Do),
    /// Another page; 0 is the first.
    Page(usize),
}

#[derive(Clone, Debug, PartialEq)]
struct Item {
    mark: Mark,
    words: String,
    what: What,
    /// Work could be lost: it is red, and asked for twice.
    twice: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum Row {
    Head(String),
    Line,
    Item(Item),
}

impl Row {
    fn high(&self) -> f32 {
        match self {
            Row::Head(_) => HEAD,
            Row::Line => LINE,
            Row::Item(_) => ROW,
        }
    }
    fn item(&self) -> Option<&Item> {
        if let Row::Item(i) = self { Some(i) } else { None }
    }
}

type Page = Vec<Row>;

/// What the machine has, so that nothing is offered that isn't there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MenuFacts {
    pub battery: bool,
    /// The island is there, not put away.
    pub island: bool,
}

struct Make {
    tr: Tr,
    pages: Vec<Page>,
}

impl Make {
    fn row(&mut self, mark: Mark, words: String, what: What, twice: bool) {
        self.pages[0].push(Row::Item(Item { mark, words, what, twice }));
    }
    fn add(&mut self, icon: Icon, k: &'static str, d: Do) {
        let words = self.tr.get(k).to_string();
        self.row(Mark::Icon(icon), words, What::Do(d), false);
    }
    fn open(&mut self, icon: Icon, k: &'static str, target: &str) {
        self.add(icon, k, Do::Open(target.into()));
    }
    fn tick(&mut self, k: &'static str, on: bool, s: Switch) {
        let words = self.tr.get(k).to_string();
        self.row(Mark::Tick(on), words, What::Do(Do::Switch(s)), false);
    }
    /// A line, unless there is nothing above it.
    fn line(&mut self) {
        if matches!(self.pages[0].last(), Some(Row::Item(_))) {
            self.pages[0].push(Row::Line);
        }
    }
    /// A page of its own, behind one row.
    fn page(&mut self, icon: Icon, k: &'static str, items: Vec<Item>) {
        let words = self.tr.get(k).to_string();
        let back = Item { mark: Mark::Icon(Icon::Left), words: words.clone(), what: What::Page(0), twice: false };
        let at = self.pages.len();
        self.row(Mark::Icon(icon), words, What::Page(at), false);
        self.pages.push([Row::Item(back), Row::Line].into_iter().chain(items.into_iter().map(Row::Item)).collect());
    }
    fn item(&self, icon: Icon, k: &'static str, d: Do, twice: bool) -> Item {
        Item { mark: Mark::Icon(icon), words: self.tr.get(k).to_string(), what: What::Do(d), twice }
    }
}

/// Windows' shell itself, or a host of many apps: ending it would take more
/// than the one app away.
fn shared(program: &str) -> bool {
    let name = program.rsplit(['\\', '/']).next().unwrap_or(program);
    program.is_empty() || ["explorer.exe", "ApplicationFrameHost.exe"].iter().any(|n| name.eq_ignore_ascii_case(n))
}

fn is_file(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() > 3 && b[1] == b':' && b[0].is_ascii_alphabetic() || s.starts_with(r"\\")
}

fn pages(of: &MenuOf, jumps: &[Group], cfg: &Config, facts: MenuFacts, tr: Tr) -> Vec<Page> {
    let mut m = Make { tr, pages: vec![Vec::new()] };
    match of {
        MenuOf::App(app) => app_rows(&mut m, app, jumps),
        MenuOf::Listed(a, pinned) => {
            m.add(Icon::Out, "menu.open", Do::Open(a.target.clone()));
            if a.kind == Kind::App {
                // Store apps never run with more rights.
                if !a.target.contains('!') {
                    m.add(Icon::Shield, "menu.admin", Do::Admin(a.target.clone()));
                }
                m.add(if *pinned { Icon::Unpin } else { Icon::Pin }, if *pinned { "dock.unpin" } else { "dock.pin" }, Do::Pin);
                m.line();
                m.open(Icon::Apps, "menu.apps", "ms-settings:appsfeatures");
            } else if matches!(a.kind, Kind::File | Kind::Folder) && is_file(&a.target) {
                m.add(Icon::Folder, "menu.reveal", Do::Reveal(a.target.clone()));
            }
        }
        MenuOf::Start => {
            // In the order of Windows' own, opened with Win+X.
            m.open(Icon::Apps, "menu.apps", "ms-settings:appsfeatures");
            if facts.battery {
                m.open(Icon::Sliders, "menu.mobility", "mblctr.exe");
            }
            m.open(Icon::Bolt, "menu.power", "ms-settings:powersleep");
            m.open(Icon::Note, "menu.events", "eventvwr.msc");
            m.open(Icon::Info, "menu.system", "ms-settings:about");
            m.open(Icon::Chip, "menu.devices", "devmgmt.msc");
            m.open(Icon::Wifi, "menu.net", "ms-settings:network");
            m.open(Icon::Disk, "menu.disks", "diskmgmt.msc");
            m.open(Icon::Desktop, "menu.computer", "compmgmt.msc");
            m.add(Icon::Terminal, "menu.terminal", Do::Terminal(false));
            m.add(Icon::Shield, "menu.terminal-admin", Do::Terminal(true));
            m.line();
            m.open(Icon::System, "menu.tasks", "taskmgr.exe");
            m.open(Icon::Settings, "menu.settings", "ms-settings:");
            m.open(Icon::Folder, "menu.explorer", "explorer.exe");
            m.add(Icon::Search, "dock.search", Do::Search);
            m.add(Icon::Out, "menu.run", Do::Run);
            m.line();
            let leave = |l: Leave, twice| m.item(l.icon(), l.key(), Do::Leave(l), twice);
            let ways = vec![
                m.item(Icon::Exit, "menu.sign-out", Do::SignOut, true),
                leave(Leave::Lock, false),
                leave(Leave::Sleep, false),
                leave(Leave::Off, true),
                leave(Leave::Restart, true),
            ];
            m.page(Icon::Power, "menu.leave", ways);
            m.add(Icon::Desktop, "dock.desktop", Do::Desktop);
        }
        MenuOf::Search => {
            m.add(Icon::Search, "dock.search", Do::Search);
            m.open(Icon::Settings, "menu.search-settings", "ms-settings:search");
        }
        MenuOf::Desktop => {
            m.add(Icon::Desktop, "dock.desktop", Do::Desktop);
            arrange(&mut m);
            m.line();
            m.open(Icon::Palette, "menu.personal", "ms-settings:personalization");
            m.open(Icon::Sun, "menu.display", "ms-settings:display");
        }
        MenuOf::Weather => {
            m.add(Icon::Cloud, "menu.weather", Do::Weather);
            m.add(Icon::Reset, "menu.refresh", Do::Refresh);
            m.add(Icon::Place, "menu.place", Do::Place);
        }
        MenuOf::Quick => {
            m.add(Icon::Sliders, "dock.quick", Do::Quick);
            m.line();
            m.open(Icon::Controls, "menu.mixer", "ms-settings:apps-volume");
            m.open(Icon::Speaker, "menu.sound", "ms-settings:sound");
            m.open(Icon::Wifi, "menu.net-settings", "ms-settings:network");
            m.open(Icon::Headset, "menu.bluetooth", "ms-settings:bluetooth");
            m.open(Icon::Bolt, "menu.power", "ms-settings:powersleep");
            m.open(Icon::Sun, "menu.display", "ms-settings:display");
        }
        MenuOf::Clock => {
            m.add(Icon::Calendar, "dock.notices", Do::Notices);
            m.line();
            m.open(Icon::Timers, "menu.date", "ms-settings:dateandtime");
            m.open(Icon::Bell, "menu.notify", "ms-settings:notifications");
        }
        MenuOf::Dock => {
            // Hidden, it has no other way back while its icon is away too.
            if !facts.island {
                m.add(Icon::Pill, "tray.resume", Do::Pause);
                m.line();
            }
            m.open(Icon::System, "menu.tasks", "taskmgr.exe");
            m.add(Icon::Desktop, "dock.desktop", Do::Desktop);
            arrange(&mut m);
            m.line();
            let edges = [(DockEdge::Bottom, "dock.bottom"), (DockEdge::Left, "dock.left"), (DockEdge::Right, "dock.right")].map(|(e, k)| Item {
                mark: Mark::Tick(cfg.dock.edge == e),
                words: tr.get(k).to_string(),
                what: What::Do(Do::Edge(e)),
                twice: false,
            });
            m.page(Icon::Bar, "menu.edge", edges.into());
            themes(&mut m, cfg);
            m.tick("dock.auto", cfg.dock.auto_hide, Switch::AutoHide);
            m.tick("dock.magnify", cfg.dock.magnify, Switch::Magnify);
            m.tick("dock.previews", cfg.dock.previews, Switch::Previews);
            m.line();
            if cfg.dock.hide_taskbar {
                m.add(Icon::Reset, "dock.restore", Do::Taskbar);
            }
            m.open(Icon::Bar, "menu.taskbar", "ms-settings:taskbar");
        }
        MenuOf::Corner(icons) => {
            for i in icons {
                m.row(i.logo.map_or(Mark::Icon(Icon::App), Mark::Own), i.name.clone(), What::Do(Do::Icon(i.id)), false);
            }
            m.line();
            m.open(Icon::Settings, "menu.corner", "ms-settings:taskbar");
        }
        MenuOf::Tray => {
            if facts.island {
                m.add(Icon::Pill, "tray.open", Do::Island);
            }
            m.add(if facts.island { Icon::Up } else { Icon::Down }, if facts.island { "tray.pause" } else { "tray.resume" }, Do::Pause);
            m.line();
            themes(&mut m, cfg);
            m.add(Icon::Settings, "tray.settings", Do::Settings);
            m.line();
            m.add(Icon::Exit, "tray.quit", Do::Quit);
        }
    }
    if !matches!(of, MenuOf::App(_) | MenuOf::Listed(..) | MenuOf::Tray | MenuOf::Corner(_)) {
        if *of != MenuOf::Dock {
            m.line();
        }
        m.add(Icon::Settings, "dock.settings", Do::Settings);
        if *of == MenuOf::Dock {
            // While Windows' taskbar is away, so is our icon next to the clock.
            m.add(Icon::Exit, "menu.quit", Do::Quit);
        }
    }
    m.pages
}

/// Every theme, with its colours; the menu stays and takes the chosen one on.
fn themes(m: &mut Make, cfg: &Config) {
    let all = ThemeId::ALL
        .into_iter()
        .map(|id| {
            let t = resolve(&Appearance { theme: id, accent: AccentSource::Theme, ..cfg.appearance.clone() }, &Found::default());
            // Glass is as dark as what is behind it: a middle grey stands in.
            let bed = if t.backdrop == Backdrop::Liquid { Rgba::rgb(0x7C838C) } else { t.tint.alpha(1.0) };
            Item { mark: Mark::Theme(bed, t.accent, cfg.appearance.theme == id), words: m.tr.get(id.key()).to_string(), what: What::Do(Do::Theme(id)), twice: false }
        })
        .collect();
    m.page(Icon::Palette, "ctl.theme", all);
}

fn arrange(m: &mut Make) {
    let ways = [
        (Icon::Cascade, "menu.cascade", Arrange::Cascade),
        (Icon::Columns, "menu.side", Arrange::SideBySide),
        (Icon::Halves, "menu.stacked", Arrange::Stacked),
        (Icon::Down, "menu.all-down", Arrange::AllDown),
        (Icon::Up, "menu.all-back", Arrange::AllBack),
    ]
    .map(|(i, k, a)| m.item(i, k, Do::Arrange(a), false));
    m.page(Icon::Cascade, "menu.arrange", ways.into());
}

fn app_rows(m: &mut Make, app: &App, jumps: &[Group]) {
    for (g, group) in jumps.iter().enumerate() {
        let title = match &group.title {
            Title::Pinned => m.tr.get("start.pinned").to_string(),
            Title::Recent => m.tr.get("menu.recent").to_string(),
            Title::Frequent => m.tr.get("menu.frequent").to_string(),
            Title::Tasks => m.tr.get("menu.jump-tasks").to_string(),
            Title::Own(t) => t.clone(),
        };
        m.pages[0].push(Row::Head(title));
        for (i, t) in group.things.iter().enumerate() {
            m.row(Mark::Jump(g, i), t.name.clone(), What::Do(Do::Jump(g, i)), false);
        }
    }
    m.line();
    let program = app.windows.first().map(|w| w.program.as_str()).filter(|p| !p.is_empty()).unwrap_or(&app.icon_of);
    if let Some(target) = app.launch_target() {
        // A window's title says what is open in it, not what opens anew.
        let name = if app.shortcut.is_some() || !app.key.starts_with("window:") && app.windows.first().is_none_or(|w| w.title != app.name) {
            app.name.clone()
        } else {
            m.tr.get("dock.new").to_string()
        };
        m.row(Mark::App, name, What::Do(Do::Open(target.into())), false);
        if is_file(program) && !shared(program) {
            m.add(Icon::Shield, "menu.admin", Do::Admin(if target.contains('!') { program } else { target }.into()));
        }
    }
    if is_file(program) && !shared(program) {
        m.add(Icon::Folder, "menu.reveal", Do::Reveal(program.into()));
    }
    if app.launch_target().is_some() {
        m.add(if app.pinned { Icon::Unpin } else { Icon::Pin }, if app.pinned { "dock.unpin" } else { "dock.pin" }, Do::Pin);
    }
    let n = app.windows.len();
    if n == 0 {
        return;
    }
    m.line();
    if n > 1 {
        let all = app.windows.iter().map(|w| Item { mark: Mark::App, words: w.title.clone(), what: What::Do(Do::Focus(w.id)), twice: false }).collect();
        m.page(Icon::Apps, "menu.windows", all);
    }
    m.add(Icon::Close, if n > 1 { "menu.close-all" } else { "dock.close" }, Do::CloseAll);
    if app.windows.iter().all(|w| !shared(&w.program)) {
        let end = m.item(Icon::Power, "menu.end", Do::End, true);
        m.pages[0].push(Row::Item(end));
    }
}

/// What a key or a click asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum MenuEffect {
    Do(Do),
    Close,
}

pub struct MenuFrame {
    pub scene: Scene,
    pub body: RectF,
    pub radius: f32,
    /// As in `DockFrame`.
    pub pane: usize,
}

pub struct Menu {
    ease: Eases,
    of: MenuOf,
    pages: Vec<Page>,
    at: usize,
    /// It grows up from its foot, or down from its head.
    up: bool,
    /// As high as it may get, in units.
    most: f32,
    down_to: f32,
    pointer: Option<(f32, f32)>,
    /// The row under the pointer, or that the keys have chosen.
    lit: Option<usize>,
    pressed: Option<usize>,
    /// Asked once already.
    sure: Option<usize>,
    /// Where the lit row is, from the first one's top.
    bed: f32,
    hits: Vec<(RectF, usize)>,
    come: Spring,
    /// A page comes from the side it lies on.
    slide: Spring,
    /// The app's own picture, and those of what it lists.
    pub logo: Option<Logo>,
    pub pictures: HashMap<(usize, usize), Logo>,
}

impl Default for Menu {
    fn default() -> Self {
        Self {
            ease: Eases::default(),
            of: MenuOf::Dock,
            pages: vec![Vec::new()],
            at: 0,
            up: true,
            most: 700.0,
            down_to: 0.0,
            pointer: None,
            lit: None,
            pressed: None,
            sure: None,
            bed: 0.0,
            hits: Vec::new(),
            come: Spring::at(1.0),
            slide: Spring::at(0.0),
            logo: None,
            pictures: HashMap::new(),
        }
    }
}

fn high(page: &[Row]) -> f32 {
    page.iter().map(Row::high).sum::<f32>() + 2.0 * PAD
}

impl Menu {
    /// Opens on `of`; `room` says how high it may get when it grows up from
    /// its foot (`true`) or down from its head.
    pub fn open(&mut self, of: MenuOf, cfg: &Config, facts: MenuFacts, tr: Tr) {
        let pages = pages(&of, &[], cfg, facts, tr);
        *self = Self { of, pages, come: Spring::at(0.0), ..Default::default() };
        self.come.target = 1.0;
    }

    /// As high as it may get, and which way it grows.
    pub fn room(&mut self, most: f32, up: bool) {
        (self.most, self.up) = (most, up);
        self.down_to = if up { f32::MAX } else { 0.0 };
    }

    pub fn of(&self) -> &MenuOf {
        &self.of
    }

    /// The programs' icons are others now; it says so if it shows them.
    pub fn icons(&mut self, now: Vec<CornerIcon>) -> bool {
        let shows = matches!(self.of, MenuOf::Corner(_));
        if shows {
            self.of = MenuOf::Corner(now);
        }
        shows
    }

    /// The app's list has come, or a switch was thrown. What is below stays
    /// where it is under the pointer.
    pub fn refill(&mut self, jumps: &[Group], cfg: &Config, facts: MenuFacts, tr: Tr) {
        let before = self.pages[0].len();
        self.pages = pages(&self.of, jumps, cfg, facts, tr);
        self.at = self.at.min(self.pages.len() - 1);
        let more = self.pages[0].len().saturating_sub(before);
        if self.at == 0 && more > 0 {
            for i in [&mut self.lit, &mut self.sure, &mut self.pressed].into_iter().flatten() {
                *i += more;
            }
            if self.up {
                self.down_to = f32::MAX;
            }
        }
    }

    pub fn canvas(&self) -> (f32, f32) {
        (WIDTH + 2.0 * ROOM, self.most + 2.0 * ROOM)
    }

    /// As high as the first page is, in units.
    pub fn high(&self) -> f32 {
        high(&self.pages[0])
    }

    /// For Windows' own kind of menu, should this one fail to come up: words
    /// and what they do; none for a line.
    pub fn plain(&self) -> Vec<(String, Option<Do>)> {
        self.pages[0]
            .iter()
            .filter_map(|r| match r {
                Row::Line => Some((String::new(), None)),
                Row::Item(Item { words, what: What::Do(d), .. }) => Some((words.clone(), Some(d.clone()))),
                _ => None,
            })
            .collect()
    }

    pub fn step(&mut self, dt: f32, cfg: &Config, moving: bool) -> bool {
        let on = moving && cfg.motion.enabled;
        if !on {
            self.come.jump(1.0);
            self.slide.jump(0.0);
        }
        let feel = Feel::new(cfg.motion.speed * 1.3, 0.0);
        let mut busy = self.come.run(dt, feel, 0.003);
        busy |= self.slide.run(dt, feel, 0.1);
        busy |= self.ease.step(dt, feel, on);
        busy
    }

    pub fn restless(&self) -> bool {
        self.ease.restless()
    }

    fn go(&mut self, page: usize) {
        self.slide.value = if page > self.at { 34.0 } else { -34.0 };
        self.slide.target = 0.0;
        self.at = page;
        self.down_to = 0.0;
        (self.lit, self.sure, self.pressed) = (None, None, None);
    }

    pub fn frame(&mut self, t: &Theme, tr: Tr) -> MenuFrame {
        let goal = high(&self.pages[self.at]).min(self.most);
        let h = self.ease.from(key("menu-high"), goal * 0.84, goal).clamp(2.0 * PAD, self.most);
        let foot = ROOM + self.most;
        let body = RectF::new(ROOM, if self.up { foot - h } else { ROOM }, WIDTH, h);
        let liquid = t.backdrop == Backdrop::Liquid;
        let radius = if liquid { 22.0 } else { (t.radius * 0.6).clamp(8.0, 20.0) };
        let round = (radius - PAD * 0.6).max(4.0);
        let (mut s, mut top) = (Scene::default(), Scene::default());
        s.body(body, radius, t, 20.0);
        if liquid {
            // Full of small words, like the Start menu.
            s.fill(body, radius, t.tint.alpha(if t.is_light() { 0.34 } else { 0.3 }));
        }
        let pane = s.cmds.len();
        self.hits.clear();

        let come = self.come.value.clamp(0.0, 1.0);
        let all = high(&self.pages[self.at]);
        let over = (all - goal).max(0.0);
        self.down_to = self.down_to.clamp(0.0, over);
        let down = self.ease.to(key(("menu-down", self.at)), self.down_to);
        // Rows hold on to the edge it grows from.
        let head = if self.up { foot - goal } else { ROOM } + PAD - down;
        let shift = self.slide.value;
        let seen = 1.0 - (shift.abs() / 34.0).min(1.0) * 0.8;
        let window = body.inset(1.0);
        top.push(window, radius, come * seen);

        // The bed under the chosen one glides from row to row.
        let mut y = head;
        let mut places = Vec::with_capacity(self.pages[self.at].len());
        for r in &self.pages[self.at] {
            places.push(RectF::new(body.x + PAD, y, body.w - 2.0 * PAD, r.high()));
            y += r.high();
        }
        let row = |i: usize| self.pages[self.at].get(i).and_then(Row::item);
        let lit = self.lit.filter(|i| row(*i).is_some());
        let glow = self.ease.glow(key(("menu-lit", self.at)), lit.is_some()).clamp(0.0, 1.0);
        // It stays where it was last while it goes out.
        if let Some(i) = lit {
            self.bed = places[i].y - head;
        }
        let at = if glow > 0.01 { self.ease.to(key(("menu-bed", self.at)), self.bed) } else { 0.0 };
        if glow > 0.01 {
            let warn = self.ease.glow(key("menu-warn"), lit.is_some_and(|i| row(i).is_some_and(|x| x.twice))).clamp(0.0, 1.0);
            let bed = RectF::new(body.x + PAD, head + at, body.w - 2.0 * PAD, ROW);
            top.fill(bed, round, t.ink.fade(0.11).mix(DANGER, warn).fade(glow));
            if liquid {
                top.rim(bed, round, 0.8 * glow);
            }
        }

        for (i, r) in self.pages[self.at].iter().enumerate() {
            let p = places[i];
            if p.bottom() < body.y || p.y > body.bottom() {
                continue;
            }
            // Those further from the button follow a moment later.
            let far = if self.up { (foot - p.bottom()) / self.most } else { (p.y - ROOM) / self.most };
            let late = (1.0 - come) * (8.0 + 26.0 * far.clamp(0.0, 1.0)) * if self.up { 1.0 } else { -1.0 };
            let p = p.offset(shift, late);
            match r {
                Row::Line => top.fill(RectF::new(p.x + 8.0, p.cy() - 0.5, p.w - 16.0, 1.0), 0.5, t.ink.fade(0.12)),
                Row::Head(words) => top.text(words.clone(), RectF::new(p.x + 11.0, p.y + 3.0, p.w - 22.0, p.h - 5.0), TextStyle::new(11.5, 700), t.dim()),
                Row::Item(x) => {
                    let from = top.cmds.len();
                    self.item(&mut top, p, i, x, t, tr, round);
                    let sink = self.ease.glow(key(("menu-sink", self.at, i)), self.pressed == Some(i) && self.lit == Some(i)).clamp(0.0, 1.0);
                    top.zoom(from, 1.0 - 0.03 * sink, p.cx(), p.cy());
                    let y = places[i].y.max(body.y);
                    let hit = RectF { y, h: (places[i].bottom().min(body.bottom()) - y).max(0.0), ..places[i] };
                    self.hits.push((hit, i));
                }
            }
        }
        top.pop();
        if over > 0.0 {
            let long = (body.h * body.h / all).max(24.0) - 2.0 * radius.min(12.0);
            let y = body.y + radius.min(12.0) + (body.h - long - 2.0 * radius.min(12.0)) * (down / over).clamp(0.0, 1.0);
            top.fill(RectF::new(body.right() - 5.5, y, 3.0, long.max(12.0)), 1.5, t.ink.fade(0.28));
        }
        s.cmds.append(&mut top.cmds);
        MenuFrame { scene: s, body, radius, pane }
    }

    #[allow(clippy::too_many_arguments)]
    fn item(&self, s: &mut Scene, p: RectF, i: usize, x: &Item, t: &Theme, tr: Tr, round: f32) {
        let armed = self.ease.glow(key(("menu-sure", self.at, i)), self.sure == Some(i)).clamp(0.0, 1.0);
        if armed > 0.01 {
            s.fill(p, round, DANGER.fade(armed));
        }
        let heat = self.ease.glow(key(("menu-heat", self.at, i)), self.lit == Some(i)).clamp(0.0, 1.0);
        // Red words, and white ones on red.
        let ink = if x.twice { t.warn().mix(Rgba::WHITE, armed.max(heat)) } else { t.ink };
        // Back leans the way it goes; the others grow a little.
        let back = matches!(x.what, What::Page(0));
        let sign = RectF::new(p.x + 10.0 - if back { 2.5 * heat } else { 0.0 }, p.cy() - 10.0, 20.0, 20.0);
        let from = s.cmds.len();
        let picture = |s: &mut Scene, l: &Logo| s.image(l.id, sign, if l.full { 4.5 } else { 0.0 });
        match &x.mark {
            Mark::Icon(icon) => eager(*icon, sign, 17.0, if x.twice { ink } else { t.ink.fade(0.82).mix(t.accent, heat * 0.9) }, heat, s),
            Mark::App => match &self.logo {
                Some(l) => picture(s, l),
                None => s.icon(Icon::App, sign, 17.0, t.dim()),
            },
            Mark::Own(l) => s.image(l.id, sign.centered(18.0, 18.0), 0.0),
            Mark::Jump(g, n) => match self.pictures.get(&(*g, *n)) {
                Some(l) => picture(s, l),
                None => s.icon(Icon::Note, sign, 16.0, t.faint()),
            },
            Mark::Tick(on) => {
                let k = self.ease.to(key(("menu-tick", self.at, i)), f32::from(*on)).clamp(0.0, 1.0);
                let b = sign.centered(18.0, 18.0);
                s.fill(b, 6.0, t.accent.fade(k));
                s.stroke(b, 6.0, 1.3, t.ink.fade(0.34 * (1.0 - k)));
                // A pen draws the tick.
                s.icon_drawn(Icon::Check, b, 13.0, t.on_accent(), smooth(k * 1.4 - 0.4));
            }
            Mark::Theme(bed, dot, on) => {
                // The island as it would be, very small.
                let k = self.ease.to(key(("menu-tick", self.at, i)), f32::from(*on)).clamp(0.0, 1.0);
                let b = sign.centered(24.0, 13.0);
                s.fill(b, 6.5, *bed);
                s.stroke(b, 6.5, 1.0, t.ink.fade(0.3));
                s.circle(b.right() - 6.5, b.cy(), 2.4, *dot);
                if k > 0.02 {
                    s.stroke(b.inset(-2.5), 9.0, 1.6, t.accent.fade(k));
                }
            }
        }
        if !back {
            s.zoom(from, 1.0 + 0.08 * heat, sign.cx(), sign.cy());
        }
        let further = matches!(x.what, What::Page(n) if n > 0);
        let words = RectF::new(p.x + 41.0, p.y, p.w - 30.0 - if further { 36.0 } else { 20.0 }, p.h);
        let style = TextStyle::new(13.0, if back || x.mark == Mark::App { 600 } else { 500 });
        s.text(if self.sure == Some(i) { tr.get("start.sure").to_string() } else { x.words.clone() }, words, style, ink);
        if further {
            s.icon(Icon::Right, RectF::new(p.right() - 26.0 + 2.5 * heat, p.y, 16.0, p.h), 13.0, t.dim().mix(t.accent, heat));
        }
    }

    // ---- The pointer and the keys ---------------------------------------

    fn spot(&self, x: f32, y: f32) -> Option<usize> {
        self.hits.iter().find(|(r, _)| r.contains(x, y)).map(|(_, i)| *i)
    }

    pub fn pointer_moved(&mut self, x: f32, y: f32) {
        // The same place again is no wish: the keys may have moved on.
        if self.pointer != Some((x, y)) {
            self.pointer = Some((x, y));
            self.lit = self.spot(x, y);
        }
    }

    pub fn pointer_left(&mut self) {
        (self.pointer, self.pressed, self.lit) = (None, None, None);
    }

    pub fn press(&mut self, x: f32, y: f32) {
        self.pressed = self.spot(x, y);
    }

    pub fn release(&mut self, x: f32, y: f32) -> Option<MenuEffect> {
        let i = self.pressed.take().filter(|p| self.spot(x, y) == Some(*p))?;
        self.choose(i)
    }

    /// The right button chooses too, as in Windows' own menus. On a program's
    /// icon it is for the program's own menu.
    pub fn context(&mut self, x: f32, y: f32) -> Option<MenuEffect> {
        let i = self.spot(x, y)?;
        match self.pages[self.at].get(i)?.item()?.what {
            What::Do(Do::Icon(id)) => Some(MenuEffect::Do(Do::IconMenu(id))),
            _ => self.choose(i),
        }
    }

    fn choose(&mut self, i: usize) -> Option<MenuEffect> {
        let x = self.pages[self.at].get(i)?.item()?;
        if x.twice && self.sure != Some(i) {
            self.sure = Some(i);
            return None;
        }
        match x.what.clone() {
            What::Page(n) => {
                self.go(n);
                None
            }
            What::Do(d) => {
                self.sure = None;
                Some(MenuEffect::Do(d))
            }
        }
    }

    pub fn wheel(&mut self, up: bool) {
        self.down_to += if up { -STEP } else { STEP };
        self.lit = None;
    }

    pub fn key(&mut self, k: Key) -> Option<MenuEffect> {
        let page = &self.pages[self.at];
        let items: Vec<usize> = (0..page.len()).filter(|i| page[*i].item().is_some()).collect();
        let now = self.lit.and_then(|l| items.iter().position(|i| *i == l));
        let n = items.len();
        let go = |i: usize| items.get(i).copied();
        self.lit = match (k, now) {
            _ if n == 0 => None,
            (Key::Down | Key::Next, i) => go(i.map_or(0, |i| (i + 1) % n)),
            (Key::Up | Key::Previous, i) => go(i.map_or(n - 1, |i| (i + n - 1) % n)),
            (Key::Home, _) => go(0),
            (Key::End, _) => go(n - 1),
            _ => self.lit,
        };
        if matches!(k, Key::Down | Key::Next | Key::Up | Key::Previous | Key::Home | Key::End) {
            self.sure = None;
            self.show_lit();
            return None;
        }
        let further = self.lit.and_then(|i| page[i].item()).is_some_and(|x| matches!(x.what, What::Page(n) if n > 0));
        match k {
            Key::Enter | Key::Space => self.lit.and_then(|i| self.choose(i)),
            Key::Right if further => self.lit.and_then(|i| self.choose(i)),
            Key::Left | Key::Backspace | Key::Escape if self.at > 0 => {
                self.go(0);
                None
            }
            Key::Escape => Some(MenuEffect::Close),
            _ => None,
        }
    }

    /// The chosen row is scrolled to.
    fn show_lit(&mut self) {
        let Some(i) = self.lit else { return };
        let page = &self.pages[self.at];
        let y: f32 = page[..i].iter().map(Row::high).sum();
        let room = high(page).min(self.most) - 2.0 * PAD;
        self.down_to = self.down_to.min(y).max(y + page[i].high() - room);
    }

    pub fn over_button(&self) -> bool {
        self.pointer.is_some_and(|(x, y)| self.spot(x, y).is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hdx_core::dock::Window;
    use hdx_core::i18n::Lang;
    use hdx_core::jumps::{How, Thing};
    use hdx_core::theme::{Found, resolve};

    fn tr() -> Tr {
        Tr::new(Lang::En, "")
    }

    fn win(id: u64, program: &str) -> Window {
        Window { id, title: format!("Page {id}"), program: program.into(), ..Default::default() }
    }

    fn app(program: &str, n: u64) -> App {
        App { key: program.to_lowercase(), name: "Notes".into(), shortcut: None, icon_of: program.into(), windows: (1..=n).map(|i| win(i, program)).collect(), pinned: false }
    }

    fn does(m: &Menu) -> Vec<Do> {
        m.pages
            .iter()
            .flatten()
            .filter_map(Row::item)
            .filter_map(|x| match &x.what {
                What::Do(d) => Some(d.clone()),
                What::Page(_) => None,
            })
            .collect()
    }

    fn opened(of: MenuOf) -> Menu {
        let mut m = Menu::default();
        m.open(of, &Config::default(), MenuFacts { battery: true, island: true }, tr());
        m.room(680.0, true);
        drawn(&mut m);
        m
    }

    fn drawn(m: &mut Menu) -> MenuFrame {
        let c = Config::default();
        let t = resolve(&c.appearance, &Found::default());
        for _ in 0..200 {
            m.frame(&t, tr());
            m.step(1.0 / 60.0, &c, true);
        }
        m.frame(&t, tr())
    }

    #[test]
    fn the_icon_next_to_the_clock_has_the_island_the_themes_and_the_way_out() {
        let m = opened(MenuOf::Tray);
        let all = does(&m);
        for d in [Do::Island, Do::Pause, Do::Settings, Do::Quit] {
            assert_eq!(all.iter().filter(|x| **x == d).count(), 1, "{d:?}");
        }
        assert_eq!(all.iter().filter(|x| matches!(x, Do::Theme(_))).count(), ThemeId::ALL.len());
        assert!(Do::Theme(ThemeId::Rose).stays(), "one after the other can be tried");
        let chosen = m.pages.iter().flatten().filter_map(Row::item).filter(|x| matches!(x.mark, Mark::Theme(_, _, true))).count();
        assert_eq!(chosen, 1);
        // An island that was put away can't be opened, only be brought back.
        let mut m = Menu::default();
        m.open(MenuOf::Tray, &Config::default(), MenuFacts::default(), tr());
        assert!(!does(&m).contains(&Do::Island) && does(&m).contains(&Do::Pause));
    }

    #[test]
    fn the_dock_brings_back_an_island_that_was_put_away() {
        assert!(!does(&opened(MenuOf::Dock)).contains(&Do::Pause), "it is there");
        let mut m = Menu::default();
        m.open(MenuOf::Dock, &Config::default(), MenuFacts::default(), tr());
        assert_eq!(does(&m).first(), Some(&Do::Pause));
    }

    #[test]
    fn other_programs_icons_take_clicks_and_have_menus_of_their_own() {
        let id = Id::Window(5, 1);
        let mut m = opened(MenuOf::Corner(vec![CornerIcon { id, name: "Sohbet".into(), logo: None, out: false }]));
        let (r, _) = m.hits[0];
        m.pointer_moved(r.cx(), r.cy());
        m.press(r.cx(), r.cy());
        assert_eq!(m.release(r.cx(), r.cy()), Some(MenuEffect::Do(Do::Icon(id))));
        assert_eq!(m.context(r.cx(), r.cy()), Some(MenuEffect::Do(Do::IconMenu(id))));
        assert!(Do::Icon(id).stays() && Do::IconMenu(id).stays(), "some want a double click");
        assert!(m.icons(Vec::new()) && !opened(MenuOf::Dock).icons(Vec::new()));
        // The dock's own menu has the way out.
        assert!(does(&opened(MenuOf::Dock)).contains(&Do::Quit));
    }

    fn all() -> Vec<MenuOf> {
        let a = Answer { kind: Kind::App, name: "Notes".into(), detail: String::new(), target: r"shell:AppsFolder\{X}\notes.exe".into() };
        vec![
            MenuOf::Dock,
            MenuOf::Start,
            MenuOf::Search,
            MenuOf::Desktop,
            MenuOf::Weather,
            MenuOf::Quick,
            MenuOf::Clock,
            MenuOf::App(app(r"C:\a\notes.exe", 3)),
            MenuOf::Listed(a, false),
            MenuOf::Tray,
        ]
    }

    #[test]
    fn every_word_is_there_in_both_languages_and_fits() {
        for lang in [Lang::En, Lang::Tr] {
            for of in all() {
                let mut m = Menu::default();
                m.open(of.clone(), &Config::default(), MenuFacts { battery: true, island: true }, Tr::new(lang, ""));
                for row in m.pages.iter().flatten() {
                    let (Row::Head(w) | Row::Item(Item { words: w, .. })) = row else { continue };
                    assert!(!w.is_empty() && !w.starts_with("menu.") && !w.starts_with("dock.") && !w.starts_with("start."), "{of:?}: {w}");
                    assert!(w.chars().count() <= 34, "{w} is too long");
                }
            }
        }
    }

    #[test]
    fn a_page_opens_and_its_first_row_goes_back() {
        let mut m = opened(MenuOf::Start);
        let i = m.pages[0].iter().position(|r| r.item().is_some_and(|x| x.what == What::Page(1))).unwrap();
        assert_eq!(m.choose(i), None);
        assert_eq!(m.at, 1);
        drawn(&mut m);
        assert_eq!(m.key(Key::Escape), None);
        assert_eq!(m.at, 0, "one step back, not away");
        assert_eq!(m.key(Key::Escape), Some(MenuEffect::Close));
        for p in &m.pages[1..] {
            assert_eq!(p[0].item().unwrap().what, What::Page(0));
        }
    }

    #[test]
    fn what_could_lose_work_is_asked_for_twice() {
        let mut m = opened(MenuOf::App(app(r"C:\a\notes.exe", 1)));
        let i = m.pages[0].iter().position(|r| r.item().is_some_and(|x| x.what == What::Do(Do::End))).unwrap();
        assert_eq!(m.choose(i), None);
        assert_eq!(m.choose(i), Some(MenuEffect::Do(Do::End)));
        for d in [Do::SignOut, Do::Leave(Leave::Off), Do::Leave(Leave::Restart)] {
            let m = opened(MenuOf::Start);
            assert!(m.pages.iter().flatten().filter_map(Row::item).any(|x| x.what == What::Do(d.clone()) && x.twice), "{d:?}");
        }
    }

    #[test]
    fn explorer_and_hosts_of_many_apps_are_never_ended() {
        for p in [r"C:\Windows\explorer.exe", r"C:\Windows\System32\ApplicationFrameHost.exe", ""] {
            let m = opened(MenuOf::App(app(p, 2)));
            assert!(!does(&m).contains(&Do::End), "{p}");
            assert!(does(&m).contains(&Do::CloseAll), "{p}");
        }
        assert!(!does(&opened(MenuOf::App(app(r"C:\a\notes.exe", 0)))).contains(&Do::CloseAll));
    }

    #[test]
    fn the_apps_list_comes_above_and_the_chosen_row_stays() {
        let mut m = opened(MenuOf::App(app(r"C:\a\notes.exe", 1)));
        let before = drawn(&mut m).body;
        let last = *m.hits.last().unwrap();
        m.pointer_moved(last.0.cx(), last.0.cy());
        let chosen = m.pages[0][m.lit.unwrap()].clone();
        let thing = |n: &str| Thing { name: n.into(), icon: None, file: None, item: None, how: How::Item(vec![]) };
        let jumps = [Group { title: Title::Recent, things: vec![thing("a.txt"), thing("b.txt")] }];
        m.refill(&jumps, &Config::default(), MenuFacts::default(), tr());
        let after = drawn(&mut m).body;
        assert!(after.h > before.h && (after.bottom() - before.bottom()).abs() < 0.01);
        assert_eq!(m.pages[0][m.lit.unwrap()], chosen);
        assert_eq!(m.hits.last().unwrap().0, last.0);
        assert!(does(&m).contains(&Do::Jump(0, 1)));
    }

    #[test]
    fn a_low_screen_scrolls_and_the_keys_reach_every_row() {
        let mut m = opened(MenuOf::Start);
        m.room(260.0, true);
        let f = drawn(&mut m);
        assert!(f.body.h <= 260.01 && f.body.bottom() <= m.canvas().1);
        let n = m.pages[0].iter().filter(|r| r.item().is_some()).count();
        for _ in 0..n {
            m.key(Key::Down);
            let f = drawn(&mut m);
            let (r, _) = *m.hits.iter().find(|(_, i)| Some(*i) == m.lit).expect("in sight");
            assert!(r.h > ROW - 1.0 && f.body.contains(r.cx(), r.cy()));
        }
    }

    #[test]
    fn it_stays_on_the_screen_and_clear_of_the_dock() {
        for (w, h, k) in [(1920, 1080, 1.25), (1366, 768, 1.0), (3840, 2160, 2.0)] {
            let s = RectI { left: 0, top: 0, right: w, bottom: h };
            let room = (ROOM * k).round() as i32;
            let dock = RectI { left: 100, top: h - 70, right: w - 100, bottom: h - 8 };
            for x in [100, w / 2, w - 140] {
                let item = RectI { left: x, top: h - 66, right: x + 40, bottom: h - 12 };
                let (c, most, up) = place(MenuAt::Dock(item, dock, DockEdge::Bottom), 500.0, s, k);
                assert!(up && c.bottom - room < dock.top && c.top + room >= 0 && most <= MOST);
                assert!(c.left + room >= 0 && c.right - room <= w, "{w}: {c:?}");
            }
            for (edge, dock) in
                [(DockEdge::Left, RectI { left: 8, top: 100, right: 70, bottom: h - 100 }), (DockEdge::Right, RectI { left: w - 70, top: 100, right: w - 8, bottom: h - 100 })]
            {
                for y in [100, h - 150] {
                    let (c, most, _) = place(MenuAt::Dock(RectI { left: dock.left, top: y, right: dock.right, bottom: y + 40 }, dock, edge), 500.0, s, k);
                    assert!(c.top + room >= 0 && c.bottom - room <= h && most >= LEAST.min((h - 40) as f32 / k) - 1.0);
                    assert!(c.left + room >= dock.right || c.right - room <= dock.left);
                }
            }
            for (x, y) in [(10, 10), (w - 4, h - 4), (w / 2, h / 2), (w / 2, h - 60)] {
                let (c, most, up) = place(MenuAt::Pointer(x, y), 200.0, s, k);
                let (top, foot, high) = (c.top + room, c.bottom - room, (200.0 * k) as i32);
                let body = if up { foot - high..foot } else { top..top + high };
                assert!(body.start >= 0 && body.end <= h && most >= 199.0, "{x},{y}: {body:?}");
                assert!(c.left + room >= 0 && c.right - room <= w);
            }
        }
    }

    #[test]
    fn switches_show_how_they_stand() {
        let mut c = Config::default();
        let ticks = |c: &Config| {
            let mut m = Menu::default();
            m.open(MenuOf::Dock, c, MenuFacts::default(), tr());
            m.pages.iter().flatten().filter_map(Row::item).filter(|x| x.mark == Mark::Tick(true)).count()
        };
        let before = ticks(&c);
        c.dock.auto_hide = !c.dock.auto_hide;
        assert_eq!(ticks(&c).abs_diff(before), 1);
        assert!(Do::Switch(Switch::AutoHide).stays() && !Do::Settings.stays());
    }
}
