//! The dock on the selected edge: its windows, what it shows, the
//! strip Windows keeps free for it, and Windows' taskbar put away when the
//! user asked for that. The pictures come from `hdx_island::Dock`; Windows'
//! side is `hdx_platform_windows::taskbar`.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use hdx_core::config::{Config, DockEdge};
use hdx_core::corner::{self, Choice, Click as CornerClick, Id, Sign};
use hdx_core::dock::{App, Click, Pin, Window};
use hdx_core::i18n::Tr;
use hdx_core::sampling::Sampling;
use hdx_core::theme::{Backdrop, Found, Theme};
use hdx_core::{RectF, RectI};
use hdx_island::{Answer, CornerIcon, Dock, DockEffect, DockModel, Kind, Logo, MenuOf, PanelKind, Says, Status, listed};
use hdx_platform_windows::corner::{self as taskbar_corner, Host};
use hdx_platform_windows::desktop::{self, Display};
use hdx_platform_windows::graphics::{Another, Canvas, Glass, Graphics, How};
use hdx_platform_windows::liquid::{self, Liquid};
use hdx_platform_windows::log::Work;
use hdx_platform_windows::taskbar::{self, Away, Held, Mend, Standing};
use hdx_platform_windows::window::{self, Event, IslandWindows};
use hdx_platform_windows::{Handle, Post, Result, finder, icons, log};
use hdx_renderer::path::Shape;
use hdx_renderer::{Images, Picture, Scene};

/// For so long after a start, and so often, its window is looked for.
const EAGER_MS: (u64, u64) = (8_000, 250);
/// Between two looks at the open windows, and at Windows' pins.
const LOOK_MS: (u64, u64) = (1_500, 30_000);
/// While nothing changes there, up to this; a window in front is told of.
const CALM_MS: u64 = 8_000;
/// After a click: the window it touched has changed by then.
const AFTER_CLICK_MS: u64 = 250;
/// After Windows told of a window that came or went.
const AFTER_NEWS_MS: u64 = 90;
/// A picture is kept for as long as its button takes to leave.
const LEAVING_MS: u64 = 1_500;
/// A dock that hides comes out for so long when a window calls.
const CALLS_MS: u64 = 5_000;
/// Between two looks at what is behind liquid glass.
const LIQUID_MS: u64 = 50;

/// What the app does for a dock's click that the dock can't.
pub enum Asked {
    /// One of the panels over the dock's end.
    Panel(PanelKind),
    /// The island's search, or Windows' when the island has none.
    Search,
    /// The Start menu, ours or Windows'.
    Start,
    /// The island's Overview, for the weather.
    Weather,
    /// The right button's menu: about what, its picture, and where that is.
    Menu(MenuOf, Option<Logo>, RectI),
    /// A program's icon was clicked, with the right button or the left.
    Icon(Id, bool),
    Order(Vec<String>),
    /// The wheel was turned over the speaker.
    Volume(bool),
}

/// Two clicks on a program's icon within this are a double click.
const TWICE_MS: u64 = 500;

/// Programs' icons next to the clock, for as long as Windows' taskbar, which
/// would show them, is away.
#[derive(Default)]
struct Icons {
    host: Option<Host>,
    /// It couldn't be had: not tried again until the dock is made anew.
    failed: bool,
    /// Which icons Windows' settings keep in sight, and for which it was read.
    choices: (Vec<Id>, Vec<Choice>),
    /// Their pictures, and what those are known by.
    pictures: HashMap<Id, (Arc<Picture>, Logo)>,
    /// The signs programs put on their buttons, by window.
    signs: HashMap<u64, (Arc<Picture>, Logo)>,
    clicked: Option<(Id, u64)>,
    first_at: u64,
}

pub struct DockPart {
    canvas: Canvas,
    liquid: Liquid,
    dock: Dock,
    model: DockModel,
    pins: Vec<Pin>,
    open: Vec<Window>,
    drawn: Option<(Scene, (i32, i32))>,
    last: Instant,
    moving: bool,
    /// Where the canvas is on the screen.
    at: RectI,
    /// Units to pixels.
    scale: f32,
    /// The strip Windows keeps free for it.
    held: Option<Held>,
    /// When to look at the windows, and at the pins.
    look_at: (u64, u64),
    looking: bool,
    /// How long between two looks at the windows.
    pace: u64,
    asked: HashSet<String>,
    sampling: Sampling,
    over: bool,
    /// A menu or Start is open next to it.
    stays: bool,
    reveal: f32,
    alpha: u8,
    check_strip: bool,
    /// The screen it is on; when its foot is looked at next, and how many looks
    /// have found room there that nobody stands in.
    screen: RectI,
    foot: (Option<Instant>, u32),
    /// Live pictures of windows, for their cards; none where Windows has none.
    thumbs: HashMap<u64, Option<taskbar::Thumbnail>>,
    /// How bright it is behind the dock; not as behind the island.
    seen: Found,
    /// The window cards' own glass, over another part of the desktop.
    cards: (Liquid, Sampling, Found),
    /// Something was started: its window is looked for more often until then.
    eager: u64,
    icons: Icons,
    /// Pictures of apps that have left, and since when.
    leaving: Vec<(u64, u64)>,
    /// Out of its edge until then: a window has called.
    called_until: u64,
    /// Its body on the screen, as it is at rest.
    pub body: RectI,
    away: Option<Away>,
    /// The taskbar is to be away; when to try again, and how often it failed.
    want_away: bool,
    try_at: Option<Instant>,
    failed: u32,
    shown: bool,
    /// Last, so that the canvas goes before its windows.
    pub windows: IslandWindows,
}

