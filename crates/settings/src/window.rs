//! The window's contents: the list of pages, the rows of one, and what the
//! pointer and the keyboard do to them.
//!
//! The measures of the list, the cards and the switches are PixelPerch's
//! (MIT; `src/settings/widgets.rs`): see COMPONENT_MAP.md.

use std::hash::Hash;

use hdx_animation::{Eases, Feel, key};
use hdx_core::color::readable_on;
use hdx_core::config::{AccentSource, Appearance, Config, Pace, Style, Tab};
use hdx_core::geom::Anchor;
use hdx_core::i18n::Tr;
use hdx_core::theme::{Backdrop, Found, Theme, ThemeId, resolve};
use hdx_core::{RectF, Rgba};
use hdx_island::{Island, Model, eager};
use hdx_renderer::{Icon, Paint, Scene, TextStyle};

use crate::intro::Intro;
use crate::pages::{Command, Kind, Page, Row, Show};
use crate::welcome::{self, Step};

/// The size of the window's inside, in units.
pub const WINDOW: (f32, f32) = (940.0, 660.0);

const SIDE: f32 = 232.0;
const LEFT: f32 = SIDE + 24.0;
const WIDTH: f32 = WINDOW.0 - LEFT - 28.0;
const TOP: f32 = 76.0;
/// Between a card's edge and its words.
const INSIDE: f32 = 16.0;
/// How long the island shows how it moves, in seconds.
const PLAYS: f32 = 4.0;

/// How a preview shows the island.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum View {
    Resting,
    Out,
    /// On the music when there is any, else on the calendar.
    Open,
}

/// What a click or key has come to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// The settings were changed.
    Config,
    /// Only the window looks different.
    Look,
    Run(Command),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Next,
    Previous,
    Left,
    Right,
    Up,
    Down,
    Enter,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Act {
    Page(Page),
    Style(Style),
    Accent(AccentSource),
    /// From the intro to the first step.
    Begin,
    /// To another step of the welcome.
    Step(Step),
    Toggle(usize),
    Slide(usize),
    Choose(usize, usize),
    Theme(ThemeId),
    TabOn(Tab),
    TabMove(Tab, i32),
    Run(Command),
    /// Shows the motion again.
    Play,
    Pace(Pace),
    /// The dock, or Windows' own taskbar.
    Dock(bool),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Hit {
    pub rect: RectF,
    pub act: Act,
}

pub struct Settings {
    pub page: Page,
    /// The welcome is shown instead of the pages.
    welcome: Option<Step>,
    /// What is seen before its first step.
    intro: Option<Intro>,
    /// Things may move.
    alive: bool,
    scroll: f32,
    /// The height of everything on the page.
    full: f32,
    pointer: Option<(f32, f32)>,
    pressed: Option<Act>,
    held: Option<(Hit, usize)>,
    /// Shown once the keyboard is used.
    focus: Option<usize>,
    hits: Vec<Hit>,
    ease: Eases,
    /// Where the last press was, while it lasts.
    down: Option<(f32, f32)>,
    /// An island that opens and closes to show how it moves: how far it is,
    /// in seconds, and for which speed and bounce.
    play: Option<(Island, f32, (f32, f32))>,
    dt: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            page: Page::General,
            welcome: None,
            intro: None,
            alive: false,
            scroll: 0.0,
            full: 0.0,
            pointer: None,
            pressed: None,
            held: None,
            focus: None,
            hits: Vec::new(),
            ease: Eases::default(),
            down: None,
            play: None,
            dt: 0.0,
        }
    }
}

pub(crate) fn words_width(s: &str) -> f32 {
    s.chars()
        .map(|c| {
            if "ilıjtfr.,:' ".contains(c) {
                4.4
            } else if c.is_uppercase() || "mw".contains(c) {
                10.0
            } else {
                7.4
            }
        })
        .sum()
}

impl Settings {
    /// Shows the steps of the first start.
    pub fn show_dock(&mut self) {
        self.welcome = None;
        self.intro = None;
        self.set_page(Page::Dock);
    }

    pub fn start_welcome(&mut self) {
        self.welcome = Some(Step::Style);
        self.intro = Some(Intro::default());
        self.focus = None;
        self.scroll = 0.0;
    }

    pub fn in_welcome(&self) -> bool {
        self.welcome.is_some()
    }

    /// The pointer was taken away in the middle of something.
    pub fn cancel(&mut self) {
        self.held = None;
        self.pressed = None;
        self.down = None;
    }

    /// `dt` seconds on. Returns whether anything still moves.
    pub fn step(&mut self, dt: f32, cfg: &Config, moving: bool) -> bool {
        self.alive = moving && cfg.motion.enabled;
        self.dt = if self.alive { dt } else { 0.0 };
        if let Some(i) = &mut self.intro {
            // A picture that took long isn't made up for: nothing is missed.
            let goes_on = if self.alive { i.step(dt.min(0.05)) } else { !i.leaves() };
            if !goes_on {
                self.intro = None;
            }
        }
        self.ease.step(dt, Feel::new(cfg.motion.speed * 1.25, 0.0), moving && cfg.motion.enabled)
    }

    /// The last picture has set something going: there has to be another.
    pub fn restless(&self) -> bool {
        // The step that shows how the island moves never stops showing it.
        self.ease.restless() || self.play.as_ref().is_some_and(|p| p.1 < PLAYS) || self.welcome == Some(Step::Pace) || self.intro.is_some() && self.alive
    }

    /// The rows that can be clicked now.
    fn rows(&self) -> Vec<Row> {
        self.welcome.map_or_else(|| self.page.rows(), Step::rows)
    }

    fn set_page(&mut self, p: Page) {
        if p != self.page {
            self.page = p;
            self.scroll = 0.0;
        }
    }

    fn max_scroll(&self) -> f32 {
        if self.in_welcome() { 0.0 } else { (self.full - (WINDOW.1 - TOP)).max(0.0) }
    }

    pub fn wheel(&mut self, up: bool) -> Option<Change> {
        let was = self.scroll;
        self.scroll = (self.scroll + if up { -72.0 } else { 72.0 }).clamp(0.0, self.max_scroll());
        (self.scroll != was).then_some(Change::Look)
    }

    fn at(&self, x: f32, y: f32) -> Option<Hit> {
        // Rows scrolled under the title can't be clicked there.
        self.hits.iter().rev().find(|h| h.rect.contains(x, y) && (y >= TOP || self.in_welcome() || matches!(h.act, Act::Page(_)))).copied()
    }

    pub fn pointer_moved(&mut self, x: f32, y: f32, cfg: &mut Config) -> Option<Change> {
        let before = self.pointer.and_then(|(x, y)| self.at(x, y)).map(|h| h.act);
        self.pointer = Some((x, y));
        if let Some((hit, row)) = self.held {
            return self.slide(hit, row, x, cfg);
        }
        (self.at(x, y).map(|h| h.act) != before).then_some(Change::Look)
    }

    pub fn pointer_left(&mut self) -> Option<Change> {
        self.pointer.take().map(|_| Change::Look)
    }

