//! When the island opens, closes and shows itself, and how it moves there.

use std::cell::Cell;

use hdx_animation::{Eases, Feel, Spring, key};
use hdx_core::config::{Config, Meter, Style, Tab};
use hdx_core::geom::Anchor;
use hdx_core::i18n::Tr;
use hdx_core::links::{Link, suggested};
use hdx_core::lists::{minute, task_from};
use hdx_core::theme::{Backdrop, Theme, ThemeId};
use hdx_core::{RectF, Rgba};
use hdx_media::Command;
use hdx_renderer::drop::breaks_at;
use hdx_renderer::path::Shape;
use hdx_renderer::{Drop, Paint, Path, Scene};

use crate::model::{Answer, Kind, Model, Peek, TimerMode};
use crate::motion::LIFE_MS;
use crate::told::Told;
use crate::view::{self, Action, Beside, Face, Hit, Look, Quick};
use crate::written::{self, Typing, copies};
use hdx_core::shelf::To;
use hdx_core::wallpapers::{Pick, Section};

/// Room around the body for its shadow and for springs that swing past.
pub const MARGIN: f32 = 40.0;

/// The hollow corners where a notch meets the screen's edge.
pub const SHOULDER: f32 = 10.0;

/// Between the island and the drop beside it.
const GAP: f32 = 9.0;
/// Where the neck between them breaks, in parts of the drop's way: past its
/// place, from where it springs back. Without any bounce just before it.
const BREAKS: (f32, f32) = (1.05, 0.975);
/// On its way back they take hold of each other this near, in units.
const HOLD: f32 = 3.5;
/// One wave of a playing song's line passes in this many milliseconds, as
/// in PixelPerch.
const WAVE_MS: u64 = 1_400;
/// How often the closed island is drawn while it only goes on by itself:
/// with a song, and with a timer. The clock alone keeps still.
const ALIVE_MS: (u64, u64) = (33, 50);

/// What the island asks of the program around it.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Media(Command),
    SetVolume(f32),
    ToggleMute,
    OpenSettings,
    SetTheme(ThemeId),
    GamingMode,
    Toggle(Quick),
    /// Somebody wants to type: the keys have to come here.
    Keyboard,
    /// The search field says something else; `Model::found` is out of date.
    Find(String),
    Open(Answer),
    /// A page of the AI tab.
    Browse(Link),
    Copy(String),
    /// `Model::lists` has changed.
    Lists,
    /// End every process of this name.
    End(String),
    /// The weather's place, as typed.
    SetPlace(String),
    /// The weather where the machine is: Windows is asked for that.
    Locate,
    /// A picture of the screen; `true` of a part of it, with Windows' tool.
    Shot(bool),
    Convert(String, To),
    /// Shows a file in its folder.
    Reveal(String),
    /// Drags a file of the shelf out of the island.
    DragOut(String),
    /// `Model::shelf` has changed.
    Shelf,
    /// Another section of wallpapers.
    WallSection(Section),
    /// This one on the desktop.
    SetWall(Pick),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Escape,
    Left,
    Right,
    Next,
    Previous,
    Enter,
    Space,
    Up,
    Down,
    Backspace,
    Delete,
    Home,
    End,
    SelectAll,
}

/// One picture of the island.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub scene: Scene,
    pub body: RectF,
    pub radius: f32,
    pub backdrop: Backdrop,
    /// A notch: square where it meets the upper edge, with shoulders.
    pub hangs: bool,
    /// What parts from it, or has.
    pub drop: Option<Drop>,
    /// How much liquid glass diffuses what is behind, in units.
    pub soft: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    Closed,
    Peek { what: Peek, until: u64 },
    Open,
}

pub struct Island {
    mode: Mode,
    tab: Tab,
    /// Months away from this one, on the Calendar tab.
    month: i32,
    w: Spring,
    h: Spring,
    radius: Spring,
    /// From the last face to this one, 0 to 1.
    turn: Spring,
    last_face: Option<Face>,
    /// The face drawn last.
    shown: Face,
    /// Where the dot under the tabs is, counted in tabs.
    dot: Spring,
    /// Animations are off.
    still: bool,
    /// Nothing but the song's line moved with the last step.
    flows: bool,
    typing: Typing,
    /// Shown once the island closes: it rang while it was open.
    later: Option<Peek>,
    /// The tab's contents coming in, 0 to 1.
    arrive: Spring,
    /// Where the edge light is.
    light: Spring,
    pointer: Option<(f32, f32)>,
    pressed: Option<(f32, f32)>,
    /// The file chosen on the shelf.
    shelf_pick: Option<usize>,
    /// What was there.
    aimed: Option<Action>,
    /// The slider being dragged.
    held: Option<Hit>,
    /// Shown instead of the player's own position until it answers.
    seek: Option<(f32, u64)>,
    /// When the pointer came onto the closed island, or left the open one.
    since: Option<u64>,
    /// The pointer must leave before hovering opens it again.
    sated: bool,
    /// Opened from the keyboard: the pointer being elsewhere doesn't close it.
    by_key: bool,
    focus: Option<usize>,
    hits: Vec<Hit>,
    placed: bool,
    ease: Eases,
    /// What the last colours give way to, and how far that has come.
    look: Option<(Theme, Theme)>,
    fade: Spring,
    /// The side the open tab comes from.
    side: f32,
    /// News ring out, and a press spreads from where it was.
    ring: Spring,
    ripple: Spring,
    /// The open tab, and since when it is seen.
    seen: (Option<Tab>, u64),
    /// What the drop beside it says, also on its way back.
    told_beside: Option<Beside>,
    /// How far it has parted from the island.
    parted: Spring,
    /// A neck still holds it, or holds it again; how much the neck is
    /// hollowed, or what is left of it; and how the drop trembles after it
    /// has broken.
    joined: bool,
    hollow: Spring,
    tremble: Spring,
    touched: (f32, f32),
    /// Where the light was last.
    lit: Option<(f32, f32)>,
    /// What the last update brought is open, and the tab that comes back
    /// after it.
    news: Option<Tab>,
    /// How far down it has been read, in units.
    read: f32,
    /// The version whose news have still to be told: something else may come
    /// between them.
    due: Option<String>,
}

impl Default for Island {
    fn default() -> Self {
        Self {
            mode: Mode::Closed,
            tab: Tab::Media,
            month: 0,
            w: Spring::at(0.0),
            h: Spring::at(0.0),
            radius: Spring::at(0.0),
            turn: Spring::at(1.0),
            last_face: None,
            shown: Face::Closed,
            dot: Spring::at(0.0),
            still: false,
            flows: false,
            typing: Typing::default(),
            later: None,
            arrive: Spring::at(1.0),
            light: Spring::at(0.0),
            pointer: None,
            pressed: None,
            shelf_pick: None,
            aimed: None,
            held: None,
            seek: None,
            since: None,
            sated: false,
            by_key: false,
            focus: None,
            hits: Vec::new(),
            placed: false,
            ease: Eases::default(),
            look: None,
            fade: Spring::at(1.0),
            side: 0.0,
            ring: Spring::at(1.0),
            ripple: Spring::at(1.0),
            seen: (None, 0),
            told_beside: None,
            parted: Spring::at(0.0),
            joined: true,
            hollow: Spring::at(0.0),
            tremble: Spring::at(0.0),
            touched: (0.0, 0.0),
            lit: None,
            news: None,
            read: 0.0,
            due: None,
        }
    }
}

impl Frame {
    pub fn shape(&self) -> Shape {
        Shape { rect: self.body, radius: self.radius, shoulder: self.hangs.then_some(SHOULDER), drop: self.drop }
    }
}

impl Island {
    pub fn is_open(&self) -> bool {
        self.mode == Mode::Open
    }

    pub fn tab(&self) -> Tab {
        self.tab
    }

    /// Something goes on that is worth a look: a song or a timer.
    pub fn busy(model: &Model, cfg: &Config) -> bool {
        model.timers.running() || model.work.is_some() || (cfg.island.show_media && model.track.as_ref().is_some_and(|t| t.playing))
    }

    fn face(&self, model: &Model, cfg: &Config) -> Face {
        match self.mode {
            // Over a game only what rings is worth more than the strip.
            Mode::Closed if model.frames.is_some() => Face::Strip,
            Mode::Peek { what, .. } if model.frames.is_some() && !matches!(what, Peek::TimerDone | Peek::PhaseDone(_) | Peek::Reminder) => Face::Strip,
            // A Hyper Island is only there when it is needed.
            Mode::Closed if cfg.island.style == Style::Hyper && self.pointer.is_none() && !Self::busy(model, cfg) => Face::Line,
            Mode::Closed => Face::Closed,
            Mode::Peek { what, .. } => Face::Peek(what),
            Mode::Open if self.news.is_some() => Face::News,
            Mode::Open => Face::Open,
        }
    }

    /// "Islera was updated" is what it says now.
    fn announces(&self, model: &Model) -> bool {
        matches!(self.mode, Mode::Peek { what: Peek::Told, .. }) && matches!(model.told, Told::Version(_))
    }

    /// Opens it on what the last update brought.
    pub fn open_news(&mut self, cfg: &Config, by_key: bool) {
        self.open(cfg, by_key);
        self.typing.on = false;
        // A tab that keeps still and takes no words, behind it.
        self.news = Some(std::mem::replace(&mut self.tab, Tab::Calendar));
        self.read = 0.0;
        self.due = None;
    }

    fn leave_news(&mut self) {
        if let Some(t) = self.news.take() {
            self.tab = t;
        }
    }

    pub fn open(&mut self, cfg: &Config, by_key: bool) {
        self.leave_news();
        if !cfg.island.tabs.contains(&self.tab) {
            self.tab = cfg.island.tabs.first().copied().unwrap_or(Tab::Home);
        }
        self.month = 0;
        self.since = None;
        self.focus = None;
        self.by_key = by_key;
        self.typing.on = by_key && self.typing.field(self.tab).is_some();
        self.typing.loaded = false;
        self.typing.adding = false;
        self.side = 0.0;
        self.arrive.jump(0.2);
        self.arrive.target = 1.0;
        self.dot.jump(self.tab_place(cfg));
        self.mode = Mode::Open;
    }

    pub fn close(&mut self) {
        self.leave_news();
        self.held = None;
        self.pressed = None;
        self.since = None;
        self.focus = None;
        self.typing.on = false;
        self.typing.placing = false;
        self.typing.ending = None;
        self.sated = self.pointer.is_some();
        self.mode = Mode::Closed;
    }

    pub fn toggle(&mut self, model: &Model, cfg: &Config) {
        if self.is_open() {
            self.close()
        } else if self.announces(model) {
            self.open_news(cfg, true)
        } else {
            self.open_at(model, cfg, true)
        }
    }

    /// Opens it where one wants to be: at the song while one plays, else
    /// where it was left.
    fn open_at(&mut self, model: &Model, cfg: &Config, by_key: bool) {
        // On the drop beside it, one wants what that tells of.
        let beside = self.pointer.filter(|_| !by_key).and_then(|(x, y)| {
            let b = Beside::of(model, cfg).filter(|_| self.shown == Face::Closed)?;
            self.drop_at(model, cfg).inset(-GAP / 2.0).contains(x, y).then(|| b.tab())
        });
        if let Some(tab) = beside.filter(|t| cfg.island.tabs.contains(t)) {
            self.tab = tab;
        } else if model.track.as_ref().is_some_and(|t| t.playing) && cfg.island.show_media && cfg.island.tabs.contains(&Tab::Media) {
            self.tab = Tab::Media;
        }
        self.open(cfg, by_key);
    }

    /// Where the drop beside the closed island has its place.
    fn drop_at(&self, model: &Model, cfg: &Config) -> RectF {
        Self::drop_beside(self.closed_body(model, cfg, 1.0))
    }

    /// The same next to a body on its way.
    fn drop_beside(b: RectF) -> RectF {
        let r = Self::drop_size(b.h);
        RectF::new(b.right() + GAP, b.cy() - r, 2.0 * r, 2.0 * r)
    }

    /// The drop's radius beside an island `h` high.
    fn drop_size(h: f32) -> f32 {
        h.min(32.0) / 2.0
    }

    /// How far its middle goes, from the middle of the island's round end.
    fn drop_way(h: f32) -> f32 {
        h / 2.0 + GAP + Self::drop_size(h)
    }

    /// The two stand in the middle together: so far to the left goes the
    /// island for a drop that is `k` of its way out.
    fn aside(h: f32, k: f32) -> f32 {
        (GAP / 2.0 + Self::drop_size(h)) * k.clamp(0.0, 1.0)
    }

    /// The closed island, with a drop `k` of its way out of it.
    fn closed_body(&self, model: &Model, cfg: &Config, k: f32) -> RectF {
        let (cw, ch) = Self::canvas(cfg);
        let (w, h) = view::size(Face::Closed, model, cfg);
        cfg.island.place().place(cw, ch, w, h, cfg.island.away()).offset(-Self::aside(h, k), 0.0)
    }

    /// Opens it on the Overview with the field for the weather's place; the
    /// keyboard has to be given to it.
    pub fn ask_place(&mut self, cfg: &Config) {
        self.open(cfg, true);
        self.set_tab(Tab::Home);
        self.start_placing();
    }

    fn start_placing(&mut self) {
        self.typing.placing = true;
        self.typing.place = hdx_core::field::Field::default();
        self.typing.on = true;
    }

    fn set_place(&mut self) -> Option<Effect> {
        let text = self.typing.place.take();
        self.typing.placing = false;
        self.typing.on = false;
        (!text.trim().is_empty()).then(|| Effect::SetPlace(text.trim().to_string()))
    }

    /// It is as far up, or down, as it goes: the island gives a little and
    /// springs back.
    pub fn nudge(&mut self) {
        self.w.value += 14.0;
    }

    /// Whether a change of the volume can be seen on it: for a moment while
    /// it is closed, on a slider while it is open.
    pub fn shows_volume(&self) -> bool {
        !self.is_open() || matches!(self.tab, Tab::Media | Tab::Controls)
    }