/// How Windows' taskbar stands next to what was asked.
#[derive(PartialEq, Eq)]
pub enum Bar {
    Kept,
    /// `--restore-taskbar` brought it back.
    AskedBack,
    GivenUp,
}

/// Tries at putting the taskbar away, and the pause between them.
const TRIES: u32 = 10;
/// Between two looks at the screen's foot.
const FOOT: std::time::Duration = std::time::Duration::from_secs(1);
const TRY_AGAIN: std::time::Duration = std::time::Duration::from_secs(3);

impl DockPart {
    pub fn new(graphics: &Graphics) -> Result<Self> {
        let windows = IslandWindows::dock()?;
        let canvas = Canvas::new(graphics, windows.seen, (1, 1), Work::Dock)?;
        Ok(Self {
            canvas,
            liquid: Liquid::default(),
            dock: Dock::default(),
            model: DockModel::default(),
            pins: Vec::new(),
            open: Vec::new(),
            drawn: None,
            last: Instant::now(),
            moving: false,
            at: RectI::default(),
            scale: 1.0,
            held: None,
            look_at: (0, 0),
            looking: false,
            pace: LOOK_MS.0,
            asked: HashSet::new(),
            sampling: Default::default(),
            over: false,
            stays: false,
            reveal: 1.0,
            alpha: 255,
            check_strip: false,
            screen: RectI::default(),
            foot: (None, 0),
            thumbs: HashMap::new(),
            seen: Default::default(),
            cards: Default::default(),
            eager: 0,
            icons: Icons::default(),
            leaving: Vec::new(),
            called_until: 0,
            body: RectI::default(),
            away: None,
            want_away: false,
            try_at: None,
            failed: 0,
            shown: false,
            windows,
        })
    }

    /// What its end says; a change is drawn with the next picture.
    pub fn status(&mut self, s: Option<Status>) {
        self.model.status = s;
    }

    /// The apps pinned to it, as the Start menu lists them.
    pub fn pinned(&self) -> Vec<(Answer, Option<Logo>)> {
        let of = |a: &hdx_core::dock::App| {
            let target = a.launch_target()?.to_string();
            Some((Answer { kind: Kind::App, name: a.name.clone(), detail: String::new(), target }, self.model.images.get(&a.icon_of).copied()))
        };
        self.model.apps.iter().filter(|a| a.pinned).filter_map(of).collect()
    }

    /// The button of a program that is pinned, by what opens it.
    pub fn pinned_app(&self, target: &str) -> Option<&App> {
        self.model.apps.iter().find(|a| a.pinned && a.launch_target().is_some_and(|t| t.eq_ignore_ascii_case(target)))
    }

    /// Stays in sight while something of it is open; `quiet`, it tells no
    /// names, since a menu or Start is in their place. `start`: that is our Start menu.
    pub fn stay(&mut self, stays: bool, quiet: bool, start: bool) {
        self.moving |= self.stays != stays || self.dock.quiet != quiet || self.dock.start_open != start;
        (self.stays, self.dock.quiet, self.dock.start_open) = (stays, quiet, start);
    }

    /// The graphics device is to be made anew: the window lets go first.
    pub fn let_go(&mut self) {
        self.canvas.let_go();
    }

    /// A canvas of the new device.
    pub fn renew(&mut self, g: &Graphics) -> Result<()> {
        self.canvas = Canvas::new(g, self.windows.seen, (1, 1), Work::Dock)?;
        self.liquid.forget();
        self.cards.0.forget();
        self.drawn = None;
        Ok(())
    }

    /// Something else is behind it, most likely.
    pub fn look_behind(&mut self) {
        self.sampling.soon();
        self.cards.1.soon();
    }

    pub fn owns(&self, h: Handle) -> bool {
        h == self.windows.felt || h == self.windows.seen
    }

