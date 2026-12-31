//! The dock at the bottom of the screen: what it does and how it looks.
//! Like the island it touches no platform: the apps come in as a
//! `DockModel`, wishes go out as `DockEffect`s, the picture is a `Scene`.
//!
//! Its body is the island's (the same theme, glass and shadow); its buttons
//! grow under the pointer, a pill marks the app in front and dots the open
//! ones, and the name of the button under the pointer rises above it.

use std::collections::HashMap;

use hdx_animation::{Eases, Feel, key};
use hdx_core::band::{Goes, Progress};
use hdx_core::color::stands_out;
use hdx_core::config::{Config, DockEdge};
use hdx_core::corner::Id;
use hdx_core::dock::{App, Click, click, magnified};
use hdx_core::i18n::Tr;
use hdx_core::theme::{Backdrop, DANGER, Theme};
use hdx_core::{RectF, Rgba};
use hdx_renderer::lens::Bead;
use hdx_renderer::path::Shape;
use hdx_renderer::{Icon, Paint, Path, Scene, TextStyle};

use crate::cards::{Card, Cards};
use crate::menu::MenuOf;
use crate::model::{Battery, Logo, Model, Volume};
use crate::motion::{self, LIFE_MS, lerp};
use crate::panel::PanelKind;
use crate::view::sky_icon;

/// Keep the long edge visible on a wallpaper of the same colour, without
/// tinting the icons or changing the island and menus.
fn dock_panel(t: &Theme) -> Theme {
    let floor = match t.backdrop {
        Backdrop::Liquid => {
            if t.is_light() {
                0.54
            } else {
                0.48
            }
        }
        Backdrop::Solid => 1.0,
        Backdrop::Blur | Backdrop::Clear => 0.90,
    };
    let dense = |c: Rgba| c.alpha((f32::from(c.3) / 255.0).max(floor));
    Theme { tint: dense(t.tint), wash: t.wash.map(dense), border: t.border.max(if t.is_light() { 0.25 } else { 0.31 }), shadow: t.shadow.max(0.36), ..*t }
}

/// How much the button under the pointer grows.
const MOST: f32 = 0.55;
/// Room above the buttons for the name and for growing.
const ABOVE: f32 = 40.0;
/// Between the buttons and the body's edge.
const PAD: f32 = 5.0;
const SPACING: f32 = 6.0;
/// Between a name and the ends of its tag.
const TAG_PAD: f32 = 12.0;
/// How much the dock's own buttons grow: they stay on the body.
const OWN_MOST: f32 = 0.2;
/// The signs in the quick settings' button.
const SIGN: f32 = 17.0;
/// The room of a program's icon next to the clock, and the icon's own side.
const CELL: f32 = 23.0;
const CORNER: f32 = 16.0;
/// How long a started app's button bounces, in milliseconds.
const BOUNCE_MS: u64 = 1400;
/// Two clicks within this are a double click.
const TWICE_MS: u64 = 700;
/// Half of the time between one button's coming and the next one's.
const STEP_MS: u64 = 17;
/// An app that calls hops this often, once in so many milliseconds.
const CALLS: u64 = 3;
const CALL_MS: u64 = 2300;
const CALL: Rgba = Rgba::rgb(0xFF9F0A);
/// The tick on an app whose work is done stands so long.
const DONE_MS: u64 = 2600;
const DONE: Rgba = Rgba::rgb(0x2FB457);
/// A bar of unknown length goes there and back in so long, a step at a time.
const BUSY_MS: u64 = 1700;
const BUSY_STEP: u64 = 33;
/// The tab that stays when it is put down, and how far from the corner: the
/// scroll bar of a window that fills the screen ends there.
const TAB: (f32, f32) = (48.0, 20.0);
const TAB_IN: f32 = 26.0;
/// Farther than this a press becomes a move.
const DRAG: f32 = 6.0;

/// What the dock shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DockModel {
    pub apps: Vec<App>,
    /// Pictures in `Images`, by `App::icon_of`.
    pub images: HashMap<String, Logo>,
    /// The window in front.
    pub front: Option<u64>,
    /// All of them, last used first.
    pub recent: Vec<u64>,
    /// How large the windows are whose pictures there are.
    pub shapes: HashMap<u64, (f32, f32)>,
    /// A clock that never goes back, in milliseconds.
    pub now: u64,
    /// The end of the dock, where Windows' taskbar has its corner; `None`
    /// when it isn't wanted.
    pub status: Option<Status>,
    /// The programs' icons next to the clock, while Windows' taskbar is away.
    pub corner: Vec<CornerIcon>,
    /// Windows that call for attention, as they do on Windows' taskbar.
    pub calls: Vec<u64>,
    /// What programs say of a window's button.
    pub says: HashMap<u64, Says>,
    /// How long its edge of the screen is, in units; 0 where nobody asked.
    pub edge_long: f32,
    /// Put down with its last button: only a tab stays in the corner.
    pub lowered: bool,
}

/// How far a window's work has come, a download say, and a sign for its icon.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Says {
    pub progress: Option<Progress>,
    pub sign: Option<Logo>,
}

impl DockModel {
    /// Whether one of the app's windows calls.
    fn calls_from(&self, app: &App) -> bool {
        !self.calls.is_empty() && app.windows.iter().any(|w| self.calls.contains(&w.id) && Some(w.id) != self.front)
    }

    fn said<'a>(&'a self, app: &'a App) -> impl Iterator<Item = &'a Says> {
        app.windows.iter().filter_map(|w| self.says.get(&w.id))
    }

    /// Of several windows' work what went wrong is shown first, then what
    /// waits, then what has the most before it.
    fn progress(&self, app: &App) -> Option<Progress> {
        let first = |p: &Progress| match p.goes {
            Goes::Failed => 0,
            Goes::Paused => 1,
            Goes::On => 2,
            Goes::Busy => 3,
        };
        self.said(app).filter_map(|s| s.progress).min_by(|a, b| first(a).cmp(&first(b)).then(a.part.total_cmp(&b.part)))
    }
}

/// A program's icon next to the clock.
#[derive(Clone, Debug, PartialEq)]
pub struct CornerIcon {
    pub id: Id,
    pub name: String,
    pub logo: Option<Logo>,
    /// On the dock itself, as Windows' settings have it; the others are in the
    /// list behind the arrow.
    pub out: bool,
}

/// What the corner of Windows' taskbar would say.
#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    pub clock: String,
    pub date: String,
    pub weather: Option<(Icon, String, String)>,
    pub volume: Option<Volume>,
    pub online: bool,
    pub battery: Option<Battery>,
    /// Programs have told something since the clock was last clicked.
    pub news: bool,
}

impl Status {
    pub fn of(m: &Model, cfg: &Config, tr: Tr) -> Self {
        let d = m.moment.date;
        let month: String = tr.get(hdx_core::calendar::month_key(d.month)).chars().take(3).collect();
        let weather = m.weather.as_ref().map(|w| {
            let warm = hdx_core::weather::degrees(w.now, hdx_core::weather::fahrenheit(cfg.weather.unit, &w.country));
            let place = if w.place.is_empty() { tr.get("wx.here") } else { &w.place };
            (sky_icon(w.sky, w.is_day), warm, format!("{} · {place}", tr.get(w.words)))
        });
        Self {
            clock: m.moment.clock(cfg.general.clock_24h, false),
            date: if tr.is_turkish() { format!("{} {month}", d.day) } else { format!("{month} {}", d.day) },
            weather,
            volume: m.volume,
            online: m.online,
            battery: m.battery,
            news: false,
        }
    }

    /// The signs side by side: the net, the sound, the battery.
    fn signs(&self) -> usize {
        1 + usize::from(self.volume.is_some()) + usize::from(self.battery.is_some())
    }
}

/// What a click asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DockEffect {
    Click(Click),
    Reorder(usize, usize),
    /// Windows' Start.
    Start,
    /// The island's search.
    Search,
    /// Down out of the way, or up again.
    Lower,
    /// Windows' quick settings: sound, net, brightness.
    Quick,
    /// Windows' notifications and calendar.
    Notices,
    /// The island's Overview, where the weather is.
    Weather,
    /// This window is to close; it asks about unsaved work itself.
    Close(u64),
    /// The list of the programs' icons that aren't on the dock.
    Corner,
    /// One of those that are.
    Icon(Id),
}

/// One place in the row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    Start,
    Search,
    Line,
    App(usize),
    Weather,
    /// The arrow and the programs' icons.
    Corner,
    /// One of these icons, by its place in the model; it lies on `Corner`.
    Icon(usize),
    Quick,
    Clock,
    /// Puts the dock down, and brings it up again.
    Lower,
}

impl Slot {
    /// As wide as what it says; it doesn't grow under the pointer.
    fn wide(self) -> bool {
        matches!(self, Slot::Weather | Slot::Corner | Slot::Quick | Slot::Clock)
    }
    fn own(self) -> bool {
        matches!(self, Slot::Start | Slot::Search | Slot::Lower)
    }
}

/// What one frame of the dock is.
pub struct DockFrame {
    pub scene: Scene,
    /// Its canvas, in units.
    pub canvas: (f32, f32),
    /// The body, in the canvas.
    pub body: RectF,
    pub radius: f32,
    /// Its buttons of liquid glass, counted from the body's corner; only on
    /// a body of liquid glass.
    pub beads: Vec<Bead>,
    /// How many of the scene's commands are the pane itself. What comes
    /// after them lies on the glass, in front of the light on its rim.
    pub pane: usize,
    /// Windows whose live pictures go there, behind what is drawn; how much of
    /// them is to be seen; and all the room their cards take.
    pub cards: Vec<(u64, RectF)>,
    pub cards_seen: f32,
    pub cards_room: Option<RectF>,
    /// The pane the cards lie on, and its outline with the holes for the
    /// pictures: a glass of its own, where the theme is liquid glass.
    pub cards_glass: Option<(Shape, Path)>,
}

#[derive(Default)]
pub struct Dock {
    ease: Eases,
    pointer: Option<(f32, f32)>,
    down: Option<(f32, f32)>,
    grabbed: Option<usize>,
    hits: Vec<(RectF, Slot)>,
    cards: Cards,
    /// A menu is open: no names, no cards.
    pub quiet: bool,
    /// The look of the cards, where it isn't the dock's: they lie over
    /// another part of the desktop, and glass turns with what is behind it.
    pub cards_look: Option<Theme>,
    /// Islera's Start menu is open.
    pub start_open: bool,
    /// The app last started, and when; and those that call, since when.
    started: Option<(String, u64)>,
    called: Vec<(String, u64)>,
    /// How far each app's work had come in the last picture, and whether it
    /// still goes on; and those that are done, since when.
    bars: Vec<(u64, Progress, bool)>,
    done: Vec<(u64, u64)>,
    /// The signs on the icons, still seen for a moment when they are gone.
    signs: Vec<(u64, Logo, bool)>,
    /// The clock of the last picture.
    now: u64,
    /// The row of the last picture, and what has left it since.
    row: Option<Vec<Stood>>,
    gone: Vec<Gone>,
    /// What the apps in it look like, for when they leave.
    looks: Vec<(u64, String, Option<Logo>)>,
    /// When it came into sight, until all of its buttons have.
    came: Option<u64>,
    /// An app on its way to another place: from where, to where.
    drag: Option<(usize, usize)>,
    /// How far from its place the hand held it, along the row and off it.
    held: Option<(u64, f32, f32)>,
    /// The name told last, what comes after it, and where.
    tag: Option<(String, String, RectF)>,
    /// Since when the weather's sign lives.
    lives: u64,
    /// How far down it is.
    low: f32,
}