    /// Shows `what` for a moment, unless the island is open anyway.
    pub fn peek(&mut self, what: Peek, now: u64) {
        if !self.is_open() {
            self.mode = Mode::Peek { what, until: now + what.stays_ms() };
            if !matches!(what, Peek::Volume | Peek::Copied | Peek::Told) {
                self.ring.jump(0.0);
                self.ring.target = 1.0;
            }
        } else if matches!(what, Peek::TimerDone | Peek::PhaseDone(_) | Peek::Reminder) {
            self.later = Some(what);
        }
    }

    /// Something about the machine is worth a moment, if it is wanted.
    pub fn tell(&mut self, told: Told, model: &mut Model, cfg: &Config) {
        if let Told::Version(v) = &told {
            self.due = Some(v.clone());
        }
        // What rang comes first, and a charger dims the screen by itself.
        let busy = match self.mode {
            Mode::Peek { what: Peek::TimerDone | Peek::PhaseDone(_) | Peek::Reminder, .. } => true,
            Mode::Peek { what: Peek::Power, .. } => matches!(told, Told::Brightness(_)),
            _ => false,
        };
        if busy || self.is_open() || !told.wanted(cfg) {
            return;
        }
        let until = model.now + told.stays_ms();
        model.told = told;
        self.peek(Peek::Told, model.now);
        self.mode = Mode::Peek { what: Peek::Told, until };
        if self.announces(model) {
            self.ring.jump(0.0);
            self.ring.target = 1.0;
        }
    }

    /// On to `tab`, its contents coming in anew.
    /// Where `a` can be clicked in the last frame.
    pub fn place_of(&self, a: &Action) -> Option<RectF> {
        self.hits.iter().find(|h| h.action == *a).map(|h| h.rect)
    }

    /// Opens it on `tab`, as when files are dragged over it.
    pub fn show_tab(&mut self, tab: Tab, cfg: &Config) {
        if !self.is_open() {
            self.open(cfg, false);
        }
        self.set_tab(tab);
    }

    pub fn set_tab(&mut self, tab: Tab) {
        self.leave_news();
        if tab != self.tab {
            self.tab = tab;
            self.typing.pick = 0;
            self.typing.top = 0;
            self.typing.ending = None;
            self.typing.adding = false;
            self.typing.on &= self.typing.field(tab).is_some();
            self.month = 0;
            self.arrive.jump(0.0);
            self.arrive.target = 1.0;
        }
    }

    fn tab_place(&self, cfg: &Config) -> f32 {
        cfg.island.tabs.iter().position(|t| *t == self.tab).unwrap_or(0) as f32
    }

    fn step_tab(&mut self, cfg: &Config, by: isize) {
        let tabs = &cfg.island.tabs;
        let at = tabs.iter().position(|t| *t == self.tab).unwrap_or(0) as isize;
        if !tabs.is_empty() {
            self.set_tab(tabs[(at + by).rem_euclid(tabs.len() as isize) as usize]);
        }
    }

    /// Text was typed or pasted.
    pub fn typed(&mut self, text: &str, model: &mut Model) -> Option<Effect> {
        if !self.is_open() {
            return None;
        }
        let tab = self.tab;
        self.typing.load_note(model);
        let f = self.typing.field_mut(tab)?;
        f.insert(text, tab == Tab::Notes);
        self.typing.on = true;
        self.focus = None;
        self.edited(model)
    }

    /// The form for another shortcut is open.
    pub fn adding(&self) -> bool {
        self.is_open() && self.tab == Tab::Ai && self.typing.adding
    }

    /// The pointer was taken away in the middle of something.
    pub fn cancel(&mut self) {
        self.held = None;
        self.pressed = None;
        self.aimed = None;
    }

    /// What is being searched for.
    pub fn query(&self) -> &str {
        &self.typing.query.text
    }

    /// The text in the field, while all of it is selected.
    pub fn selected(&self) -> Option<&str> {
        let f = self.typing.field(self.tab).filter(|f| self.typing.on && f.all)?;
        Some(&f.text)
    }

    /// The keys go to another window now.
    pub fn lost_keyboard(&mut self) {
        self.typing.on = false;
        self.by_key = false;
        if self.is_open() && self.pointer.is_none() && self.since.is_none() {
            self.since = Some(0);
        }
    }

    /// After a field has changed.
    fn edited(&mut self, model: &mut Model) -> Option<Effect> {
        match self.tab {
            Tab::Search => {
                self.typing.pick = 0;
                self.typing.top = 0;
                Some(Effect::Find(self.typing.query.text.clone()))
            }
            Tab::Clipboard => {
                self.typing.pick = 0;
                self.typing.top = 0;
                None
            }
            Tab::Notes => {
                let notes = &mut model.lists.notes;
                match notes.get_mut(self.typing.at) {
                    Some(n) => n.clone_from(&self.typing.note.text),
                    None => {
                        notes.push(self.typing.note.text.clone());
                        self.typing.at = notes.len() - 1;
                    }
                }
                Some(Effect::Lists)
            }
            Tab::Ai => {
                self.typing.wrong = None;
                None
            }
            _ => None,
        }
    }

    /// Something half written keeps the island open.
    fn holds(&self) -> bool {
        self.by_key || self.held.is_some() || (self.typing.on && self.typing.field(self.tab).is_some_and(|f| !f.is_empty()))
    }

    /// A key while a field is typed into; `None` when it isn't one for it.
    fn edit(&mut self, key: Key, model: &mut Model, cfg: &Config) -> Option<Option<Effect>> {
        if !self.typing.on || self.focus.is_some() {
            return None;
        }
        let tab = self.tab;
        let notes = tab == Tab::Notes;
        let chosen = self.typing.pick;
        let f = self.typing.field_mut(tab)?;
        match key {
            // An address is about to be written: not the moment to leave.
            Key::Left | Key::Right if f.is_empty() && tab == Tab::Ai => {}
            Key::Left | Key::Right if f.is_empty() => return None,
            Key::Left => f.left(),
            Key::Right => f.right(),
            Key::Home => f.home(),
            Key::End => f.end(),
            Key::SelectAll => f.all = true,
            Key::Up | Key::Down if notes => f.line(key == Key::Down),
            Key::Up | Key::Down => {
                let (n, fit) = written::rows(tab, cfg, model, &self.typing);
                let t = &mut self.typing;
                t.pick = if key == Key::Down { (t.pick + 1).min(n.saturating_sub(1)) } else { t.pick.saturating_sub(1) };
                t.top = t.top.clamp((t.pick + 1).saturating_sub(fit), t.pick);
            }
            Key::Backspace => {
                f.backspace();
                return Some(self.edited(model));
            }
            Key::Delete => {
                f.delete();
                return Some(self.edited(model));
            }
            Key::Enter if notes => {
                f.insert(
                    "
", true,
                );
                return Some(self.edited(model));
            }
            Key::Enter => {
                return Some(match tab {
                    Tab::Home => self.set_place(),
                    Tab::Search => self.act(Action::Found(chosen), model),
                    Tab::Clipboard => self.act(Action::Copy(chosen), model),
                    Tab::Ai => self.act(Action::AiAdd, model),
                    _ if f.text.trim().is_empty() => None,
                    _ => {
                        let text = f.take();
                        model.lists.tasks.push(task_from(&text, &model.moment));
                        model.lists.sort();
                        Some(Effect::Lists)
                    }
                });
            }
            Key::Escape if !notes && !f.is_empty() => {
                f.take();
                return Some(self.edited(model));
            }
            Key::Escape if tab == Tab::Ai => return Some(self.act(Action::AiCancel, model)),
            Key::Escape if tab == Tab::Home => {
                self.typing.placing = false;
                self.typing.on = false;
                return Some(None);
            }
            // The letter itself comes by `typed`.
            Key::Space => {}
            Key::Escape | Key::Next | Key::Previous => return None,
        }
        Some(None)
    }

    // ---- The pointer, in the canvas' units ----------------------------

    pub fn pointer_moved(&mut self, x: f32, y: f32, model: &Model) -> Option<Effect> {
        let was = self.pointer.replace((x, y));
        if was.is_none() && !self.is_open() {
            self.since = Some(model.now);
        }
        if self.is_open() {
            self.since = None;
            self.by_key = false;
        }
        if let Some(h) = self.held.clone() {
            return self.slide(&h, x, model);
        }
        let far = |(px, py): (f32, f32)| (px - x).hypot(py - y) > 6.0;
        // A file of the shelf, pulled away, goes with the pointer.
        if let (Some(p), Some(Action::ShelfPick(i))) = (self.pressed, self.aimed)
            && far(p)
            && let Some(f) = model.shelf.get(usize::from(i)).filter(|f| !f.gone)
        {
            self.pressed = None;
            self.aimed = None;
            return Some(Effect::DragOut(f.path.clone()));
        }
        // Discard a long bare drag without moving, closing or activating the island.
        if self.aimed.is_none() && self.pressed.is_some_and(far) {
            self.pressed = None;
        }
        None
    }

    pub fn pointer_left(&mut self, now: u64) {
        self.pointer = None;
        self.sated = false;
        if self.held.is_none() {
            self.pressed = None;
            self.since = self.is_open().then_some(now);
        }
    }

    pub fn press(&mut self, x: f32, y: f32, model: &Model) -> Option<Effect> {
        self.pressed = Some((x, y));
        if self.is_open() {
            self.touched = (x, y);
            self.ripple.jump(0.0);
            self.ripple.target = 1.0;
        }
        self.focus = None;
        self.aimed = self.hits.iter().rev().find(|h| h.rect.contains(x, y)).map(|h| h.action);
        let hit = self.hits.iter().rev().find(|h| h.rect.contains(x, y)).cloned()?;
        if hit.slider {
            self.held = Some(hit.clone());
            return self.slide(&hit, x, model);
        }
        None
    }

    pub fn release(&mut self, x: f32, y: f32, model: &mut Model, cfg: &Config) -> Option<Effect> {
        let pressed = self.pressed.take();
        if let Some(h) = self.held.take() {
            let effect = match h.action {
                Action::Seek => {
                    let part = h.part(x);
                    self.seek = Some((part, model.now + 1_500));
                    Some(Effect::Media(Command::Seek(part)))
                }
                _ => None,
            };
            if self.pointer.is_none() {
                self.since = Some(model.now);
            }
            return effect;
        }
        pressed?;
        if !self.is_open() {
            if self.announces(model) {
                self.open_news(cfg, false)
            } else {
                self.open_at(model, cfg, false)
            }
            return None;
        }
        // Down and up on the same thing, also when it moves meanwhile.
        let hit = self.hits.iter().rev().find(|h| h.rect.contains(x, y)).cloned()?;
        (self.aimed.take() == Some(hit.action)).then(|| self.act(hit.action, model)).flatten()
    }

    /// The wheel turns the volume, and the months on the calendar.
    pub fn wheel(&mut self, up: bool, model: &Model) -> Option<Effect> {
        if self.news.is_some() {
            self.read = (self.read + if up { -54.0 } else { 54.0 }).max(0.0);
            return None;
        }
        if self.is_open() && self.tab == Tab::Calendar {
            self.month += if up { -1 } else { 1 };
            return None;
        }
        if self.is_open() && matches!(self.tab, Tab::Search | Tab::Ai | Tab::Todo | Tab::Notes | Tab::Clipboard | Tab::Wallpapers | Tab::Shelf) {
            let t = &mut self.typing;
            t.top = if up { t.top.saturating_sub(1) } else { t.top.saturating_add(1) };
            return None;
        }
        let v = model.volume?;
        Some(Effect::SetVolume((v.level + if up { 0.02 } else { -0.02 }).clamp(0.0, 1.0)))
    }

    fn slide(&mut self, h: &Hit, x: f32, model: &Model) -> Option<Effect> {
        let part = h.part(x);
        match h.action {
            Action::Volume => Some(Effect::SetVolume(part)),
            Action::Seek => {
                // Only the picture moves; the player is asked once, on release.
                self.seek = Some((part, model.now + 60_000));
                None
            }
            _ => None,
        }
    }

    // ---- Keys ----------------------------------------------------------

    pub fn key(&mut self, key: Key, model: &mut Model, cfg: &Config) -> Option<Effect> {
        if !self.is_open() {
            return None;
        }
        if self.news.is_some() {
            match key {
                Key::Up => self.read -= 36.0,
                Key::Down => self.read += 36.0,
                Key::Home => self.read = 0.0,
                Key::End => self.read = f32::MAX,
                Key::Escape | Key::Enter | Key::Space => self.close(),
                _ => {}
            }
            self.read = self.read.max(0.0);
            return None;
        }
        if let Some(done) = self.edit(key, model, cfg) {
            return done;
        }
        let n = self.hits.len();
        let (rows, fit) = written::rows(self.tab, cfg, model, &self.typing);
        let key = match key {
            Key::Up => Key::Previous,
            Key::Down => Key::Next,
            k => k,
        };
        match key {
            Key::Escape => self.close(),
            Key::Left => self.step_tab(cfg, -1),
            Key::Right => self.step_tab(cfg, 1),
            // Past the last shortcut in sight, and back before the first.
            Key::Next if self.tab == Tab::Ai && n > 0 && self.focus == Some(n - 1) && self.typing.top + fit < rows => {
                self.typing.top += 1;
                self.focus = Some(n.saturating_sub(written::columns(model)));
            }
            Key::Previous
                if self.tab == Tab::Ai
                    && self.typing.top > 0
                    && self.focus.and_then(|f| self.hits.get(f)).is_some_and(|h| h.action == Action::Ai(self.typing.top * written::columns(model))) =>
            {
                self.typing.top -= 1;
                self.focus = self.focus.map(|f| f + written::columns(model) - 1);
            }
            Key::Next if n > 0 => self.focus = Some(self.focus.map_or(0, |f| (f + 1) % n)),
            Key::Previous if n > 0 => self.focus = Some(self.focus.map_or(n - 1, |f| (f + n - 1) % n)),
            // The pointer has a cross for it.
            Key::Delete => {
                if let Some(Action::Ai(i)) = self.focus.and_then(|f| self.hits.get(f)).map(|h| h.action) {
                    return self.act(Action::AiRemove(i), model);
                }
            }
            Key::Enter | Key::Space => {
                let hit = self.focus.and_then(|f| self.hits.get(f)).cloned();
                return match hit {
                    Some(h) if h.slider => None,
                    Some(h) => self.act(h.action, model),
                    None if self.tab == Tab::Timers => self.act(Action::TimerToggle, model),
                    None => self.act(Action::Media(Command::PlayPause), model),
                };
            }
            _ => {}
        }
        None
    }

