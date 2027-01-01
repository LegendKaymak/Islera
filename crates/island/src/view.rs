//! What the island looks like, closed, for a moment, and open.
//!
//! The open island's layout, and that of its Media, Calendar and Controls
//! tabs, follow PixelPerch's (MIT; `src/layout.rs`, `src/ui/tabs.rs`,
//! `src/music/panel.rs`): see COMPONENT_MAP.md.

use std::cell::Cell;
use std::hash::Hash;

use hdx_animation::{Eases, key};
use hdx_core::calendar::{Date, day_key, day_medium_key, day_short_key, days_in_month, month_key};
use hdx_core::color::{readable_on, stands_out};
use hdx_core::config::{Appearance, Config, Style, Tab};
use hdx_core::i18n::Tr;
use hdx_core::theme::{Backdrop, DANGER, Found, Theme, ThemeId, resolve};
use hdx_core::timers::{Phase, Pomodoro, clock, clock_left};
use hdx_core::{RectF, Rgba};
use hdx_media::Command;
use hdx_renderer::{Align, Icon, Paint, Path, Scene, TextStyle};
use hdx_system_monitor::{HISTORY, bytes};

use crate::model::{Live, Model, Peek, TimerMode};
use crate::motion::{self, lerp, rolled_width, smooth};
use crate::told::{Lock, Told, output_name};
use crate::written::{Typing, follow};
use hdx_core::wallpapers::{Pick, Section};

mod expressive;
mod extras;
mod news;
pub(crate) use extras::sky_icon;
pub use extras::{shelf_cols, shelf_rows};
pub(crate) use news::news_room;

const CLOSED_H: f32 = 32.0;
/// As wide as the notch of a phone looks on a desk.
const NOTCH_W: f32 = 210.0;
const LINE: (f32, f32) = (120.0, 5.0);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Face {
    /// A Hyper Island with nothing to show.
    Line,
    Closed,
    /// Over a game.
    Strip,
    Peek(Peek),
    Open,
    /// What the last update brought, as large as the open one.
    News,
}

/// Switches on the Controls tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quick {
    Blur,
    Motion,
    EdgeLight,
    OpenOnHover,
    DailyWallpaper,
    Lyrics,
}

impl Quick {
    pub fn get(self, c: &Config) -> bool {
        match self {
            Quick::Blur => c.appearance.blur,
            Quick::Motion => c.motion.enabled,
            Quick::EdgeLight => c.island.edge_light,
            Quick::OpenOnHover => c.island.open_on_hover,
            Quick::DailyWallpaper => c.wallpapers.daily,
            Quick::Lyrics => c.media.lyrics,
        }
    }

    pub fn toggle(self, c: &mut Config) {
        let on = !self.get(c);
        *match self {
            Quick::Blur => &mut c.appearance.blur,
            Quick::Motion => &mut c.motion.enabled,
            Quick::EdgeLight => &mut c.island.edge_light,
            Quick::OpenOnHover => &mut c.island.open_on_hover,
            Quick::Lyrics => &mut c.media.lyrics,
            Quick::DailyWallpaper => &mut c.wallpapers.daily,
        } = on;
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Tab(Tab),
    Media(Command),
    Seek,
    Volume,
    Mute,
    Settings,
    Theme(ThemeId),
    WallSection(Section),
    /// 0 the user's own, then the pictures from 1.
    Wall(u16),
    Gaming,
    Quick(Quick),
    Month(i32),
    Today,
    TimerMode(TimerMode),
    TimerToggle,
    TimerReset,
    TimerSkip,
    CountdownSet(u32),
    CountdownAdjust(i32),
    /// On the Widgets tab, whatever the Timers tab is showing.
    CountdownStart(u32),
    CountdownToggle,
    CountdownReset,
    /// Type here.
    Field,
    Found(usize),
    /// One of the apps at hand before anything is typed.
    AtHand(usize),
    Ai(usize),
    AiRemove(usize),
    /// To the form for another one, and back.
    AiNew,
    AiCancel,
    AiAdd,
    AiSuggested(usize),
    TaskDone(usize),
    TaskRemove(usize),
    TasksClear,
    Note(usize),
    NoteNew,
    NoteRemove,
    Copy(usize),
    CopyPin(usize),
    CopyRemove(usize),
    /// End a program; the second click does it.
    End(u64),
    /// Type the weather's place.
    Place,
    /// It is typed.
    PlaceSet,
    /// Where the machine is.
    PlaceHere,
    /// A picture of the screen; `true` of a part of it.
    Shot(bool),
    ShelfPick(u16),
    ShelfConvert(hdx_core::shelf::To),
    ShelfReveal,
    ShelfRemove,
    ShelfClear,
    /// What is new has been read.
    NewsDone,
}

/// A place that can be clicked, or dragged along when it is a slider.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub rect: RectF,
    pub action: Action,
    pub slider: bool,
}

/// Sliders answer a little beside their ends too.
const GRIP: f32 = 8.0;

impl Hit {
    pub fn part(&self, x: f32) -> f32 {
        ((x - self.rect.x - GRIP) / (self.rect.w - 2.0 * GRIP).max(1.0)).clamp(0.0, 1.0)
    }
}

const DIGIT: f32 = 0.56;

fn digits_width(s: &str, size: f32) -> f32 {
    s.chars()
        .map(|c| {
            if matches!(c, ':' | ' ' | '.' | ',') {
                0.28
            } else if c.is_ascii_digit() {
                DIGIT
            } else {
                0.72
            }
        })
        .sum::<f32>()
        * size
}

/// How the Wallpapers tab lays out its cards in `w` by `h`: the sections
/// above, then whole rows of cards as wide as screens are.
pub(crate) struct WallGrid {
    pub cols: usize,
    pub w: f32,
    pub h: f32,
    /// Rows in sight.
    pub fit: usize,
}

pub(crate) const WALL_GAP: f32 = 8.0;
const WALL_TOP: f32 = 30.0;

pub(crate) fn wall_grid(w: f32, h: f32) -> WallGrid {
    let cols = if w > 640.0 { 5 } else { 4 };
    let cw = (w - WALL_GAP * (cols - 1) as f32) / cols as f32;
    let ch = (cw * 9.0 / 16.0).round();
    let fit = (((h - WALL_TOP + WALL_GAP) / (ch + WALL_GAP)).floor() as usize).max(1);
    WallGrid { cols, w: cw, h: ch, fit }
}

/// A generous guess for buttons that hug their words.
pub(crate) fn words_width(s: &str, size: f32) -> f32 {
    s.chars()
        .map(|c| {
            if "ilıjtfr.,:' ".contains(c) {
                0.34
            } else if c.is_uppercase() || "mwMW".contains(c) {
                0.78
            } else {
                0.57
            }
        })
        .sum::<f32>()
        * size
}

/// A one-line caption, leaving room for the ellipsis and the bold face.
/// Only shorten the label. The underlying title and document stay intact.
pub(crate) fn caption(text: &str, room: f32, size: f32) -> String {
    let text = text.lines().next().unwrap_or_default();
    if words_width(text, size) <= room - 2.0 {
        return text.to_string();
    }
    let mut used = size * 1.2;
    let mut out = String::new();
    for c in text.chars() {
        used += words_width(c.encode_utf8(&mut [0; 4]), size);
        if used > room {
            break;
        }
        out.push(c);
    }
    out.truncate(out.trim_end().len());
    out.push('…');
    out
}

const CLOCK: TextStyle = TextStyle::new(12.5, 600);
const DAY: TextStyle = TextStyle::new(12.5, 400);

struct ClosedParts {
    words: String,
    /// The day, or nothing where something is going on.
    day: Option<Date>,
    timer: Option<Live>,
    art: bool,
    battery: bool,
}

/// As wide as the longest short day, so the island keeps its width all week.
const DAY_W: f32 = 43.0;

/// What stands beside the closed island in a drop of its own.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Beside {
    /// A timer that runs while a song has the island.
    Timer(Live),
    /// How far a file has come that is made into another.
    Work(f32),
}

impl Beside {
    pub(crate) fn of(m: &Model, cfg: &Config) -> Option<Self> {
        let i = &cfg.island;
        // A notch is grown out of the screen: nothing parts from it.
        if !i.beside || i.style == Style::Notch {
            return None;
        }
        let song = i.show_media && m.track.as_ref().is_some_and(|t| t.playing);
        let timer = if song { m.timers.live(m.now) } else { None };
        timer.map(Beside::Timer).or_else(|| m.work.as_ref().map(|w| Beside::Work(w.2)))
    }

    /// Where a click on it goes.
    pub(crate) fn tab(&self) -> Tab {
        match self {
            Beside::Timer(_) => Tab::Timers,
            Beside::Work(_) => Tab::Shelf,
        }
    }

    /// What it says, `r` being the drop.
    pub(crate) fn draw(&self, r: RectF, t: &Theme, ease: &Eases, pulse: Option<f32>, seen: f32, s: &mut Scene) {
        let (cx, cy, d) = (r.cx(), r.cy(), r.w * 0.36);
        let color = t.accent.fade(seen);
        let (part, words) = match self {
            Beside::Timer(l) => {
                let words = match l.left {
                    Some(ms) if ms > 60_000 => ms.div_ceil(60_000).to_string(),
                    Some(ms) => ms.div_ceil(1000).to_string(),
                    // A stopwatch's minutes, or its first seconds.
                    None => l.text.split(':').map(|p| p.trim_start_matches('0')).find(|p| !p.is_empty()).unwrap_or("0").to_string(),
                };
                (l.part.map(|p| 1.0 - p), words)
            }
            Beside::Work(p) => (Some(*p), format!("{:.0}", p * 100.0)),
        };
        s.path(arc(cx, cy, d, 0.0, 1.0), 2.2, t.ink.fade(0.16 * seen));
        match part {
            Some(p) => s.path(arc(cx, cy, d, 0.0, ease.to(key("beside-ring"), p).clamp(0.0, 1.0)), 2.2, color),
            None => {
                let at = (pulse.unwrap_or(0.0) * 0.5).fract();
                s.path(arc(cx, cy, d, at - 0.3, at), 2.2, color);
            }
        }
        let size = if words.len() > 2 { 8.0 } else { 10.5 };
        motion::roll_centered(ease, "beside", &words, r.inset(r.w * 0.2), TextStyle::new(size, 700), t.ink.fade(seen), s);
    }
}

fn closed_parts(m: &Model, cfg: &Config) -> ClosedParts {
    let i = &cfg.island;
    let art = i.show_media && m.track.as_ref().is_some_and(|t| t.playing);
    // The one that stands beside it isn't told twice.
    let timer = if matches!(Beside::of(m, cfg), Some(Beside::Timer(_))) { None } else { m.timers.live(m.now) };
    ClosedParts {
        day: (!art && timer.is_none()).then_some(m.moment.date),
        words: timer.as_ref().map_or_else(|| m.moment.clock(cfg.general.clock_24h, i.show_seconds), |l| l.text.clone()),
        timer,
        art,
        battery: i.show_battery && m.battery.is_some(),
    }
}

fn clock_width(words: &str) -> f32 {
    // Wider steps than a digit, so ticking seconds don't make it breathe.
    (digits_width(words, CLOCK.size) / 6.0).ceil() * 6.0 + 3.0
}

fn closed_width(m: &Model, cfg: &Config) -> f32 {
    let p = closed_parts(m, cfg);
    let part = |on: bool, w: f32| if on { w } else { 0.0 };
    let inside = part(p.art, 22.0 + 12.0)
        + part(p.timer.is_some(), 20.0)
        + clock_width(&p.words)
        + part(p.day.is_some(), 7.0 + DAY_W)
        + part(p.battery, 12.0 + 46.0)
        + part(p.art, 12.0 + 18.0);
    let w = inside + if p.art { 18.0 } else { 30.0 };
    if cfg.island.style == Style::Notch { w.max(NOTCH_W) } else { w }
}

/// "1 sa 12 dk, 141 FPS"
fn played(minutes: u32, fps: Option<u32>, tr: Tr) -> String {
    let mut s = String::new();
    if minutes >= 60 {
        s = format!("{} {} ", minutes / 60, tr.get("unit.h"));
    }
    if minutes < 60 || !minutes.is_multiple_of(60) {
        s += &format!("{} {}", minutes % 60, tr.get("unit.min"));
    }
    let s = s.trim_end().to_string();
    fps.map_or(s.clone(), |n| format!("{s}, {n} FPS"))
}

/// The strip's parts, with the room each takes whatever its number.
const STRIP: [f32; 4] = [124.0, 64.0, 66.0, 68.0];

fn strip_width(model: &Model, cfg: &Config) -> f32 {
    let c = &cfg.strip;
    let on = [c.fps && !model.frames.as_ref().is_some_and(|f| f.uncounted), c.cpu, c.gpu, c.memory];
    let w: f32 = STRIP.iter().zip(on).filter(|(_, on)| *on).map(|(w, _)| w).sum();
    w.max(60.0) + 24.0
}

/// How large the island is while it shows `face`.
/// The volume and the brightness, for a moment.
const LEVEL: (f32, f32) = (272.0, 46.0);

pub fn size(face: Face, m: &Model, cfg: &Config) -> (f32, f32) {
    match face {
        Face::Line => LINE,
        Face::Closed => (closed_width(m, cfg), CLOSED_H),
        Face::Strip => (strip_width(m, cfg), 26.0),
        Face::Peek(Peek::Volume) => LEVEL,
        Face::Peek(Peek::Told) if matches!(m.told, Told::Brightness(_)) => LEVEL,
        Face::Peek(Peek::Told) if m.told.small() => (m.told.width(), 38.0),
        Face::Peek(_) => (340.0, 58.0),
        Face::Open | Face::News => (cfg.island.width, cfg.island.height),
    }
}