    pub fn press(&mut self, x: f32, y: f32, cfg: &mut Config) -> Option<Change> {
        self.focus = None;
        self.down = Some((x, y));
        let hit = self.at(x, y)?;
        self.pressed = Some(hit.act);
        if let Act::Slide(row) = hit.act {
            self.held = Some((hit, row));
            return self.slide(hit, row, x, cfg);
        }
        Some(Change::Look)
    }

    pub fn release(&mut self, x: f32, y: f32, cfg: &mut Config) -> Option<Change> {
        self.down = None;
        let pressed = self.pressed.take()?;
        if self.held.take().is_some() {
            return Some(Change::Look);
        }
        let hit = self.at(x, y).filter(|h| h.act == pressed)?;
        self.act(hit.act, cfg)
    }

    pub fn over_button(&self) -> bool {
        self.pointer.is_some_and(|(x, y)| self.at(x, y).is_some())
    }

    fn slide(&mut self, hit: Hit, row: usize, x: f32, cfg: &mut Config) -> Option<Change> {
        let Kind::Slider { min, max, step, get, set, .. } = self.rows().into_iter().nth(row)?.kind else { return None };
        let part = ((x - hit.rect.x - 8.0) / (hit.rect.w - 16.0)).clamp(0.0, 1.0);
        let v = (min + ((max - min) * part / step).round() * step).clamp(min, max);
        if (v - get(cfg)).abs() < step * 0.4 {
            return None;
        }
        set(cfg, v);
        cfg.sanitize();
        Some(Change::Config)
    }

    fn act(&mut self, a: Act, cfg: &mut Config) -> Option<Change> {
        let kind = |i: usize| self.rows().into_iter().nth(i).map(|r| r.kind);
        match a {
            Act::Page(p) => {
                self.set_page(p);
                return Some(Change::Look);
            }
            Act::Run(c) => return Some(Change::Run(c)),
            Act::Play => {
                self.play = None;
                return Some(Change::Look);
            }
            Act::Begin => {
                match &mut self.intro {
                    Some(i) if self.alive => i.leave(),
                    _ => self.intro = None,
                }
                self.focus = None;
                return Some(Change::Look);
            }
            Act::Step(to) => {
                self.welcome = Some(to);
                self.focus = None;
                return Some(Change::Look);
            }
            Act::Style(s) => cfg.island.style = s,
            Act::Pace(p) => p.apply(cfg),
            Act::Dock(on) => cfg.dock.enabled = on,
            Act::Accent(a) => cfg.appearance.accent = a,
            Act::Slide(_) => return None,
            Act::Toggle(i) => {
                if let Some(Kind::Toggle(get, set)) = kind(i) {
                    set(cfg, !get(cfg));
                }
            }
            Act::Choose(i, n) => {
                if let Some(Kind::Choice(_, _, set)) = kind(i) {
                    set(cfg, n);
                }
            }
            Act::Theme(id) => cfg.appearance.theme = id,
            Act::TabOn(t) => {
                let tabs = &mut cfg.island.tabs;
                match tabs.iter().position(|x| *x == t) {
                    // The island needs one at least.
                    Some(_) if tabs.len() == 1 => return None,
                    Some(i) => drop(tabs.remove(i)),
                    None => tabs.push(t),
                }
            }
            Act::TabMove(t, by) => {
                let tabs = &mut cfg.island.tabs;
                let i = tabs.iter().position(|x| *x == t)?;
                let to = i.checked_add_signed(by as isize).filter(|to| *to < tabs.len())?;
                tabs.swap(i, to);
            }
        }
        cfg.sanitize();
        Some(Change::Config)
    }

    pub fn key(&mut self, key: Key, cfg: &mut Config) -> Option<Change> {
        if key == Key::Enter && self.intro.is_some_and(|i| !i.leaves()) {
            return self.act(Act::Begin, cfg);
        }
        let n = self.hits.len();
        if n == 0 {
            return None;
        }
        match key {
            Key::Next | Key::Down => self.focus = Some(self.focus.map_or(0, |f| (f + 1) % n)),
            Key::Previous | Key::Up => self.focus = Some(self.focus.map_or(n - 1, |f| (f + n - 1) % n)),
            Key::Enter => {
                let act = self.hits.get(self.focus?)?.act;
                return self.act(act, cfg);
            }
            Key::Left | Key::Right => {
                let Act::Slide(row) = self.hits.get(self.focus?)?.act else { return None };
                let Kind::Slider { min, max, step, get, set, .. } = self.rows().into_iter().nth(row)?.kind else { return None };
                let v = (get(cfg) + if key == Key::Right { step } else { -step }).clamp(min, max);
                set(cfg, v);
                cfg.sanitize();
                return Some(Change::Config);
            }
        }
        // Bring it into sight.
        if !self.in_welcome()
            && let Some(h) = self.focus.and_then(|f| self.hits.get(f)).filter(|h| !matches!(h.act, Act::Page(_)))
        {
            let (up, down) = (TOP + 8.0 - h.rect.y, h.rect.bottom() - WINDOW.1 + 16.0);
            if up > 0.0 {
                self.scroll -= up;
            } else if down > 0.0 {
                self.scroll += down;
            }
            self.scroll = self.scroll.clamp(0.0, self.max_scroll());
        }
        Some(Change::Look)
    }

    /// The window's colours: the theme's, its colour solid. `backdrop` says
    /// whether the desktop shows through.
    pub fn theme(&self, cfg: &Config, found: &Found) -> Theme {
        // What is behind the island isn't behind this window.
        let t = resolve(&cfg.appearance, &Found { bright: false, ..*found });
        if self.in_welcome() {
            return welcome::night(&t);
        }
        // A window full of words is only blurred, never bent.
        let backdrop = if t.backdrop == Backdrop::Liquid { Backdrop::Blur } else { t.backdrop };
        Theme { backdrop, tint: t.tint.alpha(1.0), radius: t.radius.clamp(6.0, 30.0), ..t }
    }

    /// One picture further with the island that shows how it moves.
    fn play(&mut self, cfg: &Config, found: &Found, model: &Model, tr: Tr) -> Option<Scene> {
        if self.page != Page::Motion || self.in_welcome() || self.dt <= 0.0 {
            self.play = None;
            return None;
        }
        let mut c = cfg.clone();
        c.island.anchor = Anchor::TopCenter;
        c.island.gap = 8.0;
        let how = (c.motion.speed, c.motion.bounce);
        if self.play.as_ref().is_none_or(|p| p.2 != how) {
            self.play = Some((Island::default(), 0.0, how));
        }
        let (island, at, _) = self.play.as_mut()?;
        let was = *at;
        *at = (*at + self.dt.min(0.05)).min(PLAYS);
        let passes = |t: f32| was < t && *at >= t;
        if passes(0.35) {
            island.open(&c, true);
        }
        if passes(1.6) {
            island.set_tab(Tab::Calendar);
        }
        if passes(2.7) {
            island.close();
        }
        let look = lit(resolve(&c.appearance, found));
        island.step(*at - was, model, &c, &look, true);
        Some(island.frame(model, &c, &look, tr).scene)
    }