    fn act(&mut self, a: Action, model: &mut Model) -> Option<Effect> {
        let now = model.now;
        let t = &mut model.timers;
        match a {
            Action::Tab(tab) => {
                self.typing.placing = false;
                self.set_tab(tab);
                // Notes are read more often than written.
                if self.typing.field(tab).is_some() && tab != Tab::Notes {
                    self.typing.on = true;
                    return Some(Effect::Keyboard);
                }
            }
            Action::Field => {
                self.typing.on = true;
                return Some(Effect::Keyboard);
            }
            Action::Found(i) => {
                let f = model.found.get(i)?.clone();
                self.typing.query.take();
                self.close();
                return Some(if f.kind == Kind::Sum { Effect::Copy(f.name) } else { Effect::Open(f) });
            }
            Action::AtHand(i) => {
                let a = model.at_hand.get(i)?.0.clone();
                self.close();
                return Some(Effect::Open(a));
            }
            Action::Ai(i) => {
                let link = model.lists.ai.get(i)?.clone();
                self.close();
                return Some(Effect::Browse(link));
            }
            Action::AiRemove(i) => {
                if i < model.lists.ai.len() {
                    model.lists.ai.remove(i);
                }
                self.focus = None;
                return Some(Effect::Lists);
            }
            Action::AiNew => {
                self.typing.form(true);
                return Some(Effect::Keyboard);
            }
            Action::AiCancel => self.typing.form(false),
            Action::AiAdd => {
                let have = &mut model.lists.ai;
                let why = match Link::read(&self.typing.link.text) {
                    None => "ai.bad",
                    Some(l) if have.iter().any(|h| h.url == l.url) => "ai.have",
                    Some(l) => {
                        have.push(l);
                        self.typing.form(false);
                        // As far down as it goes: that is where it is.
                        self.typing.top = usize::MAX;
                        return Some(Effect::Lists);
                    }
                };
                self.typing.wrong = Some((why, self.typing.wrong.map_or(0, |w| w.1) + 1));
                self.typing.on = true;
                return Some(Effect::Keyboard);
            }
            Action::AiSuggested(i) => {
                model.lists.ai.push(suggested(&model.lists.ai).into_iter().nth(i)?);
                return Some(Effect::Lists);
            }
            Action::TaskDone(i) => {
                let t = model.lists.tasks.get_mut(i)?;
                t.done = !t.done;
                model.lists.sort();
                return Some(Effect::Lists);
            }
            Action::TaskRemove(i) => {
                if i < model.lists.tasks.len() {
                    model.lists.tasks.remove(i);
                }
                return Some(Effect::Lists);
            }
            Action::TasksClear => {
                model.lists.tasks.retain(|t| !t.done);
                return Some(Effect::Lists);
            }
            Action::Note(i) => {
                self.typing.go_to_note(i);
                self.typing.on = false;
            }
            Action::NoteNew => {
                let notes = &mut model.lists.notes;
                notes.retain(|n| !n.trim().is_empty());
                notes.insert(0, String::new());
                self.typing.go_to_note(0);
                self.typing.top = 0;
                self.typing.on = true;
                return Some(Effect::Keyboard);
            }
            Action::NoteRemove => {
                if self.typing.at < model.lists.notes.len() {
                    model.lists.notes.remove(self.typing.at);
                }
                self.typing.go_to_note(self.typing.at.saturating_sub(1));
                self.typing.on = false;
                return Some(Effect::Lists);
            }
            Action::Copy(i) => {
                let (text, _) = copies(model, &self.typing.filter.text).into_iter().nth(i)?;
                self.typing.filter.take();
                self.close();
                return Some(Effect::Copy(text));
            }
            Action::CopyPin(i) => {
                let (text, pinned) = copies(model, &self.typing.filter.text).into_iter().nth(i)?;
                if pinned {
                    model.lists.pins.retain(|p| *p != text);
                    model.push_copy(text);
                } else {
                    model.lists.pins.push(text);
                }
                return Some(Effect::Lists);
            }
            Action::CopyRemove(i) => {
                let (text, pinned) = copies(model, &self.typing.filter.text).into_iter().nth(i)?;
                model.copies.retain(|c| *c != text);
                model.lists.pins.retain(|c| *c != text);
                return pinned.then_some(Effect::Lists);
            }
            Action::End(i) => {
                let p = model.processes.iter().find(|p| key(&p.name) == i)?;
                if self.typing.ending.as_ref() == Some(&p.name) {
                    return self.typing.ending.take().map(Effect::End);
                }
                self.typing.ending = Some(p.name.clone());
            }
            Action::Media(c) => return Some(Effect::Media(c)),
            Action::Mute => return Some(Effect::ToggleMute),
            Action::Settings => {
                self.close();
                return Some(Effect::OpenSettings);
            }
            Action::Theme(id) => return Some(Effect::SetTheme(id)),
            Action::Place => {
                self.start_placing();
                return Some(Effect::Keyboard);
            }
            Action::PlaceSet => return self.set_place(),
            Action::PlaceHere => {
                self.typing.placing = false;
                self.typing.on = false;
                return Some(Effect::Locate);
            }
            Action::Shot(part) => {
                self.close();
                return Some(Effect::Shot(part));
            }
            Action::ShelfPick(i) => {
                let i = usize::from(i);
                self.shelf_pick = (self.shelf_pick != Some(i) && i < model.shelf.len()).then_some(i);
            }
            Action::ShelfConvert(to) => {
                if let Some(f) = self.shelf_pick.and_then(|i| model.shelf.get(i)).filter(|_| model.work.is_none()) {
                    let path = f.path.clone();
                    model.work = Some((path.clone(), to, 0.0));
                    model.shelf_said = None;
                    return Some(Effect::Convert(path, to));
                }
            }
            Action::ShelfReveal => {
                if let Some(f) = self.shelf_pick.and_then(|i| model.shelf.get(i)) {
                    return Some(Effect::Reveal(f.path.clone()));
                }
            }
            Action::ShelfRemove => {
                if let Some(i) = self.shelf_pick.take().filter(|i| *i < model.shelf.len()) {
                    model.shelf.remove(i);
                    return Some(Effect::Shelf);
                }
            }
            Action::ShelfClear => {
                self.shelf_pick = None;
                model.shelf.clear();
                return Some(Effect::Shelf);
            }
            Action::WallSection(s) => {
                self.typing.top = 0;
                if s != model.walls.section {
                    return Some(Effect::WallSection(s));
                }
            }
            Action::Wall(i) => {
                let w = &model.walls;
                let pick = if i == 0 { Some(Pick::Yours) } else { w.pictures.get(usize::from(i) - 1).map(|p| Pick::Picture(p.id.clone())) };
                if let Some(p) = pick.filter(|p| w.busy.is_none() && *p != w.current) {
                    return Some(Effect::SetWall(p));
                }
            }
            Action::NewsDone => self.close(),
            Action::Gaming => {
                self.close();
                return Some(Effect::GamingMode);
            }
            Action::Month(by) => self.month += by,
            Action::Today => self.month = 0,
            Action::TimerMode(m) => t.mode = m,
            Action::TimerToggle => match t.mode {
                TimerMode::Countdown => t.countdown.toggle(now),
                TimerMode::Stopwatch => t.stopwatch.toggle(now),
                TimerMode::Pomodoro => t.pomodoro.count.toggle(now),
            },
            Action::TimerReset => match t.mode {
                TimerMode::Countdown => t.countdown.reset(),
                TimerMode::Stopwatch => t.stopwatch.reset(),
                TimerMode::Pomodoro => t.pomodoro = Default::default(),
            },
            Action::TimerSkip => t.pomodoro.skip(),
            Action::CountdownSet(min) => t.countdown.set(u64::from(min) * 60_000),
            Action::CountdownStart(min) => {
                t.mode = TimerMode::Countdown;
                t.countdown.set(u64::from(min) * 60_000);
                t.countdown.toggle(now);
            }
            Action::CountdownToggle => t.countdown.toggle(now),
            Action::CountdownReset => t.countdown.reset(),
            Action::Quick(q) => return Some(Effect::Toggle(q)),
            Action::CountdownAdjust(min) => t.countdown.adjust(i64::from(min) * 60_000),
            Action::Seek | Action::Volume => {}
        }
        None
    }

    // ---- Time ----------------------------------------------------------

    /// Does what is due by now: opens after a hover, closes after the pointer
    /// left, ends a peek, notices timers that have run out. Call it on every
    /// wake; `wake_in` says when that has to be. True when a timer has rung.
    pub fn advance(&mut self, model: &mut Model, cfg: &Config) -> bool {
        let now = model.now;
        if let Some(since) = self.since {
            let over = |ms: u32| now.saturating_sub(since) >= u64::from(ms);
            match self.mode {
                Mode::Open if self.holds() => {}
                Mode::Open if over(cfg.island.close_delay_ms) => self.close(),
                Mode::Open => {}
                // There to be read, not in the way: only a click opens it.
                _ if self.announces(model) => {}
                _ if cfg.island.open_on_hover && !self.sated && self.pressed.is_none() && over(cfg.island.hover_delay_ms) => self.open_at(model, cfg, false),
                _ => {}
            }
        }
        if let Mode::Peek { until, .. } = self.mode
            && now >= until
        {
            // Under the strip of a game nobody has seen it.
            if self.announces(model) && model.frames.is_none() {
                self.due = None;
            }
            if self.announces(model) && self.pointer.is_some() {
                self.mode = Mode::Peek { what: Peek::Told, until: now + 1_500 };
            } else {
                self.mode = Mode::Closed;
            }
        }
        if self.seek.is_some_and(|(_, until)| now >= until) {
            self.seek = None;
        }
        let mut rang = false;
        if let Some(text) = model.lists.take_due(minute(&model.moment)) {
            model.reminder = text;
            self.peek(Peek::Reminder, now);
            rang = true;
        }
        if self.mode == Mode::Closed
            && let Some(p) = self.later.take()
        {
            self.peek(p, now);
        }
        // Something came between: once more, from the start.
        if self.mode == Mode::Closed
            && model.frames.is_none()
            && let Some(v) = self.due.take()
        {
            self.tell(Told::Version(v), model, cfg);
        }
        if model.timers.countdown.take_finished(now) {
            self.peek(Peek::TimerDone, now);
            rang = true;
        }
        if let Some(p) = model.timers.pomodoro.take_finished(now) {
            self.peek(Peek::PhaseDone(p), now);
            rang = true;
        }
        rang
    }

    /// Milliseconds until something changes by itself.
    pub fn wake_in(&self, model: &Model, cfg: &Config) -> u64 {
        let now = model.now;
        let m = &model.moment;
        let mut next = u64::from(60 - m.second.min(59)) * 1000;
        let mut by = |ms: u64| next = next.min(ms.max(1));
        let playing = model.track.as_ref().is_some_and(|t| t.playing && t.duration_ms > 0);
        let shows_track = self.is_open() || (cfg.island.show_media && cfg.island.edge_light);
        if cfg.island.show_seconds || model.timers.running() || (playing && shows_track) {
            by(1000);
        }
        // The clock alone keeps still: it changes once a minute, and then only
        // the digit that changes rolls.
        if self.alive(model, cfg) {
            if cfg.island.show_media && model.track.as_ref().is_some_and(|t| t.playing) {
                by(ALIVE_MS.0);
            } else if model.timers.running() {
                by(ALIVE_MS.1);
            }
        }
        if let Some(min) = model.lists.next_due(minute(m)) {
            by((min.max(0) as u64 * 60).saturating_sub(u64::from(m.second)).saturating_mul(1000));
        }
        let t = &model.timers;
        for c in [&t.countdown, &t.pomodoro.count] {
            if c.running() {
                by(c.left(now));
            }
        }
        if let Mode::Peek { until, .. } = self.mode {
            by(until.saturating_sub(now));
        }
        if self.is_open() && !self.still && cfg.motion.enabled {
            match self.tab {
                Tab::Shelf if model.work.is_some() => by(ALIVE_MS.0),
                Tab::Home if model.timers.countdown.running() => by(ALIVE_MS.1),
                _ => {}
            }
        }
        // A picture on its way turns a wheel.
        if self.is_open()
            && !self.still
            && cfg.motion.enabled
            && self.tab == Tab::Wallpapers
            && (model.walls.busy.is_some() || model.walls.looking && model.walls.pictures.is_empty())
        {
            by(ALIVE_MS.0);
        }
        if let Some((_, until)) = self.seek {
            by(until.saturating_sub(now));
        }
        if let Some(s) = self.since {
            let after = |ms: u32| (s + u64::from(ms)).saturating_sub(now);
            if self.is_open() {
                if !self.holds() {
                    by(after(cfg.island.close_delay_ms));
                }
            } else if cfg.island.open_on_hover && !self.announces(model) && !self.sated && self.pressed.is_none() {
                by(after(cfg.island.hover_delay_ms));
            }
        }
        next
    }

    /// Whether the machine has to be measured for what is shown now.
    pub fn wants_monitor(&self) -> bool {
        self.is_open() && matches!(self.tab, Tab::Home | Tab::System)
    }

    /// Whether the output level has to be measured for what is shown now.
    pub fn wants_meter(&self, model: &Model, cfg: &Config) -> bool {
        let playing = model.track.as_ref().is_some_and(|t| t.playing);
        let shown = match cfg.media.meter {
            Meter::Off => false,
            Meter::WhenOpen => self.is_open() && self.tab == Tab::Media,
            Meter::Always => (self.is_open() && self.tab == Tab::Media) || (self.mode == Mode::Closed && cfg.island.show_media),
        };
        playing && shown && cfg.performance.allows_meter() && (self.is_open() || model.frames.is_none())
    }

    // ---- The picture ---------------------------------------------------

    /// The canvas everything is drawn in, big enough for every state.
    pub fn canvas(cfg: &Config) -> (f32, f32) {
        let room = 2.0 * (MARGIN + cfg.island.away());
        (cfg.island.width + room, cfg.island.height + room)
    }