    /// Keeps the dock out of the pictures liquid glass takes of the screen.
    pub fn bend(&self, on: bool) -> bool {
        liquid::hide_from_capture(self.windows.seen, on)
    }

    /// Windows' taskbar away or back, as asked.
    pub fn taskbar(&mut self, away: bool) {
        if away == self.want_away {
            return;
        }
        (self.want_away, self.try_at, self.failed, self.foot) = (away, None, 0, (None, 0));
        if !away {
            // Windows' own window for the icons is the first again before its
            // taskbar comes back.
            self.icons.host = None;
            self.away = None;
            self.check_position();
        }
    }

    /// Keeps the taskbar as asked. What goes wrong is tried again (Explorer
    /// may only be starting, as after signing in) before it is given up.
    pub fn taskbar_ok(&mut self, cfg: &Config, post: &Post, now: u64) -> Bar {
        let bar = self.keep_away();
        let gone = cfg.dock.corner && self.away.as_ref().is_some_and(Away::is_gone);
        let i = &mut self.icons;
        if !gone {
            i.host = None;
        } else if i.host.is_none() && !i.failed {
            match Host::start(post.clone()) {
                Ok(h) => i.host = Some(h),
                Err(e) => {
                    log::write(&format!("no icons next to the clock: {e}"));
                    i.failed = true;
                }
            }
        } else if let Some(h) = i.host.as_ref().filter(|_| now >= i.first_at) {
            i.first_at = now + 1_000;
            h.stay_first();
        }
        if self.icons.host.is_none() && !(self.model.corner.is_empty() && self.model.says.is_empty()) {
            self.model.corner.clear();
            self.model.says.clear();
            self.drawn = None;
        }
        bar
    }

    fn keep_away(&mut self) -> Bar {
        if !self.want_away || self.try_at.is_some_and(|t| Instant::now() < t) {
            return Bar::Kept;
        }
        self.try_at = None;
        let stands = match &mut self.away {
            Some(a) => a.maintain(),
            None => Away::start().map(|a| {
                self.away = Some(a);
                Standing::Fine
            }),
        };
        match stands {
            Ok(Standing::Fine) => {
                self.look_at_foot();
                Bar::Kept
            }
            Ok(Standing::Gone) => {
                // The screen's foot is free now: the dock moves down into it.
                // Windows may take a moment more to let go: `look_at_foot`.
                self.foot.0 = Some(Instant::now() + FOOT / 2);
                self.check_position();
                Bar::Kept
            }
            Ok(Standing::AskedBack) => {
                self.want_away = false;
                self.icons.host = None;
                self.away = None;
                self.check_position();
                Bar::AskedBack
            }
            Err(e) => {
                log::write(&format!("taskbar: {e}"));
                self.icons.host = None;
                self.away = None;
                self.failed += 1;
                self.try_at = Some(Instant::now() + TRY_AGAIN);
                if self.failed < TRIES {
                    return Bar::Kept;
                }
                self.want_away = false;
                Bar::GivenUp
            }
        }
    }

    /// Windows sometimes still keeps its hidden taskbar's strip when the dock
    /// asks for its own: the dock then stood above an empty one, and so did
    /// every maximised window.
    fn look_at_foot(&mut self) {
        let Some(a) = self.away.as_ref().filter(|a| a.is_gone()) else { return };
        let Some(held) = self.held.filter(|_| !self.check_strip && self.foot.0.is_none_or(|t| Instant::now() >= t)) else { return };
        self.foot.0 = Some(Instant::now() + FOOT);
        let Some(kept) = taskbar::kept_below(self.screen) else { return };
        // A dock at a side takes nothing of the foot.
        let ours = if held.asked.width() == self.screen.width() { held.asked.height() } else { 0 };
        let bar = a.height();
        if kept - ours <= 1 {
            if self.foot.1 > 0 {
                log::write(&format!("dock: the screen's foot is free again after {} tries", self.foot.1));
            }
            self.foot.1 = 0;
            return;
        }
        if self.foot.1 == 0 {
            log::write(&format!("dock: {kept} pixels kept free at the foot, {ours} of them its own, Windows' bar is {bar} high"));
        }
        match taskbar::mend(kept, ours, bar, self.foot.1) {
            Mend::Nothing => {}
            Mend::Ask => self.check_position(),
            Mend::Free => a.free(),
        }
        self.foot.1 = self.foot.1.saturating_add(1);
    }

    /// Explorer started anew: its taskbar shows again.
    pub fn explorer_again(&mut self) {
        self.thumbs.clear();
        if let Some(a) = &mut self.away {
            a.again();
        }
        if let Some(h) = &self.icons.host {
            h.stay_first();
        }
        self.held = None;
        self.foot = (None, 0);
        self.drawn = None;
    }