/// What a place in the row was in the last picture.
#[derive(Clone, Copy)]
struct Stood {
    id: u64,
    slot: Slot,
    /// Where it began along the row at rest, from its middle, and its room.
    x: f32,
    room: f32,
}

/// What has left the row, and is still seen on its way out.
struct Gone {
    /// Where in the row it was.
    at: usize,
    was: Stood,
    /// An app's name and picture.
    app: Option<(String, Option<Logo>)>,
}

/// One part of the row as it is drawn.
struct Part {
    id: u64,
    /// Nothing where something is leaving, which is in `Dock::gone`.
    slot: Option<Slot>,
    gone: usize,
    room: f32,
    /// How far it has come: its room and its size are that much of it.
    come: f32,
}

/// More of them than this stand on the dock only in the list.
const MOST_OUT: usize = 8;

/// The icons on the dock, and whether there are others for the list.
fn corner(m: &DockModel) -> (Vec<usize>, bool) {
    let out: Vec<usize> = m.corner.iter().enumerate().filter(|(_, i)| i.out).map(|(n, _)| n).take(MOST_OUT).collect();
    let more = m.corner.len() > out.len();
    (out, more)
}

/// Those that have no room on the dock, or aren't meant for it.
pub fn listed(m: &DockModel) -> Vec<CornerIcon> {
    let (out, _) = corner(m);
    m.corner.iter().enumerate().filter(|(n, _)| !out.contains(n)).map(|(_, i)| i.clone()).collect()
}

fn slots(m: &DockModel) -> Vec<Slot> {
    let mut s = vec![Slot::Start, Slot::Search, Slot::Line];
    s.extend((0..m.apps.len()).map(Slot::App));
    s.push(Slot::Line);
    if let Some(st) = &m.status {
        s.extend(st.weather.is_some().then_some(Slot::Weather));
    }
    s.extend((!m.corner.is_empty()).then_some(Slot::Corner));
    if m.status.is_some() {
        s.extend([Slot::Quick, Slot::Clock]);
    }
    s.push(Slot::Lower);
    s
}

/// The room a place takes along the row, at rest.
fn room(s: Slot, m: &DockModel, cfg: &Config) -> f32 {
    let step = cfg.dock.size + SPACING;
    let k = cfg.dock.size / 36.0;
    let side = cfg.dock.edge != DockEdge::Bottom;
    match (s, &m.status) {
        (Slot::Line, _) => step * 0.4,
        (Slot::Corner, _) => {
            let (out, more) = corner(m);
            ((out.len() + usize::from(more)) as f32 * CELL + 10.0).max(36.0) * k + SPACING
        }
        (Slot::Quick, Some(st)) => (st.signs() as f32 * SIGN + 16.0 + if st.battery.is_some() { 4.0 } else { 0.0 }) * k + SPACING,
        (Slot::Clock, Some(st)) if !side => (st.clock.chars().count() as f32 * 7.4 + 20.0).max(54.0) * k + SPACING,
        (Slot::Weather, Some(_)) if !side => 54.0 * k + SPACING,
        _ => step,
    }
}

/// What stays the same of a place while the others come and go.
fn id_of(slot: Slot, i: usize, m: &DockModel) -> u64 {
    match slot {
        Slot::App(a) => key(("app", m.apps[a].key.as_str())),
        // The one before the apps and the one after them.
        Slot::Line => key(("line", i < 3)),
        s => key(("slot", std::mem::discriminant(&s))),
    }
}

/// An app's picture, or its first letter until there is one.
pub(crate) fn picture(s: &mut Scene, b: RectF, name: &str, logo: Option<Logo>) {
    match logo {
        // One that fills its square is rounded; any other has a shape of
        // its own, which must not lose its corners.
        Some(l) if l.full => s.image(l.id, b.inset(b.w * 0.04), b.w * 0.22),
        Some(l) => s.image(l.id, b.inset(b.w * 0.01), 0.0),
        None => {
            s.fill(b, b.w * 0.26, tint_of(name));
            let first: String = name.chars().next().into_iter().flat_map(char::to_uppercase).collect();
            s.text(first, b, TextStyle::new(b.w * 0.46, 700).center(), Rgba::WHITE);
        }
    }
}

/// A colour of its own for an app without a picture, dark enough for a white
/// letter.
pub(crate) fn tint_of(name: &str) -> Rgba {
    let h = name.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(u32::from(b)));
    stands_out(Rgba::from_hsl((h % 360) as f32, 0.58, 0.5), Rgba::WHITE, 3.4)
}

impl Dock {
    /// The canvas for what `m` shows at `cfg`'s size: room for every button
    /// grown.
    pub fn canvas(cfg: &Config, m: &DockModel) -> (f32, f32) {
        let s = cfg.dock.size;
        let step = s + SPACING;
        let w = slots(m).into_iter().map(|p| room(p, m, cfg)).sum::<f32>() + 2.0 * PAD + step * MOST * 3.0 + 40.0;
        let side = cfg.dock.edge != DockEdge::Bottom;
        let extra = if side {
            232.0
        } else if cfg.dock.previews {
            140.0
        } else {
            0.0
        };
        // Room for a few cards also over a short dock.
        let length = w.max(match (cfg.dock.previews, side) {
            (false, _) => 320.0,
            (true, false) => 720.0,
            (true, true) => 560.0,
        });
        let depth = s + 2.0 * PAD + ABOVE + 14.0 + extra + (s - 36.0).max(0.0) * MOST;
        if side { (depth, length) } else { (length, depth) }
    }

    /// The canvas it needs now: all of its edge while its tab stands in the
    /// corner.
    pub fn canvas_now(&self, cfg: &Config, m: &DockModel) -> (f32, f32) {
        let (w, h) = Self::canvas(cfg, m);
        if m.edge_long <= 0.0 || !(m.lowered || self.low > 0.0) {
            return (w, h);
        }
        if cfg.dock.edge == DockEdge::Bottom { (m.edge_long, h) } else { (w, m.edge_long) }
    }

    /// How far down it is, 0 to 1.
    pub fn low(&self) -> f32 {
        self.low
    }

    /// The body's height at rest, in units.
    pub fn body_height(cfg: &Config) -> f32 {
        cfg.dock.size + 2.0 * PAD
    }

    pub fn step(&mut self, dt: f32, cfg: &Config, moving: bool) -> bool {
        self.ease.step(dt, Feel::new(cfg.motion.speed, cfg.motion.bounce), moving && cfg.motion.enabled)
    }

    pub fn restless(&self, now: u64) -> bool {
        self.ease.restless()
            || self.came.is_some()
            || now < self.lives + LIFE_MS
            || self.started.as_ref().is_some_and(|(_, at)| now < at + BOUNCE_MS)
            || self.called.iter().any(|(_, at)| now < at + CALLS * CALL_MS)
            || self.done.iter().any(|(_, at)| now < at + DONE_MS)
    }

    /// It comes into sight: a drop that grows into its row, one button after
    /// the other.
    pub fn enter(&mut self, now: u64) {
        self.ease = Eases::default();
        (self.row, self.came) = (Some(Vec::new()), Some(now));
        self.gone.clear();
        (self.tag, self.held) = (None, None);
        self.lives = now;
    }

    /// The app being moved and where it would go, as places in the model.
    /// The first of them begins at `x0` along the row.
    fn dragged(&self, pointer: Option<f32>, down: Option<f32>, x0: f32, step: f32, n: usize) -> Option<(usize, usize)> {
        let from = self.grabbed.filter(|i| *i < n)?;
        let (x, began) = (pointer?, down?);
        (self.drag.is_some() || (x - began).abs() > DRAG).then(|| (from, (((x - x0) / step).max(0.0) as usize).min(n - 1)))
    }