    /// Where the body is going: the place that takes the pointer.
    pub fn resting_body(&self, model: &Model, cfg: &Config) -> RectF {
        let (cw, ch) = Self::canvas(cfg);
        let (w, h) = self.size(model, cfg);
        let (anchor, away) = (cfg.island.place(), cfg.island.away());
        let face = self.face(model, cfg);
        if face != Face::Line {
            let b = anchor.place(cw, ch, w, h, away);
            if face == Face::Closed && Beside::of(model, cfg).is_some() {
                // The drop beside it takes the pointer too, and the way there.
                let b = b.offset(-Self::aside(h, 1.0), 0.0);
                return RectF { w: Self::drop_beside(b).right() - b.x, ..b };
            }
            return b;
        }
        // A line is too thin to hit: from the screen's edge to a bit past it.
        match anchor {
            Anchor::LeftEdge | Anchor::RightEdge => anchor.place(cw, ch, w + away, h + 20.0, 0.0),
            _ => anchor.place(cw, ch, w + 40.0, h + away + 5.0, 0.0),
        }
    }

    fn size(&self, model: &Model, cfg: &Config) -> (f32, f32) {
        view::size(self.face(model, cfg), model, cfg)
    }

    /// The closed island moves with what it shows, at a rate of its own.
    fn alive(&self, model: &Model, cfg: &Config) -> bool {
        !self.still && cfg.lives() && matches!(self.face(model, cfg), Face::Closed | Face::Peek(Peek::Track))
    }

    /// The weather's signs live for a moment once they are seen.
    fn lives(&self, model: &Model) -> bool {
        self.is_open() && self.tab == Tab::Home && model.weather.is_some() && model.now < self.seen.1 + LIFE_MS
    }

    /// The line of a playing song moves, and that of a timer that runs.
    fn waves(&self, model: &Model) -> bool {
        let t = &model.timers;
        self.is_open()
            && match self.tab {
                Tab::Media => model.track.as_ref().is_some_and(|t| t.playing && t.duration_ms > 0),
                Tab::Home => t.countdown.running(),
                Tab::Timers => match t.mode {
                    TimerMode::Countdown => t.countdown.running(),
                    TimerMode::Stopwatch => t.stopwatch.running(),
                    TimerMode::Pomodoro => t.pomodoro.count.running(),
                },
                _ => false,
            }
    }

    fn light_target(&self, model: &Model, cfg: &Config) -> f32 {
        if !cfg.island.edge_light || self.shown == Face::Strip {
            return 0.0;
        }
        if let Some(l) = model.timers.live(model.now).and_then(|l| l.part) {
            return l;
        }
        if let Some((p, _)) = self.seek {
            return p;
        }
        let t = model.track.as_ref().filter(|t| t.playing && (cfg.island.show_media || self.is_open()));
        t.and_then(|t| t.progress(model.now)).unwrap_or(0.0)
    }

    /// `dt` seconds on. Returns whether anything still moves.
    pub fn step(&mut self, dt: f32, model: &Model, cfg: &Config, theme: &Theme, moving: bool) -> bool {
        let face = self.face(model, cfg);
        if face != self.shown {
            self.last_face = Some(std::mem::replace(&mut self.shown, face));
            self.turn.jump(0.0);
            self.turn.target = 1.0;
        }
        self.typing.load_note(model);
        let (n, fit) = written::rows(self.tab, cfg, model, &self.typing);
        self.typing.top = self.typing.top.min(n.saturating_sub(fit));
        self.still = !moving;
        if self.news.is_some() {
            self.read = self.read.min(view::news_room(model, cfg));
        }
        self.dot.target = self.tab_place(cfg);
        if self.arrive.value == 0.0 {
            self.side = match self.dot.target - self.dot.value {
                d if d.abs() < 0.01 => 0.0,
                d => d.signum(),
            };
        }
        let (mut w, mut h) = self.size(model, cfg);
        // It swells a little towards the pointer before it opens.
        if face == Face::Closed && self.pointer.is_some() && !self.sated {
            w += 8.0;
            h += 2.0;
        }
        self.w.target = w;
        self.h.target = h;
        self.radius.target = if self.is_open() { theme.radius } else { (h / 2.0).min(theme.radius).min(22.0) };
        self.light.target = self.light_target(model, cfg);
        // It parts from the closed island, not from one that is still closing.
        let small = !moving || !self.placed || self.h.value < h + 6.0;
        self.parted.target = f32::from(face == Face::Closed && small && Beside::of(model, cfg).is_some());
        match &mut self.look {
            Some((_, to)) if to == theme => {}
            Some((from, to)) => {
                *from = from.toward(to, self.fade.value.clamp(0.0, 1.0));
                *to = *theme;
                self.fade.jump(0.0);
                self.fade.target = 1.0;
            }
            none => *none = Some((*theme, *theme)),
        }
        if !self.placed || !moving {
            self.placed = true;
            for s in [
                &mut self.w,
                &mut self.h,
                &mut self.radius,
                &mut self.turn,
                &mut self.arrive,
                &mut self.light,
                &mut self.dot,
                &mut self.fade,
                &mut self.ring,
                &mut self.ripple,
                &mut self.parted,
            ] {
                s.jump(s.target);
            }
            self.joined = self.parted.value == 0.0;
            self.hollow.jump(0.0);
            self.tremble.jump(0.0);
            self.last_face = None;
            self.ease.step(dt, Feel::new(1.0, 0.0), moving);
            self.flows = false;
            return false;
        }
        let feel = Feel::new(cfg.motion.speed, cfg.motion.bounce);
        let calm = Feel::new(cfg.motion.speed, 0.0);
        let mut on = self.w.run(dt, feel, 0.15);
        on |= self.h.run(dt, feel, 0.15);
        on |= self.radius.run(dt, calm, 0.1);
        on |= self.turn.run(dt, calm, 0.004);
        on |= self.part(dt, cfg);
        on |= self.arrive.run(dt, calm, 0.004);
        on |= self.dot.run(dt, calm, 0.01);
        on |= self.fade.run(dt, calm, 0.004);
        on |= self.ring.run(dt, Feel { response: 1.5 / cfg.motion.speed.max(0.1), damping: 1.0 }, 0.004);
        on |= self.ripple.run(dt, Feel { response: 0.7 / cfg.motion.speed.max(0.1), damping: 1.0 }, 0.004);
        on |= self.ease.step(dt, Feel::new(cfg.motion.speed * 1.25, 0.0), true);
        // A second of a song is one small step; only a seek is worth frames.
        if (self.light.target - self.light.value).abs() < 0.02 {
            self.light.jump(self.light.target);
        }
        on |= self.light.run(dt, calm, 0.0006);
        if self.turn.value >= 1.0 {
            self.last_face = None;
        }
        // Since when the open tab is seen.
        let seen = self.is_open().then_some(self.tab);
        if seen != self.seen.0 {
            self.seen = (seen, model.now);
        }
        self.flows = !on && (self.waves(model) || self.lives(model));
        on || self.flows
    }

    /// Only the line of a song moves, on and on: nothing that has to get
    /// anywhere.
    pub fn only_flows(&self) -> bool {
        self.flows && !self.ease.restless()
    }

    /// The last picture has set something going: there has to be another.
    pub fn restless(&self) -> bool {
        self.ease.restless()
    }

    /// The drop on its way: it draws the island's end out, hangs on by a neck
    /// that thins, tears off past its place and springs back. On its way in
    /// the two reach for each other and flow together.
    fn part(&mut self, dt: f32, cfg: &Config) -> bool {
        let speed = cfg.motion.speed.max(0.1);
        let springy = cfg.motion.bounce > 0.05;
        let out = self.parted.target > 0.5;
        let feel = |response: f32, damping: f32| Feel { response: response / speed, damping };
        let mut on = self.parted.run(dt, if out { feel(0.58, if springy { 0.56 } else { 1.0 }) } else { feel(0.46, 1.0) }, 0.002);
        let h = self.h.value;
        let (a, b, way) = (h / 2.0, Self::drop_size(h), Self::drop_way(h));
        let far = way * self.parted.value;
        let breaks = way * if springy { BREAKS.0 } else { BREAKS.1 };
        let full = breaks_at(a, b, breaks);
        // Where they take hold of each other again, by thin tips.
        let hold = a + b + HOLD;
        if self.parted.value <= 0.0 && !out {
            self.joined = true;
            self.hollow.jump(full);
        } else if self.joined && out && far >= breaks {
            self.joined = false;
            self.hollow.jump(full);
            if springy {
                self.tremble.kick(-2.6);
                self.w.kick(-45.0);
            }
        } else if !self.joined && !out && far <= hold {
            self.joined = true;
            self.hollow.jump(breaks_at(a, b, far.max(a + b + 0.1)));
        }
        if self.joined {
            if out && far < a {
                self.hollow.jump(full);
            }
            self.hollow.target = full;
        } else if out {
            self.hollow.target = 0.0;
        } else {
            // Nearly there, both sides reach out.
            let near = ((way - far) / (way - hold).max(0.1)).clamp(0.0, 1.0);
            self.hollow.jump(self.hollow.value.max(breaks_at(a, b, hold) * near * near));
        }
        on |= self.hollow.run(dt, feel(0.2, 1.0), 0.02);
        on |= self.tremble.run(dt, feel(0.3, 0.32), 0.01);
        on
    }

    /// The drop beside a closed island `body`, where one is to be seen.
    fn drop_of(&self, body: RectF, model: &Model, cfg: &Config) -> Option<Drop> {
        let h = view::size(Face::Closed, model, cfg).1;
        if self.shown != Face::Closed || self.parted.value <= 0.004 || body.h > h + 8.0 {
            return None;
        }
        let x = body.right() - body.h / 2.0 + Self::drop_way(body.h) * self.parted.value;
        Some(Drop { x, r: Self::drop_size(body.h) * (1.0 + self.tremble.value), joined: self.joined, hollow: self.hollow.value.max(0.0) })
    }

    /// What the drop beside the island says. When that isn't closed any more,
    /// what still sticks out of it is drawn here too.
    fn beside(&mut self, s: &mut Scene, body: RectF, drop: Option<Drop>, model: &Model, cfg: &Config, theme: &Theme) {
        let now = Beside::of(model, cfg).filter(|_| self.shown == Face::Closed);
        let k = self.parted.value;
        if now.is_some() {
            self.told_beside = now;
        }
        let Some(told) = self.told_beside.as_ref().filter(|_| k > 0.004) else {
            self.told_beside = None;
            return;
        };
        // As it is drawn out it clears up, and it says so once it is nearly free.
        let seen = ((k - 0.5) / 0.4).clamp(0.0, 1.0);
        if let Some(d) = drop {
            if seen > 0.01 {
                let pulse = (!self.still && cfg.lives()).then_some((model.now % 60_000) as f32 / 1000.0);
                let from = s.cmds.len();
                told.draw(d.rect(body), theme, &self.ease, pulse, seen, s);
                s.zoom(from, 0.7 + 0.3 * seen, d.x, body.cy());
            }
            return;
        }
        // The island grows over it.
        let home = self.closed_body(model, cfg, k);
        let r = Self::drop_size(home.h);
        let x = home.right() - home.h / 2.0 + Self::drop_way(home.h) * k;
        let hidden = ((body.right() - x) / r).max(-1.0);
        if hidden >= 1.0 {
            return;
        }
        // Nothing is blurred or bent behind it for these few pictures.
        let dense = theme.tint.alpha(if theme.backdrop == Backdrop::Liquid { 0.3 } else { 0.92 });
        let open = hidden.acos();
        let n = 12;
        let points: Vec<_> = (0..=n).map(|i| (i as f32 / n as f32 * 2.0 - 1.0) * open).map(|t| (x + r * t.cos(), home.cy() + r * t.sin())).collect();
        s.area(Path::line(&points), dense);
    }

