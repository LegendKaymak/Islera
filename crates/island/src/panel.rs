//! The two panels that open over the end of the dock: the quick settings, and
//! what programs have told with the month under it. As the Start menu they
//! touch no platform: facts come in as a `PanelModel`, wishes go out as
//! `PanelEffect`s.

use std::collections::HashMap;

use hdx_animation::{Eases, Feel, Spring, key};
use hdx_core::calendar::{Moment, day_key, day_short_key, month_grid, month_key};
use hdx_core::config::Config;
use hdx_core::i18n::Tr;
use hdx_core::panel::{Ago, Notice, Switches, ago};
use hdx_core::theme::{Backdrop, DANGER, Theme};
use hdx_core::{RectF, Rgba};
use hdx_renderer::lens::Bead;
use hdx_renderer::{Icon, Scene, TextStyle};

use crate::behaviour::Key;
use crate::dock::tint_of;
use crate::model::{Battery, Logo, Volume};
use crate::motion::{eager, lerp, smooth};
use crate::view::words_width;

/// The body at its largest, in units, and the room around it.
pub const BODY: (f32, f32) = (376.0, 612.0);
const ROOM: f32 = 26.0;
const PAD: f32 = 16.0;
const GAP: f32 = 8.0;
const TILE: f32 = 62.0;
const LEVEL: f32 = 46.0;
const FOOT: f32 = 50.0;
const HEAD: f32 = 44.0;
const ROW: f32 = 48.0;
const MONTH: f32 = 216.0;
const STEP: f32 = 64.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PanelKind {
    #[default]
    Quick,
    Notices,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
enum Page {
    #[default]
    Main,
    Nets,
    Outputs,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PanelModel {
    /// `None` until Windows has answered.
    pub switches: Option<Switches>,
    pub volume: Option<Volume>,
    pub battery: Option<Battery>,
    /// Game mode is on.
    pub game: bool,
    /// `None` until they are read.
    pub notices: Option<Vec<Notice>>,
    /// Windows doesn't let us read them.
    pub denied: bool,
    pub moment: Moment,
    /// Seconds since 1970.
    pub now: i64,
    /// Icons in `Images`, by target.
    pub images: HashMap<String, Logo>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PanelEffect {
    Wifi(bool),
    Bluetooth(bool),
    /// By its profile.
    Connect(String),
    Disconnect,
    Output(String),
    Dark(bool),
    Microphone,
    Game,
    Shot,
    Project,
    Volume(f32),
    Mute,
    Light(f32),
    /// Its program opens, and it goes.
    Take(u32),
    Drop(u32),
    Clear,
    /// One of Windows' own pages.
    Open(&'static str),
    Close,
}

#[derive(Clone, Debug, PartialEq)]
enum Spot {
    Do(PanelEffect),
    Go(Page),
    /// Months away from this one.
    Month(i32),
    Light(RectF),
    Volume(RectF),
}

impl Spot {
    fn slides(&self) -> bool {
        matches!(self, Spot::Light(_) | Spot::Volume(_))
    }
}

pub struct PanelFrame {
    pub scene: Scene,
    pub canvas: (f32, f32),
    pub body: RectF,
    pub radius: f32,
    pub beads: Vec<Bead>,
    /// As in `DockFrame`.
    pub pane: usize,
}

pub struct Panel {
    kind: PanelKind,
    page: Page,
    ease: Eases,
    down_to: f32,
    most: f32,
    pointer: Option<(f32, f32)>,
    pressed: Option<Spot>,
    hits: Vec<(RectF, Spot)>,
    /// The one the keys have chosen, among the hits.
    pick: Option<usize>,
    month: i32,
    come: Spring,
    high: Spring,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            kind: PanelKind::Quick,
            page: Page::Main,
            ease: Eases::default(),
            down_to: 0.0,
            most: 0.0,
            pointer: None,
            pressed: None,
            hits: Vec::new(),
            pick: None,
            month: 0,
            come: Spring::at(1.0),
            high: Spring::at(0.0),
        }
    }
}

/// One of the tiles.
struct Tile {
    icon: Icon,
    name: &'static str,
    says: String,
    on: bool,
    does: Spot,
    /// A second place on it that leads further.
    more: Option<Spot>,
}

/// How many lines `text` takes, up to `most`.
fn lines(text: &str, room: f32, size: f32, most: usize) -> usize {
    let one = |l: &str| ((words_width(l, size) * 0.98 / room).ceil() as usize).max(1);
    if text.is_empty() { 0 } else { text.lines().map(one).sum::<usize>().min(most) }
}

fn high_of(n: &Notice, w: f32) -> f32 {
    let title = if n.title.is_empty() { 0.0 } else { 19.0 };
    12.0 + 18.0 + 4.0 + title + 16.0 * lines(&n.body, w - 28.0, 12.0, 3) as f32 + 12.0
}

impl Panel {
    pub fn canvas() -> (f32, f32) {
        (BODY.0 + 2.0 * ROOM, BODY.1 + 2.0 * ROOM)
    }

    pub fn kind(&self) -> PanelKind {
        self.kind
    }

    pub fn open(&mut self, kind: PanelKind) {
        *self = Self { ease: std::mem::take(&mut self.ease), kind, come: Spring::at(0.0), ..Default::default() };
        self.come.target = 1.0;
    }

    fn wants(&self, m: &PanelModel) -> f32 {
        match (self.kind, self.page) {
            (PanelKind::Notices, _) => BODY.1,
            (_, Page::Main) => {
                let light = m.switches.as_ref().is_some_and(|s| s.light.is_some());
                PAD + 3.0 * TILE + 2.0 * GAP + 10.0 + LEVEL * if light { 2.0 } else { 1.0 } + 6.0 + FOOT
            }
            (_, Page::Nets) => 460.0,
            (_, Page::Outputs) => {
                let n = m.switches.as_ref().map_or(1, |s| s.outputs.len().max(1));
                (HEAD + PAD + n as f32 * ROW + 8.0 + FOOT).min(460.0)
            }
        }
    }

    /// The body when it has come to rest, for what takes the pointer.
    pub fn rests(&self, m: &PanelModel) -> RectF {
        let h = self.wants(m);
        RectF::new(ROOM, ROOM + BODY.1 - h, BODY.0, h)
    }

    pub fn step(&mut self, dt: f32, cfg: &Config, moving: bool, m: &PanelModel) -> bool {
        let on = moving && cfg.motion.enabled;
        self.high.target = self.wants(m);
        if !on {
            self.come.jump(1.0);
        }
        if !on || self.high.value == 0.0 {
            self.high.jump(self.wants(m));
        }
        let feel = Feel::new(cfg.motion.speed * 1.1, cfg.motion.bounce * 0.7);
        let mut busy = self.come.run(dt, feel, 0.003);
        busy |= self.high.run(dt, Feel::new(cfg.motion.speed * 1.2, cfg.motion.bounce * 0.4), 0.2);
        busy | self.ease.step(dt, Feel::new(cfg.motion.speed * 1.3, 0.0), on)
    }

    pub fn restless(&self) -> bool {
        self.ease.restless()
    }

    fn over(&self, r: &RectF) -> bool {
        self.pointer.is_some_and(|(x, y)| r.contains(x, y))
    }

    fn hit(&mut self, r: RectF, s: Spot) {
        self.hits.push((r, s));
    }

    pub fn frame(&mut self, m: &PanelModel, cfg: &Config, t: &Theme, tr: Tr) -> PanelFrame {
        let canvas = Self::canvas();
        let all = if self.high.value > 0.0 { self.high.value } else { self.wants(m) }.min(BODY.1);
        let body = RectF::new(ROOM, ROOM + BODY.1 - all, BODY.0, all);
        let k = self.come.value.max(0.0);
        let (w, h) = (body.w * lerp(0.8, 1.0, k), body.h * lerp(0.4, 1.0, k));
        let pane = RectF::new(body.cx() - w / 2.0, body.bottom() - h, w, h);
        let liquid = t.backdrop == Backdrop::Liquid;
        let radius = if liquid { t.radius.max(24.0) } else { t.radius.clamp(8.0, 32.0) };
        let (mut s, mut top, mut beads) = (Scene::default(), Scene::default(), Vec::new());
        s.body(pane, radius, t, 20.0);
        if liquid {
            s.fill(pane, radius, t.tint.alpha(if t.is_light() { 0.34 } else { 0.3 }));
        }
        self.hits.clear();
        let come = k.clamp(0.0, 1.0);
        s.push(pane, radius, come);
        top.push(pane, radius, come);
        let rise = (1.0 - come) * 18.0;
        let at = body.offset(0.0, rise);
        match (self.kind, self.page) {
            (PanelKind::Notices, _) => self.notices(at, m, cfg, t, tr, &mut top),
            (_, Page::Main) => self.main(at, pane, m, t, tr, &mut s, &mut top, &mut beads),
            (_, Page::Nets) => self.nets(at, m, t, tr, &mut top),
            (_, Page::Outputs) => self.outputs(at, m, t, tr, &mut top),
        }
        if let Some((r, _)) = self.pick.and_then(|i| self.hits.get(i)) {
            top.stroke(r.inset(-1.5), (r.h / 2.0).min(18.0), 1.5, t.accent.alpha(0.9));
        }
        s.pop();
        top.pop();
        if pane != body {
            beads.retain(|b: &Bead| b.rect.x > 0.0 && b.rect.y > 0.0 && b.rect.right() < pane.w && b.rect.bottom() < pane.h);
        }
        let on = s.cmds.len();
        s.cmds.append(&mut top.cmds);
        PanelFrame { scene: s, canvas, body: pane, radius, beads, pane: on }
    }

    // ---- The quick settings ----------------------------------------------

    fn tiles(m: &PanelModel, tr: Tr) -> [Tile; 8] {
        let s = m.switches.clone().unwrap_or_default();
        let state = |v: Option<bool>| tr.get(if m.switches.is_none() { "qs.wait" } else { v.map_or("qs.none", |on| if on { "qs.on" } else { "qs.off" }) }).to_string();
        let open = |uri| Spot::Do(PanelEffect::Open(uri));
        let wifi = s.wifi == Some(true);
        [
            Tile {
                icon: if s.wifi == Some(false) { Icon::Offline } else { Icon::Wifi },
                name: "qs.wifi",
                says: if wifi && !s.net.is_empty() { s.net } else { state(s.wifi) },
                on: wifi,
                does: s.wifi.map_or_else(|| open("ms-settings:network"), |on| Spot::Do(PanelEffect::Wifi(!on))),
                more: Some(if s.wifi.is_some() { Spot::Go(Page::Nets) } else { open("ms-settings:network") }),
            },
            Tile {
                icon: Icon::Bluetooth,
                name: "qs.bluetooth",
                says: state(s.bluetooth),
                on: s.bluetooth == Some(true),
                does: s.bluetooth.map_or_else(|| open("ms-settings:bluetooth"), |on| Spot::Do(PanelEffect::Bluetooth(!on))),
                more: Some(open("ms-settings:bluetooth")),
            },
            Tile { icon: Icon::Moon, name: "qs.dark", says: String::new(), on: s.dark, does: Spot::Do(PanelEffect::Dark(!s.dark)), more: None },
            Tile {
                icon: Icon::Microphone,
                name: "qs.mic",
                says: String::new(),
                on: s.hears == Some(true),
                does: if s.hears.is_some() { Spot::Do(PanelEffect::Microphone) } else { open("ms-settings:sound") },
                more: None,
            },
            Tile { icon: Icon::Game, name: "qs.game", says: String::new(), on: m.game, does: Spot::Do(PanelEffect::Game), more: None },
            Tile { icon: Icon::Crop, name: "qs.shot", says: String::new(), on: false, does: Spot::Do(PanelEffect::Shot), more: None },
            Tile { icon: Icon::Desktop, name: "qs.project", says: String::new(), on: false, does: Spot::Do(PanelEffect::Project), more: None },
            Tile { icon: Icon::Sun, name: "qs.night", says: String::new(), on: false, does: open("ms-settings:nightlight"), more: None },
        ]
    }

    #[allow(clippy::too_many_arguments)]
    fn main(&mut self, body: RectF, pane: RectF, m: &PanelModel, t: &Theme, tr: Tr, s: &mut Scene, top: &mut Scene, beads: &mut Vec<Bead>) {
        let liquid = t.backdrop == Backdrop::Liquid;
        let full = body.w - 2.0 * PAD;
        for (i, tile) in Self::tiles(m, tr).into_iter().enumerate() {
            let wide = i < 2;
            let (n, col, row) = if wide { (2.0, i, 0) } else { (3.0, (i - 2) % 3, 1 + (i - 2) / 3) };
            let w = (full - GAP * (n - 1.0)) / n;
            let r = RectF::new(body.x + PAD + col as f32 * (w + GAP), body.y + PAD + row as f32 * (TILE + GAP), w, TILE);
            let arrow = RectF::new(r.right() - 34.0, r.y + 4.0, 30.0, r.h - 8.0);
            let on_arrow = tile.more.is_some() && self.over(&arrow);
            let heat = self.ease.glow(key(("qs-heat", i)), self.over(&r) && !on_arrow).clamp(0.0, 1.0);
            let on = self.ease.glow(key(("qs-on", i)), tile.on).clamp(0.0, 1.0);
            let sink = self.ease.glow(key(("qs-sink", i)), self.pressed.as_ref() == Some(&tile.does) && self.over(&r)).clamp(0.0, 1.0);
            // What is on squares up, as elsewhere in this program.
            let round = lerp(TILE / 2.0, 18.0, if t.expressive { on } else { 1.0 }).min(if t.expressive { 31.0 } else { radius_of(t) });
            let off = if liquid { t.ink.fade(0.07 + 0.07 * heat) } else { t.container.alpha(0.22).mix(t.container, 0.42 * heat) };
            let (sf, tf) = (s.cmds.len(), top.cmds.len());
            s.fill(r, round, off.mix(t.accent.mix(t.ink, 0.14 * heat), on));
            if liquid {
                beads.push(Bead { rect: r.offset(-pane.x, -pane.y), radius: round });
            }
            let ink = t.ink.mix(t.on_accent(), on);
            if wide {
                eager(tile.icon, RectF::new(r.x + 12.0, r.y, 26.0, r.h), 21.0, ink, heat, top);
                let words = RectF::new(r.x + 46.0, r.cy() - 17.0, r.w - 46.0 - 34.0, 17.0);
                top.text(tr.get(tile.name), words, TextStyle::new(13.0, 650), ink);
                top.text(tile.says, words.offset(0.0, 17.0), TextStyle::new(11.0, 500), ink.fade(0.94));
            } else {
                eager(tile.icon, RectF::new(r.x, r.y + 8.0, r.w, 26.0), 20.0, ink, heat, top);
                top.text(tr.get(tile.name), RectF::new(r.x + 4.0, r.bottom() - 23.0, r.w - 8.0, 16.0), TextStyle::new(11.0, 600).center(), ink);
            }
            self.hit(r, tile.does);
            if let Some(more) = tile.more {
                let h = self.ease.glow(key(("qs-more", i)), on_arrow).clamp(0.0, 1.0);
                if h > 0.01 {
                    top.fill(arrow, 15.0, ink.fade(0.16 * h));
                }
                eager(Icon::Right, arrow, 13.0, ink.fade(0.85), h, top);
                self.hit(arrow, more);
            }
            for (scene, from) in [(&mut *s, sf), (&mut *top, tf)] {
                scene.zoom(from, 1.0 - 0.04 * sink, r.cx(), r.cy());
            }
        }

        let mut y = body.y + PAD + 3.0 * TILE + 2.0 * GAP + 10.0;
        let row = |y: f32| RectF::new(body.x + PAD, y, full, LEVEL);
        if let Some(light) = m.switches.as_ref().and_then(|s| s.light) {
            let r = row(y);
            top.icon(Icon::Sun, RectF::new(r.x, r.y, 34.0, r.h), 19.0, t.ink);
            self.level("light", RectF::new(r.x + 42.0, r.cy() - 15.0, r.w - 42.0, 30.0), light, t, top, Spot::Light);
            y += LEVEL;
        }
        let r = row(y);
        if let Some(Volume { level, muted }) = m.volume {
            let loud = if muted || level <= 0.0 {
                Icon::Mute
            } else if level < 0.5 {
                Icon::SpeakerLow
            } else {
                Icon::Speaker
            };
            self.button("mute", RectF::new(r.x, r.cy() - 17.0, 34.0, 34.0), loud, t, top, Spot::Do(PanelEffect::Mute));
            self.level("volume", RectF::new(r.x + 42.0, r.cy() - 15.0, r.w - 42.0 - 40.0, 30.0), if muted { 0.0 } else { level }, t, top, Spot::Volume);
            self.button("outputs", RectF::new(r.right() - 32.0, r.cy() - 17.0, 34.0, 34.0), Icon::Right, t, top, Spot::Go(Page::Outputs));
        } else {
            self.wide_button(r.inset(4.0), tr.get("qs.sound-settings"), t, top, PanelEffect::Open("ms-settings:sound"));
        }

        let foot = self.foot(body, t, top);
        if let Some(b) = m.battery {
            let words = format!("{}{}", tr.percent(f32::from(b.percent)), if b.plugged { format!(" · {}", tr.get("qs.charging")) } else { String::new() });
            top.icon(Icon::Bolt, RectF::new(foot.x, foot.y, 20.0, foot.h), 14.0, if b.plugged { t.accent } else { t.dim() });
            top.text(words, RectF::new(foot.x + 24.0, foot.y, 200.0, foot.h), TextStyle::new(12.5, 600), t.dim());
        }
        self.button("all", RectF::new(foot.right() - 34.0, foot.cy() - 17.0, 34.0, 34.0), Icon::Settings, t, top, Spot::Do(PanelEffect::Open("ms-settings:")));
    }

    /// The line at the bottom, and the room under it.
    fn foot(&self, body: RectF, t: &Theme, s: &mut Scene) -> RectF {
        let foot = RectF::new(body.x + PAD + 2.0, body.bottom() - FOOT, body.w - 2.0 * PAD - 4.0, FOOT);
        s.fill(RectF::new(foot.x, foot.y, foot.w, 1.0), 0.5, t.ink.fade(0.12));
        foot
    }

    fn button(&mut self, name: &'static str, r: RectF, icon: Icon, t: &Theme, s: &mut Scene, does: Spot) {
        let heat = self.ease.glow(key(("panel-button", name)), self.over(&r)).clamp(0.0, 1.0);
        if heat > 0.01 {
            s.fill(r, r.h / 2.0, t.ink.fade(0.12 * heat));
        }
        eager(icon, r, 17.0, t.ink.fade(lerp(0.8, 1.0, heat)), heat, s);
        self.hit(r, does);
    }

    /// The thick slider of the island: what is there, a grip, what is left.
    fn level(&mut self, name: &'static str, r: RectF, v: f32, t: &Theme, s: &mut Scene, spot: fn(RectF) -> Spot) {
        let held = self.pressed.as_ref().is_some_and(|p| *p == spot(r));
        let v = v.clamp(0.0, 1.0);
        let v = if held { v } else { self.ease.to(key(("panel-level", name)), v) }.clamp(0.0, 1.0);
        let heat = self.ease.glow(key(("panel-level-heat", name)), held || self.over(&r)).clamp(0.0, 1.0);
        let (high, grip) = (lerp(14.0, 17.0, heat), lerp(4.0, 2.5, f32::from(held)));
        let x = r.x + 3.0 + (r.w - 6.0) * v;
        let bar = |a: f32, b: f32| RectF::new(a, r.cy() - high / 2.0, (b - a).max(0.0), high);
        let (left, right) = (bar(r.x, x - grip / 2.0 - 4.0), bar(x + grip / 2.0 + 4.0, r.right()));
        if right.w > 2.0 {
            s.fill(right, (high / 2.0).min(right.w / 2.0), t.ink.fade(0.16));
        }
        if left.w > 2.0 {
            s.fill(left, (high / 2.0).min(left.w / 2.0), t.accent);
        }
        s.fill(RectF::new(x - grip / 2.0, r.cy() - 14.0, grip, 28.0), grip / 2.0, t.accent);
        self.hit(r, spot(r));
    }

    // ---- Lists -------------------------------------------------------------

    /// The name of a page with the way back; where its list goes.
    fn head(&mut self, body: RectF, words: &str, t: &Theme, s: &mut Scene) -> RectF {
        self.button("back", RectF::new(body.x + 10.0, body.y + 8.0, 34.0, 34.0), Icon::Left, t, s, Spot::Go(Page::Main));
        s.text(words, RectF::new(body.x + 50.0, body.y + 8.0, body.w - 70.0, 34.0), TextStyle::new(15.0, 700), t.ink);
        RectF::new(body.x + PAD - 4.0, body.y + HEAD + 4.0, body.w - 2.0 * PAD + 8.0, body.h - HEAD - 4.0 - FOOT)
    }

    /// How far down a list of this height is, of which `room` can be seen.
    fn down(&mut self, room: RectF, high: f32, body: RectF, t: &Theme, s: &mut Scene) -> f32 {
        self.most = (high - room.h).max(0.0);
        self.down_to = self.down_to.clamp(0.0, self.most);
        let down = self.ease.to(key(("panel-down", self.kind, self.page)), self.down_to).clamp(0.0, self.most);
        if self.most > 0.0 {
            let h = (room.h * room.h / high).max(28.0);
            s.fill(RectF::new(body.right() - 8.0, room.y + (room.h - h) * down / self.most, 3.5, h), 1.75, t.ink.fade(0.28));
        }
        down
    }

    #[allow(clippy::too_many_arguments)]
    fn row(&mut self, i: usize, r: RectF, room: RectF, t: &Theme, on: bool, s: &mut Scene, does: Spot) {
        let y = r.y.max(room.y);
        let seen = RectF { y, h: (r.bottom().min(room.bottom()) - y).max(0.0), ..r };
        let heat = self.ease.glow(key(("panel-row", self.page, i)), self.over(&seen)).clamp(0.0, 1.0);
        let lit = if on { t.accent.alpha(0.2 + 0.08 * heat) } else { t.ink.fade(0.1 * heat) };
        s.fill(r.inset(2.0), 14.0, lit);
        if seen.h > 4.0 {
            self.hit(seen, does);
        }
    }

    fn nothing(&mut self, room: RectF, icon: Icon, words: &str, t: &Theme, s: &mut Scene) {
        s.icon(icon, RectF::new(room.x, room.cy() - 48.0, room.w, 34.0), 30.0, t.ink.fade(0.4));
        s.text(words, RectF::new(room.x + 20.0, room.cy() - 4.0, room.w - 40.0, 40.0), TextStyle::new(13.0, 500).center().wrapped(), t.dim());
    }

    fn wide_button(&mut self, r: RectF, words: &str, t: &Theme, s: &mut Scene, does: PanelEffect) {
        let heat = self.ease.glow(key(("panel-wide", words)), self.over(&r)).clamp(0.0, 1.0);
        s.fill(r, r.h / 2.0, t.container.mix(t.accent, 0.2 * heat));
        s.text(words, r, TextStyle::new(12.5, 600).center(), t.on_container);
        self.hit(r, Spot::Do(does));
    }

    fn nets(&mut self, body: RectF, m: &PanelModel, t: &Theme, tr: Tr, s: &mut Scene) {
        let room = self.head(body, tr.get("qs.wifi"), t, s);
        let state = m.switches.clone().unwrap_or_default();
        let foot = self.foot(body, t, s);
        self.wide_button(RectF::new(foot.x, foot.cy() - 16.0, foot.w, 32.0), tr.get("qs.net-settings"), t, s, PanelEffect::Open("ms-settings:network-wifi"));
        if state.wifi != Some(true) {
            return self.nothing(room, Icon::Offline, tr.get("qs.wifi-off"), t, s);
        }
        let Some(nets) = state.nets else {
            self.nothing(RectF { h: room.h - 50.0, ..room }, Icon::Place, tr.get("qs.net-denied"), t, s);
            let r = RectF::new(room.cx() - 80.0, room.cy() + 24.0, 160.0, 32.0);
            return self.wide_button(r, tr.get("pn.allow"), t, s, PanelEffect::Open("ms-settings:privacy-location"));
        };
        if nets.is_empty() {
            return self.nothing(room, Icon::Wifi, tr.get("qs.net-none"), t, s);
        }
        s.push(room, 0.0, 1.0);
        let down = self.down(room, nets.len() as f32 * ROW, body, t, s);
        for (i, n) in nets.iter().enumerate() {
            let r = RectF::new(room.x, room.y + i as f32 * ROW - down, room.w, ROW);
            if r.bottom() < room.y || r.y > room.bottom() {
                continue;
            }
            let does = if n.on {
                PanelEffect::Disconnect
            } else if n.profile.is_empty() {
                // Windows itself asks for its password.
                PanelEffect::Open("ms-availablenetworks:")
            } else {
                PanelEffect::Connect(n.profile.clone())
            };
            self.row(i, r, room, t, n.on, s, Spot::Do(does));
            s.icon(Icon::Wifi, RectF::new(r.x + 12.0, r.y, 24.0, r.h), 19.0, t.ink.fade(0.35 + 0.65 * f32::from(n.bars) / 4.0));
            let says = tr.get(if n.on {
                "qs.net-on"
            } else if !n.profile.is_empty() {
                "qs.net-known"
            } else if n.locked {
                "qs.net-locked"
            } else {
                "qs.net-open"
            });
            let words = RectF::new(r.x + 46.0, r.cy() - 17.0, r.w - 86.0, 18.0);
            s.text(n.name.clone(), words, TextStyle::new(13.0, 600), t.ink);
            s.text(says, words.offset(0.0, 17.0), TextStyle::new(11.0, 500), t.dim());
            let sign = RectF::new(r.right() - 36.0, r.y, 24.0, r.h);
            if n.on {
                s.icon(Icon::Check, sign, 16.0, t.accent);
            } else if n.locked {
                s.icon(Icon::Lock, sign, 14.0, t.faint());
            }
        }
        s.pop();
    }

    fn outputs(&mut self, body: RectF, m: &PanelModel, t: &Theme, tr: Tr, s: &mut Scene) {
        let room = self.head(body, tr.get("qs.outputs"), t, s);
        let foot = self.foot(body, t, s);
        self.wide_button(RectF::new(foot.x, foot.cy() - 16.0, foot.w, 32.0), tr.get("menu.sound"), t, s, PanelEffect::Open("ms-settings:sound"));
        let list = m.switches.as_ref().map(|s| s.outputs.clone()).unwrap_or_default();
        if list.is_empty() {
            return self.nothing(room, Icon::Mute, tr.get("qs.none"), t, s);
        }
        s.push(room, 0.0, 1.0);
        let down = self.down(room, list.len() as f32 * ROW, body, t, s);
        for (i, o) in list.iter().enumerate() {
            let r = RectF::new(room.x, room.y + i as f32 * ROW - down, room.w, ROW);
            if r.bottom() < room.y || r.y > room.bottom() {
                continue;
            }
            self.row(i, r, room, t, o.on, s, Spot::Do(PanelEffect::Output(o.id.clone())));
            s.icon(Icon::Speaker, RectF::new(r.x + 12.0, r.y, 24.0, r.h), 18.0, t.ink);
            s.text(o.name.clone(), RectF::new(r.x + 46.0, r.y, r.w - 86.0, r.h), TextStyle::new(13.0, 600), t.ink);
            if o.on {
                s.icon(Icon::Check, RectF::new(r.right() - 36.0, r.y, 24.0, r.h), 16.0, t.accent);
            }
        }
        s.pop();
    }

    // ---- What programs have told -------------------------------------------

    fn notices(&mut self, body: RectF, m: &PanelModel, cfg: &Config, t: &Theme, tr: Tr, s: &mut Scene) {
        let head = RectF::new(body.x + PAD + 4.0, body.y + 10.0, body.w - 2.0 * PAD, 32.0);
        s.text(tr.get("pn.title"), head, TextStyle::new(16.0, 700), t.ink);
        let list = m.notices.clone().unwrap_or_default();
        if !list.is_empty() {
            let words = tr.get("pn.clear");
            let w = words_width(words, 12.0) + 26.0;
            self.wide_button(RectF::new(body.right() - PAD - w, head.y + 2.0, w, 28.0), words, t, s, PanelEffect::Clear);
        }
        let room = RectF::new(body.x + PAD - 4.0, body.y + 48.0, body.w - 2.0 * PAD + 8.0, body.h - 48.0 - MONTH - 8.0);
        if m.denied {
            self.nothing(RectF { h: room.h - 50.0, ..room }, Icon::Bell, tr.get("pn.denied"), t, s);
            let r = RectF::new(room.cx() - 80.0, room.cy() + 24.0, 160.0, 32.0);
            self.wide_button(r, tr.get("pn.allow"), t, s, PanelEffect::Open("ms-settings:privacy-notifications"));
        } else if list.is_empty() {
            self.nothing(room, Icon::Bell, tr.get(if m.notices.is_some() { "pn.none" } else { "qs.wait" }), t, s);
        } else {
            self.told(&list, room, body, m, cfg, t, tr, s);
        }
        self.calendar(RectF::new(body.x + PAD, body.bottom() - MONTH, body.w - 2.0 * PAD, MONTH), m, t, tr, s);
    }

    #[allow(clippy::too_many_arguments)]
    fn told(&mut self, list: &[Notice], room: RectF, body: RectF, m: &PanelModel, cfg: &Config, t: &Theme, tr: Tr, s: &mut Scene) {
        let highs: Vec<f32> = list.iter().map(|n| high_of(n, room.w)).collect();
        s.push(room, 0.0, 1.0);
        let down = self.down(room, highs.iter().map(|h| h + 6.0).sum::<f32>() - 6.0, body, t, s);
        let since_midnight = i64::from(m.moment.hour) * 3600 + i64::from(m.moment.minute) * 60 + i64::from(m.moment.second);
        let mut y = room.y - down;
        for (n, h) in list.iter().zip(highs) {
            // The others move up when one goes.
            let r = RectF::new(room.x, room.y + self.ease.to(key(("notice-at", n.id)), y + down - room.y) - down, room.w, h);
            y += h + 6.0;
            if r.bottom() < room.y || r.y > room.bottom() {
                continue;
            }
            let there = smooth(self.ease.from(key(("notice", n.id)), 0.0, 1.0).clamp(0.0, 1.0));
            let from = s.cmds.len();
            let top = r.y.max(room.y);
            let seen = RectF { y: top, h: (r.bottom().min(room.bottom()) - top).max(0.0), ..r };
            let heat = self.ease.glow(key(("notice-heat", n.id)), self.over(&seen)).clamp(0.0, 1.0);
            let bed = if t.expressive { t.container.alpha(0.5 + 0.4 * heat) } else { t.ink.fade(0.07 + 0.06 * heat) };
            s.fill(r, 16.0, bed.fade(there));
            self.hit(seen, Spot::Do(PanelEffect::Take(n.id)));
            let sign = RectF::new(r.x + 14.0, r.y + 12.0, 18.0, 18.0);
            match m.images.get(&n.target) {
                Some(l) => s.image(l.id, sign, if l.full { 4.5 } else { 0.0 }),
                None => {
                    let first: String = n.app.chars().next().into_iter().flat_map(char::to_uppercase).collect();
                    s.fill(sign, 5.0, tint_of(&n.app));
                    s.text(first, sign, TextStyle::new(10.0, 700).center(), Rgba::WHITE);
                }
            }
            let line = RectF::new(sign.right() + 8.0, sign.y, r.w - 130.0, 18.0);
            s.text(n.app.clone(), line, TextStyle::new(11.5, 600), t.dim());
            let when = match ago(n.at, m.now, since_midnight) {
                Ago::Now => tr.get("pn.now").to_string(),
                Ago::Minutes(k) => tr.get("pn.minutes").replace("{n}", &k.to_string()),
                a => {
                    // The clock then: this one, turned back.
                    let left = (since_midnight - (m.now - n.at)).rem_euclid(86_400);
                    let then = Moment { hour: (left / 3600) as u32, minute: (left / 60 % 60) as u32, second: 0, ..m.moment };
                    if a == Ago::Today { then.clock(cfg.general.clock_24h, false) } else { tr.get("pn.earlier").to_string() }
                }
            };
            let x = RectF::new(r.right() - 32.0, r.y + 9.0, 24.0, 24.0);
            s.text(when, RectF::new(r.right() - 110.0, sign.y, 98.0, 18.0), TextStyle::new(11.0, 500).right(), t.dim().fade(1.0 - heat));
            let mut y = sign.bottom() + 4.0;
            if !n.title.is_empty() {
                s.text(n.title.clone(), RectF::new(r.x + 14.0, y, r.w - 28.0, 18.0), TextStyle::new(13.0, 650), t.ink);
                y += 19.0;
            }
            let rows = lines(&n.body, r.w - 28.0, 12.0, 3);
            if rows > 0 {
                s.text(n.body.clone(), RectF::new(r.x + 14.0, y, r.w - 28.0, rows as f32 * 16.0 + 2.0), TextStyle::new(12.0, 450).wrapped(), t.ink.fade(0.85));
            }
            if heat > 0.02 {
                let hot = self.ease.glow(key(("notice-x", n.id)), self.over(&x)).clamp(0.0, 1.0);
                s.fill(x, 12.0, t.ink.fade(0.1 * heat).mix(DANGER, hot));
                s.icon(Icon::Close, x, 11.0, t.ink.mix(Rgba::WHITE, hot).fade(heat));
            }
            if x.y >= room.y && x.bottom() <= room.bottom() {
                self.hit(x, Spot::Do(PanelEffect::Drop(n.id)));
            }
            s.zoom(from, lerp(0.94, 1.0, there), r.cx(), r.cy());
        }
        s.pop();
    }

    fn calendar(&mut self, r: RectF, m: &PanelModel, t: &Theme, tr: Tr, s: &mut Scene) {
        let today = m.moment.date;
        let (year, month) = today.month_away(self.month);
        s.fill(RectF::new(r.x, r.y, r.w, 1.0), 0.5, t.ink.fade(0.12));
        let name = if self.month == 0 {
            let (d, mo) = (tr.get(day_key(today.weekday())), tr.get(month_key(month)));
            if tr.is_turkish() { format!("{} {mo} {year}, {d}", today.day) } else { format!("{d}, {mo} {}, {year}", today.day) }
        } else {
            format!("{} {year}", tr.get(month_key(month)))
        };
        s.text(name, RectF::new(r.x + 4.0, r.y + 7.0, r.w - 80.0, 30.0), TextStyle::new(13.5, 700), t.ink);
        self.button("month-before", RectF::new(r.right() - 64.0, r.y + 7.0, 30.0, 30.0), Icon::Left, t, s, Spot::Month(self.month - 1));
        self.button("month-after", RectF::new(r.right() - 32.0, r.y + 7.0, 30.0, 30.0), Icon::Right, t, s, Spot::Month(self.month + 1));
        let w = r.w / 7.0;
        for i in 0..7 {
            let at = RectF::new(r.x + i as f32 * w, r.y + 40.0, w, 18.0);
            s.text(tr.get(day_short_key(i)), at, TextStyle::new(10.5, 600).center(), if i >= 5 { t.accent } else { t.dim() });
        }
        for (row, week) in month_grid(year, month).into_iter().enumerate() {
            for (i, day) in week.into_iter().enumerate() {
                let Some(day) = day else { continue };
                let at = RectF::new(r.x + i as f32 * w, r.y + 60.0 + row as f32 * 24.5, w, 24.5);
                let now = self.month == 0 && day == today.day;
                if now {
                    s.circle(at.cx(), at.cy(), 11.8, t.accent);
                }
                let ink = if now { t.on_accent() } else { t.ink };
                s.text(day.to_string(), at, TextStyle::new(12.0, if now { 700 } else { 500 }).center(), ink);
            }
        }
    }

    // ---- The pointer and the keys ---------------------------------------

    fn spot(&self, x: f32, y: f32) -> Option<Spot> {
        self.hits.iter().rev().find(|(r, _)| r.contains(x, y)).map(|(_, s)| s.clone())
    }

    fn slide(spot: &Spot, x: f32) -> Option<PanelEffect> {
        let part = |r: &RectF| ((x - r.x - 3.0) / (r.w - 6.0)).clamp(0.0, 1.0);
        match spot {
            Spot::Light(r) => Some(PanelEffect::Light(part(r))),
            Spot::Volume(r) => Some(PanelEffect::Volume(part(r))),
            _ => None,
        }
    }

    pub fn pointer_moved(&mut self, x: f32, y: f32) -> Option<PanelEffect> {
        self.pointer = Some((x, y));
        self.pick = None;
        self.pressed.as_ref().and_then(|p| Self::slide(p, x))
    }

    pub fn pointer_left(&mut self) {
        self.pointer = None;
        self.pressed = None;
    }

    pub fn over_button(&self) -> bool {
        self.pointer.and_then(|(x, y)| self.spot(x, y)).is_some()
    }

    pub fn press(&mut self, x: f32, y: f32) -> Option<PanelEffect> {
        self.pressed = self.spot(x, y);
        self.pressed.as_ref().and_then(|p| Self::slide(p, x))
    }

    pub fn release(&mut self, x: f32, y: f32) -> Option<PanelEffect> {
        let spot = self.pressed.take()?;
        (!spot.slides() && self.spot(x, y).as_ref() == Some(&spot)).then_some(spot).and_then(|s| self.take(s))
    }

    fn take(&mut self, s: Spot) -> Option<PanelEffect> {
        match s {
            Spot::Do(e) => return Some(e),
            Spot::Go(p) => (self.page, self.down_to, self.pick) = (p, 0.0, None),
            Spot::Month(n) => self.month = n,
            Spot::Light(_) | Spot::Volume(_) => {}
        }
        None
    }

    /// Over the sound's line it turns that; elsewhere it goes down the list.
    pub fn wheel(&mut self, up: bool, m: &PanelModel) -> Option<PanelEffect> {
        let by = if up { 0.02 } else { -0.02 };
        match self.pointer.and_then(|(x, y)| self.spot(x, y)) {
            Some(Spot::Volume(_)) => return m.volume.map(|v| PanelEffect::Volume((v.level + by).clamp(0.0, 1.0))),
            Some(Spot::Light(_)) => return m.switches.as_ref()?.light.map(|l| PanelEffect::Light((l + 2.0 * by).clamp(0.0, 1.0))),
            _ => self.down_to = (self.down_to + if up { -STEP } else { STEP }).clamp(0.0, self.most),
        }
        None
    }

    pub fn key(&mut self, k: Key, m: &PanelModel) -> Option<PanelEffect> {
        let n = self.hits.len();
        let picked = self.pick.and_then(|i| self.hits.get(i)).map(|(_, s)| s.clone());
        match k {
            Key::Escape if self.page != Page::Main => (self.page, self.down_to, self.pick) = (Page::Main, 0.0, None),
            Key::Escape => return Some(PanelEffect::Close),
            Key::Left | Key::Right if picked.as_ref().is_some_and(Spot::slides) => {
                let by = if k == Key::Right { 0.05 } else { -0.05 };
                return match picked? {
                    Spot::Volume(_) => m.volume.map(|v| PanelEffect::Volume((v.level + by).clamp(0.0, 1.0))),
                    _ => m.switches.as_ref()?.light.map(|l| PanelEffect::Light((l + by).clamp(0.0, 1.0))),
                };
            }
            Key::Next | Key::Right | Key::Down if n > 0 => self.pick = Some(self.pick.map_or(0, |i| (i + 1) % n)),
            Key::Previous | Key::Left | Key::Up if n > 0 => self.pick = Some(self.pick.map_or(n - 1, |i| (i + n - 1) % n)),
            Key::Enter | Key::Space => return picked.and_then(|s| self.take(s)),
            _ => {}
        }
        None
    }
}

fn radius_of(t: &Theme) -> f32 {
    (t.radius * 0.7).clamp(8.0, 20.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hdx_core::i18n::Lang;
    use hdx_core::theme::{Found, resolve};

    fn drawn(p: &mut Panel, m: &PanelModel) {
        let cfg = Config::default();
        let t = resolve(&cfg.appearance, &Found::default());
        for _ in 0..200 {
            p.step(1.0 / 60.0, &cfg, true, m);
            p.frame(m, &cfg, &t, Tr::new(Lang::Tr, ""));
        }
    }

    fn click(p: &mut Panel, m: &PanelModel, want: impl Fn(&Spot) -> bool) -> Option<PanelEffect> {
        drawn(p, m);
        let r = p.hits.iter().find(|(_, s)| want(s)).unwrap_or_else(|| panic!("not there: {:?}", p.hits)).0;
        p.press(r.cx(), r.cy());
        p.release(r.cx(), r.cy())
    }

    fn model() -> PanelModel {
        PanelModel {
            switches: Some(Switches { wifi: Some(true), bluetooth: Some(false), light: Some(0.5), nets: Some(vec![]), ..Default::default() }),
            volume: Some(Volume { level: 0.4, muted: false }),
            ..Default::default()
        }
    }

    #[test]
    fn a_tile_switches_and_its_arrow_leads_on() {
        let (mut p, m) = (Panel::default(), model());
        p.open(PanelKind::Quick);
        assert_eq!(click(&mut p, &m, |s| *s == Spot::Do(PanelEffect::Wifi(false))), Some(PanelEffect::Wifi(false)));
        assert_eq!(click(&mut p, &m, |s| *s == Spot::Do(PanelEffect::Bluetooth(true))), Some(PanelEffect::Bluetooth(true)));
        assert_eq!(click(&mut p, &m, |s| *s == Spot::Go(Page::Nets)), None);
        assert_eq!(p.page, Page::Nets);
        assert_eq!(p.key(Key::Escape, &m), None);
        assert_eq!(p.key(Key::Escape, &m), Some(PanelEffect::Close));
    }

    #[test]
    fn unavailable_audio_opens_settings_instead_of_moving_a_dummy_slider() {
        let mut p = Panel::default();
        p.open(PanelKind::Quick);
        let m = PanelModel::default();
        drawn(&mut p, &m);
        assert!(!p.hits.iter().any(|(_, s)| matches!(s, Spot::Volume(_) | Spot::Do(PanelEffect::Mute | PanelEffect::Microphone))));
        assert_eq!(p.hits.iter().filter(|(_, s)| *s == Spot::Do(PanelEffect::Open("ms-settings:sound"))).count(), 2);
    }

    #[test]
    fn a_line_follows_the_pointer_while_it_is_held() {
        let (mut p, m) = (Panel::default(), model());
        p.open(PanelKind::Quick);
        drawn(&mut p, &m);
        let r = p.hits.iter().find(|(_, s)| matches!(s, Spot::Volume(_))).unwrap().0;
        assert!(matches!(p.press(r.cx(), r.cy()), Some(PanelEffect::Volume(v)) if (v - 0.5).abs() < 0.01));
        assert_eq!(p.pointer_moved(r.right() + 90.0, r.y - 40.0), Some(PanelEffect::Volume(1.0)));
        assert_eq!(p.release(r.right(), r.y), None);
        assert_eq!(p.pointer_moved(r.x, r.y), None);
    }

    #[test]
    fn what_is_told_can_be_opened_or_dropped_alone() {
        let mut m = model();
        m.now = 10_000;
        m.notices =
            Some((1..=9).map(|id| Notice { id, app: "Posta".into(), title: format!("{id}"), body: "Uzun bir satır ".repeat(12), at: 9_000, ..Default::default() }).collect());
        let mut p = Panel::default();
        p.open(PanelKind::Notices);
        assert_eq!(click(&mut p, &m, |s| *s == Spot::Do(PanelEffect::Take(1))), Some(PanelEffect::Take(1)));
        assert_eq!(click(&mut p, &m, |s| *s == Spot::Do(PanelEffect::Drop(2))), Some(PanelEffect::Drop(2)));
        assert_eq!(click(&mut p, &m, |s| *s == Spot::Do(PanelEffect::Clear)), Some(PanelEffect::Clear));
        // The last one is far down.
        assert!(!p.hits.iter().any(|(_, s)| *s == Spot::Do(PanelEffect::Take(9))));
        for _ in 0..40 {
            p.wheel(false, &m);
        }
        assert_eq!(click(&mut p, &m, |s| *s == Spot::Do(PanelEffect::Take(9))), Some(PanelEffect::Take(9)));
    }

    #[test]
    fn what_windows_keeps_to_itself_is_said_with_the_way_to_allow_it() {
        let mut m = model();
        m.denied = true;
        m.switches.as_mut().unwrap().nets = None;
        let mut p = Panel::default();
        p.open(PanelKind::Notices);
        assert!(matches!(click(&mut p, &m, |s| matches!(s, Spot::Do(PanelEffect::Open(_)))), Some(PanelEffect::Open("ms-settings:privacy-notifications"))));
        p.open(PanelKind::Quick);
        click(&mut p, &m, |s| *s == Spot::Go(Page::Nets));
        let e = click(&mut p, &m, |s| *s == Spot::Do(PanelEffect::Open("ms-settings:privacy-location")));
        assert!(e.is_some());
    }
}