    /// `model` is what the island shows now; the previews show it too.
    pub fn frame(&mut self, cfg: &Config, t: &Theme, found: &Found, model: &Model, tr: Tr) -> Scene {
        let played = self.play(cfg, found, model, tr);
        let mut d = Draw {
            played,
            s: Scene::default(),
            hits: Vec::new(),
            t,
            tr,
            pointer: self.pointer.filter(|_| self.held.is_none()),
            cfg,
            found,
            model,
            ease: &self.ease,
            down: self.down,
            held: self.held.is_some(),
            group: None,
        };
        if let Some(step) = self.welcome {
            let intro = self.intro.map(|i| if self.alive { i } else { Intro::still() });
            match intro {
                Some(i) => d.intro(i, step),
                None => d.welcome(step),
            }
            if let Some(h) = self.focus.and_then(|f| d.hits.get(f)) {
                d.s.stroke(h.rect.inset(-3.0), 12.0, 2.0, t.accent);
            }
            self.hits = d.hits;
            return d.s;
        }
        let all = RectF::new(0.0, 0.0, WINDOW.0, WINDOW.1);
        // Denser than the island's: here there is more to read.
        d.s.fill(all, 0.0, if t.backdrop == Backdrop::Blur { t.tint.alpha(0.84) } else { t.tint });

        let view = RectF::new(SIDE, TOP, WINDOW.0 - SIDE, WINDOW.1 - TOP);
        d.side(self.page);
        // The pages come first for the keyboard, the rows after them.
        d.s.push(view, 0.0, 1.0);
        // A page comes in from below; its rows glide when the wheel turns.
        let comes = self.ease.from(key(("page", self.page.key())), 0.0, 1.0).clamp(0.0, 1.0);
        let scroll = self.ease.to(key(("scroll", self.page.key())), self.scroll);
        if comes < 1.0 {
            d.s.push(view, 0.0, comes);
        }
        let rows_from = d.s.cmds.len();
        let mut y = TOP + 2.0 - self.scroll;
        let from = y;
        for (i, row) in self.page.rows().iter().enumerate() {
            if (row.when)(cfg) {
                y = d.row(i, row, y);
            }
        }
        let y = d.close_group(y);
        self.full = y - from + 22.0;
        d.s.shift(rows_from, 0.0, self.scroll - scroll + (1.0 - comes) * 22.0);
        if comes < 1.0 {
            d.s.pop();
        }
        if let Some(h) = self.focus.and_then(|f| d.hits.get(f)).filter(|h| !matches!(h.act, Act::Page(_))) {
            d.s.stroke(h.rect.inset(-3.0), 10.0, 2.0, t.accent);
        }
        d.s.pop();
        if let Some(h) = self.focus.and_then(|f| d.hits.get(f)).filter(|h| matches!(h.act, Act::Page(_))) {
            d.s.stroke(h.rect.inset(-2.0), 12.0, 2.0, t.accent);
        }
        d.s.text(tr.get(self.page.key()), RectF::new(LEFT + 2.0, 24.0, WIDTH, 38.0), TextStyle::new(26.0, 700), t.ink);
        let more = self.max_scroll();
        if more > 0.0 {
            let h = (view.h * view.h / self.full).max(36.0);
            let at = view.y + (view.h - h) * (scroll / more).clamp(0.0, 1.0);
            d.s.fill(RectF::new(WINDOW.0 - 9.0, at + 4.0, 4.0, h - 8.0), 2.0, t.ink.fade(0.28));
        }
        self.hits = d.hits;
        // A page that got shorter.
        if self.scroll > more {
            self.scroll = more;
            return self.frame(cfg, t, found, model, tr);
        }
        d.s
    }
}

/// Liquid glass in a preview: its rim is drawn, as no lens works there.
fn lit(t: Theme) -> Theme {
    if t.backdrop == Backdrop::Liquid { Theme { sheen: 1.0, tint: t.tint.alpha((f32::from(t.tint.3) / 255.0).max(0.56)), ..t } } else { t }
}

pub(crate) struct Draw<'a> {
    pub s: Scene,
    pub hits: Vec<Hit>,
    pub t: &'a Theme,
    pub tr: Tr,
    pub pointer: Option<(f32, f32)>,
    pub cfg: &'a Config,
    pub found: &'a Found,
    pub model: &'a Model,
    pub ease: &'a Eases,
    pub down: Option<(f32, f32)>,
    pub held: bool,
    pub played: Option<Scene>,
    /// Rows that share one card: where its first command went, and its left
    /// edge, top and width.
    pub group: Option<(usize, f32, f32, f32)>,
}

fn place(r: RectF) -> [i32; 4] {
    [r.x, r.y, r.w, r.h].map(|v| (v * 4.0).round() as i32)
}