pub struct Look<'a> {
    pub model: &'a Model,
    pub cfg: &'a Config,
    pub t: &'a Theme,
    pub tr: Tr,
    pub pointer: Option<(f32, f32)>,
    pub tab: Tab,
    /// How far down what is new has been read, in units.
    pub read: f32,
    pub month: i32,
    pub seek: Option<f32>,
    pub arrive: f32,
    /// The dot under the tabs, counted in tabs.
    pub dot: f32,
    /// How far a playing song's wave has moved, 0 to 1.
    pub wave: f32,
    /// How much of what lies along the island's right end is seen: nothing
    /// while a drop hangs there by its neck, which it would end at.
    pub whole: f32,
    /// Seconds within a minute, for what moves without end on the closed
    /// island; nothing where it keeps still.
    pub pulse: Option<f32>,
    pub typing: &'a Typing,
    /// The file chosen on the shelf.
    pub shelf_pick: Option<usize>,
    /// Everything that moves by itself.
    pub ease: &'a Eases,
    /// Where the pointer went down.
    pub down: Option<(f32, f32)>,
    /// A slider is being dragged: it follows at once.
    pub held: bool,
    /// How long the open tab has been seen, up to 1: what lives for a moment
    /// has come to rest by then.
    pub life: f32,
    /// How far this face has come in, 0 to 1.
    pub turn: f32,
    /// The side the open tab comes from: -1 left, 1 right, 0 below.
    pub side: f32,
    /// How far the last piece of news has rung out, 0 to 1.
    pub ring: f32,
    /// The cover is on its way between two places: it isn't drawn here, only
    /// where it belongs is noted.
    pub flies: bool,
    pub cover: &'a Cell<Option<(RectF, f32)>>,
    /// Which commands glow behind the cover while it flies.
    pub behind: &'a Cell<Option<(usize, usize)>>,
}

/// A rectangle as part of a key.
fn place(r: RectF) -> [i32; 4] {
    [r.x, r.y, r.w, r.h].map(|v| (v * 4.0).round() as i32)
}

type Hits = Vec<Hit>;

const TAB: f32 = 32.0;
const TAB_GAP: f32 = 4.0;
const TAB_ROW: f32 = 42.0;
const PAD: f32 = 16.0;
/// The button that plays and pauses.
const BUTTON_H: f32 = 50.0;

/// The counters' own colours, so that each is known at a glance: on a dark
/// ground, and on a light one.
const CPU: [Rgba; 2] = [Rgba::rgb(0x5AC8FA), Rgba::rgb(0x0B7AD1)];
const MEMORY: [Rgba; 2] = [Rgba::rgb(0xBF9BFF), Rgba::rgb(0x8B4FE0)];
const GPU: [Rgba; 2] = [Rgba::rgb(0xFF9F6E), Rgba::rgb(0xD9480F)];
const DISK: [Rgba; 2] = [Rgba::rgb(0xFFD166), Rgba::rgb(0xA66A00)];
const HOT: [Rgba; 2] = [Rgba::rgb(0xFF7A66), Rgba::rgb(0xC92A1E)];
/// From here on a meter of the overview is a warning.
const NEARLY_FULL: f32 = 85.0;
const NET: [Rgba; 2] = [Rgba::rgb(0x63E6A5), Rgba::rgb(0x15803D)];

/// Words on top of `c`.
fn ink_on(c: Rgba) -> Rgba {
    let dark = Rgba::rgb(0x0B0E11);
    if c.contrast(dark) >= c.contrast(Rgba::WHITE) { dark } else { Rgba::WHITE }
}

/// Join actual samples with horizontal tangents without overshooting their values.
fn history_curve(points: &[(f32, f32)]) -> Path {
    use hdx_renderer::path::Seg;
    let Some(&first) = points.first() else { return Path::default() };
    let mut p = vec![Seg::Move(first)];
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let mid = (a.0 + b.0) * 0.5;
        p.push(Seg::Cubic((mid, a.1), (mid, b.1), b));
    }
    Path(p)
}

/// Visible portion of a tile. During scrolling the rest belongs to other controls.
fn tile_hit(cell: RectF, grid: RectF) -> RectF {
    let y = cell.y.max(grid.y);
    RectF { y, h: (cell.bottom().min(grid.bottom()) - y).max(0.0), ..cell }
}

/// A part of a circle, counted in turns from the top.
fn arc(cx: f32, cy: f32, r: f32, from: f32, to: f32) -> Path {
    let n = ((to - from).abs() * 96.0).ceil().max(1.0) as usize;
    let points: Vec<_> = (0..=n)
        .map(|i| {
            let (y, x) = ((from + (to - from) * i as f32 / n as f32) * std::f32::consts::TAU).sin_cos();
            (cx + y * r, cy - x * r)
        })
        .collect();
    Path::line(&points)
}