    /// The programs' icons anew: which there are, what they are called and
    /// look like, and which of them stand on the dock.
    pub fn icons_changed(&mut self, images: &mut Images) {
        let i = &mut self.icons;
        let all = i.host.as_ref().map(Host::icons).unwrap_or_default();
        let own = std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        let seen: Vec<_> = all.into_iter().filter(|i| !i.hidden && corner::sign(i.id) != Some(Sign::Known) && !i.program.eq_ignore_ascii_case(&own)).collect();
        let ids: Vec<Id> = seen.iter().map(|i| i.id).collect();
        if ids != i.choices.0 {
            i.choices = (ids, taskbar_corner::choices());
        }
        i.pictures.retain(|id, (_, l)| {
            let keep = i.choices.0.contains(id);
            if !keep {
                images.remove(l.id);
            }
            keep
        });
        let mut next = Vec::with_capacity(seen.len());
        for icon in seen {
            if let Some(p) = &icon.picture
                && i.pictures.get(&icon.id).is_none_or(|(old, _)| !Arc::ptr_eq(old, p))
                && let Some((_, old)) = i.pictures.insert(icon.id, (p.clone(), Logo { id: images.keep(p.as_ref().clone()), full: false }))
            {
                images.remove(old.id);
            }
            next.push(CornerIcon {
                id: icon.id,
                name: icon.name(),
                logo: i.pictures.get(&icon.id).map(|p| p.1),
                out: corner::sign(icon.id) == Some(Sign::Privacy) || corner::stands_out(&i.choices.1, &icon),
            });
        }
        if next != self.model.corner {
            self.model.corner = next;
            self.drawn = None;
        }
    }

    /// What programs say of their buttons anew: how far their work has come,
    /// and their own signs.
    pub fn buttons_changed(&mut self, images: &mut Images) {
        let i = &mut self.icons;
        let (mut says, mut signs) = (HashMap::new(), HashMap::new());
        for (window, b) in i.host.as_ref().map(Host::buttons).unwrap_or_default() {
            let sign = b.sign.map(|p| {
                let logo = match i.signs.get(&window) {
                    Some((old, l)) if Arc::ptr_eq(old, &p) => *l,
                    _ => Logo { id: images.keep(p.as_ref().clone()), full: false },
                };
                signs.insert(window, (p, logo));
                logo
            });
            says.insert(window, Says { progress: b.progress, sign });
        }
        // One that is gone is still seen while it shrinks away.
        let now = self.model.now;
        let gone = i.signs.iter().filter(|(w, old)| signs.get(w).is_none_or(|new| new.1.id != old.1.id));
        self.leaving.extend(gone.map(|(_, old)| (old.1.id, now)));
        i.signs = signs;
        if says != self.model.says {
            self.model.says = says;
            self.drawn = None;
            self.moving = true;
        }
    }

    /// The icons behind the arrow.
    pub fn more_icons(&self) -> Vec<CornerIcon> {
        listed(&self.model)
    }

    /// A click on a program's icon goes to the program.
    pub fn icon_clicked(&mut self, id: Id, right: bool, now: u64, images: &mut Images) {
        let i = &mut self.icons;
        let Some(h) = &i.host else { return };
        let twice = i.clicked.take().is_some_and(|(last, at)| last == id && now < at + TWICE_MS);
        let click = match (right, twice) {
            (true, _) => CornerClick::Right,
            (_, true) => CornerClick::Double,
            _ => {
                i.clicked = Some((id, now));
                CornerClick::Left
            }
        };
        let there = h.icons().iter().find(|i| i.id == id).is_some_and(|i| h.click(i, click, desktop::pointer()));
        if !there && h.sweep() {
            self.icons_changed(images);
        }
    }

    pub fn check_position(&mut self) {
        self.check_strip = true;
        self.drawn = None;
    }

    fn on_screen(&self, r: RectF) -> RectI {
        let px = |v: f32| (v * self.scale).round() as i32;
        RectI { left: self.at.left + px(r.x), top: self.at.top + px(r.y), right: self.at.left + px(r.right()), bottom: self.at.top + px(r.bottom()) }
    }

    fn units(&self, x: i32, y: i32) -> (f32, f32) {
        ((x - self.at.left) as f32 / self.scale, (y - self.at.top) as f32 / self.scale)
    }