    pub fn frame(&mut self, model: &Model, cfg: &Config, theme: &Theme, tr: Tr) -> Frame {
        let between = self.look.as_ref().filter(|(_, to)| self.fade.value < 1.0 && to == theme).map(|(from, to)| from.toward(to, self.fade.value.clamp(0.0, 1.0)));
        let theme = between.as_ref().unwrap_or(theme);
        // Over a game it is plain and dark: easy to read on anything, and
        // nothing has to be blurred or bent.
        let strip = Theme { backdrop: Backdrop::Clear, tint: Rgba::rgb(0x0A0C0F).alpha(0.8), wash: None, ink: Rgba::WHITE, sheen: 0.0, border: 0.08, shadow: 0.0, ..*theme };
        let theme = if self.shown == Face::Strip { &strip } else { theme };
        let (cw, ch) = Self::canvas(cfg);
        let (anchor, away) = (cfg.island.place(), cfg.island.away());
        let body = anchor.place(cw, ch, self.w.value.max(1.0), self.h.value.max(1.0), away);
        let hangs = cfg.island.style == Style::Notch;
        let radius = self.radius.value.clamp(0.0, body.h / 2.0);
        // While a drop is out the island gives way to it, and its end is round.
        let body = body.offset(-Self::aside(self.h.value, self.parted.value), 0.0);
        let drop = self.drop_of(body, model, cfg);
        let radius = if drop.is_some() { radius + (body.h / 2.0 - radius) * (self.parted.value * 4.0).clamp(0.0, 1.0) } else { radius };
        let mut scene = Scene::default();
        let mut hits = Vec::new();
        // A notch is cut as a pill whose upper corners are off the screen.
        let cut = if hangs { RectF { y: body.y - radius, h: body.h + radius, ..body } } else { body };
        if hangs {
            scene.hanging_body(body, radius, SHOULDER, theme, 20.0);
        } else if let Some(d) = drop {
            scene.parting_body(body, radius, d, theme, 20.0);
        } else {
            scene.body(body, radius, theme, 20.0);
        }

        self.beside(&mut scene, body, drop, model, cfg, theme);
        let hangs_on = drop.is_some_and(|d| d.joined || self.parted.target < 0.5);
        let whole = self.ease.to(key("whole"), f32::from(!hangs_on)).min(if self.joined { 1.0 - 4.0 * self.parted.value } else { 1.0 }).clamp(0.0, 1.0);

        // Light under the pointer, as on a pane that is turned towards it, and
        // a ring where it was pressed.
        let white = Rgba::WHITE.alpha(if theme.is_light() { 0.4 } else { 0.085 });
        let near = self.ease.glow(key("light"), self.is_open() && self.pointer.is_some() && !self.still && cfg.performance.allows_meter());
        let wave = self.ripple.value.clamp(0.0, 1.0);
        if near > 0.0 || wave < 1.0 {
            scene.push(cut, radius, 1.0);
            if let Some((x, y)) = self.pointer.or(self.lit).filter(|_| near > 0.0) {
                self.lit = Some((x, y));
                scene.circle(x, y, 120.0, Paint::Glow { at: (x, y), r: 120.0, color: white.fade(near) });
            }
            if wave < 1.0 {
                let ((x, y), d) = (self.touched, 8.0 + 110.0 * wave);
                scene.circle(x, y, d, Paint::Glow { at: (x, y), r: d, color: theme.accent.alpha(0.22 * (1.0 - wave)) });
            }
            scene.pop();
        }

        let turn = self.turn.value.clamp(0.0, 1.0);
        let pointer = self.pointer.filter(|_| self.held.is_none());
        let wave = if self.still { 0.0 } else { (model.now % WAVE_MS) as f32 / WAVE_MS as f32 };
        // Whole turns fit into a minute, so it goes round without a seam.
        let pulse = (!self.still && cfg.lives()).then_some((model.now % 60_000) as f32 / 1000.0);
        let cover = Cell::new(None);
        let behind = Cell::new(None);
        let flies = self.last_face.is_some() && model.art.is_some();
        let paint = |scene: &mut Scene, face: Face, opacity: f32, hits: &mut Vec<Hit>| {
            cover.set(None);
            behind.set(None);
            // Contents stay where they are while the body grows around them.
            let area = match face {
                Face::Open | Face::News => anchor.place(cw, ch, cfg.island.width, cfg.island.height, away),
                _ => {
                    let (w, h) = view::size(face, model, cfg);
                    body.centered(w, h)
                }
            };
            let look = Look {
                model,
                cfg,
                t: theme,
                tr,
                pointer,
                tab: self.tab,
                read: self.read,
                month: self.month,
                seek: self.seek.map(|s| s.0),
                arrive: self.arrive.value.clamp(0.0, 1.0),
                dot: self.dot.value,
                wave,
                whole,
                pulse: pulse.filter(|_| matches!(face, Face::Closed | Face::Peek(Peek::Track)) || (face == Face::Open && self.tab == Tab::Media)),
                typing: &self.typing,
                shelf_pick: self.shelf_pick,
                ease: &self.ease,
                down: self.pressed,
                held: self.held.is_some(),
                side: self.side,
                ring: self.ring.value.clamp(0.0, 1.0),
                flies,
                cover: &cover,
                behind: &behind,
                turn: if face == self.shown && self.last_face.is_some() { turn } else { 1.0 },
                life: if self.still { 1.0 } else { model.now.saturating_sub(self.seen.1) as f32 / LIFE_MS as f32 },
            };
            let from = scene.cmds.len();
            scene.push(cut, radius, opacity);
            look.draw(face, area, scene, hits);
            scene.pop();
            // Gone or not there yet; still it has told where the cover is.
            if opacity <= 0.01 {
                scene.cmds.truncate(from);
                behind.set(None);
            }
            cover.take()
        };
        let before = self.last_face.and_then(|f| paint(&mut scene, f, 1.0 - turn * 3.0, &mut Vec::new()));
        let mut at = scene.cmds.len();
        let after = paint(&mut scene, self.shown, if self.last_face.is_some() { ((turn - 0.3) / 0.7).max(0.0) } else { 1.0 }, &mut hits);
        // The cover flies from where it was to where it will be, under the
        // new face's signs. Alone, it comes or goes with its face.
        // What glows behind the cover goes under it on its way, too.
        let glow: Vec<_> = behind.take().filter(|_| flies).map(|(a, b)| scene.cmds.drain(a..b).collect()).unwrap_or_default();
        if !glow.is_empty() {
            let mut under = Scene::default();
            under.push(cut, radius, ((turn - 0.3) / 0.7).max(0.0));
            under.cmds.extend(glow);
            under.pop();
            let n = under.cmds.len();
            scene.cmds.splice(at..at, under.cmds);
            at += n;
        }
        if let Some(id) = model.art.filter(|_| flies) {
            let n = |a: f32, b: f32| a + (b - a) * turn;
            let (place, part) = match (before, after) {
                (Some((a, p)), Some((b, q))) => (Some((RectF::new(n(a.x, b.x), n(a.y, b.y), n(a.w, b.w), n(a.h, b.h)), n(p, q))), 1.0),
                (Some(a), None) => (Some(a), 1.0 - turn * 3.0),
                (None, b) => (b, (turn - 0.3) / 0.7),
            };
            if let Some((r, round)) = place.filter(|_| part > 0.01) {
                let mut fly = Scene::default();
                fly.push(cut, radius, part.min(1.0));
                fly.image(id, r, round);
                fly.pop();
                scene.cmds.splice(at..at, fly.cmds);
            }
        }

        if let Some(r) = self.focus.and_then(|f| hits.get(f)).map(|h| h.rect) {
            scene.stroke(r.inset(-2.0), 12.0, 2.0, theme.accent);
        }
        if self.light.value > 0.001 {
            // It would run across the neck.
            scene.push(body.inset(-4.0), 0.0, whole);
            scene.edge_light(body, radius, self.light.value, hangs.then_some(SHOULDER), theme);
            scene.pop();
        }
        self.hits = hits;
        Frame { scene, body, radius, backdrop: theme.backdrop, hangs, drop, soft: if self.is_open() { theme.soft } else { theme.soft * 0.6 } }
    }

    /// The wallpapers in sight, counted in `Walls::pictures`, the one under
    /// the pointer first.
    pub fn walls_in_sight(&self) -> Vec<usize> {
        if !self.is_open() || self.tab != Tab::Wallpapers {
            return Vec::new();
        }
        let mut all: Vec<(bool, usize)> = self
            .hits
            .iter()
            .filter_map(|h| match h.action {
                Action::Wall(i) if i > 0 => Some((!self.pointer.is_some_and(|(x, y)| h.rect.contains(x, y)), usize::from(i) - 1)),
                _ => None,
            })
            .collect();
        all.sort_unstable();
        all.into_iter().map(|(_, i)| i).collect()
    }

    /// Whether the pointer rests on one of them.
    pub fn over_wall(&self) -> bool {
        self.pointer.is_some_and(|(x, y)| self.hits.iter().any(|h| matches!(h.action, Action::Wall(i) if i > 0) && h.rect.contains(x, y)))
    }