impl Look<'_> {
    pub fn draw(&self, face: Face, r: RectF, s: &mut Scene, hits: &mut Hits) {
        match face {
            Face::Line => s.fill(r, r.h / 2.0, self.t.ink.fade(0.45)),
            Face::Closed => self.closed(r, s),
            Face::Strip => self.strip(r, s),
            Face::Peek(p) => self.peek(p, r, s),
            Face::Open => self.open(r, s, hits),
            Face::News => self.news(r, s, hits),
        }
    }

    pub(crate) fn over(&self, r: RectF) -> bool {
        self.pointer.is_some_and(|(x, y)| r.contains(x, y))
    }

    /// The same, coming and going softly: 0 to 1.
    pub(crate) fn heat(&self, r: RectF) -> f32 {
        self.ease.glow(key(("heat", place(r))), self.over(r))
    }

    /// 1 while `r` is being pressed.
    pub(crate) fn sink(&self, r: RectF) -> f32 {
        let on = self.down.is_some_and(|(x, y)| r.contains(x, y)) && self.over(r);
        self.ease.glow(key(("sink", place(r))), on)
    }

    /// 0 to 1 once `what` is there.
    pub(crate) fn enter(&self, what: impl Hash) -> f32 {
        self.ease.from(key(("enter", what)), 0.0, 1.0).clamp(0.0, 1.0)
    }

    /// The `i`th part of a tab rises into place a moment after the one
    /// before it. Only the picture moves: clicks find it where it will be.
    pub(crate) fn land(&self, s: &mut Scene, from: usize, i: usize) {
        if self.arrive < 0.999 {
            let late = i.min(9) as f32 * 0.07;
            let p = ((self.arrive - late) / (1.0 - late)).clamp(0.0, 1.0);
            let left = 1.0 - p;
            s.shift(from, self.side * left * 34.0, left * if self.side == 0.0 { 18.0 } else { 5.0 });
        }
    }

    /// Pressed things give way a little.
    pub(crate) fn dent(&self, s: &mut Scene, from: usize, r: RectF) {
        let k = self.sink(r);
        if k > 0.004 {
            s.zoom(from, 1.0 - 0.05 * k, r.cx(), r.cy());
        }
    }

    /// Words that change: the old ones leave upwards, the new ones follow.
    fn words(&self, name: &str, text: &str, r: RectF, style: TextStyle, color: Rgba, s: &mut Scene) {
        let Some((old, k)) = self.ease.word(key(("words", name)), text) else { return s.text(text, r, style, color) };
        for (text, dy, part) in [(old.as_str(), -9.0 * k, 1.0 - k * 1.6), (text, 9.0 * (1.0 - k), k * 1.6 - 0.6)] {
            if part > 0.01 {
                s.text(text, r.offset(0.0, dy), style, color.fade(part.min(1.0)));
            }
        }
    }

    /// Digits that roll from one to the next, each in a place of its own.
    fn roll(&self, name: &str, text: &str, r: RectF, style: TextStyle, color: Rgba, s: &mut Scene) {
        motion::roll(self.ease, name, text, r, style, color, s);
    }

    /// The cover of the song, the one picture that goes from face to face.
    fn cover(&self, r: RectF, radius: f32, s: &mut Scene) {
        if self.model.art.is_some() {
            self.cover.set(Some((r, radius)));
            if self.flies {
                // Known on its way too, or it would fade in from the last
                // one seen in this place when it lands.
                self.ease.word(key("art"), &self.model.art.map(|a| a.to_string()).unwrap_or_default());
                return;
            }
        }
        self.art(r, radius, s);
    }

    /// `c`, made to read on this theme.
    fn own(&self, c: Rgba) -> Rgba {
        readable_on(c, self.t.tint.alpha(1.0))
    }

    /// A counter's colour, for its line or its ring.
    fn hue(&self, c: [Rgba; 2]) -> Rgba {
        stands_out(c[usize::from(self.t.is_light())], self.t.tint.alpha(1.0), 3.0)
    }

    /// The colour of the song that plays, from its cover.
    fn music(&self) -> Rgba {
        self.model.art_color.map_or(self.t.accent, |c| self.own(c))
    }

    // ---- Closed --------------------------------------------------------

    fn closed(&self, r: RectF, s: &mut Scene) {
        let p = closed_parts(self.model, self.cfg);
        let side = if p.art { 6.0 } else { 15.0 };
        let mut left = r.x + side;
        let mut right = r.right() - if p.art { 12.0 } else { 15.0 };
        if p.art {
            // The cover's colour glows behind it, and both go with the song.
            let loud = self.loud();
            if let Some(v) = self.sway(0.5, 0.0) {
                let from = s.cmds.len();
                let (x, d) = (left + 11.0, 30.0 + 16.0 * loud + 8.0 * v);
                s.circle(x, r.cy(), d, Paint::Glow { at: (x, r.cy()), r: d, color: self.music().alpha(0.2 + 0.3 * loud) });
                self.behind.set(self.flies.then_some((from, s.cmds.len())));
                let (x, d) = (right - 9.0, 26.0 + 16.0 * loud + 8.0 * (1.0 - v));
                s.circle(x, r.cy(), d, Paint::Glow { at: (x, r.cy()), r: d, color: self.music().alpha((0.12 + 0.25 * loud) * self.whole) });
            }
            self.cover(RectF::new(left, r.cy() - 11.0, 22.0, 22.0), 7.0, s);
            left += 34.0;
            right -= 18.0;
            self.equaliser(RectF::new(right, r.cy() - 7.0, 18.0, 14.0), 4, self.music(), s);
            right -= 12.0;
        }
        if p.battery {
            right -= 46.0;
            self.battery(RectF::new(right, r.y, 46.0, r.h), s);
            right -= 12.0;
        }
        let w = clock_width(&p.words);
        if let Some(d) = p.day {
            // On a notch they sit in its two ears, elsewhere side by side.
            let notch = self.cfg.island.style == Style::Notch;
            self.clock_words(&p.words, RectF::new(left, r.y, w, r.h), CLOCK, s);
            let at = if notch { RectF::new(right - DAY_W - 10.0, r.y, DAY_W + 10.0, r.h) } else { RectF::new(left + w + 7.0, r.y, DAY_W, r.h) };
            s.text(self.short_day(d), at, if notch { DAY.right() } else { DAY }, self.t.dim());
            return;
        }
        let words = RectF::new(left, r.y, right - left, r.h);
        if let Some(live) = &p.timer {
            let all = 20.0 + w;
            let x = words.cx() - all / 2.0;
            let at = RectF::new(x + 20.0, r.y, w, r.h);
            if self.pulse.is_none() {
                s.icon(Icon::Timers, RectF::new(x, r.y, 15.0, r.h), 15.0, self.t.accent);
                return s.text(p.words, at, CLOCK, self.t.accent);
            }
            self.little_timer(x + 7.5, r.cy(), live, s);
            let from = s.cmds.len();
            self.roll("live", &p.words, at, CLOCK, self.t.accent, s);
            // Its last seconds knock.
            if let Some(left) = live.left.filter(|l| *l < 10_000) {
                let k = (left % 1000) as f32 / 1000.0;
                s.zoom(from, 1.0 + 0.16 * k * k, at.x + rolled_width(&p.words, CLOCK.size) / 2.0, r.cy());
            }
        } else {
            self.clock_words(&p.words, RectF::new(words.x - 4.0, r.y, words.w + 8.0, r.h), CLOCK.center(), s);
        }
    }

    /// Pictures a second and how busy the machine is, over a game. Numbers
    /// change at once: each picture of ours would count as one of the game's.
    fn strip(&self, r: RectF, s: &mut Scene) {
        let c = &self.cfg.strip;
        let (ink, dim) = (Rgba::WHITE, Rgba::WHITE.alpha(0.6));
        let mut x = r.x + 12.0;
        let small = TextStyle::new(10.0, 600);
        if c.fps && !self.model.frames.as_ref().is_some_and(|f| f.uncounted) {
            let f = self.model.frames.as_ref();
            let now = f.and_then(|f| f.now);
            let color = Rgba::rgb(match now {
                None => 0x9AA3AD,
                Some(n) if n >= 55.0 => 0x46D97F,
                Some(n) if n >= 30.0 => 0xFFC53D,
                Some(_) => 0xFF6B57,
            });
            s.text(now.map_or("–".into(), |n| format!("{n:.0}")), RectF::new(x, r.y, 30.0, r.h), TextStyle::new(14.5, 700).right(), color);
            s.text("FPS", RectF::new(x + 35.0, r.y + 1.0, 26.0, r.h), small, dim);
            // The last seconds, between the lowest and the highest of them.
            // What isn't known yet is a faint line, not a hole.
            let past = f.map(|f| &f.past).filter(|p| p.len() > 1);
            let mut unknown = (44.0, r.cy());
            if let Some(p) = past {
                let low = (p.iter().fold(f32::MAX, |a, b| a.min(*b)) - 8.0).max(0.0);
                let top = p.iter().fold(0.0_f32, |a, b| a.max(*b)) + 8.0;
                let step = 44.0 / (crate::model::Frames::PAST - 1) as f32;
                let left = x + 64.0 + 44.0 - step * (p.len() - 1) as f32;
                let line: Vec<_> = p.iter().enumerate().map(|(i, v)| (left + i as f32 * step, r.bottom() - 6.0 - (r.h - 12.0) * (v - low) / (top - low))).collect();
                unknown = (left - x - 64.0, line[0].1);
                s.path(history_curve(&line), 1.5, color.fade(0.85));
            }
            if unknown.0 > 1.0 {
                s.fill(RectF::new(x + 64.0, unknown.1 - 0.75, unknown.0, 1.5), 0.75, ink.alpha(0.2));
            }
            x += STRIP[0];
        }
        let m = &self.model.monitor.now;
        for (on, name, value, w) in [(c.cpu, "CPU", m.cpu, STRIP[1]), (c.gpu, "GPU", m.gpu, STRIP[2]), (c.memory, "RAM", m.memory_percent(), STRIP[3])] {
            if on {
                s.text(name, RectF::new(x, r.y + 1.0, 26.0, r.h), small, dim);
                let hot = value.is_some_and(|v| v >= 90.0);
                let v = value.map_or("–".into(), |v| self.tr.percent(v));
                s.text(v, RectF::new(x + 25.0, r.y, w - 25.0, r.h), TextStyle::new(12.0, 600), if hot { Rgba::rgb(0xFFC53D) } else { ink });
                x += w;
            }
        }
    }

    /// Only the digits that change roll; the others stay where they are.
    fn clock_words(&self, words: &str, r: RectF, style: TextStyle, s: &mut Scene) {
        let w = rolled_width(words, style.size);
        let x = if style.align == Align::Center { r.cx() - w / 2.0 } else { r.x };
        self.roll("clock", words, RectF { x, w, ..r }, style, self.t.ink, s);
    }

    /// 0 to 1 and back, `turns` times a second and `late` turns behind.
    fn sway(&self, turns: f32, late: f32) -> Option<f32> {
        self.pulse.map(|t| 0.5 - 0.5 * (std::f32::consts::TAU * (t * turns - late)).cos())
    }

    /// How loud it is now, 0 to 1. Where nothing is measured, the same always.
    fn loud(&self) -> f32 {
        let l = &self.model.levels;
        if l.is_empty() {
            return 0.7;
        }
        let n = l.len().min(4);
        // Quiet songs are seen too; only silence lies flat.
        let v = (l.iter().rev().take(n).sum::<f32>() / n as f32).sqrt().min(1.0);
        if v > 0.02 { 0.4 + 0.6 * v } else { 0.0 }
    }

    /// What is left of a timer, as a ring that runs out, with a light going
    /// round it; a stopwatch has only the light.
    fn little_timer(&self, cx: f32, cy: f32, live: &Live, s: &mut Scene) {
        let arc = |from, to| arc(cx, cy, 6.3, from, to);
        s.stroke(RectF::new(cx - 6.3, cy - 6.3, 12.6, 12.6), 6.3, 2.0, self.t.accent.fade(0.25));
        if let Some(part) = live.part.filter(|p| *p < 0.995) {
            s.path(arc(0.0, 1.0 - part), 2.0, self.t.accent.fade(0.75));
        }
        let at = (self.pulse.unwrap_or(0.0) * 0.5).fract();
        for (long, part) in [(0.2, 0.35), (0.11, 0.6), (0.03, 1.0)] {
            s.path(arc(at - long, at), 2.0, self.t.ink.fade(part));
        }
    }

    fn short_day(&self, d: Date) -> String {
        let name = self.tr.get(day_medium_key(d.weekday()));
        if self.tr.is_turkish() { format!("{} {name}", d.day) } else { format!("{name} {}", d.day) }
    }

    fn art(&self, r: RectF, radius: f32, s: &mut Scene) {
        // The cover before this one fades away over it.
        let before = self.ease.word(key("art"), &self.model.art.map(|a| a.to_string()).unwrap_or_default());
        match self.model.art {
            Some(id) => {
                s.image(id, r, radius);
                if let Some((old, k)) = before
                    && let Ok(old) = old.parse()
                {
                    s.push(r, radius, 1.0 - k);
                    s.image(old, r, radius);
                    s.pop();
                }
            }
            None => {
                s.fill(r, radius, self.t.ink.fade(0.12));
                s.icon(Icon::Media, r, r.w * 0.5, self.t.dim());
            }
        }
    }

    /// Bars as high as the last measured levels; without any they rest in
    /// one shape, as a sign and not as a measurement.
    fn equaliser(&self, r: RectF, n: usize, color: Rgba, s: &mut Scene) {
        const REST: [f32; 4] = [0.5, 0.95, 0.35, 0.7];
        let step = r.w / n as f32;
        let w = (step * 0.6).clamp(1.5, 5.0);
        let levels = &self.model.levels;
        // On the closed island they dance, as high as the song is loud.
        const DANCE: [(f32, f32); 4] = [(1.25, 0.0), (1.6, 0.35), (1.05, 0.6), (1.45, 0.15)];
        let dance = |i: usize| {
            let (turns, late) = DANCE[i % 4];
            Some((0.2 + 0.8 * (0.65 * self.sway(turns, late)? + 0.35 * self.sway(turns * 2.0, late + 0.2)?)) * self.loud())
        };
        for i in 0..n {
            // Loudness is heard by its root, more or less.
            let part = if let Some(v) = dance(i) {
                v
            } else if levels.is_empty() {
                REST[i % 4]
            } else {
                (levels.len() + i).checked_sub(n).and_then(|k| levels.get(k)).map_or(0.0, |v| v.sqrt())
            };
            let h = (r.h * part).max(w);
            s.fill(RectF::new(r.x + i as f32 * step + (step - w) / 2.0, r.cy() - h / 2.0, w, h), w / 2.0, color);
        }
    }

    fn battery(&self, r: RectF, s: &mut Scene) {
        let Some(b) = self.model.battery else { return };
        let shell = RectF::new(r.right() - 18.0, r.cy() - 5.0, 16.0, 10.0);
        let low = b.percent <= 20 && !b.plugged;
        let color = if low {
            self.t.warn()
        } else if b.plugged {
            self.t.accent
        } else {
            self.t.ink
        };
        s.stroke(shell, 3.0, 1.2, self.t.ink.fade(0.55));
        s.fill(RectF::new(shell.right() + 0.8, r.cy() - 2.0, 1.6, 4.0), 0.8, self.t.ink.fade(0.55));
        let inner = shell.inset(2.2);
        let full = self.ease.to(key("battery"), f32::from(b.percent) / 100.0);
        s.fill(RectF { w: (inner.w * full).max(1.0), ..inner }, 1.4, color);
        s.text(b.percent.to_string(), RectF::new(r.x - 6.0, r.y, r.w - 18.0, r.h), TextStyle::new(11.5, 600).right(), self.t.dim());
    }

    // ---- For a moment --------------------------------------------------

    fn peek(&self, p: Peek, r: RectF, s: &mut Scene) {
        let t = self.t;
        if p == Peek::Volume {
            let v = self.model.volume;
            let level = v.map_or(0.0, |v| if v.muted { 0.0 } else { v.level });
            let muted = v.is_none_or(|v| v.muted || v.level <= 0.0);
            self.loudness(r.x + 26.0, r.cy(), level, muted, s);
            let word = v.is_some_and(|v| v.muted).then(|| self.tr.get("ctl.muted").to_string());
            return self.level(r, "volume", level, word, s);
        }
        if p == Peek::Told && self.model.told.small() {
            return self.small(r, s);
        }
        let badge = RectF::new(r.x + 10.0, r.cy() - 19.0, 38.0, 38.0);
        let words = RectF::new(badge.right() + 12.0, r.y, r.right() - badge.right() - 30.0, r.h);
        let two = |s: &mut Scene, a: &str, b: &str| {
            // The second line follows the first.
            let come = |late: f32| (1.0 - ((self.turn - late) / (1.0 - late)).clamp(0.0, 1.0)) * 26.0;
            s.text(a, RectF::new(words.x + come(0.0), r.cy() - 19.0, words.w, 20.0), TextStyle::new(13.5, 700), t.ink);
            s.text(b, RectF::new(words.x + come(0.25), r.cy(), words.w, 18.0), TextStyle::new(12.0, 500), t.dim());
        };
        let disc = |s: &mut Scene, icon: Icon| {
            // Rings run out from it, and a bell swings until it has rung out.
            for late in [0.0, 0.22] {
                let p = ((self.ring - late) / (1.0 - late)).clamp(0.0, 1.0);
                if p > 0.0 && p < 1.0 {
                    let out = badge.inset(-16.0 * p);
                    s.stroke(out, 12.0 + 16.0 * p, 1.6, t.accent.alpha(0.5 * (1.0 - p) * (1.0 - p)));
                }
            }
            let from = s.cmds.len();
            s.fill(badge, 12.0, t.accent.alpha(0.2));
            let swing = (self.ring * std::f32::consts::TAU * 5.0).sin() * (1.0 - self.ring) * if icon == Icon::Bell { 3.5 } else { 0.0 };
            // A pen draws the sign as the news come in.
            s.icon_drawn(icon, badge.offset(swing, 0.0), 20.0, t.accent, smooth((self.turn - 0.2) / 0.8));
            if self.turn < 1.0 {
                // It pops up a little larger than it stays.
                let k = self.turn - 1.0;
                s.zoom(from, 1.0 + 2.7 * k * k * k + 1.7 * k * k, badge.cx(), badge.cy());
            }
        };
        match p {
            Peek::Volume => {}
            Peek::Told => match &self.model.told {
                Told::Output(name) => {
                    let (name, kind) = output_name(name);
                    disc(s, Icon::Headset);
                    two(s, name, if kind.is_empty() { self.tr.get("told.output") } else { kind });
                }
                Told::Drive(letter, came) => {
                    // It is pushed in from above, or drawn out.
                    let from = s.cmds.len();
                    disc(s, Icon::Drive);
                    let left = 1.0 - self.turn.clamp(0.0, 1.0);
                    s.shift(from, 0.0, if *came { -22.0 * left } else { 0.0 });
                    two(s, self.tr.get(if *came { "told.drive.in" } else { "told.drive.out" }), &format!("{letter}:"));
                }
                Told::Version(v) => {
                    disc(s, Icon::Spark);
                    two(s, self.tr.get("told.version"), &self.tr.get("told.version.see").replace("{}", v));
                }
                low => self.cell(badge, *low == Told::BatteryFull, s, |s, a, b| two(s, a, b)),
            },
            Peek::Power => {
                let Some(b) = self.model.battery else { return };
                disc(s, Icon::Bolt);
                two(s, self.tr.get(if b.plugged { "power.charging" } else { "power.battery" }), &self.tr.percent(f32::from(b.percent)));
            }
            Peek::Track => {
                let Some(track) = &self.model.track else { return };
                self.cover(badge, 11.0, s);
                two(s, self.title(), &track.artist);
                self.equaliser(RectF::new(r.right() - 36.0, r.cy() - 8.0, 20.0, 16.0), 4, self.music(), s);
            }
            Peek::TimerDone => {
                disc(s, Icon::Bell);
                two(s, self.tr.get("timer.done"), self.tr.get("timer.countdown"));
            }
            Peek::PhaseDone(phase) => {
                disc(s, Icon::Bell);
                two(s, self.tr.get(if phase == Phase::Focus { "timer.focus.done" } else { "timer.break.done" }), self.tr.get("timer.pomodoro"));
            }
            Peek::Reminder => {
                disc(s, Icon::Bell);
                two(s, &self.model.reminder, self.tr.get("todo.due"));
            }
            Peek::Copied => {
                disc(s, Icon::Check);
                two(s, self.tr.get("clip.copied"), self.model.copies.first().map_or("", |c| c.lines().next().unwrap_or("")));
            }
            Peek::Hello => {
                let style = self.cfg.island.style;
                disc(
                    s,
                    match style {
                        Style::Island => Icon::Pill,
                        Style::Notch => Icon::Notch,
                        Style::Hyper => Icon::Line,
                    },
                );
                two(s, self.tr.get(style.key()), self.tr.get("wel.hello"));
            }
        }
    }

    /// A battery that runs down to what is left, or up until it is full.
    fn cell(&self, at: RectF, full: bool, s: &mut Scene, two: impl Fn(&mut Scene, &str, &str)) {
        let Some(b) = self.model.battery else { return };
        let color = if full { self.own(Rgba::rgb(0x34C759)) } else { self.t.warn() };
        let level = f32::from(b.percent) / 100.0;
        let part = lerp(if full { 0.25 } else { 0.9 }, level, self.turn.clamp(0.0, 1.0));
        s.fill(at, 12.0, color.alpha(0.2));
        // It shakes its head until it has come in.
        let shake = if full { 0.0 } else { (self.turn * std::f32::consts::TAU * 3.0).sin() * (1.0 - self.turn) * 4.0 };
        let shell = RectF::new(at.cx() - 11.5 + shake, at.cy() - 6.5, 21.0, 13.0);
        s.stroke(shell, 4.0, 1.6, color);
        s.fill(RectF::new(shell.right() + 1.2, shell.cy() - 2.5, 2.0, 5.0), 1.0, color);
        let inner = shell.inset(2.8);
        s.fill(RectF { w: (inner.w * part).max(2.0), ..inner }, 1.8, color);
        two(s, self.tr.get(if full { "told.battery.full" } else { "told.battery.low" }), &self.tr.percent(f32::from(b.percent)));
    }

    /// News of one line: a sign, what it is, and how it is now.
    fn small(&self, r: RectF, s: &mut Scene) {
        let t = self.t;
        let at = RectF::new(r.x + 12.0, r.y, 20.0, r.h);
        let (cx, cy) = (at.cx(), at.cy());
        let turn = self.turn.clamp(0.0, 1.0);
        // Signs are drawn by a pen as they come.
        let pen = smooth(turn * 1.4);
        // First as it was, then as it is: so the change itself is seen.
        let goes = |name: &str, on: bool| self.ease.glow(key(("told", name)), if turn < 0.4 { !on } else { on });
        let label = |s: &mut Scene, text: &str| s.text(text, RectF::new(at.right() + 10.0 + (1.0 - turn) * 14.0, r.y, r.w - 100.0, r.h), TextStyle::new(13.0, 600), t.ink);
        let slash = |s: &mut Scene, k: f32| {
            if k > 0.02 {
                s.path(Path::line(&[(cx - 8.0, cy - 8.0), (cx - 8.0 + 16.0 * k, cy - 8.0 + 16.0 * k)]), 1.9, t.ink);
            }
        };
        match &self.model.told {
            Told::Lock(lock, on) => {
                let (name, label_is) = match lock {
                    Lock::Caps => ("caps", "Caps Lock"),
                    Lock::Num => ("num", "Num Lock"),
                    Lock::Scroll => ("scroll", "Scroll Lock"),
                };
                let k = goes(name, *on);
                let ink = t.ink.mix(t.accent, k);
                // It hops as it locks.
                let hop = -5.0 * (k * std::f32::consts::PI).sin();
                match lock {
                    Lock::Num => s.text("1", at.offset(0.0, hop), TextStyle::new(17.0, 700).center(), ink),
                    Lock::Caps => s.icon_drawn(Icon::Caps, at.offset(0.0, hop), 19.0, ink, pen),
                    Lock::Scroll => s.icon_drawn(Icon::Line, at.offset(0.0, -hop), 19.0, ink, pen),
                }
                label(s, label_is);
                self.knob(r, k, s);
            }
            Told::Microphone(on) => {
                let k = goes("microphone", *on);
                s.icon_drawn(Icon::Microphone, at, 19.0, t.ink.mix(t.accent, k), pen);
                slash(s, 1.0 - k);
                label(s, self.tr.get("told.microphone"));
                self.knob(r, k, s);
            }
            Told::Internet(on) => {
                let k = goes("internet", *on);
                // Its waves go out one after the other.
                s.circle(cx, cy + 5.5, 1.7, t.ink.mix(t.accent, k));
                for (i, d) in [5.0, 9.0, 13.0].into_iter().enumerate() {
                    let lit = (k * 3.6 - i as f32 * 0.8).clamp(0.0, 1.0);
                    s.path(arc(cx, cy + 5.5, d, -0.125, 0.125), 1.9, t.ink.fade(0.35).mix(t.accent, lit));
                }
                slash(s, 1.0 - k);
                label(s, self.tr.get(if *on { "told.online" } else { "told.offline" }));
            }
            Told::Brightness(level) => {
                let part = self.ease.to(key("brightness"), *level);
                s.circle(cx, cy, 3.6, t.accent);
                for i in 0..8 {
                    let (y, x) = (i as f32 * std::f32::consts::FRAC_PI_4 + part * 1.6).sin_cos();
                    let end = 6.6 + 3.0 * part;
                    s.path(Path::line(&[(cx + x * 6.0, cy + y * 6.0), (cx + x * end, cy + y * end)]), 1.7, t.accent);
                }
                self.level(r, "brightness", *level, None, s);
            }
            Told::Strip(on) => {
                let k = goes("strip", *on);
                s.icon_drawn(Icon::Gauge, at, 19.0, t.ink.mix(t.accent, k), pen);
                label(s, self.tr.get("told.strip"));
                self.knob(r, k, s);
            }
            Told::Shot(_) | Told::Made(_) | Told::Newer(_) | Told::Quiet | Told::Played(..) | Told::Unseen => {
                let word = |k: &'static str| self.tr.get(k).to_string();
                let (icon, said, name) = match &self.model.told {
                    Told::Shot(name) => (Icon::Camera, word("told.shot"), name.clone()),
                    Told::Newer(name) => (Icon::Spark, format!("Islera {name}"), word("told.newer")),
                    Told::Quiet => (Icon::Game, word("ctl.gaming"), if self.cfg.general.hotkey { word("told.quiet") } else { String::new() }),
                    Told::Played(minutes, fps) => (Icon::Game, word("told.played"), played(*minutes, *fps, self.tr)),
                    Told::Unseen => (Icon::Game, word("told.strip"), word("told.unseen")),
                    Told::Made(name) => (Icon::Check, word("told.made"), name.clone()),
                    _ => return,
                };
                // A flash, then the sign.
                let flash = (1.0 - turn * 2.5).clamp(0.0, 1.0);
                if flash > 0.0 {
                    s.fill(r, r.h / 2.0, Rgba::WHITE.alpha(0.35 * flash));
                }
                s.icon_drawn(icon, at, 19.0, t.accent, pen);
                let x = at.right() + 10.0 + (1.0 - turn) * 14.0;
                let lw = words_width(&said, 13.0) + 6.0;
                s.text(said, RectF::new(x, r.y, lw, r.h), TextStyle::new(13.0, 600), t.ink);
                let nx = x + lw + 8.0;
                if r.right() - 14.0 - nx > 40.0 {
                    s.text(name, RectF::new(nx, r.y, r.right() - 14.0 - nx, r.h), TextStyle::new(11.5, 500).right(), t.dim());
                }
            }
            Told::Language(sign, name) => {
                s.icon_drawn(Icon::Keyboard, at, 19.0, t.accent, pen);
                label(s, name);
                let chip = RectF::new(r.right() - 48.0, cy - 11.0, 36.0, 22.0);
                let from = s.cmds.len();
                s.fill(chip, 7.0, t.accent);
                s.text(sign, chip, TextStyle::new(12.0, 700).center(), ink_on(t.accent));
                s.zoom(from, 0.6 + 0.4 * turn, chip.cx(), chip.cy());
            }
            _ => {}
        }
    }

    /// How far something is turned up: the thick line the sliders have, and
    /// its percent, of which only the digits that change roll. Or a `word`.
    fn level(&self, r: RectF, name: &'static str, level: f32, word: Option<String>, s: &mut Scene) {
        let part = self.ease.to(key(("level", name)), level);
        self.thick_slider(RectF::new(r.x + 50.0, r.cy(), r.w - 50.0 - 66.0, 0.0), part, self.t.accent, 0.6, s);
        let style = TextStyle::new(14.0, 700);
        if let Some(word) = word {
            return s.text(word, RectF::new(r.right() - 72.0, r.y, 58.0, r.h), TextStyle::new(12.5, 600).right(), self.t.dim());
        }
        let words = self.tr.percent(level * 100.0);
        let w = rolled_width(&words, style.size);
        self.roll(name, &words, RectF::new(r.right() - 16.0 - w, r.y, w, r.h), style, self.t.ink, s);
    }

    /// A speaker whose waves come and go with the volume, and that is
    /// crossed out while nothing is heard.
    fn loudness(&self, cx: f32, cy: f32, level: f32, muted: bool, s: &mut Scene) {
        let ink = self.t.ink;
        let k = 20.0 / 24.0;
        let at = |p: &str| Path::parse(p).placed(k, cx - 12.0 * k, cy - 12.0 * k);
        s.path(at("M 4 9.5 L 7.5 9.5 L 12 5.5 L 12 18.5 L 7.5 14.5 L 4 14.5 Z"), 1.6, ink);
        let off = self.ease.to(key("level-muted"), f32::from(muted)).clamp(0.0, 1.0);
        let heard = self.ease.to(key("level-waves"), level) * (1.0 - off);
        for (wave, from, full) in [("M 15.2 9 C 16.8 10.7 16.8 13.3 15.2 15", 0.0, 0.3), ("M 17.9 6.6 C 20.9 9.6 20.9 14.4 17.9 17.4", 0.35, 0.75)] {
            let lit = ((heard - from) / (full - from)).clamp(0.0, 1.0);
            s.path(at(wave), 1.6, ink.fade((0.2 * (1.0 - off)).max(lit)));
        }
        if off > 0.02 {
            let d = 4.6 * off * k;
            let (x, y) = (cx + 6.0 * k, cy);
            s.path(Path::line(&[(x - d, y - d), (x + d, y + d)]), 1.8, ink);
            s.path(Path::line(&[(x + d, y - d), (x - d, y + d)]), 1.8, ink);
        }
    }

    /// A switch that nobody can press: how it stands.
    fn knob(&self, r: RectF, k: f32, s: &mut Scene) {
        self.switch(RectF::new(r.right() - 54.0, r.cy() - 12.0, 42.0, 24.0), k, s);
    }

    fn speaker(&self) -> Icon {
        match self.model.volume {
            Some(v) if v.muted || v.level <= 0.0 => Icon::Mute,
            Some(v) if v.level < 0.5 => Icon::SpeakerLow,
            _ => Icon::Speaker,
        }
    }

    // ---- Parts ---------------------------------------------------------

    /// A line filled up to `part`.
    fn track_line(&self, r: RectF, part: f32, color: Rgba, s: &mut Scene) {
        let part = part.clamp(0.0, 1.0);
        s.fill(r, r.h / 2.0, self.t.ink.fade(0.16));
        if part > 0.0 {
            s.fill(RectF { w: (r.w * part).max(r.h), ..r }, r.h / 2.0, color);
        }
    }

    /// The same, filling up softly.
    pub(crate) fn bar(&self, r: RectF, part: f32, color: Rgba, s: &mut Scene) {
        let part = self.ease.from(key(("bar", place(r))), 0.0, part.clamp(0.0, 1.0));
        self.track_line(r, part, color, s);
    }

    /// A line whose filled end can be dragged.
    fn slider(&self, r: RectF, part: f32, color: Rgba, action: Action, s: &mut Scene, hits: &mut Hits) {
        let zone = RectF::new(r.x - GRIP, r.cy() - 13.0, r.w + 2.0 * GRIP, 26.0);
        let part = part.clamp(0.0, 1.0);
        let part = if self.held { part } else { self.ease.to(key(("slider", place(r))), part) };
        self.thick_slider(r, part, color, self.heat(zone), s);
        hits.push(Hit { rect: zone, action, slider: true });
    }

    pub(crate) fn icon_button(&self, r: RectF, icon: Icon, size: f32, action: Action, s: &mut Scene, hits: &mut Hits) {
        let (heat, from) = (self.heat(r), s.cmds.len());
        if heat > 0.0 {
            s.fill(r, r.h.min(r.w) / 2.0, self.t.ink.fade(0.11 * heat));
        }
        motion::eager(icon, r, size, self.t.ink.fade(if icon.filled() { 1.0 } else { lerp(0.82, 1.0, heat) }), heat, s);
        let sink = self.sink(r);
        if sink > 0.004 {
            s.zoom(from, 1.0 - 0.12 * sink, r.cx(), r.cy());
        }
        hits.push(Hit { rect: r, action, slider: false });
    }

    /// A pill with words; `main` is the one thing to do here.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn button(&self, r: RectF, icon: Option<Icon>, label: &str, main: bool, action: Action, s: &mut Scene, hits: &mut Hits) {
        let (heat, from) = (self.heat(r), s.cmds.len());
        let (bg, fg) = if main { (self.t.accent.mix(self.t.ink, 0.2 * heat), self.t.on_accent()) } else { (self.t.card().mix(self.t.card_hover(), heat), self.t.ink) };
        // Expressive buttons square up a little under the pointer.
        let round = lerp(r.h / 2.0, r.h * 0.28, heat.max(self.sink(r)));
        let bg = match main {
            true => bg,
            // Read over a bright spot behind the glass too.
            _ if self.t.backdrop == Backdrop::Liquid => self.t.bed(0.36).mix(self.t.accent.alpha(0.5), 0.3 * heat),
            _ => self.t.container.mix(self.t.accent, 0.12 * heat),
        };
        let fg = if main { fg } else { self.t.on_container };
        if main {
            s.fill(r, round, bg)
        } else {
            self.pane(r, round, bg, s)
        }
        let style = TextStyle::new(12.5, 600);
        match icon {
            Some(i) if label.is_empty() => motion::eager(i, r, 16.0, fg, heat, s),
            Some(i) => {
                // The sign and the words together in the middle.
                let x = r.x + ((r.w - 24.0 - words_width(label, style.size)) / 2.0).max(10.0);
                motion::eager(i, RectF::new(x, r.y, 18.0, r.h), 16.0, fg, heat, s);
                s.text(label, RectF::new(x + 24.0, r.y, r.right() - 6.0 - x - 24.0, r.h), style, fg);
            }
            None => s.text(label, r.inset(4.0), style.center(), fg),
        }
        self.dent(s, from, r);
        hits.push(Hit { rect: r, action, slider: false });
    }

    fn card(&self, r: RectF, s: &mut Scene) {
        self.pane(r, self.card_radius(), self.t.card(), s);
    }

    /// A surface on the island; of liquid glass, it has a rim that shines.
    pub(crate) fn pane(&self, r: RectF, radius: f32, color: Rgba, s: &mut Scene) {
        s.fill(r, radius, color);
        if self.t.backdrop == Backdrop::Liquid {
            s.rim(r, radius, if self.t.is_light() { 1.8 } else { 1.0 });
        }
    }

    fn card_radius(&self) -> f32 {
        (self.t.radius * 0.64).min(20.0)
    }

    /// A short word in a soft pill; gives where the next one goes.
    fn chip(&self, x: f32, cy: f32, label: &str, ink: Rgba, bg: Rgba, s: &mut Scene) -> f32 {
        let w = words_width(label, 11.0) + 18.0;
        let r = RectF::new(x, cy - 10.0, w, 20.0);
        s.fill(r, 10.0, bg);
        s.text(label, r.inset(2.0), TextStyle::new(11.0, 600).center(), ink);
        r.right() + 6.0
    }

    // ---- Open ----------------------------------------------------------

    fn open(&self, r: RectF, s: &mut Scene, hits: &mut Hits) {
        self.tabs(RectF { h: TAB_ROW, ..r }, s, hits);
        let at = RectF::new(r.x + PAD, r.y + TAB_ROW + 4.0, r.w - 2.0 * PAD, r.h - TAB_ROW - 4.0 - PAD);
        // A tab's contents come in part by part; see `land`.
        let fade = self.arrive < 0.999;
        if fade {
            s.push(r, 0.0, self.arrive);
        }
        match self.tab {
            Tab::Home => self.widgets(at, s, hits),
            Tab::Media => self.media(at, s, hits),
            Tab::Calendar => self.calendar(at, s, hits),
            Tab::System => self.system(at, s, hits),
            Tab::Search => self.search(at, s, hits),
            Tab::Ai => self.ai(at, s, hits),
            Tab::Todo => self.todo(at, s, hits),
            Tab::Notes => self.notes(at, s, hits),
            Tab::Clipboard => self.clipboard(at, s, hits),
            Tab::Timers => self.timers(at, s, hits),
            Tab::Controls => self.controls(at, s, hits),
            Tab::Wallpapers => self.wallpapers(at, s, hits),
            Tab::Shelf => self.shelf(at, s, hits),
        }
        if fade {
            s.pop();
        }
    }

    /// The tabs in the middle, a dot under the one that is open.
    fn tabs(&self, r: RectF, s: &mut Scene, hits: &mut Hits) {
        let t = self.t;
        let n = self.cfg.island.tabs.len() as f32;
        // Between the battery and the settings; closer together where it is
        // narrow.
        let left = r.x + if self.model.battery.is_some() { PAD + 52.0 } else { PAD };
        let right = r.right() - 12.0 - TAB - 6.0;
        let step = (TAB + TAB_GAP).min((right - left + TAB_GAP) / n);
        let tw = TAB.min(step - 2.0);
        let all = n * step - (step - tw);
        let x0 = (r.cx() - all / 2.0).clamp(left, (right - all).max(left));
        let y = r.y + 5.0;
        let liquid = t.backdrop == Backdrop::Liquid;
        let goal = self.cfg.island.tabs.iter().position(|x| *x == self.tab).unwrap_or(0) as f32;
        if !liquid {
            // A pill of the deeper accent; it stretches and springs on its way.
            let w = tw + 8.0 + (goal - self.dot).abs().min(1.0) * 26.0;
            s.fill(RectF::new(x0 + self.dot * step + (tw - w) / 2.0, y, w, TAB), TAB / 2.0, t.container);
        } else {
            // A drop of glass under the open tab; it stretches on its way.
            let w = tw + 4.0 + (goal - self.dot).abs().min(1.0) * 22.0;
            let d = RectF::new(x0 + self.dot * step + (tw - w) / 2.0, y, w, TAB);
            s.fill(d, 16.0, t.ink.fade(0.17));
            s.stroke(d, 16.0, 1.0, Paint::Linear { from: (d.x, d.y), to: (d.x, d.bottom()), a: Rgba::WHITE.alpha(0.5), b: Rgba::WHITE.alpha(0.08) });
        }
        for (i, tab) in self.cfg.island.tabs.iter().enumerate() {
            let b = RectF::new(x0 + i as f32 * step, y, tw, TAB);
            let on = self.ease.to(key(("tab", *tab as u8)), f32::from(*tab == self.tab)).clamp(0.0, 1.0);
            let heat = self.heat(b);
            if heat > 0.0 && on < 1.0 {
                s.fill(b, if liquid { 16.0 } else { 11.0 }, t.ink.fade(0.11 * heat * (1.0 - on)));
            }
            let size = 18.0 * (1.0 + 0.1 * heat * (1.0 - on) - 0.14 * self.sink(b));
            let ink = t.ink.fade(lerp(0.6, 1.0, heat)).mix(t.on_container, on);
            // The one that is chosen is drawn anew by a pen.
            let pen = if *tab == self.tab { smooth(self.enter(("tab-pen", *tab as u8)) * 1.1) } else { 1.0 };
            s.icon_drawn(tab_icon(*tab), b, size, ink, pen);
            hits.push(Hit { rect: b, action: Action::Tab(*tab), slider: false });
        }

        self.icon_button(RectF::new(r.right() - 12.0 - TAB, y, TAB, TAB), Icon::Settings, 17.0, Action::Settings, s, hits);
        if self.model.battery.is_some() {
            self.battery(RectF::new(r.x + PAD, y, 46.0, TAB), s);
        }
    }

    fn title(&self) -> &str {
        let t = self.model.track.as_ref().map_or("", |t| t.title.as_str());
        if t.trim().is_empty() { self.tr.get("media.untitled") } else { t }
    }

    fn nothing_playing(&self, r: RectF, s: &mut Scene) {
        let disc = RectF::new(r.cx() - 26.0, r.cy() - 62.0, 52.0, 52.0);
        self.pane(disc, 17.0, self.t.card(), s);
        s.icon(Icon::Media, disc, 26.0, self.t.dim());
        s.text(self.tr.get("media.none"), RectF::new(r.x + 12.0, r.cy() + 2.0, r.w - 24.0, 22.0), TextStyle::new(15.0, 700).center(), self.t.ink);
        s.text(self.tr.get("media.none.hint"), RectF::new(r.x + 16.0, r.cy() + 26.0, r.w - 32.0, 20.0), TextStyle::new(12.5, 400).center(), self.t.dim());
    }

    fn media(&self, r: RectF, s: &mut Scene, hits: &mut Hits) {
        let t = self.t;
        let m = self.model;
        let Some(track) = &m.track else { return self.nothing_playing(r, s) };
        let accent = self.music();
        // The cover and the words, the line along the song, and the buttons.
        const ART: f32 = 78.0;
        const LINE: f32 = 40.0;
        const BUTTONS: f32 = 54.0;
        let air = ((r.h - ART - LINE - BUTTONS) / 4.0).clamp(2.0, 14.0);
        let top = r.y + (r.h - ART - LINE - BUTTONS - 2.0 * air) / 2.0;

        // 1 while it plays. Paused, the cover steps back into the dark.
        let plays = self.ease.to(key("plays"), f32::from(track.playing)).clamp(0.0, 1.0);
        let art = RectF::new(r.x, top, ART, ART);
        let from = s.cmds.len();
        if plays > 0.0 {
            // Its colour lies behind it, and faintly at the other end, as far
            // as the song is loud.
            let far = self.ease.to(key("media-loud"), self.loud());
            for (x, y, d, k) in [(art.cx(), art.cy(), ART * (0.85 + 0.25 * far), 0.34), (r.right() - 30.0, r.bottom(), 120.0 + 40.0 * far, 0.16)] {
                s.circle(x, y, d, Paint::Glow { at: (x, y), r: d, color: accent.alpha(k * plays) });
            }
            self.behind.set(self.flies.then_some((from, s.cmds.len())));
        }
        s.shadow(art.inset(2.0), 17.0, 9.0, 0.7 * plays);
        self.cover(art, 18.0, s);
        if plays < 1.0 {
            s.fill(art, 18.0, Rgba::BLACK.alpha(0.35 * (1.0 - plays)));
        }
        s.zoom(from, lerp(0.94, 1.0, plays), art.cx(), art.cy());
        self.land(s, from, 0);

        let from = s.cmds.len();
        // They lie down when it pauses.
        let high = lerp(3.0, 26.0, plays);
        let bars = RectF::new(r.right() - 32.0, art.cy() - high / 2.0, 30.0, high);
        let words = RectF::new(art.right() + 18.0, top, bars.x - art.right() - 32.0, ART);
        let mid = words.cy();
        self.equaliser(bars, 5, accent.fade(lerp(0.45, 1.0, plays)), s);
        let part = self.seek.or_else(|| track.progress(m.now)).filter(|_| track.duration_ms > 0);
        if self.cfg.media.lyrics {
            self.lyrics(words, track, part, accent, s);
        } else {
            self.words("title", self.title(), RectF { y: mid - 37.0, h: 26.0, ..words }, TextStyle::new(19.0, 700), t.ink, s);
            let player = track.player();
            let (second, chip) = if track.artist.is_empty() { (player.as_str(), None) } else { (track.artist.as_str(), Some(player.as_str())) };
            self.words("artist", second, RectF { y: mid - 10.0, h: 20.0, ..words }, TextStyle::new(13.5, 600), accent, s);
            let mut x = words.x;
            if let Some(c) = chip.filter(|c| !c.is_empty()) {
                x = self.chip(x, mid + 26.0, c, t.dim(), t.ink.fade(0.09), s);
            }
            if !track.playing {
                self.chip(x, mid + 26.0, self.tr.get("media.paused"), accent, accent.alpha(0.16), s);
            }
        }
        self.land(s, from, 1);

        // How far it is, between the two times.
        let from = s.cmds.len();
        let y = top + ART + air + LINE / 2.0;
        match part {
            Some(part) => {
                const TIME: f32 = 46.0;
                let line = RectF::new(r.x + TIME, y, r.w - 2.0 * TIME, 0.0);
                self.wavy(RectF::new(line.x, y - 2.5, line.w, 5.0), part, accent, plays, s);
                if track.can_seek {
                    hits.push(Hit { rect: RectF::new(line.x - GRIP, y - 12.0, line.w + 2.0 * GRIP, 24.0), action: Action::Seek, slider: true });
                }
                let pos = (part as f64 * track.duration_ms as f64) as u64;
                let (times, style) = (RectF::new(r.x, y - 9.0, r.w, 18.0), TextStyle::new(12.0, 600));
                s.text(song_time(pos), times, style, t.dim());
                s.text(format!("-{}", song_time(track.duration_ms.saturating_sub(pos))), times, style.right(), t.dim());
            }
            None => s.text(self.tr.get("media.live"), RectF::new(r.x, y - 10.0, r.w, 20.0), TextStyle::new(13.0, 600), accent),
        }
        self.land(s, from, 2);
        let from = s.cmds.len();
        self.media_buttons(RectF::new(r.x, top + ART + LINE + 2.0 * air, r.w, BUTTONS), accent, plays, s, hits);
        self.land(s, from, 3);
    }

    /// The song's buttons in the middle, its words on the left, the volume on
    /// the right.
    fn media_buttons(&self, r: RectF, accent: Rgba, plays: f32, s: &mut Scene, hits: &mut Hits) {
        let t = self.t;
        let liquid = t.backdrop == Backdrop::Liquid;
        let at = |cx: f32, w: f32, h: f32| RectF::new(cx - w / 2.0, r.cy() - h / 2.0, w, h);
        for (x, icon, command) in [(-72.0, Icon::Previous, Command::Previous), (72.0, Icon::Next, Command::Next)] {
            let b = at(r.cx() + x, 50.0, 42.0);
            // A bed of its own: it is read over a bright page too.
            let bed = if liquid { t.bed(0.42) } else { t.ink.fade(0.07) };
            self.pane(b, 21.0, bed, s);
            self.icon_button(b, icon, 24.0, Action::Media(command), s, hits);
        }
        let play = at(r.cx(), 66.0, BUTTON_H);
        let press = s.cmds.len();
        if plays > 0.0 {
            s.shadow(play.inset(3.0), 20.0, 8.0, 0.45 * plays);
        }
        // A pill while it waits, a soft square while it plays.
        s.fill(play, lerp(BUTTON_H / 2.0, 18.0, plays), accent.mix(t.ink, 0.2 * self.heat(play)));
        // One sign shrinks away while the other grows.
        for (icon, k) in [(Icon::Pause, plays * 2.0 - 1.0), (Icon::Play, 1.0 - plays * 2.0)] {
            if k > 0.02 {
                s.icon(icon, play, 27.0 * lerp(0.4, 1.0, k), ink_on(accent).fade(k));
            }
        }
        s.zoom(press, 1.0 - 0.1 * self.sink(play), play.cx(), play.cy());
        hits.push(Hit { rect: play, action: Action::Media(Command::PlayPause), slider: false });

        // The words of the song, sent for only once asked for.
        let lit = self.ease.to(key("lyrics-on"), f32::from(self.cfg.media.lyrics)).clamp(0.0, 1.0);
        let label = self.tr.get("media.lyrics.short");
        let b = RectF::new(r.x, r.cy() - 15.0, words_width(label, 12.0) + 44.0, 30.0);
        let heat = self.heat(b);
        let press = s.cmds.len();
        let bed = if liquid { t.bed(0.42) } else { t.ink.fade(0.07) };
        self.pane(b, 15.0, bed.mix(accent.alpha(0.3), lit).mix(t.ink.fade(0.16), 0.5 * heat), s);
        s.icon(Icon::Quote, RectF::new(b.x + 10.0, b.y, 16.0, b.h), 15.0, t.ink.fade(lerp(0.85, 1.0, lit)));
        s.text(label, RectF::new(b.x + 32.0, b.y, b.w - 38.0, b.h), TextStyle::new(12.0, 600), t.ink);
        self.dent(s, press, b);
        hits.push(Hit { rect: b, action: Action::Quick(Quick::Lyrics), slider: false });

        if let Some(v) = self.model.volume {
            let x = r.right() - 104.0;
            self.icon_button(RectF::new(x - 38.0, r.cy() - 13.0, 26.0, 26.0), self.speaker(), 17.0, Action::Mute, s, hits);
            self.slider(RectF::new(x, r.cy() - 2.5, r.right() - GRIP - x, 5.0), if v.muted { 0.0 } else { v.level }, accent, Action::Volume, s, hits);
        }
    }

    // ---- Widgets -------------------------------------------------------

    fn widgets(&self, r: RectF, s: &mut Scene, hits: &mut Hits) {
        let t = self.t;
        let m = self.model;
        let gap = 10.0;
        let w = (r.w - 2.0 * gap) / 3.0;
        let cards: [RectF; 3] = std::array::from_fn(|i| RectF::new(r.x + i as f32 * (w + gap), r.y, w, r.h));
        let label = TextStyle::new(12.0, 600);

        // The time, the date, and how far the year has come.
        let from = s.cmds.len();
        self.leading_card(cards[0], Tab::Calendar, s, hits);
        let c = cards[0].inset(14.0);
        let time = m.moment.clock(self.cfg.general.clock_24h, false);
        // As large as it goes, beside the weather where there is some.
        let style = TextStyle::new(
            if self.cfg.general.clock_24h { if self.no_sky() { 50.0 } else { 42.0 } } else { 30.0_f32 }
                .min((c.w - if self.no_sky() { 0.0 } else { 27.0 }) / rolled_width(&time, 1.0)),
            700,
        );
        self.roll("big clock", &time, RectF::new(c.x, c.y - 4.0, c.w, 48.0), style, t.ink, s);
        let d = m.moment.date;
        s.text(self.tr.get(day_key(d.weekday())), RectF::new(c.x, c.y + 48.0, c.w, 18.0), TextStyle::new(13.5, 600), t.accent);
        // The place being typed takes the room under the day.
        if !self.typing.placing {
            s.text(self.day_month(d), RectF::new(c.x, c.y + 67.0, c.w, 18.0), TextStyle::new(12.5, 500), t.dim());
        }
        let days = 337 + days_in_month(d.year, 2);
        let gone = d.day_of_year();
        let y = c.bottom() - 40.0;
        let typing_place = self.weather_corner(c, s, hits);
        let asks = self.no_sky();
        if typing_place {
        } else if m.weather.is_some() {
            self.days_ahead(c, s);
        } else if asks {
            if m.weather_said.is_none() {
                self.this_week(RectF::new(c.x - 3.0, c.y + 90.0, c.w + 6.0, 34.0), s);
            }
            self.ask_weather(c, s, hits);
        } else {
            s.text(self.tr.get("cal.year").replace("%d", &gone.to_string()), RectF::new(c.x, y, c.w, 16.0), TextStyle::new(11.5, 600), t.ink);
            self.bar(RectF::new(c.x, y + 20.0, c.w, 4.0), gone as f32 / days as f32, t.accent, s);
            s.text(self.tr.get("cal.left").replace("%d", &(days - gone).to_string()), RectF::new(c.x, y + 27.0, c.w, 16.0), TextStyle::new(11.5, 500), t.dim());
        }
        if !typing_place && m.weather.is_some() {
            self.weather_line(c, s);
        }

        // What the PC is doing.
        self.land(s, from, 0);
        let from = s.cmds.len();
        self.leading_card(cards[1], Tab::System, s, hits);
        let c = cards[1].inset(14.0);
        let now = &m.monitor.now;
        let disk = now.disk.filter(|d| d.1 > 0).map(|(free, all)| (1.0 - free as f32 / all as f32) * 100.0);
        let meters = [("sys.cpu", now.cpu), ("sys.memory", now.memory_percent()), ("sys.gpu", now.gpu), ("sys.disk", disk)];
        // One under the other, in the theme's own colour: what is nearly full
        // is the one that stands out.
        let (high, line) = (c.h / 4.0, TextStyle::new(12.5, 600));
        for (i, (name, v)) in meters.into_iter().enumerate() {
            let row = RectF::new(c.x, c.y + i as f32 * high, c.w, high);
            let full = v.is_some_and(|v| v >= NEARLY_FULL);
            let words = RectF::new(row.x, row.cy() - 15.0, row.w, 18.0);
            s.text(self.tr.get(name), RectF { w: words.w - 46.0, ..words }, line, t.dim());
            match v {
                Some(v) => motion::roll_right(self.ease, name, &self.tr.percent(v), words, TextStyle::new(13.5, 700), t.ink, s),
                None => s.text("–", words, line.right(), t.dim()),
            }
            // It runs in from the left, one after the other.
            let part = self.ease.from(key(("meter", i)), 0.0, v.unwrap_or(0.0) / 100.0).clamp(0.0, 1.0);
            let color = if full { self.hue(HOT) } else { t.accent };
            self.track_line(RectF::new(row.x, words.bottom() + 4.0, row.w, 5.0), part, color, s);
        }

        // A timer, one click away.
        self.land(s, from, 1);
        let from = s.cmds.len();
        self.leading_card(cards[2], Tab::Timers, s, hits);
        let c = cards[2].inset(14.0);
        let count = &m.timers.countdown;
        let begun = count.running() || count.begun(m.now);
        s.icon(Icon::Timers, RectF::new(c.x, c.y, 16.0, 18.0), 16.0, t.accent);
        s.text(self.tr.get("timer.countdown"), RectF::new(c.x + 22.0, c.y, c.w - 22.0, 18.0), label, t.dim());
        self.roll("left", &clock_left(count.left(m.now)), RectF::new(c.x, c.y + 24.0, c.w, 40.0), TextStyle::new(32.0, 700), if count.running() { t.accent } else { t.ink }, s);
        let (bw, bh) = ((c.w - 8.0) / 2.0, 32.0);
        let low = c.bottom() - 2.0 * bh - 8.0;
        if begun {
            // The wave moves while the time runs and lies flat while it waits.
            let runs = self.ease.to(key("count-runs"), f32::from(count.running())).clamp(0.0, 1.0);
            self.wavy(RectF::new(c.x, c.y + 72.0, c.w, 5.0), count.done(m.now), t.accent, runs, s);
            let (icon, key) = if count.running() { (Icon::Pause, "timer.pause") } else { (Icon::Play, "timer.resume") };
            self.button(RectF::new(c.x, low, c.w, bh), Some(icon), self.tr.get(key), true, Action::CountdownToggle, s, hits);
            self.button(RectF::new(c.x, low + bh + 8.0, c.w, bh), Some(Icon::Reset), self.tr.get("timer.reset"), false, Action::CountdownReset, s, hits);
        } else {
            for (i, min) in [5u32, 15, 25, 60].into_iter().enumerate() {
                let b = RectF::new(c.x + (i % 2) as f32 * (bw + 8.0), low + (i / 2) as f32 * (bh + 8.0), bw, bh);
                self.button(b, None, &format!("{min} {}", self.tr.get("sys.minutes")), false, Action::CountdownStart(min), s, hits);
            }
        }
        self.land(s, from, 2);
    }

    /// The seven days of this week, today's with a sign on it.
    fn this_week(&self, r: RectF, s: &mut Scene) {
        let t = self.t;
        let today = self.model.moment.date;
        let (at, wide) = (today.weekday(), r.w / 7.0);
        let mut day = (0..at).fold(today, |d, _| d.before());
        for d in 0..7 {
            let cell = RectF::new(r.x + d as f32 * wide, r.y, wide, r.h);
            let here = d == at;
            if here {
                s.fill(RectF::new(cell.cx() - 11.0, cell.y + 12.0, 22.0, 22.0), 11.0, t.accent);
            }
            s.text(self.tr.get(day_short_key(d)), RectF { h: 12.0, ..cell }, TextStyle::new(9.5, 600).center(), t.dim());
            let ink = if here {
                ink_on(t.accent)
            } else if d < at {
                t.faint()
            } else {
                t.ink
            };
            s.text(day.day.to_string(), RectF::new(cell.x, cell.y + 12.0, cell.w, 22.0), TextStyle::new(11.5, 600).center(), ink);
            day = day.next();
        }
    }

    /// A card of the overview that leads to its tab, where there is one. What
    /// lies on it comes later, and before it.
    fn leading_card(&self, r: RectF, tab: Tab, s: &mut Scene, hits: &mut Hits) {
        let goes = self.cfg.island.tabs.contains(&tab);
        let heat = if goes { self.heat(r) } else { 0.0 };
        self.pane(r, self.card_radius(), self.t.card().mix(self.t.card_hover(), 0.55 * heat), s);
        if goes {
            hits.push(Hit { rect: r, action: Action::Tab(tab), slider: false });
        }
    }

    fn day_month(&self, d: Date) -> String {
        let month = self.tr.get(month_key(d.month));
        if self.tr.is_turkish() { format!("{} {month} {}", d.day, d.year) } else { format!("{month} {}, {}", d.day, d.year) }
    }

    // ---- Calendar ------------------------------------------------------

    fn calendar(&self, r: RectF, s: &mut Scene, hits: &mut Hits) {
        let t = self.t;
        let today = self.model.moment.date;
        let (year, month) = today.month_away(self.month);

        let from = s.cmds.len();
        let left = RectF::new(r.x + 6.0, r.y, (r.w * 0.36).min(220.0), r.h);
        s.text(today.day.to_string(), RectF::new(left.x - 2.0, left.y, left.w, 72.0), TextStyle::new(68.0, 700), t.ink);
        s.text(self.tr.get(day_key(today.weekday())), RectF::new(left.x, left.y + 76.0, left.w, 22.0), TextStyle::new(17.0, 700), t.accent);
        let week = if self.tr.is_turkish() { format!("{}. hafta", today.week()) } else { format!("Week {}", today.week()) };
        s.text(format!("{}, {week}", self.tr.get("cal.today.w")), RectF::new(left.x, left.y + 100.0, left.w, 18.0), TextStyle::new(12.5, 600), t.dim());
        s.text(self.tr.get("cal.year").replace("%d", &today.day_of_year().to_string()), RectF::new(left.x, left.y + 119.0, left.w, 18.0), TextStyle::new(12.5, 400), t.dim());
        if self.month != 0 {
            let label = self.tr.get("cal.today");
            self.button(RectF::new(left.x, r.bottom() - 32.0, words_width(label, 12.5) + 30.0, 30.0), None, label, true, Action::Today, s, hits);
        }

        self.land(s, from, 0);
        let from = s.cmds.len();
        let x = left.right() + 14.0;
        let w = r.right() - x;
        self.words("month", &format!("{} {year}", self.tr.get(month_key(month))), RectF::new(x + 10.0, r.y, w - 80.0, 26.0), TextStyle::new(14.0, 700), t.ink, s);
        self.icon_button(RectF::new(r.right() - 58.0, r.y, 28.0, 26.0), Icon::Left, 14.0, Action::Month(-1), s, hits);
        self.icon_button(RectF::new(r.right() - 28.0, r.y, 28.0, 26.0), Icon::Right, 14.0, Action::Month(1), s, hits);
        let col = w / 7.0;
        for d in 0..7 {
            s.text(self.tr.get(day_short_key(d)), RectF::new(x + d as f32 * col, r.y + 28.0, col, 16.0), TextStyle::new(11.0, 600).center(), t.dim());
        }
        // Six rows always: the days don't jump from month to month.
        let top = r.y + 46.0;
        let row = (r.bottom() - top) / 6.0;
        let first = Date::new(year, month, 1).weekday() as i64;
        let (py, pm) = Date::new(year, month, 1).month_away(-1);
        let (before, here) = (i64::from(days_in_month(py, pm)), i64::from(days_in_month(year, month)));
        // The days come in from the side one turns to.
        let away = (self.ease.to(key("month"), self.month as f32) - self.month as f32).clamp(-1.0, 1.0);
        if away != 0.0 {
            s.push(RectF::new(x, top, w, r.bottom() - top), 0.0, 1.0 - away.abs());
        }
        let days = s.cmds.len();
        for i in 0..42i64 {
            let cell = RectF::new(x + (i % 7) as f32 * col, top + (i / 7) as f32 * row, col, row);
            let n = i - first + 1;
            let (day, own) = if n < 1 {
                (before + n, false)
            } else if n > here {
                (n - here, false)
            } else {
                (n, true)
            };
            let is_today = own && self.month == 0 && n == i64::from(today.day);
            if is_today {
                s.circle(cell.cx(), cell.cy(), row.min(col).min(26.0) / 2.0, t.accent);
            }
            let color = match (is_today, own, i % 7 >= 5) {
                (true, ..) => t.on_accent(),
                // Of the month before or after: there, and out of the way.
                (_, false, _) => t.faint().fade(0.8),
                (_, _, true) => t.dim(),
                _ => t.ink,
            };
            s.text(day.to_string(), cell, TextStyle::new(12.5, if is_today { 700 } else { 500 }).center(), color);
        }
        if away != 0.0 {
            s.shift(days, -away * 30.0, 0.0);
            s.pop();
        }
        self.land(s, from, 2);
    }

    // ---- System --------------------------------------------------------

    fn system(&self, r: RectF, s: &mut Scene, hits: &mut Hits) {
        let m = &self.model.monitor;
        let n = &m.now;
        let t = self.t;
        let none = || "–".to_string();
        let size = |v: u64| {
            let (v, places, unit) = bytes(v);
            format!("{} {unit}", self.tr.decimal(v, places))
        };
        let gap = 8.0;
        let (w, h) = ((r.w - 4.0 * gap) / 5.0, 82.0);
        let top_net = m.net.iter().copied().fold(64.0 * 1024.0, f32::max);
        let disk = n.disk.filter(|d| d.1 > 0).map(|(free, all)| (1.0 - free as f32 / all as f32) * 100.0);
        let percent = |v: Option<f32>| v.map(|v| self.tr.percent(v));
        let cards = [
            ("sys.cpu", percent(n.cpu), Some((&m.cpu, 100.0)), CPU),
            ("sys.memory", percent(n.memory_percent()), Some((&m.memory, 100.0)), MEMORY),
            ("sys.gpu", percent(n.gpu), Some((&m.gpu, 100.0)), GPU),
            ("sys.disk", percent(disk), None, DISK),
            ("sys.network", n.down.zip(n.up).map(|(d, u)| size(d + u)), Some((&m.net, top_net)), NET),
        ];
        for (i, (name, value, history, color)) in cards.into_iter().enumerate() {
            let c = RectF::new(r.x + i as f32 * (w + gap), r.y, w, h);
            let color = self.hue(color);
            let from = s.cmds.len();
            self.card(c, s);
            s.text(self.tr.get(name), RectF::new(c.x + 11.0, c.y + 7.0, c.w - 18.0, 16.0), TextStyle::new(11.0, 600), t.dim());
            let at = RectF::new(c.x + 11.0, c.y + 22.0, c.w - 18.0, 22.0);
            match value {
                Some(v) if v.contains('%') => self.roll(name, &v, at, TextStyle::new(15.5, 700), t.ink, s),
                Some(v) => s.text(v, at, TextStyle::new(15.5, 700), t.ink),
                None => s.text(none(), at, TextStyle::new(15.5, 700), t.faint()),
            }
            if let Some((values, max)) = history {
                self.graph(RectF::new(c.x + 11.0, c.y + 48.0, c.w - 22.0, c.h - 57.0), values, max, color, s);
            } else {
                self.bar(RectF::new(c.x + 11.0, c.bottom() - 16.0, c.w - 22.0, 5.0), disk.unwrap_or(0.0) / 100.0, color, s);
            }
            self.land(s, from, i);
        }

        // What keeps the PC busy.
        let body = RectF::new(r.x, r.y + h + gap, r.w, r.h - h - gap);
        let list = &self.model.processes;
        if list.is_empty() {
            s.text(self.tr.get("sys.measuring"), body, TextStyle::new(12.5, 500).center(), t.faint());
            return;
        }
        let fit = ((body.h / 25.0) as usize).max(1);
        let high = body.h / fit as f32;
        for (i, p) in list.iter().take(fit).enumerate() {
            let r = RectF::new(body.x, body.y + i as f32 * high, body.w, high - 1.0);
            let asks = self.typing.ending.as_deref() == Some(p.name.as_str());
            let (from, first) = (s.cmds.len(), hits.len());
            let heat = self.heat(r).max(f32::from(asks));
            if heat > 0.0 {
                s.fill(r, 8.0, t.ink.fade(0.07 * heat));
            }
            let end = RectF::new(r.right() - 30.0, r.y, 26.0, r.h);
            s.text(p.name.as_str(), RectF::new(r.x + 12.0, r.y, r.w - 270.0, r.h), TextStyle::new(12.5, 600), t.ink);
            if asks {
                let k = self.enter(("ends", &p.name));
                let b = RectF::new(r.right() - 100.0, r.y + 1.0, 96.0, r.h - 2.0);
                let pill = RectF { x: b.right() - b.w * lerp(0.4, 1.0, k), w: b.w * lerp(0.4, 1.0, k), ..b };
                s.fill(pill, b.h / 2.0, DANGER.mix(Rgba::BLACK, 0.14 * self.heat(b)));
                s.text(self.tr.get("proc.end"), pill, TextStyle::new(11.5, 700).center(), Rgba::WHITE.alpha(k));
                hits.push(Hit { rect: b, action: Action::End(key(&p.name)), slider: false });
            } else {
                s.text(self.tr.percent_one(p.cpu), RectF::new(r.right() - 230.0, r.y, 80.0, r.h), TextStyle::new(12.0, 600).right(), self.own(CPU[usize::from(t.is_light())]));
                s.text(size(p.memory), RectF::new(r.right() - 140.0, r.y, 96.0, r.h), TextStyle::new(12.0, 500).right(), t.dim());
                if !p.fixed {
                    s.icon(Icon::Close, end, 12.0, t.ink.fade(lerp(0.4, 1.0, self.heat(end))));
                    hits.push(Hit { rect: end, action: Action::End(key(&p.name)), slider: false });
                }
            }
            // A program that gets busier climbs to its new place.
            let twins = list[..i].iter().filter(|q| q.name == p.name).count();
            let at = self.ease.to(key(("process", &p.name, twins)), i as f32);
            s.shift(from, 0.0, (at - i as f32) * high);
            follow(hits, first, (at - i as f32) * high, body);
            self.land(s, from, 3 + i);
        }
    }

    /// A line through the last minute, with a dot where it is now.
    fn graph(&self, r: RectF, values: &std::collections::VecDeque<f32>, max: f32, color: Rgba, s: &mut Scene) {
        if values.len() < 2 {
            return;
        }
        let right = r.right() - 3.0;
        let step = (right - r.x) / (HISTORY - 1) as f32;
        let x0 = right - (values.len() - 1) as f32 * step;
        let points: Vec<(f32, f32)> = values.iter().enumerate().map(|(i, v)| (x0 + i as f32 * step, r.bottom() - (v / max).clamp(0.0, 1.0) * r.h)).collect();
        let path = history_curve(&points);
        let mut under = path.clone();
        under.0.push(hdx_renderer::path::Seg::Line((right, r.bottom() + 4.0)));
        under.0.push(hdx_renderer::path::Seg::Line((x0, r.bottom() + 4.0)));
        s.area(under, Paint::Linear { from: (r.x, r.y), to: (r.x, r.bottom() + 4.0), a: color.alpha(0.32 * self.arrive), b: color.alpha(0.0) });
        let last = points[points.len() - 1];
        // As the tab opens, a pen draws it up to now.
        let pen = smooth(self.arrive * 1.05);
        s.path(path.drawn(pen), 1.8, color);
        s.circle(last.0, last.1, 3.0 * smooth(pen * 5.0 - 4.0), color);
    }

    // ---- Timers --------------------------------------------------------

    fn timers(&self, r: RectF, s: &mut Scene, hits: &mut Hits) {
        let t = self.t;
        let tm = &self.model.timers;
        let now = self.model.now;
        let w = if r.w < 510.0 { 140.0 } else { 158.0 };
        let h = (r.h - 16.0) / 3.0;
        let list = [
            (TimerMode::Countdown, "timer.countdown", clock_left(tm.countdown.left(now)), tm.countdown.running()),
            (TimerMode::Stopwatch, "timer.stopwatch", clock(tm.stopwatch.elapsed(now)), tm.stopwatch.running()),
            (TimerMode::Pomodoro, "timer.pomodoro", clock_left(tm.pomodoro.count.left(now)), tm.pomodoro.count.running()),
        ];
        let from = s.cmds.len();
        // The bed under the chosen one slides from one to the next.
        let at = self.ease.to(key("mode"), tm.mode as usize as f32);
        self.pane(RectF::new(r.x, r.y + at * (h + 8.0), w, h), self.card_radius(), t.card_hover(), s);
        for (i, (mode, name, time, running)) in list.iter().enumerate() {
            let b = RectF::new(r.x, r.y + i as f32 * (h + 8.0), w, h);
            let on = tm.mode == *mode;
            let heat = self.heat(b);
            if heat > 0.0 && !on {
                s.fill(b, self.card_radius(), t.card().fade(heat));
            }
            s.text(self.tr.get(name), RectF::new(b.x + 14.0, b.cy() - 19.0, w - 28.0, 18.0), TextStyle::new(13.0, if on { 600 } else { 500 }), if on { t.ink } else { t.dim() });
            let ink = if *running {
                t.accent
            } else if on {
                t.ink.fade(0.86)
            } else {
                t.dim()
            };
            s.text(time.as_str(), RectF::new(b.x + 14.0, b.cy() + 1.0, w - 28.0, 18.0), TextStyle::new(12.0, 500), ink);
            hits.push(Hit { rect: b, action: Action::TimerMode(*mode), slider: false });
        }
        self.land(s, from, 0);

        let from = s.cmds.len();
        let comes = self.enter(("timer", tm.mode as usize));
        if comes < 1.0 {
            s.push(r, 0.0, comes);
        }
        const SIDE: f32 = 148.0;
        let side = RectF::new(r.right() - SIDE, r.y, SIDE, r.h);
        let room = side.x - r.x - w;
        let d = r.h.min(room - 20.0).min(236.0);
        let (_, _, time, running) = &list[tm.mode as usize];
        let begun = match tm.mode {
            TimerMode::Countdown => tm.countdown.begun(now),
            TimerMode::Stopwatch => tm.stopwatch.elapsed(now) > 0,
            TimerMode::Pomodoro => tm.pomodoro.count.begun(now) || tm.pomodoro.rounds > 0 || tm.pomodoro.phase != Phase::Focus,
        };
        let dial = s.cmds.len();
        self.dial((side.x - room / 2.0, r.cy()), d, time, *running, begun, s);
        if comes < 1.0 {
            s.zoom(dial, 0.9 + 0.1 * comes, side.x - room / 2.0, r.cy());
        }

        // What can be done, beside it.
        let beside = s.cmds.len();
        let half = (SIDE - 8.0) / 2.0;
        let cell = |i: usize| RectF::new(side.x + (i % 2) as f32 * (half + 8.0), side.y + (i / 2) as f32 * 39.0, half, 32.0);
        let mut foot = side.bottom() - 38.0;
        match tm.mode {
            TimerMode::Countdown => {
                for (i, (icon, by)) in [(Icon::Minus, -1), (Icon::Plus, 1)].into_iter().enumerate() {
                    self.pane(cell(i), 16.0_f32.min(t.radius * 0.6), t.card(), s);
                    self.icon_button(cell(i), icon, 15.0, Action::CountdownAdjust(by), s, hits);
                }
                for (i, min) in [5u32, 10, 25, 45].into_iter().enumerate() {
                    self.button(cell(i + 2), None, &format!("{min} {}", self.tr.get("sys.minutes")), false, Action::CountdownSet(min), s, hits);
                }
            }
            TimerMode::Stopwatch => foot = side.cy() - 19.0,
            TimerMode::Pomodoro => {
                let p = &tm.pomodoro;
                for (i, (phase, name)) in [(Phase::Focus, "timer.focus"), (Phase::Break, "timer.break"), (Phase::LongBreak, "timer.long-break")].into_iter().enumerate() {
                    let y = side.y + 4.0 + i as f32 * 25.0;
                    let on = self.ease.to(key(("phase", i)), f32::from(p.phase == phase)).clamp(0.0, 1.0);
                    let ink = t.dim().mix(t.accent, on);
                    s.circle(side.x + 7.0, y + 10.0, 2.5 + 1.5 * on, ink);
                    s.text(self.tr.get(name), RectF::new(side.x + 20.0, y, SIDE - 66.0, 20.0), TextStyle::new(12.5, 600), ink);
                    let min = format!("{} {}", Pomodoro::length(phase) / 60_000, self.tr.get("sys.minutes"));
                    s.text(min, RectF::new(side.right() - 50.0, y, 50.0, 20.0), TextStyle::new(12.0, 500).right(), ink);
                }
                self.button(RectF::new(side.x, foot - 42.0, SIDE, 32.0), Some(Icon::Next), self.tr.get("timer.skip"), false, Action::TimerSkip, s, hits);
            }
        }
        let (icon, name) = match (running, begun) {
            (true, _) => (Icon::Pause, "timer.pause"),
            (false, true) => (Icon::Play, "timer.resume"),
            (false, false) => (Icon::Play, "timer.start"),
        };
        // The main button gives way to the one that sets everything back.
        let back = self.ease.to(key("timer-back"), f32::from(begun)).clamp(0.0, 1.0);
        let main = RectF::new(side.x, foot, SIDE - 46.0 * back, 38.0);
        if back > 0.02 {
            let b = RectF::new(side.right() - 38.0, foot, 38.0, 38.0);
            let at = s.cmds.len();
            self.button(b, Some(Icon::Reset), "", false, Action::TimerReset, s, hits);
            s.zoom(at, 0.4 + 0.6 * back, b.cx(), b.cy());
        }
        self.button(main, Some(icon), self.tr.get(name), true, Action::TimerToggle, s, hits);
        if comes < 1.0 {
            s.shift(beside, (1.0 - comes) * 16.0, 0.0);
            s.pop();
        }
        self.land(s, from, 1);
    }

    /// The timer's face, `d` wide: a ring that runs out, or a second's hand
    /// of light over sixty marks, round the time.
    fn dial(&self, (cx, cy): (f32, f32), d: f32, time: &str, running: bool, begun: bool, s: &mut Scene) {
        let t = self.t;
        let tm = &self.model.timers;
        let now = self.model.now;
        let runs = self.ease.to(key("dial-runs"), f32::from(running)).clamp(0.0, 1.0);
        let color = t.accent.mix(t.ink, 0.35 * (1.0 - runs) * f32::from(begun));
        let r = d / 2.0 - 7.0;
        let ring = |done: f32, s: &mut Scene| self.ring(cx, cy, r, 7.0, self.ease.from(key("dial"), 0.0, 1.0 - done), color, runs, s);
        // What stands under the time.
        let mut under = None;
        match tm.mode {
            TimerMode::Countdown => {
                ring(tm.countdown.done(now), s);
                if running {
                    under = Some((self.tr.get("timer.until").replace("%s", &self.later(tm.countdown.left(now))), t.accent));
                }
            }
            TimerMode::Stopwatch => {
                // Lit up to the second it is, brightest there.
                let at = (tm.stopwatch.elapsed(now) % 60_000) as f32 / 1000.0;
                let come = self.enter("marks");
                for i in 0..60 {
                    let lit = if begun { (at - i as f32 + 1.0).clamp(0.0, 1.0) } else { 0.0 };
                    let head = if begun { (1.0 - (at - i as f32).abs() / 2.5).max(0.0) } else { 0.0 };
                    let (y, x) = (i as f32 / 60.0 * std::f32::consts::TAU * come).sin_cos();
                    let (near, far) = (r - 6.0 - 3.0 * head, r + 3.0);
                    let ink = t.ink.fade(if i % 5 == 0 { 0.3 } else { 0.16 }).mix(color, lit);
                    s.path(Path::line(&[(cx + y * near, cy - x * near), (cx + y * far, cy - x * far)]), 2.2 + 0.8 * head, ink);
                }
            }
            TimerMode::Pomodoro => {
                let p = &tm.pomodoro;
                ring(p.count.done(now), s);
                let name = match p.phase {
                    Phase::Focus => "timer.focus",
                    Phase::Break => "timer.break",
                    Phase::LongBreak => "timer.long-break",
                };
                under = Some((self.tr.get(name).to_string(), t.accent));
                for i in 0..Pomodoro::SET {
                    let done = i < p.rounds % Pomodoro::SET || p.phase == Phase::LongBreak;
                    let k = self.ease.to(key(("round", i)), f32::from(done)).clamp(0.0, 1.0);
                    s.circle(cx + (i as f32 - (Pomodoro::SET as f32 - 1.0) / 2.0) * 13.0, cy + d * 0.27, 3.2 + 0.8 * k, t.ink.fade(0.2).mix(t.accent, k));
                }
            }
        }
        if begun && !running && under.is_none() {
            under = Some((self.tr.get("media.paused").to_string(), t.dim()));
        }
        // The time steps up to make room for the words.
        let up = self.ease.to(key("dial-words"), f32::from(under.is_some())).clamp(0.0, 1.0);
        let big = d * 0.24;
        motion::roll_centered(self.ease, "time", time, RectF::new(cx - d * 0.35, cy - big * 0.7 - 9.0 * up, d * 0.7, big * 1.4), TextStyle::new(big, 700), t.ink, s);
        if let Some((words, ink)) = under {
            self.words("dial-under", &words, RectF::new(cx - d * 0.34, cy + big * 0.52, d * 0.68, 18.0), TextStyle::new(12.0, 600).center(), ink.fade(up), s);
        }
    }

    /// The clock in `ms`.
    fn later(&self, ms: u64) -> String {
        let m = self.model.moment;
        let at = m.hour * 3600 + m.minute * 60 + m.second + ms.div_ceil(1000) as u32;
        hdx_core::calendar::Moment { hour: at / 3600 % 24, minute: at / 60 % 60, second: 0, ..m }.clock(self.cfg.general.clock_24h, false)
    }

    // ---- Controls ------------------------------------------------------

    fn controls(&self, r: RectF, s: &mut Scene, hits: &mut Hits) {
        let t = self.t;
        let gap = 10.0;
        let w = ((r.w - gap) / 2.0).min(300.0);
        let from = s.cmds.len();
        let card = RectF::new(r.x, r.y, w, 66.0);
        self.card(card, s);
        let line = |y: f32| RectF::new(card.x + 14.0, y, card.w - 28.0, 18.0);
        s.text(self.tr.get("ctl.volume"), line(card.y + 10.0), TextStyle::new(12.0, 600), t.dim());
        if let Some(v) = self.model.volume {
            let value = if v.muted { self.tr.get("ctl.muted").into() } else { self.tr.percent(v.level * 100.0) };
            s.text(value, line(card.y + 10.0), TextStyle::new(12.0, 700).right(), t.ink);
            let cy = card.y + 46.0;
            self.icon_button(RectF::new(card.x + 10.0, cy - 13.0, 26.0, 26.0), self.speaker(), 18.0, Action::Mute, s, hits);
            let x = card.x + 52.0;
            self.slider(RectF::new(x, cy - 2.5, card.right() - 22.0 - x, 5.0), if v.muted { 0.0 } else { v.level }, t.accent, Action::Volume, s, hits);
        } else {
            s.text(self.tr.get("ctl.no-device"), line(card.y + 34.0), TextStyle::new(12.5, 500), t.faint());
        }

        self.land(s, from, 0);
        let from = s.cmds.len();
        let card = RectF::new(r.x, card.bottom() + gap, w, r.h - card.h - gap);
        self.card(card, s);
        let now = self.cfg.appearance.theme;
        let solid = t.backdrop == Backdrop::Solid && hdx_core::theme::needs_glass(&self.cfg.appearance);
        let label = self.tr.get(if solid { "ctl.opaque" } else { "ctl.theme" });
        s.text(label, RectF::new(card.x + 14.0, card.y + 10.0, 56.0, 18.0), TextStyle::new(12.0, 600), t.dim());
        s.text(self.tr.get(now.key()), RectF::new(card.x + 70.0, card.y + 10.0, card.w - 84.0, 18.0), TextStyle::new(12.0, 700).right(), t.ink);
        const COLS: usize = 9;
        let step = (card.w - 20.0) / COLS as f32;
        let high = ((card.h - 40.0) / 2.0).min(36.0);
        // Two rows of nine; one's own colours are made in the settings.
        for (i, id) in ThemeId::ALL.into_iter().filter(|id| *id != ThemeId::Custom).enumerate() {
            let cell = RectF::new(card.x + 10.0 + (i % COLS) as f32 * step, card.y + 34.0 + (i / COLS) as f32 * high, step, high);
            let b = cell.centered(26.0_f32.min(step), 26.0);
            self.drop(b, id, id == now, s);
            hits.push(Hit { rect: b, action: Action::Theme(id), slider: false });
        }

        self.land(s, from, 1);
        let x0 = r.x + w + gap;
        let (tw, th) = ((r.right() - x0 - 2.0 * gap) / 3.0, (r.h - gap) / 2.0);
        let quick = |q: Quick| (q.get(self.cfg), Action::Quick(q));
        let tiles = [
            (Icon::Drop, "ctl.blur", quick(Quick::Blur)),
            (Icon::Motion, "ctl.motion", quick(Quick::Motion)),
            (Icon::Pill, "ctl.edge", quick(Quick::EdgeLight)),
            (Icon::Line, "ctl.hover", quick(Quick::OpenOnHover)),
            (Icon::Game, "ctl.gaming", (false, Action::Gaming)),
            (Icon::Settings, "ctl.settings", (false, Action::Settings)),
        ];
        for (i, (icon, name, (on, action))) in tiles.into_iter().enumerate() {
            let cell = RectF::new(x0 + (i % 3) as f32 * (tw + gap), r.y + (i / 3) as f32 * (th + gap), tw, th);
            let tile = RectF { h: th - 21.0, ..cell };
            let from = s.cmds.len();
            let lit = self.ease.to(key(("tile", i)), f32::from(on)).clamp(0.0, 1.0);
            let heat = self.heat(cell);
            let bed = t.card().mix(t.card_hover(), heat).mix(t.accent.mix(t.ink, 0.2 * heat), lit);
            self.pane(tile, self.card_radius(), bed, s);
            s.icon(icon, tile, 22.0 * (1.0 + 0.08 * heat), t.ink.mix(t.on_accent(), lit));
            self.dent(s, from, cell);
            s.text(self.tr.get(name), RectF::new(cell.x - 4.0, tile.bottom() + 4.0, cell.w + 8.0, 16.0), TextStyle::new(11.5, 600).center(), t.dim().mix(t.ink, lit));
            self.land(s, from, 1 + i);
            hits.push(Hit { rect: cell, action, slider: false });
        }
    }

    /// Sections, and below them their pictures: the user's own first.
    fn wallpapers(&self, r: RectF, s: &mut Scene, hits: &mut Hits) {
        let t = self.t;
        let w = &self.model.walls;
        let from = s.cmds.len();
        // The daily switch on the right, the sections as far as they go.
        let daily = self.cfg.wallpapers.daily;
        let names: Vec<&str> = Section::ALL.iter().map(|s| self.tr.get(s.key())).collect();
        // Every section has to be there: narrower chips first, then smaller
        // words, then the daily switch without its word.
        let fits = |pad: f32, size: f32, word: bool| {
            let dw = if word { words_width(self.tr.get("wall.daily"), size) + 34.0 } else { 26.0 };
            let all: f32 = names.iter().map(|n| words_width(n, size) + pad).sum::<f32>() + 5.0 * (names.len() - 1) as f32;
            (all + 6.0 + dw <= r.w).then_some((pad, size, word, dw))
        };
        let (pad, size, word, dw) =
            fits(16.0, 11.0, true).or_else(|| fits(11.0, 11.0, true)).or_else(|| fits(10.0, 10.5, true)).or_else(|| fits(10.0, 10.5, false)).unwrap_or((8.0, 10.0, false, 26.0));
        let label = if word { self.tr.get("wall.daily") } else { "" };
        let d = RectF::new(r.right() - dw, r.y, dw, 22.0);
        let lit = self.ease.to(key("daily"), f32::from(daily)).clamp(0.0, 1.0);
        let heat = self.heat(d);
        s.fill(d, 11.0, t.card().mix(t.card_hover(), heat).mix(t.accent, lit));
        let dot = if word { RectF::new(d.x + 8.0, d.cy() - 5.0, 10.0, 10.0) } else { d.centered(10.0, 10.0) };
        s.stroke(dot, 5.0, 1.4, t.ink.fade(0.6).mix(t.on_accent(), lit));
        if lit > 0.02 {
            s.circle(dot.cx(), dot.cy(), 2.8 * lit, t.on_accent());
        }
        if word {
            s.text(label, RectF::new(d.x + 22.0, d.y, d.w - 26.0, d.h), TextStyle::new(size, 600), t.ink.mix(t.on_accent(), lit));
        }
        self.dent(s, from, d);
        hits.push(Hit { rect: d, action: Action::Quick(Quick::DailyWallpaper), slider: false });
        let mut x = r.x;
        for (sec, name) in Section::ALL.into_iter().zip(names) {
            let start = s.cmds.len();
            let cw = words_width(name, size) + pad;
            let c = RectF::new(x, r.y, cw, 22.0);
            let on = self.ease.to(key(("section", sec.name())), f32::from(sec == w.section)).clamp(0.0, 1.0);
            let heat = self.heat(c);
            s.fill(c, 11.0, t.ink.fade(0.07 + 0.06 * heat).mix(t.ink, on));
            s.text(name, c, TextStyle::new(size, 600).center(), t.ink.fade(0.8).mix(t.tint.alpha(1.0), on));
            self.dent(s, start, c);
            hits.push(Hit { rect: c, action: Action::WallSection(sec), slider: false });
            x = c.right() + 5.0;
        }
        self.land(s, from, 0);

        // Only whole rows are in sight; the next ones come up from under.
        let g = wall_grid(r.w, r.h);
        let (cols, cw, ch, fit, gap) = (g.cols, g.w, g.h, g.fit, WALL_GAP);
        let grid = RectF::new(r.x, r.y + WALL_TOP, r.w, fit as f32 * (ch + gap) - gap);
        let n = w.pictures.len() + 1;
        let rows = n.div_ceil(cols);
        let top = self.typing.top.min(rows.saturating_sub(fit));
        let y0 = grid.y - self.ease.to(key("wall-top"), top as f32) * (ch + gap);
        s.push(grid, 0.0, 1.0);
        let spin = (self.model.now % 1000) as f32 / 1000.0;
        for i in (top * cols).saturating_sub(cols)..n.min((top + fit + 1) * cols) {
            let cell = RectF::new(grid.x + (i % cols) as f32 * (cw + gap), y0 + (i / cols) as f32 * (ch + gap), cw, ch);
            if cell.bottom() < grid.y || cell.y > grid.bottom() {
                continue;
            }
            let (pick, image) = match i {
                0 => (Pick::Yours, w.yours),
                _ => {
                    let p = &w.pictures[i - 1];
                    (Pick::Picture(p.id.clone()), p.image)
                }
            };
            let from = s.cmds.len();
            let heat = self.heat(cell);
            let on = self.ease.to(key(("wall-on", i)), f32::from(pick == w.current)).clamp(0.0, 1.0);
            // The chosen one steps back into its ring. All of it stays within
            // the cell: what is outside is cut off at the grid's edge.
            let pic = cell.inset(4.0 * on);
            let radius = 11.0 - 3.5 * on;
            match image {
                Some(id) => s.image(id, pic, radius),
                None => {
                    s.fill(pic, radius, t.card());
                    s.icon(Icon::Picture, pic, 20.0, t.faint());
                }
            }
            if heat > 0.01 {
                s.fill(pic, radius, Rgba::WHITE.alpha(0.1 * heat));
            }
            // A fine edge, so that dark and light pictures end as clearly.
            s.stroke(pic.inset(0.5), radius - 0.5, 1.0, Rgba::WHITE.alpha((0.14 + 0.3 * heat) * (1.0 - on)));
            if on > 0.01 {
                s.stroke(cell.inset(1.0), 10.0, 2.0, t.accent.fade(on));
            }
            if on > 0.01 {
                // A tick in the corner of the one on the desktop.
                let (cx, cy) = (pic.right() - 12.0, pic.y + 12.0);
                s.circle(cx, cy, 8.0 * on, t.accent);
                s.path(Path::line(&[(cx - 3.4, cy + 0.2), (cx - 0.8, cy + 2.8), (cx + 3.6, cy - 2.6)]), 1.7, t.on_accent().fade(on));
            }
            if w.busy.as_ref() == Some(&pick) {
                let (x, y) = (pic.x + 15.0, pic.y + 15.0);
                s.stroke(cell.inset(1.0), 10.0, 2.0, t.accent);
                s.circle(x, y, 11.0, Rgba::BLACK.alpha(0.68));
                s.path(arc(x, y, 7.0, spin, spin + 0.7), 2.0, Rgba::WHITE);
            }
            if i == 0 {
                let tag = RectF::new(pic.x + 6.0, pic.bottom() - 22.0, words_width(self.tr.get("wall.yours"), 10.5) + 14.0, 16.0);
                s.fill(tag, 8.0, Rgba::BLACK.alpha(0.55));
                s.text(self.tr.get("wall.yours"), tag, TextStyle::new(10.5, 600).center(), Rgba::WHITE);
            }
            self.dent(s, from, cell);
            self.land(s, from, 1 + i % 9);
            hits.push(Hit { rect: tile_hit(cell, grid), action: Action::Wall(i.min(usize::from(u16::MAX)) as u16), slider: false });
        }
        s.pop();
        // What is to be seen of the rest.
        if rows > fit {
            let k = top as f32 / (rows - fit) as f32;
            let bar = (grid.h * fit as f32 / rows as f32).max(18.0);
            s.fill(RectF::new(grid.right() + 4.0, grid.y + (grid.h - bar) * k, 3.0, bar), 1.5, t.ink.fade(0.25));
        }
        let note = if w.pictures.is_empty() && w.looking { Some(self.tr.get("wall.looking")) } else { w.said.map(|k| self.tr.get(k)) };
        if let Some(note) = note {
            let wide = words_width(note, 11.5) + 24.0;
            let p = RectF::new(grid.cx() - wide / 2.0 + cw / 2.0 + gap / 2.0, grid.y + ch / 2.0 - 12.0, wide, 24.0);
            let p = if w.pictures.is_empty() { p } else { RectF::new(r.cx() - wide / 2.0, (grid.bottom() + 2.0).min(r.bottom() - 24.0), wide, 24.0) };
            s.fill(p, 12.0, Rgba::BLACK.alpha(0.55));
            s.text(note, p, TextStyle::new(11.5, 600).center(), Rgba::WHITE);
        }
    }

    /// A theme as a drop of its colours.
    fn drop(&self, b: RectF, id: ThemeId, on: bool, s: &mut Scene) {
        let (cx, cy) = (b.cx(), b.cy());
        let look = resolve(&Appearance { theme: id, custom: self.cfg.appearance.custom.clone(), ..Default::default() }, &Found::default());
        let on = self.ease.to(key(("drop", id.key())), f32::from(on)).clamp(0.0, 1.0);
        let heat = self.heat(b);
        theme_drop(cx, cy, 9.5 * (1.0 + 0.1 * heat - 0.15 * self.sink(b)), &look, s);
        let ring = on.max(heat);
        if ring > 0.0 {
            let d = lerp(19.0, 25.0, ring);
            s.stroke(RectF::new(cx - d / 2.0, cy - d / 2.0, d, d), d / 2.0, 1.8, self.t.faint().mix(self.t.ink, on).fade(ring));
        }
    }
}