    /// A pointer event from its window; what to do comes back.
    pub fn event(&mut self, e: Event, now: u64, cfg: &Config) -> Option<Asked> {
        self.model.now = now;
        self.moving = true;
        match e {
            Event::Context(x, y) => {
                let (u, v) = self.units(x, y);
                // Programs have menus of their own.
                if let Some(id) = self.dock.icon_at(u, v, &self.model) {
                    return Some(Asked::Icon(id, true));
                }
                let (of, r) = self.dock.menu_at(u, v, &self.model);
                self.thumbs.clear();
                let logo = if let MenuOf::App(a) = &of { self.model.images.get(&a.icon_of).copied() } else { None };
                let item = r.map_or(RectI { left: x, top: y, right: x + 1, bottom: y + 1 }, |r| self.on_screen(r));
                return Some(Asked::Menu(of, logo, item));
            }
            Event::Move(x, y) => {
                let (u, v) = self.units(x, y);
                self.dock.pointer_moved(u, v);
                self.over = true;
                window::set_hand(self.dock.over_button());
            }
            Event::Leave | Event::Cancel => {
                self.dock.pointer_left();
                self.over = false;
            }
            Event::Wheel(up) => return self.dock.over_quick().then_some(Asked::Volume(up)),
            // Another window of the app, as on Windows' own taskbar.
            Event::Middle(x, y) => {
                let (u, v) = self.units(x, y);
                if let Some(id) = self.dock.card_at(u, v) {
                    return self.carry_out(DockEffect::Close(id), now);
                }
                let target = self.dock.app_at(u, v).and_then(|i| self.model.apps.get(i)).and_then(|a| a.launch_target()).map(str::to_string);
                if let Some(t) = target {
                    finder::open(&t);
                    self.started(now);
                }
            }
            Event::Press(x, y) => {
                let (u, v) = self.units(x, y);
                self.dock.press(u, v);
            }
            Event::Release(x, y) => {
                let (u, v) = self.units(x, y);
                let effect = self.dock.release(u, v, &self.model)?;
                return match effect {
                    DockEffect::Reorder(from, to) => Some(Asked::Order(cfg.dock.reordered(&self.model.apps, from, to))),
                    other => self.carry_out(other, now),
                };
            }
            _ => {}
        }
        None
    }

    fn carry_out(&mut self, effect: DockEffect, now: u64) -> Option<Asked> {
        match effect {
            DockEffect::Reorder(..) => unreachable!("handled on release"),
            DockEffect::Click(c) => {
                match c {
                    Click::Launch(s) => {
                        finder::open(&s);
                        self.eager = now + EAGER_MS.0;
                    }
                    Click::Focus(id) => taskbar::focus(id),
                    Click::Minimize(id) => taskbar::minimize(id),
                    Click::Nothing => {}
                }
                self.look_at.0 = now + AFTER_CLICK_MS;
                None
            }
            DockEffect::Start => Some(Asked::Start),
            DockEffect::Weather => Some(Asked::Weather),
            DockEffect::Quick => Some(Asked::Panel(PanelKind::Quick)),
            DockEffect::Notices => Some(Asked::Panel(PanelKind::Notices)),
            DockEffect::Desktop => {
                taskbar::desktop();
                self.look_at.0 = now + AFTER_CLICK_MS;
                None
            }
            DockEffect::Search => Some(Asked::Search),
            DockEffect::Icon(id) => Some(Asked::Icon(id, false)),
            DockEffect::Corner => {
                let at = self.dock.corner_rect().map_or(self.body, |r| self.on_screen(r));
                Some(Asked::Menu(MenuOf::Corner(self.more_icons()), None, at))
            }
            DockEffect::Close(id) => {
                if let Some(w) = self.open.iter().find(|w| w.id == id) {
                    taskbar::request_close(w);
                }
                self.look_at.0 = now + AFTER_CLICK_MS;
                None
            }
        }
    }

    /// The quick settings' signs or the clock, on the screen.
    pub fn end_of(&self, kind: PanelKind) -> RectI {
        self.dock.end_rect(kind).map_or(self.body, |r| self.on_screen(r))
    }

    /// Something was started from elsewhere: its window is looked for.
    pub fn started(&mut self, now: u64) {
        self.eager = now + EAGER_MS.0;
        self.look_at.0 = now + AFTER_CLICK_MS;
    }

    /// The window in front changed.
    pub fn front(&mut self, now: u64) {
        let front = taskbar::front();
        if front != self.model.front {
            self.model.front = front;
            self.drawn = None;
        }
        self.model.calls.retain(|c| Some(*c) != front);
        self.look_at.0 = self.look_at.0.min(now + AFTER_CLICK_MS);
    }

    /// Asks for what is due.
    pub fn tick(&mut self, now: u64, post: &Post) {
        if !self.looking && now >= self.look_at.0 {
            let pins = now >= self.look_at.1;
            self.looking = true;
            self.look_at.0 = now + if now < self.eager { EAGER_MS.1 } else { self.pace };
            if pins {
                self.look_at.1 = now + LOOK_MS.1;
            }
            taskbar::look(post.clone(), pins);
        }
    }