    /// Follows what is in the row: what is new comes, what is missing leaves
    /// in its place, and what changed places glides there.
    fn follow(&mut self, row: Vec<Stood>, m: &DockModel) -> Vec<Part> {
        let first = self.row.is_none();
        let last = self.row.take().unwrap_or_default();
        let has = |row: &[Stood], id: u64| row.iter().any(|s| s.id == id);
        for (at, was) in last.iter().enumerate().filter(|(_, s)| !has(&row, s.id)) {
            let app = self.looks.iter().find(|l| l.0 == was.id).map(|l| (l.1.clone(), l.2));
            self.gone.push(Gone { at, was: *was, app });
        }
        self.gone.retain(|g| !has(&row, g.was.id));
        // Looked at every time, written down only when it is another.
        let looks = || row.iter().filter_map(|s| if let Slot::App(a) = s.slot { Some((s.id, &m.apps[a])) } else { None }).map(|(id, a)| (id, a, m.images.get(&a.icon_of).copied()));
        if !looks().map(|(id, _, l)| (id, l)).eq(self.looks.iter().map(|l| (l.0, l.2))) {
            self.looks = looks().map(|(id, a, l)| (id, a.name.clone(), l)).collect();
        }
        let both = |a: &[Stood], b: &[Stood]| a.iter().map(|s| s.id).filter(|id| has(b, *id)).collect::<Vec<_>>();
        if both(&last, &row) != both(&row, &last) {
            for (new, old) in row.iter().filter_map(|n| Some((n, last.iter().find(|o| o.id == n.id)?))) {
                self.ease.push(key(("dock-slide", new.id)), old.x - new.x);
            }
        }
        let mut parts: Vec<Part> = row
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let k = key(("dock-come", s.id));
                // From the middle outwards.
                let late = (2 * i + 1).abs_diff(row.len()) as u64 * STEP_MS;
                let due = f32::from(self.came.is_none_or(|at| self.now >= at + late));
                let come = if first || has(&last, s.id) { self.ease.to(k, due) } else { self.ease.from(k, 0.0, due) };
                Part { id: s.id, slot: Some(s.slot), gone: 0, room: self.ease.to(key(("dock-room", s.id)), s.room), come: come.max(0.0) }
            })
            .collect();
        if self.came.is_some_and(|at| self.now >= at + row.len() as u64 * STEP_MS) {
            self.came = None;
        }
        let ease = &self.ease;
        self.gone.retain(|g| ease.to(key(("dock-come", g.was.id)), 0.0) > 0.02);
        for (i, g) in self.gone.iter().enumerate() {
            let come = ease.to(key(("dock-come", g.was.id)), 0.0).max(0.0);
            parts.insert(g.at.min(parts.len()), Part { id: g.was.id, slot: None, gone: i, room: g.was.room, come });
        }
        self.row = Some(row);
        parts
    }

    /// Follows what programs say of their buttons. What is taken back is seen
    /// until it has faded; work that was all but done then is done.
    fn follow_work(&mut self, m: &DockModel) {
        let id = |a: &App| key(("app", a.key.as_str()));
        let now: Vec<_> = m.apps.iter().filter_map(|a| Some((id(a), m.progress(a)?))).collect();
        for (id, p, on) in &mut self.bars {
            match now.iter().find(|n| n.0 == *id) {
                Some(n) => (*p, *on) = (n.1, true),
                None => {
                    if std::mem::take(on) && p.goes == Goes::On && p.part > 0.97 && m.apps.iter().any(|a| key(("app", a.key.as_str())) == *id) {
                        self.done.push((*id, m.now));
                    }
                }
            }
        }
        let signs: Vec<_> = m.apps.iter().filter_map(|a| Some((id(a), m.said(a).find_map(|s| s.sign)?))).collect();
        for (id, l, on) in &mut self.signs {
            match signs.iter().find(|n| n.0 == *id) {
                Some(n) => (*l, *on) = (n.1, true),
                None => *on = false,
            }
        }
        let ease = &self.ease;
        self.bars.retain(|(id, _, on)| *on || ease.glow(key(("dock-bar", id)), false) > 0.01);
        self.signs.retain(|(id, _, on)| *on || ease.glow(key(("dock-sign", id)), false) > 0.01);
        self.done.retain(|(id, at)| m.now < at + DONE_MS && !now.iter().any(|n| n.0 == *id));
        for (id, p) in now {
            if !self.bars.iter().any(|b| b.0 == id) {
                self.bars.push((id, p, true));
            }
        }
        for (id, l) in signs {
            if !self.signs.iter().any(|b| b.0 == id) {
                self.signs.push((id, l, true));
            }
        }
    }

    /// How high an app's button is off the ground, in sizes: it was started,
    /// or one of its windows calls.
    fn hop(&self, app: &App) -> f32 {
        let jump = |since: u64| {
            let p = (since as f32 / BOUNCE_MS as f32).min(1.0);
            (p * std::f32::consts::PI * 3.0).sin().abs() * (1.0 - p) * 0.35
        };
        let since = |at: u64| self.now.saturating_sub(at);
        let started = self.started.as_ref().filter(|(k, _)| *k == app.key).map(|(_, at)| since(*at));
        let called = self.called.iter().find(|(k, _)| *k == app.key).map(|(_, at)| since(*at)).filter(|s| *s < CALLS * CALL_MS).map(|s| s % CALL_MS);
        started.into_iter().chain(called).map(jump).fold(0.0, f32::max)
    }

    pub fn frame(&mut self, m: &DockModel, cfg: &Config, t: &Theme, tr: Tr) -> DockFrame {
        self.now = m.now;
        let canvas = self.canvas_now(cfg, m);
        let on = f32::from(m.lowered);
        let low = self.ease.to(key("dock-low"), on).clamp(0.0, 1.0);
        // The last of the way can't be seen, but would keep its window large.
        self.low = if (low - on).abs() < 0.002 { on } else { low };
        let low = self.low;
        let edge = cfg.dock.edge;
        let (w, h) = if edge == DockEdge::Bottom { canvas } else { (canvas.1, canvas.0) };
        // Lay out the row once. Only the rectangles change axes, never the glyphs.
        let orient = |r: RectF| match edge {
            DockEdge::Bottom => r,
            DockEdge::Left => RectF::new(h - r.bottom(), r.x, r.h, r.w),
            DockEdge::Right => RectF::new(r.y, r.x, r.h, r.w),
        };
        let lie = |(x, y): (f32, f32)| match edge {
            DockEdge::Bottom => (x, y),
            DockEdge::Left => (y, h - x),
            DockEdge::Right => (y, x),
        };
        let pointer = self.pointer.map(lie);
        let size = cfg.dock.size;
        let step = size + SPACING;
        let liquid = t.backdrop == Backdrop::Liquid;
        if !cfg.motion.enabled {
            (self.came, self.lives) = (None, 0);
        }

        // An app that is moved stands where it would go already.
        let mut all = slots(m);
        let base = |s: Slot| room(s, m, cfg);
        let rest_w: f32 = all.iter().map(|s| base(*s)).sum();
        if let Some(first) = all.iter().position(|s| matches!(s, Slot::App(_))) {
            let x0 = (w - rest_w) / 2.0 + all[..first].iter().map(|s| base(*s)).sum::<f32>();
            self.drag = self.dragged(pointer.map(|p| p.0), self.down.map(|d| lie(d).0), x0, step, m.apps.len());
            if let Some((from, to)) = self.drag {
                let app = all.remove(first + from);
                all.insert(first + to, app);
            }
        } else {
            self.drag = None;
        }
        if self.drag.is_none()
            && let Some((id, along, up)) = self.held.take()
        {
            // Let go, it glides from there into its place.
            self.ease.push(key(("dock-slide", id)), along);
            self.ease.push(key(("dock-fall", id)), up);
        }
        let mut x = -rest_w / 2.0;
        let row = all
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let (at, room) = (x, base(*s));
                x += room;
                Stood { id: id_of(*s, i, m), slot: *s, x: at, room }
            })
            .collect();
        let parts = self.follow(row, m);
        self.called.retain(|(k, _)| m.apps.iter().any(|a| a.key == *k && m.calls_from(a)));
        for a in m.apps.iter().filter(|a| m.calls_from(a)) {
            if !self.called.iter().any(|(k, _)| *k == a.key) {
                self.called.push((a.key.clone(), m.now));
            }
        }

        self.follow_work(m);

        // Where the pointer is along the row at rest, for the growing.
        let rest = |p: &Part| p.room * p.come.min(1.0);
        let over = pointer.filter(|(_, y)| *y > h - size - 2.0 * PAD - ABOVE * 0.6 && self.drag.is_none()).map(|p| p.0);
        let mut at = (w - parts.iter().map(rest).sum::<f32>()) / 2.0;
        let mut grow = vec![1.0; parts.len()];
        if cfg.dock.magnify {
            for (p, k) in parts.iter().zip(&mut grow) {
                // Its centre at rest, and its growth from how far that is.
                let centre = at + rest(p) / 2.0;
                at += rest(p);
                if let Some(s) = p.slot.filter(|s| *s != Slot::Line && !s.wide()) {
                    let most = if s.own() { OWN_MOST.min((2.0 * PAD - 1.0) / size) } else { MOST };
                    *k = self.ease.to(key(("dock-grow", p.id)), magnified(1, step, over.map(|o| o - centre + step / 2.0), most)[0]);
                }
            }
        }
        let widths: Vec<f32> = parts.iter().zip(&grow).map(|(p, k)| p.room * p.come * k).collect();
        let row: f32 = widths.iter().sum();
        let high = size + 2.0 * PAD;
        // Before there is any button it is a round drop.
        let body_w = (row + 2.0 * PAD).max(high);
        // Put down, it is just out of sight.
        let body = RectF::new((w - body_w) / 2.0, h - 6.0 - high + low * (high + 8.0), body_w, high);
        // Of liquid glass it is one round drop, and so are its buttons.
        let radius = if liquid { (t.radius * 0.65).min(body.h / 2.0) } else { (t.radius * 0.55).clamp(10.0, body.h * 0.38) };
        let radius = lerp(high / 2.0, radius, ((body_w - high) / (2.0 * high)).clamp(0.0, 1.0));
        if low >= 1.0 {
            return self.tab(m, t, tr, canvas, RectF::new(w - TAB.0 - TAB_IN, h - 6.0 - TAB.1, TAB.0, TAB.1), &orient, edge);
        }
        let mut beads = Vec::new();

        // What lies on the glass is drawn after all of the glass: a grown
        // button stands in front of the pane's edge.
        let (mut s, mut top) = (Scene::default(), Scene::default());
        s.body(orient(body), radius, &dock_panel(t), 18.0);
        self.hits.clear();
        let mut x = (w - row) / 2.0;
        let (mut named, mut named_icon, mut lifted) = (None, None, None);
        let mut buttons = vec![None; m.apps.len()];
        // The mark of the app in front goes from one to the other.
        let front = m.apps.iter().find(|a| a.windows.iter().any(|w| Some(w.id) == m.front && !w.minimized)).map_or(0, |a| key(("app", a.key.as_str())));
        let goes = self.ease.turn(key("dock-front"), front);
        let lit = |id: u64| match goes {
            Some((before, k)) if id == before => 1.0 - k,
            Some((_, k)) if id == front => k,
            _ => f32::from(id == front),
        };
        let mut marks: [Option<(f32, f32)>; 2] = [None; 2];
        for (part, (wd, k)) in parts.iter().zip(widths.into_iter().zip(grow)) {
            let Some(slot) = part.slot else {
                // It shrinks away where it stood.
                if let Some((name, logo)) = self.gone.get(part.gone).and_then(|g| g.app.as_ref()) {
                    let b = orient(RectF::new(x + (wd - size) / 2.0, body.bottom() - PAD - size, size, size));
                    let from = top.cmds.len();
                    top.push(b, 0.0, part.come.min(1.0));
                    picture(&mut top, b, name, *logo);
                    top.pop();
                    top.zoom(from, part.come, b.cx(), b.cy());
                }
                x += wd;
                continue;
            };
            if slot == Slot::Line {
                let long = (size - 12.0) * part.come.min(1.0);
                s.fill(orient(RectF::new(x + wd / 2.0 - 0.5, body.cy() - long / 2.0, 1.0, long)), 0.5, t.ink.fade(0.16));
                x += wd;
                continue;
            }
            let side = size * k;
            let mid = x + wd / 2.0;
            let mut b = if slot.wide() {
                RectF::new(mid - (part.room - SPACING) / 2.0, body.bottom() - PAD - size, part.room - SPACING, size)
            } else if slot.own() {
                RectF::new(mid - side / 2.0, body.cy() - side / 2.0, side, side)
            } else {
                RectF::new(mid - side / 2.0, body.bottom() - PAD - side, side, side)
            };
            if let Slot::App(a) = slot {
                b.x += self.ease.to(key(("dock-slide", part.id)), 0.0);
                b.y -= self.ease.to(key(("dock-fall", part.id)), 0.0);
                // A started app hops while it opens, and one that calls.
                if cfg.motion.enabled {
                    b.y -= self.hop(&m.apps[a]) * size;
                }
                for (mark, id) in marks.iter_mut().zip([goes.map_or(front, |g| g.0), front]) {
                    if id == part.id {
                        *mark = Some((b.cx(), part.come.min(1.0)));
                    }
                }
            }
            let hit = orient(RectF::new(x, b.y.min(body.y), wd, body.bottom() - b.y.min(body.y)));
            let b = orient(b);
            let pressed = self.down.is_some_and(|(px, py)| b.contains(px, py)) && self.pointer.is_some_and(|(px, py)| b.contains(px, py));
            let sink = self.ease.glow(key(("dock-sink", part.id)), pressed);
            // Smaller while it comes, and while it is pressed.
            let shown = part.come * (1.0 - 0.1 * sink);
            let from = (s.cmds.len(), top.cmds.len());
            let hot = self.pointer.is_some_and(|(px, py)| hit.contains(px, py)) && self.drag.is_none();
            let heat = if slot.wide() || slot.own() { self.ease.glow(key(("dock-heat", part.id)), hot).clamp(0.0, 1.0) } else { 0.0 };
            if slot.wide() || slot.own() {
                let round = if liquid { b.w.min(b.h) / 2.0 } else { b.w.min(b.h) * 0.3 };
                self.plate(&mut s, b, round, t, heat);
                if liquid && shown > 0.05 {
                    let at = orient(body);
                    beads.push(Bead { rect: b.centered(b.w * shown, b.h * shown).offset(-at.x, -at.y), radius: round * shown });
                }
            }
            let own = b.w * 0.48 * (1.0 + 0.08 * heat);
            match slot {
                Slot::Start => {
                    // Its panes go round while the menu is open.
                    let open = self.ease.to(key("dock-start"), f32::from(self.start_open));
                    top.icon_turned(Icon::Apps, b, own, t.on_container, 0.25 * open);
                }
                Slot::Search => top.icon(Icon::Search, b, own, t.on_container),
                Slot::Lower => {
                    let away = match edge {
                        DockEdge::Bottom => Icon::Down,
                        DockEdge::Left => Icon::Left,
                        DockEdge::Right => Icon::Right,
                    };
                    top.icon(away, b, own, t.on_container);
                }
                Slot::Corner => named_icon = self.icons(&mut top, b, m, t, size / 36.0, edge),
                Slot::Weather | Slot::Quick | Slot::Clock => {
                    if slot == Slot::Weather && hot && heat < 0.05 {
                        self.lives = m.now;
                    }
                    if let Some(st) = &m.status {
                        self.say(&mut top, b, slot, st, t, size / 36.0, edge);
                    }
                }
                Slot::App(a) if self.drag.is_some_and(|d| d.0 == a) => lifted = Some((a, b, part.id)),
                Slot::App(a) => self.app(&mut top, b, &m.apps[a], m, t, lit(part.id)),
                Slot::Icon(_) | Slot::Line => {}
            }
            if let Slot::App(a) = slot
                && lit(part.id) < 1.0
            {
                self.dots(&mut top, orient(RectF::new(mid - 0.5, body.bottom() - 3.0, 1.0, 1.0)), &m.apps[a], m, t, edge, (1.0 - lit(part.id)) * part.come.min(1.0));
            }
            if shown != 1.0 {
                s.zoom(from.0, shown, b.cx(), b.cy());
                top.zoom(from.1, shown, b.cx(), b.cy());
            }
            if !self.quiet && self.drag.is_none() && self.pointer.is_some_and(|(px, py)| b.inset(-4.0).contains(px, py)) {
                named = Some(if slot == Slot::Corner { named_icon.unwrap_or((b, slot)) } else { (b, slot) });
            }
            if let Slot::App(a) = slot {
                buttons[a] = Some(b);
            }
            self.hits.push((hit, slot));
            x += wd;
        }
        self.mark(&mut top, marks, goes.map_or(1.0, |g| g.1), body.bottom() - 4.0, &orient, t);
        if let (Some((a, b, id)), Some((px, py))) = (lifted, self.pointer) {
            // In the hand it is a little larger, and off the ground.
            let up = self.ease.from(key("dock-lift"), 0.0, 1.0).clamp(0.0, 1.0);
            let (cx, cy) = match edge {
                DockEdge::Bottom => (lerp(b.cx(), px, up), b.cy() - 9.0 * up),
                DockEdge::Left => (b.cx() + 9.0 * up, lerp(b.cy(), py, up)),
                DockEdge::Right => (b.cx() - 9.0 * up, lerp(b.cy(), py, up)),
            };
            let d = size * (1.0 + 0.16 * up);
            let r = RectF::new(cx - d / 2.0, cy - d / 2.0, d, d);
            top.shadow(r.inset(d * 0.06), d * 0.24, 10.0, 0.7 * up);
            let app = &m.apps[a];
            picture(&mut top, r, &app.name, m.images.get(&app.icon_of).copied());
            self.held = Some((id, if edge == DockEdge::Bottom { cx - b.cx() } else { cy - b.cy() }, 9.0 * up));
        }
        // The windows of the app under the pointer, once it rests there.
        let over_app = match named {
            Some((_, Slot::App(i))) if cfg.dock.previews && self.down.is_none() => m.apps.get(i),
            _ => None,
        };
        if self.quiet || !cfg.dock.previews || self.drag.is_some() {
            self.cards.hide();
        }
        self.cards.follow(over_app, self.pointer, m);
        let button = m.apps.iter().position(|a| self.cards.shows(&a.key)).and_then(|i| buttons.get(i).copied().flatten());
        let grown = orient(RectF::new(0.0, body.bottom() - PAD - size * if cfg.dock.magnify { 1.0 + MOST } else { 1.0 }, 1.0, 1.0));
        let across = match edge {
            DockEdge::Bottom => grown.y,
            DockEdge::Left => grown.right(),
            DockEdge::Right => grown.x,
        };
        let (cards, cards_seen) = self.cards.draw(&mut top, &self.ease, m, self.cards_look.as_ref().unwrap_or(t), button, across, canvas, edge, self.pointer);
        // They say more than its name.
        let named = named.filter(|(_, slot)| !matches!(slot, Slot::App(i) if self.cards.shows(&m.apps[*i].key)));
        self.name(&mut top, named, m, canvas, edge, t, tr);
        let pane = s.cmds.len();
        s.cmds.append(&mut top.cmds);
        DockFrame {
            scene: s,
            canvas,
            body: orient(body),
            radius,
            beads,
            pane,
            cards,
            cards_seen,
            cards_room: self.cards.room.filter(|_| self.cards.is_open()),
            cards_glass: self.cards.pane.clone().filter(|_| liquid),
        }
    }

    /// All that is left of it once it is put down: a tab at its edge, which
    /// brings it up again.
    #[allow(clippy::too_many_arguments)]
    fn tab(&mut self, m: &DockModel, t: &Theme, tr: Tr, canvas: (f32, f32), at: RectF, orient: &dyn Fn(RectF) -> RectF, edge: DockEdge) -> DockFrame {
        self.cards.hide();
        let b = orient(at);
        let (mut s, radius) = (Scene::default(), TAB.1 * 0.45);
        s.body(b, radius, &dock_panel(t), 10.0);
        let pane = s.cmds.len();
        let hot = self.pointer.is_some_and(|(x, y)| b.contains(x, y));
        let heat = self.ease.glow(key("dock-tab-heat"), hot).clamp(0.0, 1.0);
        s.fill(b.inset(3.0), (radius - 3.0).max(0.0), t.ink.fade(0.12 * heat));
        let back = match edge {
            DockEdge::Bottom => Icon::Up,
            DockEdge::Left => Icon::Right,
            DockEdge::Right => Icon::Left,
        };
        // An app that calls is seen here too.
        let calls = self.ease.glow(key("dock-tab-calls"), !m.calls.is_empty()).clamp(0.0, 1.0);
        s.icon(back, b, 14.0 + heat, t.ink.mix(stands_out(CALL, t.tint.alpha(1.0), 2.4), calls));
        self.hits.clear();
        self.hits.push((b, Slot::Lower));
        self.name(&mut s, (hot && !self.quiet).then_some((b, Slot::Lower)), m, canvas, edge, t, tr);
        DockFrame { scene: s, canvas, body: b, radius, beads: Vec::new(), pane, cards: Vec::new(), cards_seen: 0.0, cards_room: None, cards_glass: None }
    }

    /// The mark under the app in front. On its way to another it stretches as
    /// a drop does: the end that leads goes first, the other one follows.
    /// `at` are the middles of the one before and of this one, `y` its place
    /// on the body's edge.
    fn mark(&self, s: &mut Scene, at: [Option<(f32, f32)>; 2], k: f32, y: f32, orient: &dyn Fn(RectF) -> RectF, t: &Theme) {
        // Only as large as the button above it is by now.
        let half = 9.0 * at[1].or(at[0]).map_or(1.0, |a| a.1);
        let at = at.map(|a| a.map(|a| a.0));
        let (lead, trail) = (1.0 - (1.0 - k).powi(3), k * k * k);
        let (from, to, seen) = match at {
            [Some(a), Some(b)] if b >= a => (lerp(a, b, trail) - half, lerp(a, b, lead) + half, 1.0),
            [Some(a), Some(b)] => (lerp(a, b, lead) - half, lerp(a, b, trail) + half, 1.0),
            [None, Some(b)] => (b - lerp(2.0, half, k), b + lerp(2.0, half, k), k),
            [Some(a), None] => (a - lerp(half, 2.0, k), a + lerp(half, 2.0, k), 1.0 - k),
            [None, None] => return,
        };
        if seen > 0.01 {
            s.fill(orient(RectF::new(from, y, (to - from).max(0.0), 3.0)), 1.5, t.accent.alpha(seen));
        }
    }

    /// The name of what is under the pointer. The tag glides from button to
    /// button, and fades where there is none.
    #[allow(clippy::too_many_arguments)]
    fn name(&mut self, s: &mut Scene, named: Option<(RectF, Slot)>, m: &DockModel, canvas: (f32, f32), edge: DockEdge, t: &Theme, tr: Tr) {
        let on = named.is_some();
        if let Some((b, slot)) = named {
            let mut more = String::new();
            let name = match slot {
                Slot::Start => tr.get("dock.start").to_string(),
                Slot::Search => tr.get("dock.search").to_string(),
                Slot::Lower => tr.get(if m.lowered { "dock.raise" } else { "dock.lower" }).to_string(),
                Slot::Weather => m.status.as_ref().and_then(|s| s.weather.as_ref()).map(|w| w.2.clone()).unwrap_or_default(),
                Slot::Quick => tr.get("dock.quick").to_string(),
                Slot::Clock => tr.get("dock.notices").to_string(),
                Slot::App(a) => {
                    if let Some(p) = m.progress(&m.apps[a]).filter(|p| p.goes != Goes::Busy) {
                        more = format!(" · {}", tr.percent(p.part * 100.0));
                    }
                    m.apps[a].name.clone()
                }
                Slot::Corner => tr.get("dock.corner.more").to_string(),
                Slot::Icon(i) => m.corner[i].name.clone(),
                Slot::Line => String::new(),
            };
            let tw = (reach(&name) + reach(&more) + 2.0 * TAG_PAD).clamp(34.0, 204.0);
            let py = (b.cy() - 12.0).clamp(4.0, canvas.1 - 28.0);
            let tag = match edge {
                DockEdge::Bottom => RectF::new((b.cx() - tw / 2.0).clamp(4.0, canvas.0 - tw - 4.0), b.y - 30.0, tw, 24.0),
                DockEdge::Left => RectF::new(b.right() + 8.0, py, tw, 24.0),
                DockEdge::Right => RectF::new(b.x - 8.0 - tw, py, tw, 24.0),
            };
            self.tag = Some((name, more, tag));
        }
        let shown = self.ease.glow(key("dock-tag"), on).clamp(0.0, 1.0);
        if shown <= 0.01 && !on {
            self.tag = None;
        }
        let Some((name, more, r)) = &self.tag else { return };
        let ease = |k: &str, v: f32| self.ease.to(key(("dock-tag", k)), v);
        let (cx, w) = (ease("x", r.cx()), ease("w", r.w));
        let tag = RectF::new(cx - w / 2.0, ease("y", r.y) + if edge == DockEdge::Bottom { 5.0 * (1.0 - shown) } else { 0.0 }, w, r.h);
        if t.backdrop == Backdrop::Liquid {
            s.push(tag, 0.0, shown);
            s.fill(tag, 12.0, t.tint.alpha(0.86));
            s.drop(tag, 12.0, t, 0.0);
            s.pop();
        } else {
            s.fill(tag, 12.0, t.tint.alpha(1.0).mix(t.ink, 0.08).alpha(shown));
        }
        let style = TextStyle::new(12.0, 600).center();
        let (before, k) = self.ease.word(key("dock-tag-name"), name).unwrap_or_default();
        let k = if before.is_empty() { 1.0 } else { k };
        for (words, seen) in [(before, 1.0 - 2.0 * k), (format!("{name}{more}"), 2.0 * k - 1.0)] {
            if seen > 0.01 {
                s.text(words, RectF { x: tag.x + TAG_PAD - 1.0, w: (tag.w - 2.0 * TAG_PAD + 2.0).max(0.0), ..tag }, style, t.ink.fade(shown * seen));
            }
        }
    }

    /// What lies under the dock's own signs: the theme's deeper accent, or a
    /// drop of glass, whose rim the lens draws.
    fn plate(&self, s: &mut Scene, b: RectF, round: f32, t: &Theme, heat: f32) {
        if t.backdrop == Backdrop::Liquid {
            s.fill(b, round, t.ink.fade(if t.is_light() { 0.05 } else { 0.08 } + 0.1 * heat));
        } else {
            s.fill(b, round, t.container.mix(t.accent, 0.14 * heat));
        }
    }

    /// The arrow to the list, and the icons that stand on the dock. Says which
    /// of them is under the pointer.
    #[allow(clippy::too_many_arguments)]
    fn icons(&mut self, s: &mut Scene, b: RectF, m: &DockModel, t: &Theme, k: f32, edge: DockEdge) -> Option<(RectF, Slot)> {
        let side = edge != DockEdge::Bottom;
        let (out, more) = corner(m);
        let n = (out.len() + usize::from(more)) as f32;
        let cell = CELL * k;
        let from = (if side { b.h } else { b.w } - n * cell) / 2.0;
        let place = |i: usize| {
            let at = from + i as f32 * cell;
            if side { RectF::new(b.x, b.y + at, b.w, cell) } else { RectF::new(b.x + at, b.y, cell, b.h) }
        };
        let mut under = None;
        if more {
            let icon = match edge {
                DockEdge::Bottom => Icon::Up,
                DockEdge::Left => Icon::Right,
                DockEdge::Right => Icon::Left,
            };
            s.icon(icon, place(0), 14.0 * k, t.on_container);
        }
        for (i, n) in out.into_iter().enumerate() {
            let r = place(i + usize::from(more));
            let over = self.pointer.is_some_and(|(x, y)| r.contains(x, y));
            let heat = self.ease.glow(key(("corner-heat", m.corner[n].id)), over).clamp(0.0, 1.0);
            let at = r.centered(CORNER * k, CORNER * k);
            let from = s.cmds.len();
            match m.corner[n].logo {
                Some(l) => s.image(l.id, at, 0.0),
                None => s.icon(Icon::App, at, CORNER * k, t.on_container),
            }
            s.zoom(from, 1.0 + 0.14 * heat, at.cx(), at.cy());
            // Before the button it lies on: the first that is hit counts.
            self.hits.push((r, Slot::Icon(n)));
            if over {
                under = Some((r, Slot::Icon(n)));
            }
        }
        under
    }

    /// The weather, the quick settings' signs, or the time over the date.
    #[allow(clippy::too_many_arguments)]
    fn say(&self, s: &mut Scene, b: RectF, slot: Slot, st: &Status, t: &Theme, k: f32, edge: DockEdge) {
        let side = edge != DockEdge::Bottom;
        let (ink, dim) = (t.on_container, t.on_container.fade(0.84 + 0.16 * (3.0 * t.firm).min(1.0)));
        let two = |s: &mut Scene, a: &str, z: &str, big: f32| {
            motion::roll_centered(&self.ease, "dock-clock", a, RectF::new(b.x, b.cy() - 14.5 * k, b.w, 17.0 * k), TextStyle::new(big * k, 700), ink, s);
            s.text(z, RectF::new(b.x, b.cy() + 1.5 * k, b.w, 13.0 * k), TextStyle::new(9.5 * k, 600).center(), dim);
        };
        if slot == Slot::Clock {
            let k2 = self.ease.glow(key("dock-news"), st.news).clamp(0.0, 1.0);
            if k2 > 0.01 {
                s.circle(b.right() - 5.0 * k, b.y + 5.0 * k, 3.4 * k * k2, t.accent);
            }
        }
        match slot {
            Slot::Clock => two(
                s,
                &st.clock,
                &st.date,
                if side && st.clock.len() > 5 {
                    8.0
                } else if side {
                    11.5
                } else {
                    13.5
                },
            ),
            Slot::Weather => {
                let Some((icon, warm, _)) = &st.weather else { return };
                let life = self.now.saturating_sub(self.lives) as f32 / LIFE_MS as f32;
                let (at, high, words, style) = if side {
                    (RectF::new(b.x, b.y + 3.0 * k, b.w, 17.0 * k), 15.0, RectF::new(b.x, b.bottom() - 16.0 * k, b.w, 13.0 * k), TextStyle::new(10.5 * k, 700))
                } else {
                    (RectF::new(b.x + 7.0 * k, b.y, 18.0 * k, b.h), 17.0, RectF::new(b.x + 26.0 * k, b.y, b.w - 32.0 * k, b.h), TextStyle::new(13.0 * k, 700))
                };
                motion::sky(*icon, at, high * k, ink, life, s);
                motion::roll_centered(&self.ease, "dock-warm", warm, words, style, ink, s);
            }
            Slot::Quick => {
                let n = st.signs();
                let long = if side { b.h } else { b.w };
                let all = n as f32 * SIGN * k + if st.battery.is_some() { 4.0 * k } else { 0.0 };
                let mut at = (long - all) / 2.0;
                let mut next = |w: f32| {
                    let r = if side { RectF::new(b.x, b.y + at, b.w, w) } else { RectF::new(b.x + at, b.y, w, b.h) };
                    at += w;
                    r
                };
                motion::sign(&self.ease, "dock-net", if st.online { Icon::Wifi } else { Icon::Offline }, next(SIGN * k), 15.5 * k, if st.online { ink } else { dim }, s);
                if let Some(v) = st.volume {
                    let icon = if v.muted || v.level <= 0.0 {
                        Icon::Mute
                    } else if v.level < 0.5 {
                        Icon::SpeakerLow
                    } else {
                        Icon::Speaker
                    };
                    motion::sign(&self.ease, "dock-sound", icon, next(SIGN * k), 15.0 * k, ink, s);
                }
                if let Some(p) = st.battery {
                    let r = next((SIGN + 4.0) * k);
                    let shell = RectF::new(r.cx() - 9.0 * k, r.cy() - 5.0 * k, 16.0 * k, 10.0 * k);
                    let low = p.percent <= 20 && !p.plugged;
                    s.stroke(shell, 3.0 * k, 1.2 * k, dim);
                    s.fill(RectF::new(shell.right() + 0.8 * k, r.cy() - 2.0 * k, 1.6 * k, 4.0 * k), 0.8 * k, dim);
                    let inner = shell.inset(2.2 * k);
                    let full = self.ease.to(key("dock-battery"), f32::from(p.percent) / 100.0);
                    let color = if low {
                        t.warn()
                    } else if p.plugged {
                        Rgba::rgb(0x34C759)
                    } else {
                        ink
                    };
                    s.fill(RectF { w: (inner.w * full).max(1.0), ..inner }, 1.4 * k, color);
                }
            }
            _ => {}
        }
    }

    fn app(&self, s: &mut Scene, b: RectF, app: &App, m: &DockModel, t: &Theme, lit: f32) {
        let calls = self.ease.glow(key(("dock-calls", app.key.as_str())), m.calls_from(app)).clamp(0.0, 1.0);
        if calls > 0.01 {
            let r = b.w * 0.95;
            s.circle(b.cx(), b.cy(), r, Paint::Glow { at: (b.cx(), b.cy()), r, color: CALL.alpha(0.55 * calls) });
        } else if lit > 0.01 {
            // A trace of light behind the one in front.
            let r = b.w * 0.8;
            s.circle(b.cx(), b.cy(), r, Paint::Glow { at: (b.cx(), b.cy()), r, color: t.accent.alpha(0.16 * lit) });
        }
        picture(s, b, &app.name, m.images.get(&app.icon_of).copied());
        // Show the actual number of grouped windows, never an inferred unread count.
        let many = self.ease.glow(key(("dock-many", app.key.as_str())), app.windows.len() > 1).max(0.0);
        if many > 0.01 {
            let badge = RectF::new(b.right() - 14.0, b.y, 14.0, 14.0);
            let label = if app.windows.len() > 9 { "9+".into() } else { app.windows.len().max(2).to_string() };
            // It jumps when the number changes.
            let k = self.ease.word(key(("dock-badge", app.key.as_str())), &label).map_or(1.0, |(_, k)| 1.0 + 0.35 * (k * std::f32::consts::PI).sin());
            let from = s.cmds.len();
            s.fill(badge, 7.0, t.accent);
            s.stroke(badge, 7.0, 1.0, t.tint.alpha(1.0));
            s.text(label, badge, TextStyle::new(9.0, 700).center(), t.on_accent());
            s.zoom(from, many * k, badge.cx(), badge.cy());
        }
        self.work(s, b, key(("app", app.key.as_str())), t);
    }

    /// What the program itself says on its picture: how far its work has come
    /// at the foot, a tick once it is done, and its own sign in the corner.
    fn work(&self, s: &mut Scene, b: RectF, id: u64, t: &Theme) {
        let k = b.w / 40.0;
        let corner = RectF::new(b.right() - 14.0 * k, b.bottom() - 14.0 * k, 16.0 * k, 16.0 * k);
        let sign = self.signs.iter().find(|x| x.0 == id);
        let signed = sign.map_or(0.0, |x| self.ease.glow(key(("dock-sign", id)), x.2)).max(0.0);
        if let Some((_, p, on)) = self.bars.iter().find(|x| x.0 == id) {
            let seen = self.ease.glow(key(("dock-bar", id)), *on).clamp(0.0, 1.0);
            // Beside the sign, and grown from its middle.
            let room = RectF::new(b.x + 4.0 * k, b.bottom() - 9.5 * k, b.w - (8.0 + 11.0 * signed.min(1.0)) * k, 5.5 * k);
            let track = room.centered(room.w * lerp(0.3, 1.0, seen), room.h);
            let ground = t.tint.alpha(1.0);
            let round = track.h / 2.0;
            s.fill(track.inset(-1.2 * k), round + 1.2 * k, ground.alpha(0.88 * seen));
            s.fill(track, round, t.ink.fade(0.2 * seen));
            let color = stands_out(
                match p.goes {
                    Goes::Failed => DANGER,
                    Goes::Paused => t.warn(),
                    _ => t.accent,
                },
                ground,
                2.6,
            );
            let inner = if p.goes == Goes::Busy {
                let turn = (self.now % BUSY_MS) as f32 / BUSY_MS as f32;
                let w = track.w * 0.38;
                RectF { x: track.x + (track.w - w) * (0.5 - 0.5 * (turn * std::f32::consts::TAU).cos()), w, ..track }
            } else {
                RectF { w: (track.w * self.ease.to(key(("dock-part", id)), if *on { p.part } else { 1.0 }).clamp(0.0, 1.0)).max(track.h), ..track }
            };
            s.fill(inner, round, color.fade(seen));
        }
        if let Some((_, at)) = self.done.iter().find(|x| x.0 == id) {
            let since = self.now.saturating_sub(*at) as f32;
            let left = DONE_MS as f32 - since;
            let come = self.ease.from(key(("dock-done", id)), 0.0, f32::from(left > 320.0)).max(0.0);
            let from = s.cmds.len();
            s.fill(corner.inset(-1.4 * k), 9.4 * k, t.tint.alpha(1.0));
            s.fill(corner, 8.0 * k, DONE);
            s.icon_drawn(Icon::Check, corner, 11.0 * k, Rgba::WHITE, motion::smooth((since - 120.0) / 380.0));
            s.zoom(from, come, corner.cx(), corner.cy());
        } else if let Some((_, l, _)) = sign.filter(|_| signed > 0.01) {
            // It jumps when it changes: one message more, say.
            let jump = self.ease.turn(key(("dock-signed", id)), l.id).map_or(0.0, |(_, c)| 0.3 * (c * std::f32::consts::PI).sin());
            let from = s.cmds.len();
            s.image(l.id, corner, 0.0);
            s.zoom(from, signed * (1.0 + jump), corner.cx(), corner.cy());
        }
    }

    /// Under an app that isn't in front: a dot for each open window, two at
    /// most, or a longer mark while it calls. `at` is their middle.
    #[allow(clippy::too_many_arguments)]
    fn dots(&self, s: &mut Scene, at: RectF, app: &App, m: &DockModel, t: &Theme, edge: DockEdge, seen: f32) {
        let calls = self.ease.glow(key(("dock-calls", app.key.as_str())), m.calls_from(app)).clamp(0.0, 1.0);
        let n = app.windows.len().min(2);
        let long = 3.2 + 9.0 * calls;
        for i in 0..n {
            let d = (i as f32 - (n as f32 - 1.0) / 2.0) * 6.0 * (1.0 - calls);
            let (x, y, w, h) = if edge == DockEdge::Bottom { (at.cx() + d, at.cy(), long, 3.2) } else { (at.cx(), at.cy() + d, 3.2, long) };
            s.fill(RectF::new(x - w / 2.0, y - h / 2.0, w, h), 1.6, t.ink.fade(0.55).mix(stands_out(CALL, t.tint.alpha(1.0), 2.4), calls).fade(seen));
        }
    }

    pub fn pointer_moved(&mut self, x: f32, y: f32) {
        self.pointer = Some((x, y));
    }

    pub fn pointer_left(&mut self) {
        self.pointer = None;
        self.down = None;
        self.grabbed = None;
        self.drag = None;
    }

    pub fn app_at(&self, x: f32, y: f32) -> Option<usize> {
        self.hits.iter().find_map(|(r, slot)| match slot {
            Slot::App(i) if r.contains(x, y) => Some(*i),
            _ => None,
        })
    }

    /// What the menu there is about, and where that was drawn; between the
    /// buttons it is the dock itself.
    pub fn menu_at(&self, x: f32, y: f32, m: &DockModel) -> (MenuOf, Option<RectF>) {
        if self.cards.contains(x, y)
            && let Some(a) = self.cards.app(m)
        {
            let i = m.apps.iter().position(|b| b.key == a.key);
            return (MenuOf::App(a.clone()), i.and_then(|i| self.app_rect(i)));
        }
        let Some((r, slot)) = self.hits.iter().find(|(r, _)| r.contains(x, y)) else { return (MenuOf::Dock, None) };
        let of = match slot {
            Slot::Start => MenuOf::Start,
            Slot::Search => MenuOf::Search,
            Slot::Lower => MenuOf::Desktop,
            Slot::Weather => MenuOf::Weather,
            Slot::Quick => MenuOf::Quick,
            Slot::Clock => MenuOf::Clock,
            Slot::App(i) => match m.apps.get(*i) {
                Some(a) => MenuOf::App(a.clone()),
                None => return (MenuOf::Dock, None),
            },
            Slot::Corner | Slot::Icon(_) => MenuOf::Corner(listed(m)),
            Slot::Line => return (MenuOf::Dock, None),
        };
        (of, Some(*r))
    }

    /// Where the `i`th app was drawn last.
    pub fn app_rect(&self, i: usize) -> Option<RectF> {
        self.hits.iter().find(|(_, s)| *s == Slot::App(i)).map(|(r, _)| *r)
    }

    pub fn press(&mut self, x: f32, y: f32) {
        self.cards.pressed = self.cards.hit(x, y);
        if self.cards.pressed.is_some() || self.cards.contains(x, y) {
            return;
        }
        self.grabbed = self.app_at(x, y);
        self.down = Some((x, y));
    }

    /// A click that started and ended on the same button.
    pub fn release(&mut self, x: f32, y: f32, m: &DockModel) -> Option<DockEffect> {
        if let Some(c) = self.cards.pressed.take() {
            return self.cards.hit(x, y).filter(|h| *h == c).map(|c| self.card(c));
        }
        let down = self.down.take()?;
        if let Some((from, to)) = self.drag.take() {
            self.grabbed = None;
            return (from != to).then_some(DockEffect::Reorder(from, to));
        }
        if let Some(from) = self.grabbed.take() {
            let to = self.app_at(x, y)?;
            if from != to {
                return ((x - down.0).hypot(y - down.1) > DRAG).then_some(DockEffect::Reorder(from, to));
            }
            if (x - down.0).hypot(y - down.1) > DRAG {
                return None;
            }
        }
        let at = |p: (f32, f32)| self.hits.iter().find(|(r, _)| r.contains(p.0, p.1)).map(|(_, s)| *s);
        let slot = at((x, y)).filter(|s| Some(*s) == at(down))?;
        Some(match slot {
            Slot::Start => DockEffect::Start,
            Slot::Search => DockEffect::Search,
            Slot::Lower => DockEffect::Lower,
            Slot::Weather => DockEffect::Weather,
            Slot::Quick => DockEffect::Quick,
            Slot::Clock => DockEffect::Notices,
            Slot::Corner => DockEffect::Corner,
            Slot::Icon(i) => DockEffect::Icon(m.corner.get(i)?.id),
            Slot::App(i) => {
                let app = m.apps.get(i)?;
                self.cards.clicked(app, m.now);
                let c = click(app, m.front, &m.recent);
                if matches!(c, Click::Launch(_)) {
                    // The second click of a double click starts it no second time.
                    if self.started.as_ref().is_some_and(|(k, at)| *k == app.key && m.now < at + TWICE_MS) {
                        return None;
                    }
                    self.started = Some((app.key.clone(), m.now));
                }
                DockEffect::Click(c)
            }
            Slot::Line => return None,
        })
    }

    fn card(&mut self, c: Card) -> DockEffect {
        match c {
            Card::Focus(id) => {
                self.cards.hide();
                DockEffect::Click(Click::Focus(id))
            }
            Card::Close(id) => DockEffect::Close(id),
        }
    }

    /// The window whose card is there.
    pub fn card_at(&self, x: f32, y: f32) -> Option<u64> {
        self.cards.hit(x, y).map(|c| match c {
            Card::Focus(id) | Card::Close(id) => id,
        })
    }

    /// How long until the cards come or go by themselves.
    pub fn due(&self, now: u64) -> Option<u64> {
        let busy = self.bars.iter().any(|(_, p, on)| *on && p.goes == Goes::Busy).then_some(BUSY_STEP);
        self.cards.due(now).into_iter().chain(busy).min()
    }

    /// The program's icon there.
    pub fn icon_at(&self, x: f32, y: f32, m: &DockModel) -> Option<Id> {
        self.hits.iter().find_map(|(r, s)| if let Slot::Icon(i) = s { r.contains(x, y).then(|| m.corner.get(*i).map(|i| i.id)).flatten() } else { None })
    }

    /// Where the programs' icons are: the arrow and those on the dock.
    pub fn corner_rect(&self) -> Option<RectF> {
        self.hits.iter().find(|(_, s)| *s == Slot::Corner).map(|(r, _)| *r)
    }

    /// Where a panel opens: over the signs, or over the clock.
    pub fn end_rect(&self, kind: PanelKind) -> Option<RectF> {
        let of = if kind == PanelKind::Quick { Slot::Quick } else { Slot::Clock };
        self.hits.iter().find(|(_, s)| *s == of).map(|(r, _)| *r)
    }

    /// Whether it is over the quick settings, where the speaker is.
    pub fn over_quick(&self) -> bool {
        self.pointer.is_some_and(|(x, y)| self.hits.iter().any(|(r, s)| *s == Slot::Quick && r.contains(x, y)))
    }

    /// Whether the pointer is over a button.
    pub fn over_button(&self) -> bool {
        self.pointer.is_some_and(|(x, y)| self.cards.hit(x, y).is_some() || self.hits.iter().any(|(r, _)| r.contains(x, y)))
    }
}