impl Draw<'_> {
    pub fn over(&self, r: RectF) -> bool {
        self.pointer.is_some_and(|(x, y)| r.contains(x, y))
    }

    /// The same for something that is known by `what`, coming and going
    /// softly: 0 to 1.
    pub fn heat(&self, what: impl Hash, r: RectF) -> f32 {
        self.ease.glow(key(("heat", what)), self.over(r)).clamp(0.0, 1.0)
    }

    /// 0 to 1 as `on` says, on its way when that changes.
    pub fn lit(&self, what: impl Hash, on: bool) -> f32 {
        self.ease.to(key(("lit", what)), f32::from(on)).clamp(0.0, 1.0)
    }

    /// Pressed things give way a little.
    pub fn dent(&mut self, from: usize, r: RectF) {
        let on = self.over(r) && self.down.is_some_and(|(x, y)| r.contains(x, y));
        let k = self.ease.glow(key(("sink", place(r))), on);
        if k > 0.004 {
            self.s.zoom(from, 1.0 - 0.05 * k, r.cx(), r.cy());
        }
    }

    pub fn hit(&mut self, rect: RectF, act: Act) {
        self.hits.push(Hit { rect, act });
    }

    pub fn soft(&self) -> f32 {
        (self.t.radius * 0.36).min(10.0)
    }

    /// A bit of desktop, for an island to lie on.
    pub fn desk(&mut self, r: RectF, radius: f32) {
        self.s.seaside(r, radius);
    }

    /// The program's sign on that desk, growing out of a dot, with its drop
    /// beside it; and its name.
    fn hero(&mut self, r: RectF, radius: f32) {
        self.s.seaside_aside(r, radius);
        // White words read on every part of it.
        let (dark, clear) = (Rgba::BLACK.alpha(0.5), Rgba::BLACK.alpha(0.06));
        self.s.fill(r, radius, Paint::Linear { from: (r.x + r.w * 0.45, 0.0), to: (r.x + r.w * 0.82, 0.0), a: dark, b: clear });
        let grows = |late: f32, k: f32| ((k - late) / (1.0 - late)).clamp(0.0, 1.0);
        let k = self.ease.from(key("hero"), 0.0, 1.0);
        let accent = readable_on(self.t.accent, Rgba::BLACK);
        let (white, s) = (Rgba::WHITE, &mut self.s);
        const HIGH: f32 = 54.0;
        let b = RectF::new(r.x + 34.0, r.cy() - HIGH / 2.0, HIGH + 88.0 * k, HIGH);
        s.shadow(b, HIGH / 2.0, 20.0, 0.8);
        s.fill(b, HIGH / 2.0, Rgba::rgb(0x07090C));
        s.stroke(b, HIGH / 2.0, 1.0, white.alpha(0.14));
        s.circle(b.right() - HIGH / 2.0, b.cy(), HIGH * 0.2, accent);
        let clock = self.model.moment.clock(true, false);
        s.text(clock, RectF::new(b.x + 20.0, b.y, 66.0, b.h), TextStyle::new(21.0, 700), white.alpha(grows(0.5, k)));
        let d = grows(0.25, k);
        if d > 0.0 {
            let (cx, round) = (b.right() + 9.0 + 19.0 * d, 19.0 * d);
            s.circle(cx, b.cy(), round, Rgba::rgb(0x07090C));
            s.stroke(RectF::new(cx - round * 0.62, b.cy() - round * 0.62, round * 1.24, round * 1.24), round * 0.62, 3.0 * d, accent);
        }
        let x = b.x + HIGH + 88.0 + 74.0;
        let seen = grows(0.3, k);
        let words = |y: f32, h: f32| RectF::new(x + (1.0 - seen) * 14.0, r.cy() + y, r.right() - x - 20.0, h);
        s.text("Islera", words(-38.0, 44.0), TextStyle::new(36.0, 700), white.alpha(seen));
        s.text(self.tr.get("app.slogan"), words(9.0, 22.0), TextStyle::new(14.0, 500), white.alpha(0.86 * seen));
    }

    /// The real island on that desk, `k` as large, as `cfg` has it. `r` is
    /// the part of it the island may use.
    #[allow(clippy::too_many_arguments)]
    pub fn island_on(&mut self, desk: RectF, r: RectF, radius: f32, k: f32, cfg: &Config, face: View, opacity: f32) {
        let look = lit(resolve(&cfg.appearance, self.found));
        let mut island = Island::default();
        match face {
            View::Open => {
                island.open(cfg, true);
                island.set_tab(if self.model.track.is_some() { Tab::Media } else { Tab::Calendar });
            }
            // As if the pointer were near: a Hyper Island comes out.
            View::Out => drop(island.pointer_moved(-1.0, -1.0, self.model)),
            View::Resting => {}
        }
        island.step(0.0, self.model, cfg, &look, false);
        let f = island.frame(self.model, cfg, &look, self.tr);
        let (w, _) = Island::canvas(cfg);
        let x = r.cx() - w * k / 2.0;
        self.s.push(r, radius, opacity);
        // Glass blurs what is behind it, which nothing does in here.
        if matches!(f.backdrop, Backdrop::Blur | Backdrop::Liquid) {
            let off = if f.hangs { f.radius } else { 0.0 };
            let b = f.body;
            self.s.seaside_frosted(desk, RectF::new(x + b.x * k, r.y + (b.y - off) * k, b.w * k, (b.h + off) * k), f.radius * k);
        }
        self.s.place(&f.scene, k, x, r.y);
        self.s.pop();
    }

    /// `cfg` with another type or theme, and nothing that moves it aside.
    pub fn sample(&self, f: impl FnOnce(&mut Config)) -> Config {
        let mut c = self.cfg.clone();
        c.island.anchor = Anchor::TopCenter;
        c.island.gap = 8.0;
        f(&mut c);
        c
    }

    pub fn mark(&mut self, r: RectF) {
        self.s.fill(r, r.h / 2.0, Rgba::BLACK);
        self.s.stroke(r, r.h / 2.0, 1.0, self.t.ink.alpha(0.16));
        self.s.circle(r.right() - r.h / 2.0, r.cy(), r.h * 0.2, readable_on(self.t.accent, Rgba::BLACK));
    }

    fn side(&mut self, page: Page) {
        let t = self.t;
        self.s.fill(RectF::new(0.0, 0.0, SIDE, WINDOW.1), 0.0, t.ink.alpha(0.035));
        self.s.fill(RectF::new(SIDE - 1.0, 0.0, 1.0, WINDOW.1), 0.0, t.ink.fade(0.07));
        self.mark(RectF::new(20.0, 33.0, 40.0, 18.0));
        self.s.text("Islera", RectF::new(72.0, 28.0, SIDE - 82.0, 28.0), TextStyle::new(16.0, 700), t.ink);
        // One bed for the open page; it slides from one to the next.
        let at = self.ease.to(key("side"), Page::ALL.iter().position(|p| *p == page).unwrap_or(0) as f32);
        // The open page sits on a pill of the deeper accent, as Material's
        // navigation does; the signs stay one colour, so the words lead.
        let bed = RectF::new(12.0, TOP + at * 40.0, SIDE - 24.0, 36.0);
        self.s.fill(bed, 18.0, t.container);
        for (i, p) in Page::ALL.into_iter().enumerate() {
            let r = RectF::new(12.0, TOP + i as f32 * 40.0, SIDE - 24.0, 36.0);
            let on = self.lit(("side", p.key()), p == page);
            let heat = self.heat(p.key(), r);
            if heat > 0.0 && on < 1.0 {
                self.s.fill(r, 18.0, t.ink.fade(0.06 * heat * (1.0 - on)));
            }
            let ink = t.ink.fade(0.72).mix(t.on_container, on);
            let at = RectF::new(r.x + 14.0, r.y, 20.0, r.h);
            if p == page {
                // A pen draws the sign of the page that opens.
                let pen = self.ease.from(key(("pen", p.key())), 0.0, 1.0);
                self.s.icon_drawn(p.icon(), at, 17.0, ink, pen);
            } else {
                eager(p.icon(), at, 17.0 * (1.0 + 0.08 * heat), ink, heat, &mut self.s);
            }
            self.s.text(self.tr.get(p.key()), RectF::new(r.x + 46.0, r.y, r.w - 52.0, r.h), TextStyle::new(13.5, if p == page { 650 } else { 500 }), t.ink.mix(t.on_container, on));
            self.hit(r, Act::Page(p));
        }
        self.s.text(self.tr.get("app.slogan"), RectF::new(20.0, WINDOW.1 - 44.0, SIDE - 36.0, 34.0), TextStyle::new(11.5, 400).wrapped(), t.faint());
    }

    /// Draws a row at `y` and gives where the next one goes.
    fn row(&mut self, i: usize, row: &Row, y: f32) -> f32 {
        let y = match row.kind {
            Kind::Themes | Kind::Tabs | Kind::Styles | Kind::Preview | Kind::Play | Kind::Hero => self.close_group(y),
            _ => y,
        };
        match row.kind {
            Kind::Themes => self.themes(y),
            Kind::Tabs => self.tabs(row, y),
            Kind::Styles => {
                self.styles(RectF::new(LEFT, y, WIDTH, 188.0), 112.0);
                y + 196.0
            }
            Kind::Hero => {
                let r = RectF::new(LEFT, y, WIDTH, 176.0);
                self.hero(r, 14.0);
                r.bottom() + 12.0
            }
            Kind::Preview => {
                let r = RectF::new(LEFT, y, WIDTH, 190.0);
                self.desk(r, 14.0);
                let c = self.sample(|_| {});
                self.island_on(r, r, 14.0, 0.62, &c, View::Open, 1.0);
                r.bottom() + 12.0
            }
            Kind::Play => {
                let (r, k) = (RectF::new(LEFT, y, WIDTH, 190.0), 0.62);
                self.desk(r, 14.0);
                let c = self.sample(|_| {});
                match self.played.take() {
                    Some(s) => {
                        self.s.push(r, 14.0, 1.0);
                        self.s.place(&s, k, r.cx() - Island::canvas(&c).0 * k / 2.0, r.y);
                        self.s.pop();
                    }
                    None => self.island_on(r, r, 14.0, k, &c, View::Open, 1.0),
                }
                let b = RectF::new(r.right() - 46.0, r.bottom() - 46.0, 34.0, 34.0);
                let from = self.s.cmds.len();
                let heat = self.heat("play", r);
                self.s.circle(b.cx(), b.cy(), 17.0, Rgba::BLACK.alpha(0.35 + 0.2 * heat));
                self.s.icon(Icon::Reset, b, 17.0, Rgba::WHITE);
                self.dent(from, b);
                self.hit(r, Act::Play);
                r.bottom() + 12.0
            }
            _ => self.plain_row(i, row, RectF::new(LEFT, y, WIDTH, 0.0)),
        }
    }

    /// A card with words on the left and a control on the right, as high as
    /// its words need it. Gives where the next one goes.
    pub fn plain_row(&mut self, i: usize, row: &Row, at: RectF) -> f32 {
        let t = self.t;
        let wide = matches!(row.kind, Kind::Note);
        let control = if wide { 0.0 } else { self.control_width(&row.kind) };
        let words = at.w - 2.0 * INSIDE - control - if wide { 0.0 } else { 24.0 };
        let own = matches!(row.kind, Kind::Update).then(|| self.model.update.words(self.tr));
        let note = own.as_deref().or(row.note.map(|n| self.tr.get(n)));
        let lines = note.map_or(0.0, |n| (words_width(n) * 0.95 / words).ceil().max(1.0));
        let h = (26.0 + lines * 17.0 + if note.is_some() { 12.0 } else { 18.0 }).max(48.0);
        let r = RectF { h, ..at };
        // Rows one after another share a card, split by a hairline.
        match self.group {
            None => self.group = Some((self.s.cmds.len(), r.x, r.y, r.w)),
            Some(_) => self.s.fill(RectF::new(r.x + INSIDE, r.y, r.w - INSIDE, 1.0), 0.0, t.ink.fade(0.08)),
        }
        let block = 20.0 + if note.is_some() { 3.0 + lines * 17.0 } else { 0.0 };
        let top = r.cy() - block / 2.0;
        self.s.text(self.tr.get(row.title), RectF::new(r.x + INSIDE, top, words, 20.0), TextStyle::new(14.0, 500), t.ink);
        if let Some(n) = note {
            self.s.text(n, RectF::new(r.x + INSIDE, top + 22.0, words, lines * 17.0), TextStyle::new(12.5, 400).wrapped(), t.dim());
        }
        self.control(i, &row.kind, RectF::new(r.right() - INSIDE - control, r.y, control, r.h));
        r.bottom()
    }

    /// Puts the card under the rows since the last one and gives where what
    /// follows goes.
    pub fn close_group(&mut self, y: f32) -> f32 {
        let Some((at, x, top, w)) = self.group.take() else { return y };
        self.s.fill(RectF::new(x, top, w, y - top), 14.0, self.t.ink.fade(0.055));
        if let Some(card) = self.s.cmds.pop() {
            self.s.cmds.insert(at.min(self.s.cmds.len()), card);
        }
        y + 14.0
    }

    /// The three types side by side, each the real island on a desk of its
    /// own, with its name and, where there is room, what it does.
    pub fn styles(&mut self, r: RectF, desk: f32) {
        let t = self.t;
        let gap = 14.0;
        let w = (r.w - 2.0 * gap) / 3.0;
        for (i, style) in Style::ALL.into_iter().enumerate() {
            let c = RectF::new(r.x + i as f32 * (w + gap), r.y, w, r.h);
            let on = self.lit(style.key(), style == self.cfg.island.style);
            let heat = self.heat(style.key(), c);
            let from = self.s.cmds.len();
            self.s.fill(c, 16.0, t.ink.fade(0.055 + 0.055 * on.max(heat)));
            let d = RectF::new(c.x + 6.0, c.y + 6.0, w - 12.0, desk);
            self.desk(d, 11.0);
            let cfg = self.sample(|c| {
                c.island.style = style;
                c.island.show_battery = false;
                c.island.show_seconds = false;
            });
            self.island_on(d, d, 11.0, 0.9, &cfg, View::Resting, 1.0);
            if style == Style::Hyper && !Island::busy(self.model, &cfg) {
                // What the line becomes when it is needed.
                let low = RectF { y: d.y + desk * 0.4, h: desk * 0.6, ..d };
                self.s.icon(Icon::Down, RectF::new(d.cx() - 8.0, d.y + desk * 0.22, 16.0, 16.0), 14.0, Rgba::WHITE.alpha(0.75));
                self.island_on(d, low, 11.0, 0.9, &cfg, View::Out, 0.8);
            }
            let name = RectF::new(c.x + 16.0, d.bottom() + 12.0, w - 56.0, 22.0);
            self.s.text(self.tr.get(style.key()), name, TextStyle::new(15.0, 700), t.ink);
            let dot = (c.right() - 25.0, name.cy());
            let round = RectF::new(dot.0 - 9.0, dot.1 - 9.0, 18.0, 18.0);
            if on < 1.0 {
                self.s.stroke(round, 9.0, 1.5, t.ink.fade(0.35));
            }
            if on > 0.0 {
                self.s.circle(dot.0, dot.1, 9.0 * on, t.accent);
                self.s.icon(Icon::Check, round, 13.0 * on, t.on_accent().fade(on));
            }
            let note = RectF::new(name.x, name.bottom() + 3.0, w - 30.0, c.bottom() - name.bottom() - 10.0);
            let words = self.tr.get(style.key_note());
            if note.h >= 60.0 {
                self.s.text(words, note, TextStyle::new(12.5, 400).wrapped(), t.dim());
            } else {
                // The first sentence does.
                let first = words.split_inclusive(". ").next().unwrap_or(words).trim();
                self.s.text(first, note, TextStyle::new(11.5, 400).wrapped(), t.dim());
            }
            if on > 0.0 {
                self.s.stroke(c, 16.0, 2.0, t.accent.fade(on));
            }
            self.dent(from, c);
            self.hit(c, Act::Style(style));
        }
    }

    fn word(&self, k: &'static str) -> &'static str {
        if k.contains('.') { self.tr.get(k) } else { k }
    }

    fn control_width(&self, k: &Kind) -> f32 {
        match k {
            Kind::Toggle(..) => 40.0,
            Kind::Slider { .. } => 290.0,
            Kind::Choice(words, ..) if words.len() <= 4 => words.iter().map(|w| words_width(self.word(w)) + 24.0).sum::<f32>() + 6.0,
            Kind::Choice(..) => 250.0,
            Kind::Buttons(b) => b.iter().map(|b| words_width(self.tr.get(b.0)) + 36.0 + 8.0).sum::<f32>() - 8.0,
            Kind::Value(..) => 220.0,
            Kind::Update => self.update_buttons().iter().map(|b| words_width(self.tr.get(b.0)) + 36.0).sum(),
            Kind::Themes | Kind::Tabs | Kind::Styles | Kind::Preview | Kind::Play | Kind::Hero | Kind::Note => 0.0,
        }
    }

    /// Nothing can be asked while an answer is awaited.
    fn update_buttons(&self) -> &'static [(&'static str, Command)] {
        match &self.model.update {
            u if u.busy() => &[],
            u if u.there() => &[("up.put", Command::Update)],
            _ => &[("up.look", Command::LookForUpdate)],
        }
    }

    fn control(&mut self, i: usize, k: &Kind, c: RectF) {
        let t = self.t;
        match *k {
            Kind::Toggle(get, _) => self.toggle(i, RectF::new(c.x, c.cy() - 10.0, 40.0, 20.0), get(self.cfg), Act::Toggle(i)),
            Kind::Slider { min, max, show, get, .. } => {
                let v = get(self.cfg);
                let part = ((v - min) / (max - min)).clamp(0.0, 1.0);
                // It follows the hand at once, and everything else softly.
                let part = if self.held { part } else { self.ease.to(key(("slider", i)), part) };
                let line = RectF::new(c.x + 8.0, c.cy() - 2.5, 200.0, 5.0);
                let zone = RectF::new(line.x - 8.0, c.cy() - 14.0, line.w + 16.0, 28.0);
                // Material 3: a thick track, a gap each side of a tall handle.
                let heat = self.heat(("slider", i), zone);
                let (h, gap, at) = (14.0 + 2.0 * heat, 4.0, line.x + line.w * part);
                let y = c.cy() - h / 2.0;
                if at - gap > line.x + 2.0 {
                    self.s.fill(RectF::new(line.x, y, at - gap - line.x, h), (h / 2.0).min((at - gap - line.x) / 2.0), t.accent);
                }
                if at + gap < line.right() - 2.0 {
                    let w = line.right() - at - gap;
                    self.s.fill(RectF::new(at + gap, y, w, h), (h / 2.0).min(w / 2.0), t.container);
                    self.s.circle(line.right() - h / 2.0, c.cy(), 2.0, t.accent);
                }
                self.s.fill(RectF::new(at - 2.0, c.cy() - 14.0, 4.0, 28.0), 2.0, t.accent);
                self.s.text(self.number(v, show), RectF::new(c.right() - 74.0, c.y, 74.0, c.h), TextStyle::new(13.0, 600).right(), t.ink);
                self.hit(zone, Act::Slide(i));
            }
            Kind::Choice(words, get, _) if words.len() <= 4 => {
                let on = get(self.cfg);
                let bed = RectF::new(c.x, c.cy() - 17.0, c.w, 34.0);
                self.s.fill(bed, self.soft(), t.card());
                let mut x = bed.x + 3.0;
                // The chosen one's bed slides under the words.
                let wide = |n: usize| words_width(self.word(words[n])) + 24.0;
                let left = x + (0..on).map(wide).sum::<f32>() - bed.x;
                let (left, w) = (self.ease.to(key(("left", i)), left), self.ease.to(key(("wide", i)), wide(on)));
                let (bed_on, ink_on) = (t.container, t.on_container);
                let soft = 14.0;
                self.s.fill(RectF::new(bed.x + left, bed.y + 3.0, w, 28.0), soft, bed_on);
                for (n, w) in words.iter().enumerate() {
                    let w = self.word(w);
                    let r = RectF::new(x, bed.y + 3.0, words_width(w) + 24.0, 28.0);
                    let heat = self.heat(("choice", i, n), r);
                    if n != on && heat > 0.0 {
                        self.s.fill(r, soft, t.card_hover().fade(heat));
                    }
                    let lit = self.lit(("choice", i, n), n == on);
                    self.s.text(w, r, TextStyle::new(13.0, if n == on { 600 } else { 400 }).center(), t.ink.mix(ink_on, lit));
                    self.hit(r, Act::Choose(i, n));
                    x = r.right();
                }
            }
            Kind::Choice(words, get, _) => {
                let on = get(self.cfg);
                let n = words.len();
                let bed = RectF::new(c.x, c.cy() - 17.0, c.w, 34.0);
                self.s.fill(bed, self.soft(), t.card());
                self.s.text(self.word(words[on]), bed.inset(34.0_f32.min(bed.h)).centered(bed.w - 76.0, 34.0), TextStyle::new(13.0, 500).center(), t.ink);
                for (icon, x, to) in [(Icon::Left, bed.x, (on + n - 1) % n), (Icon::Right, bed.right() - 34.0, (on + 1) % n)] {
                    let r = RectF::new(x, bed.y, 34.0, 34.0);
                    let heat = self.heat(("step", i, x > bed.cx()), r);
                    if heat > 0.0 {
                        self.s.fill(r, self.soft(), t.card_hover().fade(heat));
                    }
                    let from = self.s.cmds.len();
                    self.s.icon(icon, r, 15.0, t.ink);
                    self.dent(from, r);
                    self.hit(r, Act::Choose(i, to));
                }
            }
            Kind::Buttons(_) | Kind::Update => {
                let list = if let Kind::Buttons(l) = *k { l } else { self.update_buttons() };
                let mut x = c.x;
                for (key, command) in list {
                    let w = self.tr.get(key);
                    let r = RectF::new(x, c.cy() - 17.0, words_width(w) + 36.0, 34.0);
                    let from = self.s.cmds.len();
                    let heat = self.heat(("button", key), r);
                    // A tonal button that squares up under the pointer.
                    self.s.fill(r, 17.0 - 8.0 * heat, t.container.mix(t.accent, 0.12 * heat));
                    self.s.text(w, r, TextStyle::new(13.0, 600).center(), t.on_container);
                    self.dent(from, r);
                    self.hit(r, Act::Run(*command));
                    x = r.right() + 8.0;
                }
            }
            Kind::Value(v) => self.s.text(v(), c, TextStyle::new(14.0, 500).right(), t.dim()),
            Kind::Themes | Kind::Tabs | Kind::Styles | Kind::Preview | Kind::Play | Kind::Hero | Kind::Note => {}
        }
    }

    /// A switch of 40 by 20; a bit around it answers too.
    fn toggle(&mut self, what: impl Hash + Copy, r: RectF, on: bool, act: Act) {
        let t = self.t;
        let zone = r.inset(-5.0);
        let heat = self.heat(("toggle", what), zone);
        let on = self.lit(("toggle", what), on);
        // Material 3's switch: a small thumb while off, a big one with a
        // tick when on.
        let r = RectF::new(r.x - 4.0, r.cy() - 12.0, r.w + 8.0, 24.0);
        self.s.fill(r, 12.0, t.ink.fade(0.1 + 0.06 * heat).mix(t.accent, on));
        if on < 1.0 {
            self.s.stroke(r, 12.0, 1.6, t.ink.fade(0.55 * (1.0 - on)));
        }
        let d = 12.0 + 6.0 * on + 4.0 * heat;
        let x = r.x + 12.0 + (r.w - 24.0) * on;
        self.s.circle(x, r.cy(), d / 2.0, t.ink.fade(0.65).mix(t.on_accent(), on));
        if on > 0.5 {
            self.s.icon(Icon::Check, RectF::new(x - 8.0, r.cy() - 8.0, 16.0, 16.0), 12.0, t.accent.fade((on - 0.5) * 2.0));
        }
        self.hit(zone, act);
    }

    fn themes(&mut self, y: f32) -> f32 {
        let t = self.t;
        let (cols, gap) = (5usize, 12.0);
        let w = (WIDTH - gap * (cols as f32 - 1.0)) / cols as f32;
        let h = 66.0;
        for (i, id) in ThemeId::ALL.into_iter().enumerate() {
            let r = RectF::new(LEFT + (i % cols) as f32 * (w + gap), y + 4.0 + (i / cols) as f32 * (h + 30.0), w, h);
            let on = id == self.cfg.appearance.theme;
            self.desk(r, 12.0);
            let look = lit(resolve(&Appearance { theme: id, custom: self.cfg.appearance.custom.clone(), ..Default::default() }, &Found::default()));
            let island = RectF::new(r.cx() - 41.0, r.y + 14.0, 82.0, 28.0);
            if matches!(look.backdrop, Backdrop::Blur | Backdrop::Liquid) {
                self.s.seaside_frosted(r, island, look.radius.min(14.0));
            }
            self.s.body(island, look.radius.min(14.0), &look, 7.0);
            self.s.text("21:47", RectF::new(island.x + 13.0, island.y, 40.0, island.h), TextStyle::new(12.0, 600), look.ink);
            self.s.circle(island.right() - 16.0, island.cy(), 4.5, look.accent);
            let (lit, heat) = (self.lit(("theme", id.key()), on), self.heat(("theme", id.key()), r));
            if lit.max(heat) > 0.0 {
                let out = 3.0 * lit.max(heat);
                self.s.stroke(r.inset(-out), 12.0 + out, 2.0, t.faint().mix(t.accent, lit).fade(lit.max(heat)));
            }
            let name = RectF::new(r.x, r.bottom() + 5.0, r.w, 20.0);
            self.s.text(self.tr.get(id.key()), name, TextStyle::new(12.0, if on { 600 } else { 500 }).center(), if on { t.ink } else { t.dim() });
            self.hit(r, Act::Theme(id));
        }
        y + ThemeId::ALL.len().div_ceil(cols) as f32 * (h + 30.0) + 10.0
    }

    fn tabs(&mut self, row: &Row, y: f32) -> f32 {
        let t = self.t;
        self.s.text(self.tr.get(row.title), RectF::new(LEFT + 2.0, y, WIDTH, 20.0), TextStyle::new(13.0, 400), t.dim());
        let on = &self.cfg.island.tabs;
        let off = Tab::ALL.into_iter().filter(|x| !on.contains(x));
        let mut y = y + 32.0;
        for (i, tab) in on.iter().copied().chain(off).enumerate() {
            let shown = i < on.len();
            let r = RectF::new(LEFT, y, WIDTH, 48.0);
            let from = self.s.cmds.len();
            self.s.fill(r, self.soft(), t.ink.fade(0.055));
            self.s.text(self.tr.get(tab.key()), RectF::new(r.x + INSIDE, r.y, 260.0, r.h), TextStyle::new(14.0, 500), if shown { t.ink } else { t.faint() });
            let right = r.right() - INSIDE;
            if shown {
                for (icon, x, by, can) in [(Icon::Up, 126.0, -1, i > 0), (Icon::Down, 92.0, 1, i + 1 < on.len())] {
                    let b = RectF::new(right - x, r.cy() - 15.0, 30.0, 30.0);
                    if can {
                        let heat = self.heat(("move", tab.key(), by), b);
                        if heat > 0.0 {
                            self.s.fill(b, self.soft(), t.card_hover().fade(heat));
                        }
                        self.hit(b, Act::TabMove(tab, by));
                    }
                    self.s.icon(icon, b, 15.0, if can { t.ink } else { t.ink.fade(0.2) });
                }
            }
            self.toggle(tab.key(), RectF::new(right - 40.0, r.cy() - 10.0, 40.0, 20.0), shown, Act::TabOn(tab));
            // Moved ones glide past each other.
            let at = self.ease.to(key(("row", tab.key())), i as f32);
            self.s.shift(from, 0.0, (at - i as f32) * 52.0);
            y = r.bottom() + 4.0;
        }
        y
    }

    fn number(&self, v: f32, show: Show) -> String {
        let tr = self.tr;
        match show {
            Show::Percent => tr.percent(v * 100.0),
            Show::Units => format!("{v:.0} px"),
            Show::Ms => format!("{v:.0} {}", tr.get("unit.ms")),
            Show::Seconds => format!("{} {}", tr.decimal(f64::from(v) / 1000.0, 1), tr.get("unit.s")),
            Show::Degrees => format!("{v:.0}°"),
            Show::Times => format!("{}×", tr.decimal(f64::from(v), 2)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hdx_core::i18n::Lang;

    struct Open {
        s: Settings,
        c: Config,
    }

    impl Open {
        fn at(page: Page) -> Self {
            let mut o = Open { s: Settings::default(), c: Config::default() };
            o.s.set_page(page);
            o.draw();
            o
        }
        fn draw(&mut self) {
            let t = self.s.theme(&self.c, &Found::default());
            self.s.frame(&self.c, &t, &Found::default(), &Model::default(), Tr::new(Lang::Tr, ""));
        }
        fn click(&mut self, act: Act) -> Option<Change> {
            let r = self.s.hits.iter().find(|h| h.act == act).unwrap().rect;
            self.s.press(r.cx(), r.cy(), &mut self.c);
            let c = self.s.release(r.cx(), r.cy(), &mut self.c);
            self.draw();
            c
        }
    }

    #[test]
    fn clicks_change_the_settings() {
        let mut o = Open::at(Page::General);
        assert_eq!(o.click(Act::Toggle(5)), Some(Change::Config));
        assert_eq!(o.click(Act::Toggle(4)), Some(Change::Config));
        assert!(!o.c.general.mic_key, "the microphone key can be turned off");
        assert!(!o.c.general.clock_24h);
        assert_eq!(o.click(Act::Choose(1, 2)), Some(Change::Config));
        assert_eq!(o.c.general.language, Lang::En);
        assert_eq!(o.click(Act::Run(Command::Export)), Some(Change::Run(Command::Export)));
        o.click(Act::Page(Page::Appearance));
        o.click(Act::Theme(ThemeId::Midnight));
        assert_eq!(o.c.appearance.theme, ThemeId::Midnight);
    }

    #[test]
    fn the_whole_window_works_from_the_keyboard() {
        let mut o = Open::at(Page::Island);
        let n = o.s.hits.len();
        let before = o.c.island.width;
        for _ in 0..n {
            o.s.key(Key::Next, &mut o.c);
            o.draw();
            let h = o.s.hits[o.s.focus.unwrap()];
            assert!(matches!(h.act, Act::Page(_)) || (h.rect.y >= TOP - 1.0 && h.rect.bottom() <= WINDOW.1), "out of sight: {h:?}");
            if h.act == Act::Slide(3) {
                assert_eq!(o.s.key(Key::Right, &mut o.c), Some(Change::Config));
            }
        }
        assert_eq!(o.c.island.width, before + 10.0);
    }

    #[test]
    fn the_welcome_goes_through_its_steps_and_changes_the_real_settings() {
        for lang in [Lang::Tr, Lang::En] {
            let mut o = Open::at(Page::General);
            o.c.general.language = lang;
            o.s.start_welcome();
            o.draw();
            assert_eq!(o.click(Act::Begin), Some(Change::Look));
            o.draw();
            assert_eq!(o.click(Act::Style(Style::Hyper)), Some(Change::Config));
            assert_eq!(o.c.island.style, Style::Hyper);
            o.click(Act::Step(Step::Color));
            o.click(Act::Theme(ThemeId::Ocean));
            assert_eq!(o.c.appearance.theme, ThemeId::Ocean);
            o.click(Act::Step(Step::Look));
            o.click(Act::Toggle(0));
            assert!(!o.c.appearance.blur);
            o.click(Act::Step(Step::Color));
            o.click(Act::Step(Step::Look));
            o.click(Act::Step(Step::Pace));
            o.draw();
            assert_eq!(o.click(Act::Pace(Pace::Light)), Some(Change::Config));
            assert_eq!(Pace::of(&o.c), Some(Pace::Light));
            assert!(!o.c.motion.alive);
            o.click(Act::Step(Step::Dock));
            assert!(!o.c.dock.enabled, "nobody gets one who hasn't asked for it");
            assert_eq!(o.click(Act::Dock(true)), Some(Change::Config));
            assert!(o.c.dock.enabled && o.c.dock.hide_taskbar, "it takes the taskbar's place");
            o.click(Act::Dock(false));
            assert!(!o.c.dock.enabled);
            o.click(Act::Step(Step::Use));
            let was = o.c.island.open_on_hover;
            o.click(Act::Toggle(2));
            assert_ne!(o.c.island.open_on_hover, was);
            assert_eq!(o.click(Act::Run(Command::Done)), Some(Change::Run(Command::Done)));
        }
    }

    #[test]
    fn the_intro_can_be_left_at_any_time_and_leaves_the_steps_as_they_are() {
        for wait in [0, 1, 40, 200, 600] {
            let mut o = Open::at(Page::General);
            o.s.start_welcome();
            for _ in 0..wait {
                o.s.step(1.0 / 60.0, &o.c, true);
                assert!(o.s.restless());
            }
            o.draw();
            assert!(o.s.hits.len() == 1 && o.s.hits[0].act == Act::Begin, "{wait}");
            let r = o.s.hits[0].rect;
            assert!(r.x >= 0.0 && r.right() <= WINDOW.0 && r.bottom() <= WINDOW.1);
            assert_eq!(o.s.key(Key::Enter, &mut o.c), Some(Change::Look));
            for _ in 0..135 {
                o.s.step(1.0 / 60.0, &o.c, true);
                o.draw();
            }
            assert!(o.s.intro.is_none() && o.s.welcome == Some(Step::Style), "{wait}");
            assert!(o.s.hits.iter().any(|h| h.act == Act::Step(Step::Color)));
        }
    }

    #[test]
    fn nothing_in_the_welcome_overlaps_or_leaves_the_window() {
        for step in Step::ALL {
            let mut o = Open::at(Page::General);
            o.c.dock.enabled = true;
            o.s.welcome = Some(step);
            o.draw();
            for (i, a) in o.s.hits.iter().enumerate() {
                let r = a.rect;
                assert!(r.x >= 0.0 && r.y >= 0.0 && r.right() <= WINDOW.0 && r.bottom() <= WINDOW.1, "{step:?} {a:?}");
                for b in &o.s.hits[i + 1..] {
                    let b = b.rect;
                    assert!(r.right() <= b.x + 0.01 || b.right() <= r.x + 0.01 || r.bottom() <= b.y + 0.01 || b.bottom() <= r.y + 0.01, "{step:?} {a:?} over {b:?}");
                }
            }
        }
    }

    #[test]
    fn the_last_tab_stays() {
        let mut o = Open::at(Page::Tabs);
        for t in &Tab::ALL[1..] {
            o.click(Act::TabOn(*t));
        }
        assert_eq!(o.c.island.tabs, [Tab::Media]);
        assert_eq!(o.click(Act::TabOn(Tab::Media)), None);
        o.click(Act::TabOn(Tab::Timers));
        o.click(Act::TabMove(Tab::Timers, -1));
        assert_eq!(o.c.island.tabs, [Tab::Timers, Tab::Media]);
    }

    #[test]
    fn pages_scroll_to_their_end_and_no_further() {
        let mut o = Open::at(Page::Island);
        while o.s.wheel(false).is_some() {
            o.draw();
        }
        let last = o.s.hits.last().unwrap().rect;
        assert!(last.bottom() <= WINDOW.1, "{last:?}");
        o.click(Act::Page(Page::Motion));
        assert_eq!(o.s.scroll, 0.0);
    }

    #[test]
    fn controls_never_run_into_their_words() {
        for lang in [Lang::Tr, Lang::En] {
            let c = Config::default();
            let t = Settings::default().theme(&c, &Found::default());
            let (found, model) = (Found::default(), Model::default());
            let d = Draw {
                s: Scene::default(),
                hits: vec![],
                t: &t,
                tr: Tr::new(lang, ""),
                pointer: None,
                cfg: &c,
                found: &found,
                model: &model,
                ease: &Eases::default(),
                down: None,
                held: false,
                played: None,
                group: None,
            };
            for row in Page::ALL.into_iter().flat_map(Page::rows) {
                let w = d.control_width(&row.kind) + 24.0 + if matches!(row.kind, Kind::Tabs | Kind::Note) { 0.0 } else { words_width(d.tr.get(row.title)) };
                assert!(w <= WIDTH - 2.0 * INSIDE + 1.0, "{lang:?} {}: {w} of {WIDTH}", row.title);
            }
        }
    }
}