    pub fn wake_in(&self, now: u64, awake: bool) -> u64 {
        let scan = if !awake || self.looking { u64::MAX } else { self.look_at.0.saturating_sub(now).max(50) };
        scan.min(if self.want_away { 500 } else { u64::MAX })
    }

    /// The windows, and the pins when they were looked at.
    pub fn heard(&mut self, pins: Option<Vec<Pin>>, open: Vec<Window>, cfg: &Config, post: &Post, images: &mut Images) {
        self.looking = false;
        let now = self.model.now;
        self.leaving.retain(|(id, since)| {
            let keep = now < since + LEAVING_MS;
            if !keep {
                images.remove(*id);
            }
            keep
        });
        if let Some(p) = pins {
            self.pins = p;
        }
        self.model.recent = open.iter().map(|w| w.id).collect();
        let open = hdx_core::dock::steady(&self.open, open);
        // Titles change all the time; what matters is which windows there are.
        let same = self.open.len() == open.len() && self.open.iter().zip(&open).all(|(a, b)| (a.id, a.minimized) == (b.id, b.minimized));
        self.pace = if same { (self.pace * 3 / 2).min(CALM_MS) } else { LOOK_MS.0 };
        self.open = open;
        self.model.front = taskbar::front();
        let (open, front) = (&self.open, self.model.front);
        self.model.calls.retain(|c| Some(*c) != front && open.iter().any(|w| w.id == *c));
        self.rebuild(cfg, post);
    }

    /// The buttons anew, and the pictures they still need.
    pub fn rebuild(&mut self, cfg: &Config, post: &Post) {
        let next = cfg.dock.buttons(&self.pins, &self.open);
        if next != self.model.apps {
            if self.model.apps.iter().map(|a| &a.key).ne(next.iter().map(|a| &a.key)) {
                self.dock.pointer_left();
                self.over = false;
            }
            let live: HashSet<&str> = next.iter().map(|a| a.icon_of.as_str()).collect();
            self.asked.retain(|key| live.contains(key.as_str()));
            // The button is still seen while it leaves.
            let (leaving, now) = (&mut self.leaving, self.model.now);
            self.model.images.retain(|key, id| {
                let keep = live.contains(key.as_str());
                if !keep {
                    leaving.push((id.id, now));
                }
                keep
            });
            self.model.apps = next;
            self.drawn = None;
        }
        let wanted: Vec<String> = self.model.apps.iter().map(|a| a.icon_of.clone()).filter(|i| !i.is_empty() && !self.asked.contains(i)).collect();
        if !wanted.is_empty() {
            self.asked.extend(wanted.iter().cloned());
            icons::for_dock(post.clone(), wanted);
        }
    }

    pub fn release_images(&mut self, images: &mut Images) {
        for l in self.icons.pictures.drain().map(|(_, p)| p.1).chain(self.icons.signs.drain().map(|(_, p)| p.1)) {
            images.remove(l.id);
        }
        for id in self.model.images.drain().map(|(_, l)| l.id).chain(self.leaving.drain(..).map(|(id, _)| id)) {
            images.remove(id);
        }
    }

    /// A window came or went: it is looked at soon, not at the next turn.
    pub fn windows_changed(&mut self, now: u64) {
        self.look_at.0 = self.look_at.0.min(now + AFTER_NEWS_MS);
    }

    /// A window calls for attention, until it comes to the front.
    pub fn calls(&mut self, id: u64, now: u64) {
        if taskbar::front() != Some(id) && !self.model.calls.contains(&id) {
            self.model.calls.push(id);
            self.called_until = now + CALLS_MS;
            self.drawn = None;
            self.moving = true;
        }
    }

    pub fn picture(&mut self, of: String, p: Picture, images: &mut Images) {
        if !self.asked.contains(&of) {
            return;
        }
        let full = p.fills_its_square();
        let id = images.keep(p);
        if let Some(old) = self.model.images.insert(of, Logo { id, full }) {
            images.remove(old.id);
        }
        self.drawn = None;
    }