/// 1:05, not 01:05.
fn song_time(ms: u64) -> String {
    let t = clock(ms);
    t.strip_prefix('0').map_or_else(|| t.clone(), str::to_owned)
}

/// A theme in miniature: its body with its accent in the middle.
pub fn theme_drop(cx: f32, cy: f32, radius: f32, look: &Theme, s: &mut Scene) {
    let r = RectF::new(cx - radius, cy - radius, 2.0 * radius, 2.0 * radius);
    let solid = look.tint.alpha(1.0);
    let other = look.wash.map_or(solid, |w| w.alpha(1.0));
    if look.expressive {
        // Material's cookie shape, with its container and primary colours.
        s.area(expressive::shape_at(cx, cy, radius * 1.08, 1), solid);
        s.circle(cx, cy, radius * 0.62, look.container);
        s.circle(cx, cy, radius * 0.34, look.accent);
        return;
    }
    s.fill(r, radius, Paint::Linear { from: (r.x, r.y), to: (r.right(), r.bottom()), a: solid, b: other });
    s.stroke(r, radius, 1.0, look.ink.alpha(0.3));
    s.circle(cx, cy, radius * 0.42, look.accent);
}

fn tab_icon(t: Tab) -> Icon {
    match t {
        Tab::Home => Icon::Home,
        Tab::Media => Icon::Media,
        Tab::Calendar => Icon::Calendar,
        Tab::System => Icon::System,
        Tab::Timers => Icon::Timers,
        Tab::Controls => Icon::Controls,
        Tab::Search => Icon::Search,
        Tab::Ai => Icon::Spark,
        Tab::Todo => Icon::Tasks,
        Tab::Notes => Icon::Note,
        Tab::Clipboard => Icon::Clip,
        Tab::Wallpapers => Icon::Picture,
        Tab::Shelf => Icon::Tray,
    }
}