/// About how far words of a tag reach; rather too far than cut off.
fn reach(words: &str) -> f32 {
    words
        .chars()
        .map(|c| match c {
            'i' | 'j' | 'l' | 'ı' | 'I' | 'İ' | ' ' | '.' | ',' | ':' | '\'' | '|' | '!' => 3.8,
            'f' | 'r' | 't' | '-' | '(' | ')' | '·' => 5.2,
            'm' | 'w' | 'M' | 'W' | '%' | '@' => 13.2,
            c if c as u32 >= 0x2E80 => 12.5,
            c if c.is_uppercase() => 8.8,
            _ => 7.2,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use hdx_core::dock::Window;
    use hdx_core::i18n::Lang;
    use hdx_core::theme::{Found, resolve};

    fn model() -> DockModel {
        let app = |name: &str, windows: Vec<Window>, shortcut: Option<&str>| App {
            key: name.to_lowercase(),
            name: name.into(),
            shortcut: shortcut.map(Into::into),
            icon_of: name.into(),
            windows,
            pinned: shortcut.is_some(),
        };
        let w = |id| Window { id, title: "x".into(), program: "p".into(), ..Default::default() };
        DockModel {
            apps: vec![app("Dosyalar", vec![w(1)], Some("f.lnk")), app("Notlar", vec![], Some("n.lnk")), app("Terminal", vec![w(2), w(3)], None)],
            images: HashMap::new(),
            front: Some(1),
            now: 1000,
            status: None,
            ..Default::default()
        }
    }

    fn draw(d: &mut Dock, m: &DockModel) -> DockFrame {
        let cfg = Config::default();
        let t = resolve(&cfg.appearance, &Found::default());
        for _ in 0..40 {
            d.step(0.05, &cfg, true);
            d.frame(m, &cfg, &t, Tr::new(Lang::Tr, ""));
        }
        d.frame(m, &cfg, &t, Tr::new(Lang::Tr, ""))
    }

    fn middle(d: &Dock, slot: Slot) -> (f32, f32) {
        let r = d.hits.iter().find(|(_, s)| *s == slot).unwrap().0;
        (r.cx(), r.bottom() - 20.0)
    }

    #[test]
    fn dock_has_a_continuous_edge_even_at_minimum_opacity() {
        for theme in hdx_core::theme::ThemeId::ALL {
            let a = hdx_core::config::Appearance { theme, opacity: 0.0, border: 0.0, shadow: 0.0, ..Default::default() };
            for bright in [true, false] {
                let t = resolve(&a, &Found { bright, ..Default::default() });
                let panel = dock_panel(&t);
                assert_eq!(panel.backdrop, t.backdrop);
                assert!(panel.tint.3 >= if t.backdrop == Backdrop::Liquid { 122 } else { 229 });
                assert!(panel.wash.is_none_or(|c| c.3 >= 229));
                assert!(panel.border >= 0.25 && panel.shadow >= 0.36);
            }
        }
    }

    #[test]
    fn vertical_docks_keep_live_hit_targets_and_drag_order() {
        for edge in [DockEdge::Bottom, DockEdge::Left, DockEdge::Right] {
            let mut cfg = Config::default();
            cfg.dock.edge = edge;
            let m = model();
            let mut d = Dock::default();
            let t = resolve(&cfg.appearance, &Found::default());
            let tr = Tr::new(Lang::En, "");
            let f = d.frame(&m, &cfg, &t, tr);
            assert_eq!(f.body.w > f.body.h, edge == DockEdge::Bottom);
            let center = |index| d.hits.iter().find(|(_, s)| *s == Slot::App(index)).unwrap().0;
            let (a, b) = (center(0), center(1));
            d.pointer_moved(a.cx(), a.cy());
            d.frame(&m, &cfg, &t, tr);
            let later = DockModel { now: m.now + 400, ..m.clone() };
            let shown = d.frame(&later, &cfg, &t, tr);
            let r = shown.cards_room.expect("the cards of its windows");
            assert!(r.x >= 0.0 && r.y >= 0.0 && r.right() <= f.canvas.0 && r.bottom() <= f.canvas.1, "{edge:?} {r:?} in {:?}", f.canvas);
            assert!(!shown.cards.is_empty());
            d.press(a.cx(), a.cy());
            assert_eq!(d.release(b.cx(), b.cy(), &m), Some(DockEffect::Reorder(0, 1)));
        }
    }

    #[test]
    fn cards_come_after_a_rest_stay_under_the_pointer_and_do_what_they_say() {
        let cfg = Config::default();
        let t = resolve(&cfg.appearance, &Found::default());
        let tr = Tr::new(Lang::En, "");
        let mut m = model();
        m.apps[0].windows = (1..=3).map(|id| Window { id, title: format!("Page {id}"), ..Default::default() }).collect();
        m.shapes.insert(2, (1000.0, 500.0));
        let mut d = Dock::default();
        d.frame(&m, &cfg, &t, tr);
        let (x, y) = middle(&d, Slot::App(0));
        d.pointer_moved(x, y);
        assert!(d.frame(&m, &cfg, &t, tr).cards_room.is_none());
        assert_eq!(d.due(m.now), Some(380));
        m.now += 380;
        let f = d.frame(&m, &cfg, &t, tr);
        let room = f.cards_room.unwrap();
        assert_eq!(f.cards.iter().map(|c| c.0).collect::<Vec<_>>(), [1, 2, 3]);
        assert!((f.cards[1].1.w / f.cards[1].1.h - 2.0).abs() < 0.01, "as wide as the window is");
        assert!(room.bottom() <= f.body.y, "above the dock");
        // From the button up to them, and to rest there: the buttons shrink on
        // the way, the cards don't move from under the pointer.
        let on = f.cards[1].1;
        d.pointer_moved(on.cx(), on.cy());
        m.now += 200;
        for _ in 0..60 {
            d.step(1.0 / 60.0, &cfg, true);
            d.frame(&m, &cfg, &t, tr);
        }
        let on = d.frame(&m, &cfg, &t, tr).cards[1].1;
        assert!((on.cx() - f.cards[1].1.cx()).abs() < 0.5 && (on.cy() - f.cards[1].1.cy()).abs() < 9.0, "{on:?} {:?}", f.cards[1].1);
        m.now += 5_000;
        assert!(d.frame(&m, &cfg, &t, tr).cards_room.is_some());
        d.press(on.cx(), on.cy());
        assert_eq!(d.release(on.cx(), on.cy(), &m), Some(DockEffect::Click(Click::Focus(2))));
        assert!(d.frame(&m, &cfg, &t, tr).cards_room.is_none(), "chosen, they go");
        // The cross closes that window only.
        d.pointer_moved(x, y);
        d.frame(&m, &cfg, &t, tr);
        m.now += 400;
        let f = d.frame(&m, &cfg, &t, tr);
        let cross = (f.cards[2].1.right(), f.cards[2].1.y - 14.0);
        let cross = (cross.0 - 8.0, cross.1);
        d.press(cross.0, cross.1);
        assert_eq!(d.release(cross.0, cross.1, &m), Some(DockEffect::Close(3)));
        // Away from both they go after a moment.
        d.pointer_left();
        d.frame(&m, &cfg, &t, tr);
        m.now += 300;
        assert!(d.frame(&m, &cfg, &t, tr).cards_room.is_none());
        // A menu takes their place.
        d.pointer_moved(x, y);
        d.frame(&m, &cfg, &t, tr);
        d.quiet = true;
        m.now += 900;
        assert!(d.frame(&m, &cfg, &t, tr).cards_room.is_none());
    }

    #[test]
    fn compact_defaults_keep_magnification_and_room_for_dots() {
        let cfg = Config::default();
        assert_eq!((cfg.dock.size, cfg.dock.gap, Dock::body_height(&cfg)), (36.0, 6.0, 46.0));
        assert!(cfg.dock.magnify);
        assert!(!cfg.dock.enabled && cfg.dock.hide_taskbar);
    }

    #[test]
    fn the_body_sits_inside_its_canvas_and_every_button_inside_the_body_row() {
        let (mut d, m) = (Dock::default(), model());
        let f = draw(&mut d, &m);
        assert!(f.body.x >= 0.0 && f.body.right() <= f.canvas.0 && f.body.bottom() <= f.canvas.1);
        assert_eq!(d.hits.len(), 3 + 2 + 1, "start, search, three apps, down");
        for (r, _) in &d.hits {
            assert!(r.x >= f.body.x - 0.5 && r.right() <= f.body.right() + 0.5, "{r:?} in {:?}", f.body);
        }
    }

    #[test]
    fn clicks_ask_for_what_a_taskbar_does() {
        let (mut d, m) = (Dock::default(), model());
        draw(&mut d, &m);
        let click_at = |d: &mut Dock, slot| {
            let (x, y) = middle(d, slot);
            d.pointer_moved(x, y);
            d.press(x, y);
            d.release(x, y, &m)
        };
        assert_eq!(click_at(&mut d, Slot::Start), Some(DockEffect::Start));
        assert_eq!(click_at(&mut d, Slot::App(0)), Some(DockEffect::Click(Click::Minimize(1))));
        assert_eq!(click_at(&mut d, Slot::App(1)), Some(DockEffect::Click(Click::Launch("n.lnk".into()))));
        assert!(d.restless(m.now + 100), "a started app hops");
        assert_eq!(click_at(&mut d, Slot::Lower), Some(DockEffect::Lower));
        // Pressed on one and let go on another: nothing.
        let (a, b) = (middle(&d, Slot::Start), middle(&d, Slot::Search));
        d.press(a.0, a.1);
        assert_eq!(d.release(b.0, b.1, &m), None);
    }

    #[test]
    fn put_down_only_a_tab_stays_that_brings_it_back() {
        for edge in [DockEdge::Bottom, DockEdge::Left, DockEdge::Right] {
            let mut cfg = Config::default();
            cfg.dock.edge = edge;
            let t = resolve(&cfg.appearance, &Found::default());
            let tr = Tr::new(Lang::Tr, "");
            let mut m = DockModel { edge_long: 1600.0, ..model() };
            let mut d = Dock::default();
            d.frame(&m, &cfg, &t, tr);
            m.lowered = true;
            let run = |d: &mut Dock, m: &DockModel| {
                for _ in 0..90 {
                    d.step(1.0 / 60.0, &cfg, true);
                    d.frame(m, &cfg, &t, tr);
                }
                d.frame(m, &cfg, &t, tr)
            };
            let f = run(&mut d, &m);
            assert_eq!(d.low(), 1.0);
            assert_eq!(d.hits.len(), 1);
            assert!(f.body.w.max(f.body.h) == TAB.0 && f.body.x >= 0.0 && f.body.right() <= f.canvas.0 && f.body.bottom() <= f.canvas.1);
            let (x, y) = (f.body.cx(), f.body.cy());
            d.pointer_moved(x, y);
            d.press(x, y);
            assert_eq!(d.release(x, y, &m), Some(DockEffect::Lower));
            m.lowered = false;
            let f = run(&mut d, &m);
            assert_eq!((d.low(), f.canvas), (0.0, Dock::canvas(&cfg, &m)));
        }
    }

    fn status() -> Status {
        Status {
            news: false,
            clock: "21:47".into(),
            date: "16 Ara".into(),
            weather: Some((Icon::Rain, "9°".into(), "Yağmurlu · İzmir".into())),
            volume: Some(Volume { level: 0.4, muted: false }),
            online: true,
            battery: Some(Battery { percent: 82, plugged: false }),
        }
    }

    #[test]
    fn the_end_of_the_dock_opens_what_the_taskbar_s_corner_does() {
        for edge in [DockEdge::Bottom, DockEdge::Left, DockEdge::Right] {
            let mut cfg = Config::default();
            cfg.dock.edge = edge;
            let m = DockModel { status: Some(status()), ..model() };
            let t = resolve(&cfg.appearance, &Found::default());
            let mut d = Dock::default();
            let f = d.frame(&m, &cfg, &t, Tr::new(Lang::Tr, ""));
            for (slot, wants) in [(Slot::Weather, DockEffect::Weather), (Slot::Quick, DockEffect::Quick), (Slot::Clock, DockEffect::Notices)] {
                let r = d.hits.iter().find(|(_, s)| *s == slot).unwrap().0;
                assert!(r.x >= f.body.x && r.right() <= f.body.right() && r.y >= f.body.y && r.bottom() <= f.body.bottom(), "{edge:?} {slot:?}");
                d.press(r.cx(), r.cy());
                assert_eq!(d.release(r.cx(), r.cy(), &m), Some(wants));
            }
        }
    }

    #[test]
    fn programs_icons_stand_next_to_the_clock_and_the_others_behind_the_arrow() {
        let icon = |n: u32, out| CornerIcon { id: Id::Window(n, 1), name: format!("Program {n}"), logo: None, out };
        for edge in [DockEdge::Bottom, DockEdge::Left, DockEdge::Right] {
            let mut cfg = Config::default();
            cfg.dock.edge = edge;
            let t = resolve(&cfg.appearance, &Found::default());
            let mut m = DockModel { status: Some(status()), corner: vec![icon(1, false), icon(2, true), icon(3, true)], ..model() };
            let mut d = Dock::default();
            let f = d.frame(&m, &cfg, &t, Tr::new(Lang::Tr, ""));
            let click = |d: &mut Dock, m: &DockModel, (x, y): (f32, f32)| {
                d.press(x, y);
                d.release(x, y, m)
            };
            for (n, id) in [(1, Id::Window(2, 1)), (2, Id::Window(3, 1))] {
                let at = middle(&d, Slot::Icon(n));
                assert!(f.body.contains(at.0, at.1), "{edge:?}");
                assert_eq!(click(&mut d, &m, at), Some(DockEffect::Icon(id)));
                assert_eq!(d.icon_at(at.0, at.1, &m), Some(id));
            }
            // The arrow is what is left of the button.
            let all = d.corner_rect().unwrap();
            let arrow = if edge == DockEdge::Bottom { (all.x + 12.0, all.cy()) } else { (all.cx(), all.y + 12.0) };
            assert_eq!(click(&mut d, &m, arrow), Some(DockEffect::Corner));
            let (of, _) = d.menu_at(arrow.0, arrow.1, &m);
            assert!(matches!(of, MenuOf::Corner(list) if list.len() == 1 && list[0].name == "Program 1"));
            // Its name is told as an app's is.
            let at = middle(&d, Slot::Icon(1));
            d.pointer_moved(at.0, at.1);
            let f = d.frame(&m, &cfg, &t, Tr::new(Lang::Tr, ""));
            assert!(f.scene.cmds.iter().any(|c| matches!(c, hdx_renderer::Cmd::Text { text, .. } if text == "Program 2")));
            // Without any there is no button for them.
            m.corner.clear();
            d.frame(&m, &cfg, &t, Tr::new(Lang::Tr, ""));
            assert!(d.corner_rect().is_none());
        }
    }

    #[test]
    fn on_liquid_glass_the_dock_s_own_buttons_are_drops_inside_the_body() {
        let mut cfg = Config::default();
        cfg.appearance.theme = hdx_core::theme::ThemeId::LiquidGlass;
        let t = resolve(&cfg.appearance, &Found::default());
        let m = DockModel { status: Some(status()), ..model() };
        let mut d = Dock::default();
        d.frame(&m, &cfg, &t, Tr::new(Lang::Tr, ""));
        let (x, y) = middle(&d, Slot::Start);
        d.pointer_moved(x, y);
        for _ in 0..60 {
            d.step(0.05, &cfg, true);
            d.frame(&m, &cfg, &t, Tr::new(Lang::Tr, ""));
        }
        let f = d.frame(&m, &cfg, &t, Tr::new(Lang::Tr, ""));
        assert_eq!(f.beads.len(), 6);
        for b in &f.beads {
            assert!(b.rect.x > 0.0 && b.rect.y > 0.0 && b.rect.right() < f.body.w && b.rect.bottom() < f.body.h, "{b:?} in {:?}", f.body);
        }
        // The icons come after the pane: in front of its edge.
        let words = |c: &hdx_renderer::Cmd| matches!(c, hdx_renderer::Cmd::Text { .. } | hdx_renderer::Cmd::Image { .. });
        assert!(f.pane > 0 && !f.scene.cmds[..f.pane].iter().any(words) && f.scene.cmds[f.pane..].iter().any(words));
        // The other themes keep their own plates.
        let plain = Config::default();
        assert!(d.frame(&m, &plain, &resolve(&plain.appearance, &Found::default()), Tr::new(Lang::Tr, "")).beads.is_empty());
    }

    #[test]
    fn the_button_under_the_pointer_grows_and_shows_its_name() {
        let (mut d, m) = (Dock::default(), model());
        let at_rest = draw(&mut d, &m).body.w;
        let (x, y) = middle(&d, Slot::App(1));
        d.pointer_moved(x, y);
        let f = draw(&mut d, &m);
        assert!(f.body.w > at_rest + 10.0, "the row widened");
        let words: Vec<String> = f
            .scene
            .cmds
            .iter()
            .filter_map(|c| match c {
                hdx_renderer::Cmd::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect();
        assert!(words.iter().any(|w| w == "Notlar"), "{words:?}");
    }

    /// One picture later.
    fn next(d: &mut Dock, m: &mut DockModel, cfg: &Config) -> DockFrame {
        m.now += 16;
        d.step(0.016, cfg, true);
        d.frame(m, cfg, &resolve(&cfg.appearance, &Found::default()), Tr::new(Lang::Tr, ""))
    }

    fn after(d: &mut Dock, m: &mut DockModel, cfg: &Config, pictures: usize) -> DockFrame {
        (0..pictures).map(|_| next(d, m, cfg)).last().unwrap()
    }

    #[test]
    fn the_row_grows_out_of_a_drop_and_then_stands_still() {
        let (cfg, mut d, mut m) = (Config::default(), Dock::default(), DockModel { status: Some(status()), ..model() });
        d.enter(m.now);
        let first = next(&mut d, &mut m, &cfg);
        assert_eq!(first.body.w, first.body.h, "a round drop");
        assert!(d.restless(m.now));
        let mut wide = 0.0;
        for _ in 0..10 {
            let w = next(&mut d, &mut m, &cfg).body.w;
            assert!(w >= wide);
            wide = w;
        }
        let end = after(&mut d, &mut m, &cfg, 120);
        let still = Dock::default().frame(&m, &cfg, &resolve(&cfg.appearance, &Found::default()), Tr::new(Lang::Tr, ""));
        assert!((end.body.w - still.body.w).abs() < 0.5 && end.body.w > wide);
        assert_eq!(d.hits.len(), still_hits(&m, &cfg));
        // Without motion all of it is there at once.
        let mut quiet = cfg.clone();
        quiet.motion.enabled = false;
        d.enter(m.now);
        let f = next(&mut d, &mut m, &quiet);
        assert!((f.body.w - still.body.w).abs() < 0.5 && !d.ease.restless() && d.came.is_none());
    }

    fn still_hits(m: &DockModel, cfg: &Config) -> usize {
        let mut d = Dock::default();
        d.frame(m, cfg, &resolve(&cfg.appearance, &Found::default()), Tr::new(Lang::Tr, ""));
        d.hits.len()
    }

    #[test]
    fn apps_come_and_leave_without_a_jump() {
        let (cfg, mut d, mut m) = (Config::default(), Dock::default(), model());
        let before = after(&mut d, &mut m, &cfg, 5).body.w;
        let new = App { key: "yeni".into(), name: "Yeni".into(), ..m.apps[1].clone() };
        m.apps.push(new);
        let first = next(&mut d, &mut m, &cfg).body.w;
        assert!((first - before).abs() < 1.0, "it begins with nothing: {first} after {before}");
        let grown = after(&mut d, &mut m, &cfg, 90).body.w;
        assert!((grown - before - cfg.dock.size - SPACING).abs() < 0.5, "{grown} {before}");
        // The one in the middle goes: no click finds it, but it is still seen.
        m.apps.remove(1);
        let f = next(&mut d, &mut m, &cfg);
        assert!((f.body.w - grown).abs() < 1.0);
        assert_eq!(d.gone.len(), 1);
        assert_eq!(d.hits.iter().filter(|(_, s)| matches!(s, Slot::App(_))).count(), 3);
        // It is back before it was gone: nothing is there twice.
        after(&mut d, &mut m, &cfg, 4);
        let back = App { key: "notlar".into(), name: "Notlar".into(), ..m.apps[0].clone() };
        m.apps.insert(1, back);
        next(&mut d, &mut m, &cfg);
        assert!(d.gone.is_empty());
        m.apps.remove(1);
        let f = after(&mut d, &mut m, &cfg, 90);
        assert!((f.body.w - before).abs() < 0.5 && d.gone.is_empty());
    }

    #[test]
    fn a_moved_app_follows_the_hand_and_the_others_make_room() {
        for edge in [DockEdge::Bottom, DockEdge::Left, DockEdge::Right] {
            let mut cfg = Config::default();
            cfg.dock.edge = edge;
            let (mut d, mut m) = (Dock::default(), model());
            after(&mut d, &mut m, &cfg, 3);
            let at = |d: &Dock, i| {
                let r = d.app_rect(i).unwrap();
                (r.cx(), r.cy())
            };
            let (a, c) = (at(&d, 0), at(&d, 2));
            let second = at(&d, 1);
            d.pointer_moved(a.0, a.1);
            d.press(a.0, a.1);
            next(&mut d, &mut m, &cfg);
            assert!(d.drag.is_none(), "a press alone moves nothing");
            d.pointer_moved(c.0, c.1);
            after(&mut d, &mut m, &cfg, 60);
            assert_eq!(d.drag, Some((0, 2)), "{edge:?}");
            // The second stands where the first was.
            let now = at(&d, 1);
            assert!((now.0 - a.0).abs() < 1.0 && (now.1 - a.1).abs() < 1.0 && now != second, "{edge:?} {now:?} {a:?}");
            assert_eq!(d.release(c.0, c.1, &m), Some(DockEffect::Reorder(0, 2)));
            // Taken over, the new order doesn't move the others once more.
            let app = m.apps.remove(0);
            m.apps.insert(2, app);
            d.pointer_left();
            next(&mut d, &mut m, &cfg);
            let there = at(&d, 0);
            assert!((there.0 - a.0).abs() < 1.0 && (there.1 - a.1).abs() < 1.0);
            // Put back where it was, it is no new order and no click either.
            let a = at(&d, 0);
            d.pointer_moved(a.0, a.1);
            d.press(a.0, a.1);
            d.pointer_moved(c.0, c.1);
            next(&mut d, &mut m, &cfg);
            d.pointer_moved(a.0, a.1);
            next(&mut d, &mut m, &cfg);
            assert_eq!(d.release(a.0, a.1, &m), None);
        }
    }

    #[test]
    fn a_download_is_followed_on_its_app_and_ends_with_a_tick() {
        let (cfg, mut d, mut m) = (Config::default(), Dock::default(), DockModel { now: 60_000, ..model() });
        after(&mut d, &mut m, &cfg, 3);
        let say = |m: &mut DockModel, goes, part| m.says = HashMap::from([(3, Says { progress: Some(Progress { goes, part }), sign: None })]);
        say(&mut m, Goes::On, 0.4);
        next(&mut d, &mut m, &cfg);
        assert_eq!((d.bars.len(), d.done.len()), (1, 0));
        assert_eq!(d.due(m.now), None, "it is drawn when it changes, not all the time");
        // One of unknown length moves by itself, a few times a second.
        say(&mut m, Goes::Busy, 0.4);
        next(&mut d, &mut m, &cfg);
        assert_eq!(d.due(m.now), Some(BUSY_STEP));
        // Given up halfway there is nothing to be glad of.
        say(&mut m, Goes::On, 0.6);
        next(&mut d, &mut m, &cfg);
        m.says.clear();
        after(&mut d, &mut m, &cfg, 60);
        assert_eq!((d.bars.len(), d.done.len(), d.restless(m.now)), (0, 0, false));
        // Done, a tick stands on it for a while.
        say(&mut m, Goes::On, 1.0);
        next(&mut d, &mut m, &cfg);
        m.says.clear();
        next(&mut d, &mut m, &cfg);
        assert!(d.done.len() == 1 && d.restless(m.now));
        after(&mut d, &mut m, &cfg, 60);
        assert_eq!((d.bars.len(), d.done.len()), (0, 1));
        m.now += DONE_MS;
        after(&mut d, &mut m, &cfg, 60);
        assert!(d.done.is_empty() && !d.restless(m.now));
        // Of two windows the one that failed is shown.
        say(&mut m, Goes::On, 0.2);
        m.says.insert(2, Says { progress: Some(Progress { goes: Goes::Failed, part: 0.9 }), sign: None });
        assert_eq!(m.progress(&m.apps[2]).unwrap().goes, Goes::Failed);
    }

    #[test]
    fn a_sign_of_the_app_s_own_is_seen_until_it_has_shrunk_away() {
        let (cfg, mut d, mut m) = (Config::default(), Dock::default(), model());
        after(&mut d, &mut m, &cfg, 3);
        m.says.insert(3, Says { progress: None, sign: Some(Logo { id: 77, full: false }) });
        let there = |f: &DockFrame| f.scene.cmds.iter().any(|c| matches!(c, hdx_renderer::Cmd::Image { id: 77, .. }));
        after(&mut d, &mut m, &cfg, 30);
        let t = resolve(&cfg.appearance, &Found::default());
        let tr = Tr::new(Lang::Tr, "");
        assert!(there(&d.frame(&m, &cfg, &t, tr)));
        m.says.clear();
        next(&mut d, &mut m, &cfg);
        assert!(there(&d.frame(&m, &cfg, &t, tr)));
        after(&mut d, &mut m, &cfg, 60);
        assert!(!there(&d.frame(&m, &cfg, &t, tr)));
    }

    #[test]
    fn a_window_that_calls_is_seen_until_it_is_in_front() {
        let (cfg, mut d, mut m) = (Config::default(), Dock::default(), model());
        after(&mut d, &mut m, &cfg, 3);
        m.calls = vec![3];
        next(&mut d, &mut m, &cfg);
        assert_eq!(d.called.len(), 1);
        assert!(d.restless(m.now));
        let ground = d.app_rect(0).unwrap().y;
        let high = (0..40)
            .map(|_| {
                next(&mut d, &mut m, &cfg);
                d.app_rect(2).unwrap().y
            })
            .fold(ground, f32::min);
        assert!(high < ground - 4.0, "it hops");
        m.now += CALLS * CALL_MS;
        next(&mut d, &mut m, &cfg);
        assert!(!d.restless(m.now), "and then rests, with its mark");
        assert_eq!(d.called.len(), 1);
        m.front = Some(3);
        next(&mut d, &mut m, &cfg);
        assert!(d.called.is_empty());
    }
}