    /// Draws a frame when one is due; when the next one is. `themes` are the
    /// look over a dark part of the desktop, and over a bright one.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        g: &mut Graphics,
        images: &Images,
        cfg: &Config,
        themes: &[Theme; 2],
        tr: Tr,
        display: Display,
        hide: bool,
        frame: Duration,
        now: u64,
    ) -> Result<Option<Duration>> {
        let on = cfg.dock.enabled;
        let theme = &themes[usize::from(self.seen.bright)];
        let screen = display.rect;
        self.screen = screen;
        let edge = cfg.dock.edge;
        // The strip at the foot of the screen: kept while the dock is on,
        // a fullscreen window or not, so that windows don't jump.
        let (w, h) = Dock::canvas(cfg, &self.model);
        let k = display.scale.min(screen.width() as f32 / w).min(screen.height() as f32 / h);
        let thickness = if cfg.dock.auto_hide { 3 } else { ((cfg.dock.gap + Dock::body_height(cfg) + 6.0) * k).ceil() as i32 };
        let want = on.then_some(match edge {
            DockEdge::Bottom => RectI { top: screen.bottom - thickness, ..screen },
            DockEdge::Left => RectI { right: screen.left + thickness, ..screen },
            DockEdge::Right => RectI { left: screen.right - thickness, ..screen },
        });
        if self.held.is_some_and(|held| Some(held.asked) != want) {
            self.held = taskbar::hold(self.windows.seen, self.held, None, edge);
        }
        if std::mem::take(&mut self.check_strip)
            && let Some(held) = self.held.as_mut()
        {
            held.asked = RectI::default();
        }
        self.held = taskbar::hold(self.windows.seen, self.held, want, edge);
        if !on || hide {
            self.thumbs.clear();
            self.over = false;
            self.dock.pointer_left();
            self.reveal = if cfg.dock.auto_hide { 0.0 } else { 1.0 };
            self.windows.show(false);
            self.shown = false;
            self.drawn = None;
            self.moving = false;
            return Ok(None);
        }
        let since = self.last.elapsed();
        if self.moving && since + Duration::from_micros(700) < frame {
            return Ok(Some(frame - since));
        }
        let dt = if self.moving { since.as_secs_f32().min(0.1) } else { frame.as_secs_f32() };
        self.last = Instant::now();
        self.model.now = now;
        self.scale = k;
        if !self.shown {
            self.dock.enter(now);
        }
        self.moving = self.dock.step(dt, cfg, cfg.motion.enabled);

        self.dock.cards_look = Some(themes[usize::from(self.cards.2.bright)]);
        let f = self.dock.frame(&self.model, cfg, theme, tr);
        let size = ((w * k).ceil() as i32, (h * k).ceil() as i32);
        // The body's foot `gap` above the strip's foot (Windows' taskbar's
        // top, while that shows).
        let px = |v: f32| (v * k).round() as i32;
        let strip = self.held.map_or(screen, |x| x.got);
        let called = now < self.called_until;
        let target = f32::from(!cfg.dock.auto_hide || self.over || self.stays || called);
        let step = if cfg.motion.enabled { (dt * 18.0).min(1.0) } else { 1.0 };
        self.reveal += (target - self.reveal) * step;
        if (self.reveal - target).abs() < 0.01 {
            self.reveal = target;
        } else {
            self.moving = true;
        }
        let gap = px(cfg.dock.gap);
        let alpha = (255.0 * self.reveal).round() as u8;
        if !self.shown || self.reveal != target || self.alpha != alpha {
            self.windows.opacity(alpha);
            self.alpha = alpha;
        }
        let (left, top) = match edge {
            DockEdge::Bottom => (strip.left + (strip.width() - size.0) / 2, strip.bottom - gap - px(f.body.bottom())),
            DockEdge::Left => (strip.left + gap - px(f.body.x), strip.top + (strip.height() - size.1) / 2),
            DockEdge::Right => (strip.right - gap - px(f.body.right()), strip.top + (strip.height() - size.1) / 2),
        };
        // One that hides slides into its edge.
        let away = ((1.0 - self.reveal) * (gap as f32 + Dock::body_height(cfg) * k)).round() as i32;
        let (left, top) = match edge {
            DockEdge::Bottom => (left, top + away),
            DockEdge::Left => (left - away, top),
            DockEdge::Right => (left + away, top),
        };
        self.at = RectI { left, top, right: left + size.0, bottom: top + size.1 };

        if self.canvas.resize(g, size)? {
            self.drawn = None;
        }
        let shape = Shape { rect: f.body, radius: f.radius, shoulder: None, drop: None };
        let bent = theme.backdrop == Backdrop::Liquid;
        let at = self.at;
        let on_screen = |b: RectF| RectI { left: at.left + px(b.x), top: at.top + px(b.y), right: at.left + px(b.right()), bottom: at.top + px(b.bottom()) };
        let mut behind = bent && self.reveal > 0.0 && {
            let changed = self.liquid.follow(&mut self.sampling, on_screen(shape.bounds()), screen, now, LIQUID_MS);
            self.moving |= self.seen.see(self.liquid.light);
            changed
        };
        if let Some((pane, _)) = &f.cards_glass {
            let (glass, sampling, seen) = &mut self.cards;
            behind |= glass.follow(sampling, on_screen(pane.bounds()), screen, now, LIQUID_MS);
            self.moving |= seen.see(glass.light);
        }
        let same = self.drawn.as_ref().is_some_and(|(s, z)| *s == f.scene && *z == size);
        if behind || !same {
            let glass = matches!(theme.backdrop, Backdrop::Blur | Backdrop::Liquid).then_some(Glass {
                shape,
                how: if bent { How::Liquid { soft: theme.soft } } else { How::Blurred },
                pane: f.pane,
            });
            self.liquid.beads = f.beads;
            let another = f.cards_glass.as_ref().map(|(shape, outline)| Another {
                glass: Glass { shape: *shape, how: How::Liquid { soft: theme.soft }, pane: 0 },
                outline,
                seen: f.cards_seen,
                liquid: &mut self.cards.0,
            });
            self.canvas.draw_both(g, &f.scene, images, k, glass, &mut self.liquid, another)?;
            self.drawn = Some((f.scene, size));
        }

        // The pointer is felt on the body, and while it is on the dock, over
        // the room the grown buttons take too.
        let b = f.body;
        let mut felt = on_screen(b);
        self.body = felt;
        // Programs that ask where their icon is open their windows there.
        if let (Some(h), Some(r)) = (&self.icons.host, self.dock.corner_rect()) {
            h.stand(on_screen(r));
        }
        let reach = if self.over { px(cfg.dock.size * 0.65) } else { 0 };
        let bridge = if cfg.dock.auto_hide { gap.max(0) } else { 0 };
        match edge {
            DockEdge::Bottom => {
                felt.top -= reach;
                felt.bottom += bridge;
            }
            DockEdge::Left => {
                felt.right += reach;
                felt.left -= bridge;
            }
            DockEdge::Right => {
                felt.left -= reach;
                felt.right += bridge;
            }
        }
        if let Some(r) = f.cards_room {
            // The cards, and the way to them.
            let r = on_screen(r);
            felt = RectI { left: felt.left.min(r.left), top: felt.top.min(r.top), right: felt.right.max(r.right), bottom: felt.bottom.max(r.bottom) };
        }
        if cfg.dock.auto_hide && !self.over && !self.stays && !called {
            // Hidden, it is felt at the very edge.
            match edge {
                DockEdge::Bottom => (felt.top, felt.bottom) = (strip.bottom - 3, strip.bottom),
                DockEdge::Left => (felt.left, felt.right) = (strip.left, strip.left + 3),
                DockEdge::Right => (felt.left, felt.right) = (strip.right - 3, strip.right),
            }
        }
        self.windows.place(self.at, felt);
        if !self.shown {
            self.windows.show(true);
            self.shown = true;
        }
        self.show_windows(&f.cards, f.cards_seen);
        let hides = (called && cfg.dock.auto_hide).then(|| self.called_until - now);
        let hover_wait = self.dock.due(now).into_iter().chain(hides).min().map(Duration::from_millis);
        self.moving |= cfg.motion.enabled && self.dock.restless(now);
        // Liquid glass looks behind itself now and then, moving or not.
        let next = if self.moving {
            Some(frame.saturating_sub(self.last.elapsed()))
        } else {
            let cards = if f.cards_glass.is_some() { self.cards.1.remaining(now) } else { u64::MAX };
            (bent && self.reveal > 0.0).then(|| Duration::from_millis(self.sampling.remaining(now).min(cards).max(1)))
        };
        Ok(next.into_iter().chain(hover_wait).min())
    }

    /// Puts the live pictures behind their cards. They show in the next picture,
    /// once it is known how large the windows are.
    fn show_windows(&mut self, cards: &[(u64, RectF)], seen: f32) {
        self.thumbs.retain(|id, _| cards.iter().any(|c| c.0 == *id));
        self.model.shapes.retain(|id, _| cards.iter().any(|c| c.0 == *id));
        for (id, r) in cards {
            let owner = self.windows.seen;
            let Some(t) = self.thumbs.entry(*id).or_insert_with(|| taskbar::Thumbnail::new(owner, *id)) else { continue };
            if let Some(shape) = t.shape()
                && self.model.shapes.insert(*id, shape) != Some(shape)
            {
                self.moving = true;
            }
            // A pixel more than the hole, so that no line shows between them.
            let px = |v: f32| (v * self.scale).round() as i32;
            t.place(RectI { left: px(r.x) - 1, top: px(r.y) - 1, right: px(r.right()) + 1, bottom: px(r.bottom()) + 1 }, seen);
        }
    }

    /// Above windows that stay on top, as the island is.
    pub fn raise(&self) {
        self.windows.raise();
    }

    /// Gives everything back: the strip and Windows' taskbar.
    pub fn end(&mut self) {
        self.thumbs.clear();
        self.icons.host = None;
        self.held = taskbar::hold(self.windows.seen, self.held, None, DockEdge::Bottom);
        self.away = None;
        self.want_away = false;
        self.windows.show(false);
    }
}

impl Drop for DockPart {
    fn drop(&mut self) {
        self.end();
    }
}