    /// A hand instead of an arrow.
    pub fn over_button(&self) -> bool {
        self.pointer.is_some_and(|(x, y)| !self.is_open() || self.hits.iter().any(|h| h.rect.contains(x, y)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Volume;
    use crate::model::{Shelved, Wall};
    use crate::told::Lock;
    use hdx_core::config::AccentSource;
    use hdx_core::i18n::Lang;
    use hdx_core::theme::{Found, resolve};
    use hdx_media::Track;

    struct Desk {
        island: Island,
        model: Model,
        cfg: Config,
    }

    impl Desk {
        fn new() -> Self {
            let mut d = Desk { island: Island::default(), model: Model::default(), cfg: Config::default() };
            d.settle();
            d
        }
        fn theme(&self) -> Theme {
            assert_eq!(self.cfg.appearance.accent, AccentSource::Theme);
            resolve(&self.cfg.appearance, &Found::default())
        }
        fn settle(&mut self) -> Frame {
            let t = self.theme();
            for _ in 0..400 {
                let on = self.island.step(1.0 / 60.0, &self.model, &self.cfg, &t, true);
                self.island.frame(&self.model, &self.cfg, &t, Tr::new(Lang::En, ""));
                if !on && !self.island.restless() {
                    break;
                }
            }
            self.island.frame(&self.model, &self.cfg, &t, Tr::new(Lang::En, ""))
        }
        fn wait(&mut self, ms: u64) {
            self.model.now += ms;
            let _ = self.island.advance(&mut self.model, &self.cfg);
        }
        fn face(&self) -> Face {
            self.island.face(&self.model, &self.cfg)
        }
        fn mid(&self) -> (f32, f32) {
            let b = self.island.resting_body(&self.model, &self.cfg);
            (b.cx(), b.cy())
        }
        fn enter(&mut self) {
            let (x, y) = self.mid();
            self.island.pointer_moved(x, y, &self.model);
        }
        fn click(&mut self, a: Action) -> Option<Effect> {
            self.settle();
            let r = self.island.hits.iter().find(|h| h.action == a).unwrap_or_else(|| panic!("no {a:?}")).rect;
            self.island.press(r.cx(), r.cy(), &self.model);
            self.island.release(r.cx(), r.cy(), &mut self.model, &self.cfg)
        }
    }

    #[test]
    fn hovering_opens_it_after_the_delay_and_leaving_closes_it() {
        let mut d = Desk::new();
        d.enter();
        d.wait(100);
        assert!(!d.island.is_open());
        d.wait(120);
        assert!(d.island.is_open());
        d.island.pointer_left(d.model.now);
        d.wait(200);
        assert!(d.island.is_open(), "a short slip outside is forgiven");
        d.wait(200);
        assert!(!d.island.is_open());
    }

    fn updated() -> Desk {
        let mut d = Desk::new();
        let things = (0..14).map(|i| format!("{i:02}: something that takes a few more words than one line of the island has room for, so it goes on.")).collect();
        d.model.news = vec![hdx_core::news::Brought { version: "9.0.0".into(), things }];
        d.island.tell(Told::Version("9.0.0".into()), &mut d.model, &d.cfg);
        d
    }

    #[test]
    fn after_an_update_a_click_says_what_is_new() {
        let mut d = updated();
        assert_eq!(d.face(), Face::Peek(Peek::Told));
        d.settle();
        // The pointer on it keeps it there, and doesn't open something else.
        d.enter();
        for _ in 0..40 {
            d.wait(500);
            assert_eq!(d.face(), Face::Peek(Peek::Told));
            assert!(d.island.wake_in(&d.model, &d.cfg) >= 16, "it doesn't turn round and round");
        }
        let (x, y) = d.mid();
        d.island.press(x, y, &d.model);
        d.island.release(x, y, &mut d.model, &d.cfg);
        assert_eq!(d.face(), Face::News);
        let says = |f: &Frame, w: &str| f.scene.cmds.iter().any(|c| matches!(c, hdx_renderer::Cmd::Text { text, .. } if text.contains(w)));
        let f = d.settle();
        assert!(says(&f, "00: something") && !says(&f, "13: something"));
        for _ in 0..60 {
            assert_eq!(d.island.wheel(false, &d.model), None);
        }
        let f = d.settle();
        assert!(!says(&f, "00: something") && says(&f, "13: something"));
        d.click(Action::NewsDone);
        assert!(!d.island.is_open());
        // What was open before is open again, and it isn't told twice.
        let tab = d.island.tab();
        d.wait(60_000);
        assert_eq!((d.face(), tab), (Face::Closed, Tab::Media));
    }

    #[test]
    fn news_of_an_update_are_told_again_when_something_came_between() {
        let mut d = updated();
        d.wait(1_000);
        d.island.peek(Peek::Volume, d.model.now);
        d.wait(1_500);
        assert!(d.island.announces(&d.model));
        d.wait(12_100);
        d.wait(100);
        assert_eq!(d.face(), Face::Closed, "nobody wanted to know");
        d.wait(60_000);
        assert_eq!(d.face(), Face::Closed);
    }

    #[test]
    fn wakes_are_never_later_than_what_they_are_for() {
        let mut d = Desk::new();
        d.cfg.motion.alive = false;
        d.settle();
        d.enter();
        // Only waking when told to, it still opens on time.
        let w = d.island.wake_in(&d.model, &d.cfg);
        assert_eq!(w, u64::from(d.cfg.island.hover_delay_ms));
        d.wait(w);
        assert!(d.island.is_open());
        d.island.pointer_left(d.model.now);
        let w = d.island.wake_in(&d.model, &d.cfg);
        d.wait(w);
        assert!(!d.island.is_open());
    }

    #[test]
    fn a_game_gets_the_strip_and_only_what_rings_comes_before_it() {
        let mut d = Desk::new();
        d.cfg.strip.on = true;
        d.model.frames = Some(Default::default());
        d.model.frames.as_mut().unwrap().push(Some(143.6));
        let f = d.settle();
        assert_eq!(d.face(), Face::Strip);
        assert!(f.scene.cmds.iter().any(|c| matches!(c, hdx_renderer::Cmd::Text { text, .. } if text == "144")));
        assert!(d.island.wake_in(&d.model, &d.cfg) > 500, "it moves only when there is a new number");
        assert!(!d.island.wants_meter(&d.model, &d.cfg));
        d.island.tell(Told::Lock(Lock::Caps, true), &mut d.model, &d.cfg);
        assert_eq!(d.face(), Face::Strip);
        d.island.peek(Peek::Reminder, d.model.now);
        assert_eq!(d.face(), Face::Peek(Peek::Reminder));
    }

    #[test]
    fn only_the_digit_that_changes_rolls() {
        let mut d = Desk::new();
        let digits = |f: &Frame| -> Vec<(String, i32, u8)> {
            let all = f.scene.cmds.iter().filter_map(|c| match c {
                hdx_renderer::Cmd::Text { text, rect, color, .. } if text.len() == 1 && text != ":" => Some((text.clone(), rect.y as i32, color.3)),
                _ => None,
            });
            all.collect()
        };
        let before = digits(&d.settle());
        assert_eq!(before.len(), 4);
        d.model.moment.minute = 1;
        let t = d.theme();
        for _ in 0..4 {
            d.island.step(1.0 / 60.0, &d.model, &d.cfg, &t, true);
            let now = digits(&d.island.frame(&d.model, &d.cfg, &t, Tr::new(Lang::En, "")));
            assert_eq!(now[..3], before[..3], "00:0 stays where it is");
        }
        let after = digits(&d.settle());
        assert_eq!(after[3].0, "1");
    }

    #[test]
    fn the_overview_s_cards_lead_to_their_tabs() {
        for (i, tab) in [Tab::Calendar, Tab::System, Tab::Timers].into_iter().enumerate() {
            let mut d = Desk::new();
            d.island.open(&d.cfg, false);
            d.island.set_tab(Tab::Home);
            let f = d.settle();
            // Under the weather, in the middle, and beside the time.
            let x = f.body.x + 16.0 + (i as f32 + 0.5) * (f.body.w - 32.0) / 3.0;
            let y = f.body.y + 46.0 + [60.0, 100.0, 40.0][i];
            d.island.press(x, y, &d.model);
            d.island.release(x, y, &mut d.model, &d.cfg);
            assert_eq!(d.island.tab(), tab);
        }
        // Without its tab a card is only a card.
        let mut d = Desk::new();
        d.cfg.island.tabs.retain(|t| *t != Tab::System);
        d.island.open(&d.cfg, false);
        d.island.set_tab(Tab::Home);
        d.settle();
        assert!(!d.island.hits.iter().any(|h| h.action == Action::Tab(Tab::System)));
    }

    #[test]
    fn a_place_is_typed_on_the_clock_card_and_sent_with_enter() {
        let mut d = Desk::new();
        d.island.open(&d.cfg, false);
        d.click(Action::Tab(Tab::Home));
        assert_eq!(d.click(Action::Place), Some(Effect::Keyboard));
        d.island.typed("İzmir", &mut d.model);
        assert_eq!(d.island.key(Key::Enter, &mut d.model, &d.cfg), Some(Effect::SetPlace("İzmir".into())));
        assert!(!d.island.typing.placing);
        d.click(Action::Place);
        d.island.key(Key::Escape, &mut d.model, &d.cfg);
        assert!(!d.island.typing.placing, "Esc gives it up");
    }

    #[test]
    fn a_file_on_the_shelf_is_chosen_made_into_another_and_dragged_out() {
        let mut d = Desk::new();
        d.model.shelf = vec![Shelved::new(r"C:\Users\Kaymak\Desktop\foto.heic".into()), Shelved::new(r"C:\Users\Kaymak\ses.wav".into())];
        d.island.open(&d.cfg, false);
        d.click(Action::Tab(Tab::Shelf));
        assert_eq!(d.click(Action::ShelfPick(0)), None);
        d.settle();
        let png = Action::ShelfConvert(To::Png);
        assert!(d.island.hits.iter().any(|h| h.action == png), "the formats of a picture are offered");
        assert!(!d.island.hits.iter().any(|h| h.action == Action::ShelfConvert(To::Mp3)));
        assert_eq!(d.click(png), Some(Effect::Convert(r"C:\Users\Kaymak\Desktop\foto.heic".into(), To::Png)));
        assert!(d.model.work.is_some());
        d.settle();
        assert!(!d.island.hits.iter().any(|h| matches!(h.action, Action::ShelfConvert(_))), "one at a time: a bar takes their place");
        d.model.work = None;
        // Pressed and pulled away, a tile leaves with the pointer.
        d.settle();
        let r = d.island.hits.iter().find(|h| h.action == Action::ShelfPick(1)).unwrap().rect;
        d.island.press(r.cx(), r.cy(), &d.model);
        assert_eq!(d.island.pointer_moved(r.cx() + 30.0, r.cy(), &d.model), Some(Effect::DragOut(r"C:\Users\Kaymak\ses.wav".into())));
        d.island.release(r.cx() + 30.0, r.cy(), &mut d.model, &d.cfg);
        assert_eq!(d.click(Action::ShelfClear), Some(Effect::Shelf));
        assert!(d.model.shelf.is_empty());
    }

    #[test]
    fn wheel_on_shelf_scrolls_instead_of_changing_volume() {
        let mut d = Desk::new();
        d.model.shelf = (0..20).map(|i| Shelved::new(format!("file {i}.jpg"))).collect();
        d.island.open(&d.cfg, false);
        d.click(Action::Tab(Tab::Shelf));
        assert_eq!(d.island.wheel(false, &d.model), None);
        d.settle();
        assert_eq!(d.island.typing.top, 1);
        assert!(!d.island.hits.iter().any(|h| h.action == Action::ShelfPick(0)));
    }

    #[test]
    fn a_screenshot_closes_the_island_first() {
        let mut d = Desk::new();
        d.island.open(&d.cfg, false);
        d.click(Action::Tab(Tab::Shelf));
        assert_eq!(d.click(Action::Shot(false)), Some(Effect::Shot(false)));
        assert!(!d.island.is_open());
    }

    #[test]
    fn a_wallpaper_is_asked_for_once_and_not_while_another_goes_up() {
        let mut d = Desk::new();
        d.model.walls.pictures = vec![Wall { id: "ps-1".into(), title: String::new(), image: None }];
        d.island.open(&d.cfg, false);
        d.click(Action::Tab(Tab::Wallpapers));
        assert_eq!(d.click(Action::Wall(1)), Some(Effect::SetWall(Pick::Picture("ps-1".into()))));
        assert_eq!(d.click(Action::Wall(0)), None, "it is up already");
        d.model.walls.busy = Some(Pick::Picture("ps-1".into()));
        assert_eq!(d.click(Action::Wall(1)), None);
        assert_eq!(d.click(Action::WallSection(Section::Space)), Some(Effect::WallSection(Section::Space)));
        assert!(d.island.wake_in(&d.model, &d.cfg) <= ALIVE_MS.0, "its wheel turns");
    }

    #[test]
    fn every_section_fits_and_the_cards_scroll_even_when_narrow() {
        let mut d = Desk::new();
        (d.cfg.island.width, d.cfg.island.height) = (520.0, 250.0);
        d.model.walls.pictures = (1..=14).map(|i| Wall { id: format!("ps-{i}"), title: String::new(), image: None }).collect();
        d.island.open(&d.cfg, false);
        d.click(Action::Tab(Tab::Wallpapers));
        d.settle();
        for s in Section::ALL {
            assert!(d.island.hits.iter().any(|h| h.action == Action::WallSection(s)), "{s:?}");
        }
        let bar = d.island.hits.iter().find(|h| h.action == Action::Tab(Tab::Media)).unwrap().rect;
        assert!(bar.x > 16.0 + 46.0, "the tabs keep clear of the battery");
        d.island.wheel(false, &d.model);
        d.settle();
        assert_eq!(d.island.typing.top, 1);
        // Only whole rows are in sight: a card that is hit is whole.
        let cards: Vec<RectF> = d.island.hits.iter().filter(|h| matches!(h.action, Action::Wall(_))).map(|h| h.rect).collect();
        assert!(cards.iter().all(|r| r.bottom() <= 250.0));
    }

    #[test]
    fn a_lock_key_shows_itself_for_a_moment() {
        let mut d = Desk::new();
        let caps = Told::Lock(Lock::Caps, true);
        d.island.tell(caps.clone(), &mut d.model, &d.cfg);
        assert_eq!((d.face(), &d.model.told), (Face::Peek(Peek::Told), &caps));
        d.settle();
        d.wait(Peek::Told.stays_ms());
        assert_eq!(d.face(), Face::Closed);
        // Not wanted, or while something rings, it keeps quiet.
        d.cfg.alerts.locks = false;
        d.island.tell(caps.clone(), &mut d.model, &d.cfg);
        assert_eq!(d.face(), Face::Closed);
        d.cfg.alerts.locks = true;
        d.island.peek(Peek::Reminder, d.model.now);
        d.island.tell(caps, &mut d.model, &d.cfg);
        assert_eq!(d.face(), Face::Peek(Peek::Reminder));
    }

    #[test]
    fn what_takes_longer_to_read_stays_longer() {
        let mut d = Desk::new();
        d.island.tell(Told::Played(72, Some(141)), &mut d.model, &d.cfg);
        d.settle();
        d.wait(Peek::Told.stays_ms());
        assert_eq!(d.face(), Face::Peek(Peek::Told));
        d.wait(Told::Played(72, None).stays_ms());
        assert_eq!(d.face(), Face::Closed);
    }

    #[test]
    fn the_closed_island_lives_with_the_clock_a_timer_and_a_song() {
        for what in ["clock", "timer", "song"] {
            let mut d = Desk::new();
            match what {
                "timer" => d.model.timers.countdown.toggle(d.model.now),
                "song" => d.model.track = Some(Track { title: "a".into(), playing: true, duration_ms: 100_000, ..Default::default() }),
                _ => {}
            }
            let a = d.settle();
            let w = d.island.wake_in(&d.model, &d.cfg);
            let want = match what {
                "clock" => u64::from(60 - d.model.moment.second.min(59)) * 1000,
                "timer" => ALIVE_MS.1,
                _ => ALIVE_MS.0,
            };
            assert_eq!(w, want, "{what}");
            d.model.now += 200;
            d.model.moment.second += 1;
            if what != "clock" {
                assert_ne!(a.scene, d.settle().scene, "{what} moves");
            }
            // Saving power, it rests again.
            d.cfg.performance.profile = hdx_core::config::Profile::BatterySaver;
            d.settle();
            assert!(d.island.wake_in(&d.model, &d.cfg) > 500, "{what} rests");
        }
    }

    #[test]
    fn an_idle_island_wakes_once_a_minute() {
        let mut d = Desk::new();
        d.cfg.motion.alive = false;
        d.settle();
        d.model.moment.second = 10;
        assert_eq!(d.island.wake_in(&d.model, &d.cfg), 50_000);
        assert!(!d.island.wants_monitor() && !d.island.wants_meter(&d.model, &d.cfg));
    }

    #[test]
    fn escape_closes_and_the_resting_pointer_does_not_reopen_it() {
        let mut d = Desk::new();
        d.enter();
        d.wait(500);
        d.island.key(Key::Escape, &mut d.model, &d.cfg);
        assert!(!d.island.is_open());
        d.enter();
        d.wait(5_000);
        assert!(!d.island.is_open(), "the pointer never left");
        d.island.pointer_left(d.model.now);
        d.enter();
        d.wait(500);
        assert!(d.island.is_open());
    }

    #[test]
    fn opened_by_key_it_stays_without_the_pointer() {
        let mut d = Desk::new();
        d.island.toggle(&d.model, &d.cfg);
        d.wait(60_000);
        assert!(d.island.is_open());
        d.island.toggle(&d.model, &d.cfg);
        assert!(!d.island.is_open());
    }

    #[test]
    fn dragging_the_closed_island_does_not_move_or_open_it() {
        let mut d = Desk::new();
        let (x, y) = d.mid();
        d.enter();
        d.island.press(x, y, &d.model);
        assert_eq!(d.island.pointer_moved(x + 3.0, y, &d.model), None);
        assert_eq!(d.island.pointer_moved(x + 20.0, y, &d.model), None);
        assert_eq!(d.island.release(x + 20.0, y, &mut d.model, &d.cfg), None);
        assert!(!d.island.is_open());
    }

    #[test]
    fn an_open_island_stays_put_on_a_bare_drag() {
        let mut d = Desk::new();
        d.island.open(&d.cfg, false);
        let b = d.settle().body;
        let tab = d.island.hits[0].rect;
        d.island.press(tab.cx(), tab.cy(), &d.model);
        assert_eq!(d.island.pointer_moved(tab.cx() + 30.0, tab.cy(), &d.model), None, "that was a button");
        d.island.release(tab.cx() + 30.0, tab.cy(), &mut d.model, &d.cfg);
        let (x, y) = (b.x + 6.0, b.cy());
        d.island.press(x, y, &d.model);
        assert_eq!(d.island.pointer_moved(x + 20.0, y, &d.model), None);
        assert!(d.island.is_open());
        assert_eq!(d.settle().body, b);
    }

    #[test]
    fn legacy_positions_do_not_move_the_island() {
        let mut cfg = Config::default();
        for style in Style::ALL {
            cfg.island.style = style;
            cfg.island.anchor = Anchor::BottomCenter;
            cfg.island.gap = 75.0;
            assert_eq!(cfg.island.place(), Anchor::TopCenter);
            assert_eq!(cfg.island.away(), if style == Style::Notch { 0.0 } else { 8.0 });
        }
    }

    #[test]
    fn a_finished_timer_shows_itself_and_leaves() {
        let mut d = Desk::new();
        d.cfg.motion.alive = false;
        d.settle();
        d.model.timers.countdown.set(60_000);
        d.model.timers.countdown.toggle(0);
        let w = d.island.wake_in(&d.model, &d.cfg);
        assert_eq!(w, 1_000, "it counts every second");
        d.wait(60_000);
        assert_eq!(d.face(), Face::Peek(Peek::TimerDone));
        d.wait(Peek::TimerDone.stays_ms());
        assert_eq!(d.face(), Face::Closed);
    }

    #[test]
    fn a_task_is_written_ticked_and_told_about() {
        let mut d = Desk::new();
        d.model.moment = hdx_core::calendar::Moment { date: hdx_core::calendar::Date::new(2026, 12, 17), hour: 18, minute: 59, second: 30 };
        d.island.open(&d.cfg, false);
        assert_eq!(d.click(Action::Tab(Tab::Todo)), Some(Effect::Keyboard));
        d.island.typed("Süt al 19:00", &mut d.model);
        assert_eq!(d.island.key(Key::Enter, &mut d.model, &d.cfg), Some(Effect::Lists));
        assert_eq!(d.model.lists.tasks[0].text, "Süt al");
        d.island.close();
        assert!(d.island.wake_in(&d.model, &d.cfg) <= 30_000);
        (d.model.moment.hour, d.model.moment.minute) = (19, 0);
        assert!(d.island.advance(&mut d.model, &d.cfg));
        assert_eq!((d.face(), d.model.reminder.as_str()), (Face::Peek(Peek::Reminder), "Süt al"));
        d.island.open(&d.cfg, true);
        assert_eq!(d.click(Action::TaskDone(0)), Some(Effect::Lists));
        assert_eq!(d.click(Action::TasksClear), Some(Effect::Lists));
        assert!(d.model.lists.tasks.is_empty());
    }

    #[test]
    fn what_rings_while_it_is_open_is_shown_afterwards() {
        let mut d = Desk::new();
        d.model.timers.countdown.set(1_000);
        d.model.timers.countdown.toggle(0);
        d.island.open(&d.cfg, true);
        d.wait(1_500);
        assert!(d.island.is_open());
        d.island.close();
        d.wait(1);
        assert_eq!(d.face(), Face::Peek(Peek::TimerDone));
    }

    #[test]
    fn a_search_is_typed_chosen_from_and_opened() {
        let mut d = Desk::new();
        d.island.open(&d.cfg, true);
        d.click(Action::Tab(Tab::Search));
        assert_eq!(d.island.typed("not", &mut d.model), Some(Effect::Find("not".into())));
        let f = |name: &str| Answer { kind: Kind::App, name: name.into(), detail: String::new(), target: String::new() };
        d.model.found = vec![f("Notepad"), f("Notion")];
        // Letters go to the field, not to the tabs.
        d.island.key(Key::Left, &mut d.model, &d.cfg);
        assert_eq!(d.island.tab(), Tab::Search);
        d.island.key(Key::Down, &mut d.model, &d.cfg);
        assert_eq!(d.island.key(Key::Enter, &mut d.model, &d.cfg), Some(Effect::Open(f("Notion"))));
        assert!(!d.island.is_open());
    }

    #[test]
    fn shortcuts_are_opened_added_and_removed() {
        let mut d = Desk::new();
        d.enter();
        d.wait(500);
        d.click(Action::Tab(Tab::Ai));
        assert_eq!(d.model.lists.ai.len(), 6);
        // A word is no address, and one that is there isn't added again.
        assert_eq!(d.click(Action::AiNew), Some(Effect::Keyboard));
        d.island.typed("claude", &mut d.model);
        d.click(Action::AiAdd);
        assert_eq!(d.island.typing.wrong.map(|w| w.0), Some("ai.bad"));
        d.island.typing.link.take();
        d.island.typed("claude.ai/new", &mut d.model);
        d.island.key(Key::Enter, &mut d.model, &d.cfg);
        assert_eq!(d.island.typing.wrong.map(|w| w.0), Some("ai.have"));
        d.island.typing.link.take();
        d.island.typed("Botum example.com", &mut d.model);
        assert_eq!(d.island.key(Key::Enter, &mut d.model, &d.cfg), Some(Effect::Lists));
        assert!(!d.island.typing.adding && d.model.lists.ai.len() == 7);
        d.settle();
        // Suggested ones come with one click, as many as there are.
        d.click(Action::AiNew);
        for _ in 0..8 {
            d.settle();
            assert_eq!(d.click(Action::AiSuggested(0)), Some(Effect::Lists));
        }
        d.click(Action::AiCancel);
        assert!(d.model.lists.ai.len() == 15 && d.island.is_open());
        // Fifteen and the plus are three rows of seven: the wheel gets there.
        d.settle();
        assert!(!d.island.hits.iter().any(|h| h.action == Action::AiNew));
        d.island.wheel(false, &d.model);
        d.settle();
        assert!(d.island.hits.iter().any(|h| h.action == Action::AiNew));
        d.island.wheel(true, &d.model);
        d.settle();
        // The cross is there while the pointer is on the card.
        let r = d.island.hits.iter().find(|h| h.action == Action::Ai(1)).unwrap().rect;
        assert!(!d.island.hits.iter().any(|h| h.action == Action::AiRemove(1)));
        d.island.pointer_moved(r.cx(), r.cy(), &d.model);
        d.settle();
        assert_eq!(d.click(Action::AiRemove(1)), Some(Effect::Lists));
        assert!(d.model.lists.ai.iter().all(|l| l.name != "ChatGPT"));
        match d.click(Action::Ai(0)) {
            Some(Effect::Browse(l)) => assert_eq!(l.url, "https://claude.ai/new"),
            e => panic!("{e:?}"),
        }
        assert!(!d.island.is_open());
    }

    #[test]
    fn every_shortcut_is_reached_from_the_keyboard() {
        let mut d = Desk::new();
        d.model.lists.ai = (0..20).map(|i| Link::read(&format!("s{i}.com")).unwrap()).collect();
        d.island.toggle(&d.model, &d.cfg);
        d.settle();
        d.island.set_tab(Tab::Ai);
        d.settle();
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..60 {
            d.island.key(Key::Next, &mut d.model, &d.cfg);
            d.settle();
            if let Some(h) = d.island.focus.and_then(|f| d.island.hits.get(f)) {
                match h.action {
                    Action::Ai(i) => drop(seen.insert(i)),
                    Action::AiNew => drop(seen.insert(20)),
                    _ => {}
                }
            }
        }
        assert_eq!(seen.len(), 21, "{seen:?}");
    }

    #[test]
    fn two_tasks_of_the_same_words_rest_too() {
        let mut d = Desk::new();
        d.enter();
        d.wait(500);
        let task = |done| hdx_core::lists::Task { text: "Kitap oku".into(), done, ..Default::default() };
        d.model.lists.tasks = vec![task(false), task(true)];
        d.island.set_tab(Tab::Todo);
        d.settle();
        let t = d.theme();
        d.island.step(1.0 / 60.0, &d.model, &d.cfg, &t, true);
        d.island.frame(&d.model, &d.cfg, &t, Tr::new(Lang::En, ""));
        assert!(!d.island.restless());
    }

    #[test]
    fn what_glides_is_clicked_where_it_is_seen() {
        let mut d = Desk::new();
        d.enter();
        d.wait(500);
        d.model.lists.tasks = (0..20).map(|i| hdx_core::lists::Task { text: format!("iş {i}"), ..Default::default() }).collect();
        d.island.set_tab(Tab::Todo);
        d.settle();
        let place = |d: &Desk, i| d.island.hits.iter().find(|h| h.action == Action::TaskRemove(i)).map(|h| h.rect.y);
        let (before, t) = (place(&d, 3).unwrap(), d.theme());
        d.island.wheel(false, &d.model);
        let mut last = before;
        for _ in 0..40 {
            d.island.step(1.0 / 60.0, &d.model, &d.cfg, &t, true);
            let f = d.island.frame(&d.model, &d.cfg, &t, Tr::new(Lang::En, ""));
            let y = place(&d, 3).unwrap();
            let seen = f.scene.cmds.iter().find_map(|c| match c {
                hdx_renderer::Cmd::Text { text, rect, .. } if text == "iş 3" => Some(rect.y),
                _ => None,
            });
            assert!((seen.unwrap() - y).abs() < 0.01 && y <= last);
            last = y;
        }
        assert!(last < before - 20.0);
    }

    #[test]
    fn the_cover_flies_from_the_closed_island_to_the_open_one() {
        let mut d = Desk::new();
        d.model.art = Some(7);
        d.model.track = Some(Track { title: "a".into(), playing: true, duration_ms: 100_000, ..Default::default() });
        d.settle();
        let t = d.theme();
        d.island.toggle(&d.model, &d.cfg);
        let mut sizes = Vec::new();
        for _ in 0..90 {
            d.island.step(1.0 / 60.0, &d.model, &d.cfg, &t, true);
            let f = d.island.frame(&d.model, &d.cfg, &t, Tr::new(Lang::En, ""));
            let covers: Vec<f32> = f.scene.cmds.iter().filter_map(|c| if let hdx_renderer::Cmd::Image { id: 7, rect, .. } = c { Some(rect.w) } else { None }).collect();
            assert_eq!(covers.len(), 1, "one cover in every picture");
            sizes.push(covers[0]);
        }
        assert!(sizes[0] < 45.0 && sizes[89] > 75.0, "{sizes:?}");
        assert!(sizes.windows(2).all(|w| w[1] >= w[0] - 0.01), "{sizes:?}");
    }

    /// Nothing may lie on the cover while it flies but the signs of the face
    /// it goes to: its own light once did, and washed it out.
    #[test]
    fn nothing_glows_over_the_flying_cover() {
        use hdx_renderer::{Cmd, Paint};
        let mut d = Desk::new();
        d.model.art = Some(7);
        d.model.track = Some(Track { title: "a".into(), playing: true, duration_ms: 100_000, ..Default::default() });
        d.settle();
        let t = d.theme();
        for _ in 0..2 {
            // There, and back again.
            d.island.toggle(&d.model, &d.cfg);
            for n in 0..60 {
                d.island.step(1.0 / 60.0, &d.model, &d.cfg, &t, true);
                let cmds = d.island.frame(&d.model, &d.cfg, &t, Tr::new(Lang::En, "")).scene.cmds;
                let (at, cover) = cmds.iter().enumerate().find_map(|(i, c)| if let Cmd::Image { id: 7, rect, .. } = c { Some((i, *rect)) } else { None }).unwrap();
                for c in &cmds[at..] {
                    if let Cmd::Fill { rect, paint: Paint::Glow { .. }, .. } = c {
                        assert!(!rect.contains(cover.cx(), cover.cy()), "frame {n}: {rect:?} over {cover:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_new_song_s_cover_does_not_fade_in_from_an_old_one_on_opening() {
        let mut d = Desk::new();
        let song = |t: &str| Some(Track { title: t.into(), playing: true, duration_ms: 100_000, ..Default::default() });
        (d.model.art, d.model.track) = (Some(7), song("a"));
        d.settle();
        d.island.toggle(&d.model, &d.cfg);
        d.settle();
        d.island.toggle(&d.model, &d.cfg);
        d.settle();
        (d.model.art, d.model.track) = (Some(8), song("b"));
        d.settle();
        let t = d.theme();
        d.island.toggle(&d.model, &d.cfg);
        for _ in 0..90 {
            d.island.step(1.0 / 60.0, &d.model, &d.cfg, &t, true);
            let f = d.island.frame(&d.model, &d.cfg, &t, Tr::new(Lang::En, ""));
            assert!(!f.scene.cmds.iter().any(|c| matches!(c, hdx_renderer::Cmd::Image { id: 7, .. })));
        }
    }

    #[test]
    fn while_a_song_plays_it_opens_at_the_song() {
        let mut d = Desk::new();
        d.island.toggle(&d.model, &d.cfg);
        d.island.set_tab(Tab::Calendar);
        d.island.toggle(&d.model, &d.cfg);
        d.island.toggle(&d.model, &d.cfg);
        assert_eq!(d.island.tab(), Tab::Calendar, "nothing plays: where it was left");
        d.island.close();
        d.model.track = Some(Track { title: "a".into(), playing: true, duration_ms: 100_000, ..Default::default() });
        d.settle();
        let (x, y) = d.mid();
        d.island.press(x, y, &d.model);
        d.island.release(x, y, &mut d.model, &d.cfg);
        assert_eq!(d.island.tab(), Tab::Media);
        // Paused, or without the tab: as before.
        d.island.set_tab(Tab::Notes);
        d.island.close();
        d.model.track.as_mut().unwrap().playing = false;
        d.island.toggle(&d.model, &d.cfg);
        assert_eq!(d.island.tab(), Tab::Notes);
    }

    #[test]
    fn the_weather_can_be_asked_for_here_or_by_a_button() {
        let mut d = Desk::new();
        d.island.ask_place(&d.cfg);
        d.island.typed("Konak", &mut d.model);
        assert_eq!(d.click(Action::PlaceSet), Some(Effect::SetPlace("Konak".into())));
        assert_eq!(d.click(Action::Place), Some(Effect::Keyboard));
        assert_eq!(d.click(Action::PlaceHere), Some(Effect::Locate));
        assert!(!d.island.typing.placing);
    }

    #[test]
    fn a_tab_comes_from_its_own_side() {
        let mut d = Desk::new();
        d.island.toggle(&d.model, &d.cfg);
        d.settle();
        let t = d.theme();
        for (tab, side) in [(Tab::Controls, 1.0), (Tab::Search, -1.0)] {
            d.island.set_tab(tab);
            d.island.step(1.0 / 60.0, &d.model, &d.cfg, &t, true);
            assert_eq!(d.island.side, side);
            d.settle();
        }
    }

    #[test]
    fn everything_comes_to_rest() {
        let mut d = Desk::new();
        d.enter();
        d.wait(500);
        let t = d.theme();
        for tab in Tab::ALL {
            d.island.set_tab(tab);
            let mut frames = 0;
            loop {
                let on = d.island.step(1.0 / 60.0, &d.model, &d.cfg, &t, true);
                d.island.frame(&d.model, &d.cfg, &t, Tr::new(Lang::En, ""));
                if !on && !d.island.restless() {
                    break;
                }
                frames += 1;
                assert!(frames < 120, "{tab:?} never rests");
            }
        }
    }

    #[test]
    fn half_written_words_keep_it_open() {
        let mut d = Desk::new();
        d.island.open(&d.cfg, false);
        d.click(Action::Tab(Tab::Todo));
        d.island.typed("S", &mut d.model);
        d.island.pointer_left(d.model.now);
        d.wait(60_000);
        assert!(d.island.is_open());
        d.island.key(Key::Backspace, &mut d.model, &d.cfg);
        d.wait(60_000);
        assert!(!d.island.is_open());
    }

    #[test]
    fn notes_are_kept_as_they_are_typed() {
        let mut d = Desk::new();
        d.island.open(&d.cfg, true);
        d.click(Action::Tab(Tab::Notes));
        assert_eq!(d.click(Action::Field), Some(Effect::Keyboard));
        d.island.typed("bir", &mut d.model);
        d.island.key(Key::Enter, &mut d.model, &d.cfg);
        assert_eq!(d.island.typed("iki", &mut d.model), Some(Effect::Lists));
        assert_eq!(d.model.lists.notes, ["bir\niki"]);
        d.click(Action::NoteNew);
        d.settle();
        d.island.typed("yeni", &mut d.model);
        assert_eq!(d.model.lists.notes, ["yeni", "bir\niki"]);
        d.click(Action::Note(1));
        d.settle();
        assert_eq!(d.island.typing.note.text, "bir\niki");
        d.click(Action::NoteRemove);
        assert_eq!(d.model.lists.notes, ["yeni"]);
    }

    #[test]
    fn copies_are_pinned_copied_and_removed() {
        let mut d = Desk::new();
        d.model.push_copy("a".into());
        d.model.push_copy("b".into());
        d.island.open(&d.cfg, true);
        d.click(Action::Tab(Tab::Clipboard));
        assert_eq!(d.click(Action::CopyPin(1)), Some(Effect::Lists));
        assert_eq!(d.model.lists.pins, ["a"]);
        assert_eq!(d.click(Action::CopyRemove(1)), None);
        assert_eq!(d.model.copies, ["a"]);
        assert_eq!(d.click(Action::Copy(0)), Some(Effect::Copy("a".into())));
    }

    #[test]
    fn ending_a_program_takes_two_clicks() {
        let mut d = Desk::new();
        d.model.processes = vec![crate::model::Process { name: "Oyun".into(), ..Default::default() }];
        d.island.open(&d.cfg, true);
        d.island.set_tab(Tab::System);
        assert_eq!(d.click(Action::End(key("Oyun"))), None);
        assert_eq!(d.click(Action::End(key("Oyun"))), Some(Effect::End("Oyun".into())));
    }

    #[test]
    fn buttons_do_what_they_say() {
        let mut d = Desk::new();
        d.model.track = Some(Track { title: "A".into(), playing: true, duration_ms: 100_000, can_seek: true, rate: 1.0, ..Default::default() });
        d.model.volume = Some(Volume { level: 0.5, muted: false });
        d.island.open(&d.cfg, true);
        assert_eq!(d.click(Action::Media(Command::PlayPause)), Some(Effect::Media(Command::PlayPause)));
        d.click(Action::Tab(Tab::Timers));
        d.click(Action::CountdownSet(10));
        d.click(Action::TimerToggle);
        assert!(d.model.timers.countdown.running());
        assert_eq!(d.model.timers.countdown.total, 600_000);
        d.click(Action::Tab(Tab::Calendar));
        d.click(Action::Month(1));
        assert_eq!(d.island.month, 1);
        d.click(Action::Today);
        assert_eq!(d.island.month, 0);
        d.click(Action::Tab(Tab::Controls));
        assert_eq!(d.click(Action::Mute), Some(Effect::ToggleMute));
        assert_eq!(d.click(Action::Theme(ThemeId::Frost)), Some(Effect::SetTheme(ThemeId::Frost)));
        assert_eq!(d.click(Action::Settings), Some(Effect::OpenSettings));
        assert!(!d.island.is_open());
    }

    #[test]
    fn every_button_is_inside_the_island_and_big_enough() {
        for (tab, style) in Tab::ALL.into_iter().flat_map(|t| [Style::Island, Style::Notch].map(|s| (t, s))) {
            for (w, h) in [(520.0, 250.0), (560.0, 260.0), (760.0, 380.0)] {
                let mut d = Desk::new();
                d.cfg.island.style = style;
                d.model.battery = Some(crate::model::Battery { percent: 100, plugged: false });
                (d.cfg.island.width, d.cfg.island.height) = (w, h);
                d.model.track = Some(Track { title: "A".into(), playing: true, duration_ms: 100_000, can_seek: true, ..Default::default() });
                d.model.volume = Some(Volume { level: 0.5, muted: false });
                d.model.lists.tasks = (0..9).map(|i| hdx_core::lists::Task { text: "t".into(), done: i > 4, ..Default::default() }).collect();
                d.model.lists.notes = vec!["n".into(); 9];
                (0..9).for_each(|i| d.model.push_copy(format!("c{i}")));
                d.model.processes = vec![crate::model::Process { name: "p".into(), ..Default::default() }; 9];
                d.island.typing.query = hdx_core::field::Field::of("x");
                d.model.found = vec![Answer { kind: Kind::App, name: "x".into(), detail: String::new(), target: String::new() }; 9];
                d.model.at_hand = vec![(d.model.found[0].clone(), None); 9];
                if style == Style::Notch {
                    d.island.typing.query.take();
                }
                d.island.open(&d.cfg, true);
                d.island.set_tab(tab);
                let f = d.settle();
                for h in &d.island.hits {
                    let r = h.rect;
                    assert!(r.x >= f.body.x && r.right() <= f.body.right() && r.y >= f.body.y && r.bottom() <= f.body.bottom(), "{tab:?} {h:?}");
                    assert!(r.w >= 22.0 && r.h >= 22.0, "{tab:?}: too small to hit: {h:?}");
                }
                for (i, a) in d.island.hits.iter().enumerate() {
                    for b in &d.island.hits[i + 1..] {
                        let apart =
                            a.rect.right() <= b.rect.x + 0.01 || b.rect.right() <= a.rect.x + 0.01 || a.rect.bottom() <= b.rect.y + 0.01 || b.rect.bottom() <= a.rect.y + 0.01;
                        // The overview's cards lead to their tabs; buttons lie on them.
                        let on_card = tab == Tab::Home && matches!(a.action, Action::Tab(_)) && a.rect.contains(b.rect.cx(), b.rect.cy());
                        assert!(apart || on_card, "{tab:?}: {a:?} over {b:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn seeking_asks_the_player_once() {
        let mut d = Desk::new();
        d.model.track = Some(Track { title: "A".into(), playing: true, duration_ms: 100_000, can_seek: true, ..Default::default() });
        d.island.open(&d.cfg, false);
        d.island.set_tab(Tab::Media);
        d.settle();
        let r = d.island.hits.iter().find(|h| h.action == Action::Seek).unwrap().rect;
        assert_eq!(d.island.press(r.x, r.cy(), &d.model), None);
        assert_eq!(d.island.pointer_moved(r.cx(), r.cy(), &d.model), None);
        let Some(Effect::Media(Command::Seek(p))) = d.island.release(r.cx(), r.cy(), &mut d.model, &d.cfg) else { panic!() };
        assert!((p - 0.5).abs() < 0.02);
    }

    #[test]
    fn nothing_new_means_the_same_picture() {
        let mut d = Desk::new();
        d.cfg.motion.alive = false;
        d.settle();
        let a = d.settle();
        d.model.now += 900;
        assert_eq!(a, d.settle(), "so nothing is drawn");
    }

    #[test]
    fn a_second_of_music_costs_one_picture() {
        let mut d = Desk::new();
        d.cfg.island.edge_light = true;
        d.model.track = Some(Track { title: "A".into(), playing: true, duration_ms: 200_000, rate: 1.0, ..Default::default() });
        let before = d.settle();
        d.model.now += 1_000;
        let t = d.theme();
        assert!(!d.island.step(1.0 / 60.0, &d.model, &d.cfg, &t, true), "no animation for it");
        assert_ne!(before, d.settle());
    }

    #[test]
    fn a_hyper_island_comes_when_it_is_needed_and_goes_again() {
        let mut d = Desk::new();
        d.cfg.island.style = Style::Hyper;
        assert_eq!(d.face(), Face::Line);
        assert!(d.settle().body.h < 8.0);
        // The pointer at the screen's edge is enough.
        let zone = d.island.resting_body(&d.model, &d.cfg);
        assert_eq!(zone.y, 0.0);
        d.island.pointer_moved(zone.cx(), 0.0, &d.model);
        assert_eq!(d.face(), Face::Closed);
        d.wait(500);
        assert!(d.island.is_open());
        d.island.pointer_left(d.model.now);
        d.wait(1_000);
        assert_eq!(d.face(), Face::Line);
        // News, a running timer and music bring it out by themselves.
        d.island.peek(Peek::Volume, d.model.now);
        assert_eq!(d.face(), Face::Peek(Peek::Volume));
        d.wait(Peek::Volume.stays_ms());
        assert_eq!(d.face(), Face::Line);
        d.model.timers.stopwatch.toggle(d.model.now);
        assert_eq!(d.face(), Face::Closed);
        d.model.timers.stopwatch.reset();
        d.model.track = Some(Track { title: "A".into(), playing: true, ..Default::default() });
        assert_eq!(d.face(), Face::Closed);
        d.model.track.as_mut().unwrap().playing = false;
        assert_eq!(d.face(), Face::Line);
    }

    #[test]
    fn a_notch_grows_out_of_the_edge_and_stays_there() {
        let mut d = Desk::new();
        d.cfg.island.style = Style::Notch;
        d.cfg.island.anchor = Anchor::BottomCenter;
        let f = d.settle();
        assert!(f.hangs && f.body.y == 0.0 && f.body.w >= 200.0);
        let (x, y) = d.mid();
        d.enter();
        d.island.press(x, y, &d.model);
        assert_eq!(d.island.pointer_moved(x + 30.0, y, &d.model), None, "it isn't dragged off");
        d.island.open(&d.cfg, true);
        assert_eq!(d.settle().body.y, 0.0);
    }

    #[test]
    fn the_wave_moves_only_while_it_is_looked_at() {
        let mut d = Desk::new();
        d.model.track = Some(Track { title: "A".into(), playing: true, duration_ms: 200_000, rate: 1.0, ..Default::default() });
        d.settle();
        let t = d.theme();
        assert!(!d.island.step(0.01, &d.model, &d.cfg, &t, true), "closed, nothing moves");
        d.island.open(&d.cfg, true);
        d.settle();
        assert!(d.island.step(0.01, &d.model, &d.cfg, &t, true));
        d.island.set_tab(Tab::Calendar);
        d.settle();
        assert!(!d.island.step(0.01, &d.model, &d.cfg, &t, true));
    }

    #[test]
    fn without_animations_it_is_there_at_once() {
        let mut d = Desk::new();
        d.island.open(&d.cfg, true);
        let t = d.theme();
        assert!(!d.island.step(0.0, &d.model, &d.cfg, &t, false));
        assert_eq!(d.island.frame(&d.model, &d.cfg, &t, Tr::new(Lang::En, "")).body.w, d.cfg.island.width);
    }

    #[test]
    fn the_volume_is_seen_closed_and_where_it_has_a_slider() {
        let mut d = Desk::new();
        assert!(d.island.shows_volume());
        let still = d.island.w.value;
        d.island.nudge();
        assert!(d.island.w.value > still);
        d.settle();
        assert!((d.island.w.value - still).abs() < 0.5, "it springs back");
        d.island.open(&d.cfg, false);
        for (tab, seen) in [(Tab::Media, true), (Tab::Controls, true), (Tab::Todo, false)] {
            d.island.tab = tab;
            assert_eq!(d.island.shows_volume(), seen, "{tab:?}");
        }
    }

    #[test]
    fn a_timer_beside_a_song_parts_from_the_island_and_leads_to_the_timers() {
        let mut d = Desk::new();
        d.model.track = Some(Track { title: "A".into(), playing: true, duration_ms: 100_000, ..Default::default() });
        let alone = d.settle().body;
        let room = d.island.resting_body(&d.model, &d.cfg);
        d.model.timers.countdown.toggle(d.model.now);
        let f = d.settle();
        assert!((f.body.w - alone.w).abs() < 7.0, "the island itself keeps to the song");
        let wide = d.island.resting_body(&d.model, &d.cfg);
        assert!(wide.w > room.w + 30.0, "the drop takes the pointer too");
        let drop = d.island.drop_at(&d.model, &d.cfg);
        assert!((drop.x - f.body.right() - GAP).abs() < 7.0 && drop.w == 32.0);
        // Five minutes are left.
        let words = |f: &Frame| {
            f.scene.cmds.iter().filter_map(|c| if let hdx_renderer::Cmd::Text { text, rect, .. } = c { Some((text.clone(), rect.cx())) } else { None }).collect::<Vec<_>>()
        };
        assert!(words(&f).iter().any(|(w, x)| w == "5" && drop.contains(*x, drop.cy())), "{:?}", words(&f));
        // A click on it opens the timers, one on the island the song.
        d.island.pointer_moved(drop.cx(), drop.cy(), &d.model);
        d.island.press(drop.cx(), drop.cy(), &d.model);
        d.island.release(drop.cx(), drop.cy(), &mut d.model, &d.cfg);
        assert_eq!((d.island.is_open(), d.island.tab()), (true, Tab::Timers));
        d.settle();
        d.island.close();
        d.island.pointer_left(d.model.now);
        d.settle();
        let (x, y) = (f.body.cx(), f.body.cy());
        d.island.pointer_moved(x, y, &d.model);
        d.island.press(x, y, &d.model);
        d.island.release(x, y, &mut d.model, &d.cfg);
        assert_eq!(d.island.tab(), Tab::Media);
        d.island.close();
        d.island.pointer_left(d.model.now);
        d.settle();
        // Not wanted, or on a notch, the time stands on the island as before.
        for turn_off in [|c: &mut Config| c.island.beside = false, |c: &mut Config| c.island.style = Style::Notch] {
            let mut c = d.cfg.clone();
            turn_off(&mut c);
            assert!(Beside::of(&d.model, &c).is_none());
        }
    }

    #[test]
    fn the_drop_grows_on_its_way_out_and_is_gone_when_it_is_back() {
        let mut d = Desk::new();
        d.settle();
        let calm = d.settle().scene.cmds.len();
        d.model.work = Some(("a.wav".into(), To::Mp3, 0.4));
        let t = hdx_core::theme::resolve(&d.cfg.appearance, &Default::default());
        let mut seen = 0.0;
        for _ in 0..12 {
            d.island.step(1.0 / 60.0, &d.model, &d.cfg, &t, true);
            d.island.frame(&d.model, &d.cfg, &t, Tr::new(Lang::En, ""));
            let now = d.island.parted.value;
            assert!(now >= seen);
            seen = now;
        }
        assert!(seen > 0.2);
        // It hangs on by its neck until that breaks, and goes past its place.
        let mut broke = 0.0;
        let mut most = 0.0f32;
        for _ in 0..90 {
            let held = d.island.joined;
            d.island.step(1.0 / 60.0, &d.model, &d.cfg, &t, true);
            let f = d.island.frame(&d.model, &d.cfg, &t, Tr::new(Lang::En, ""));
            assert_eq!(f.drop.map(|p| p.joined), Some(d.island.joined));
            if held && !d.island.joined {
                broke = d.island.parted.value;
            }
            assert!(d.island.joined <= held, "once it is free it stays so");
            most = most.max(d.island.parted.value);
        }
        assert!(broke >= BREAKS.0 && most > 1.05 && d.island.parted.value == 1.0, "{broke} {most}");
        assert!(d.island.hollow.value == 0.0 && d.island.tremble.value == 0.0);
        d.model.work = None;
        assert_eq!(d.settle().scene.cmds.len(), calm);
        assert!(d.island.told_beside.is_none());
    }
}
