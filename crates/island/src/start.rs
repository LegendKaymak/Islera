//! The Start menu that opens above the dock: a field that finds things, the
//! apps pinned to the dock, all the others, and the ways to leave. Like the
//! dock it touches no platform: the apps come in as a `StartModel`, wishes go
//! out as `StartEffect`s.

use std::collections::HashMap;

use hdx_animation::{Eases, Feel, Spring, key};
use hdx_core::config::{Config, DockEdge};
use hdx_core::field::Field;
use hdx_core::i18n::Tr;
use hdx_core::theme::{Backdrop, DANGER, Theme};
use hdx_core::{RectF, Rgba};
use hdx_renderer::lens::Bead;
use hdx_renderer::{Cmd, Icon, Scene, TextStyle};

use crate::behaviour::Key;
use crate::dock::tint_of;
use crate::model::{Answer, Kind, Logo};
use crate::motion::{eager, lerp, smooth};
use crate::view::words_width;

/// The body, in units, and the room around it for its shadow.
pub const BODY: (f32, f32) = (600.0, 580.0);
const ROOM: f32 = 26.0;
const PAD: f32 = 20.0;
const COLS: usize = 6;
const TILE_H: f32 = 90.0;
const HEAD_H: f32 = 34.0;
const ROW_H: f32 = 46.0;
const FIELD: f32 = 44.0;
const FOOT: f32 = 60.0;
/// How far one step of the wheel goes.
const STEP: f32 = TILE_H;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StartModel {
    /// What is pinned to the dock.
    pub pinned: Vec<Answer>,
    /// Every program, by name.
    pub all: Vec<Answer>,
    /// What the query finds.
    pub found: Vec<Answer>,
    /// Icons in `Images`, by target.
    pub images: HashMap<String, Logo>,
    /// Who is signed in.
    pub user: String,
}

/// The ways to leave the machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Leave {
    Lock,
    Sleep,
    Restart,
    Off,
}

impl Leave {
    const ALL: [Leave; 4] = [Leave::Lock, Leave::Sleep, Leave::Restart, Leave::Off];

    /// Open work could be lost: it is asked for twice.
    fn twice(self) -> bool {
        matches!(self, Leave::Restart | Leave::Off)
    }
    pub(crate) fn icon(self) -> Icon {
        match self {
            Leave::Lock => Icon::Lock,
            Leave::Sleep => Icon::Moon,
            Leave::Restart => Icon::Reset,
            Leave::Off => Icon::Power,
        }
    }
    pub(crate) fn key(self) -> &'static str {
        match self {
            Leave::Lock => "start.lock",
            Leave::Sleep => "start.sleep",
            Leave::Restart => "start.restart",
            Leave::Off => "start.off",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum StartEffect {
    Open(Answer),
    /// The query changed.
    Find(String),
    Leave(Leave),
    Settings,
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spot {
    Field,
    /// The `i`th of what is listed.
    Item(usize),
    Settings,
    Leave(Leave),
}

pub struct StartFrame {
    pub scene: Scene,
    pub canvas: (f32, f32),
    pub body: RectF,
    pub radius: f32,
    pub beads: Vec<Bead>,
    /// As in `DockFrame`.
    pub pane: usize,
}

pub struct Start {
    ease: Eases,
    field: Field,
    /// The one the keys have chosen.
    pick: Option<usize>,
    /// How far down it is, in units, and where it is on its way there.
    down_to: f32,
    pointer: Option<(f32, f32)>,
    pressed: Option<Spot>,
    hits: Vec<(RectF, Spot)>,
    /// Asked once already.
    sure: Option<Leave>,
    /// It and its contents coming in, out of the dock at `edge`.
    come: Spring,
    edge: DockEdge,
}

impl Default for Start {
    fn default() -> Self {
        Self {
            ease: Eases::default(),
            field: Field::default(),
            pick: None,
            down_to: 0.0,
            pointer: None,
            pressed: None,
            hits: Vec::new(),
            sure: None,
            come: Spring::at(1.0),
            edge: DockEdge::Bottom,
        }
    }
}

/// Where everything is when nothing is searched for: the pinned ones, a
/// heading, all the others.
struct Plan {
    /// Rows of pinned tiles.
    pins: usize,
    /// From the top of the room to the first of all apps.
    rest: f32,
    high: f32,
}

fn plan(m: &StartModel) -> Plan {
    let rows = |n: usize| n.div_ceil(COLS);
    let pins = rows(m.pinned.len());
    let rest = if pins > 0 { HEAD_H + pins as f32 * TILE_H } else { 0.0 } + HEAD_H;
    Plan { pins, rest, high: rest + rows(m.all.len()) as f32 * TILE_H }
}

/// The room the tiles and rows have.
fn room() -> RectF {
    RectF::new(ROOM + PAD, ROOM + PAD + FIELD + 8.0, BODY.0 - 2.0 * PAD, BODY.1 - PAD - FIELD - 8.0 - FOOT - 4.0)
}

/// A name on one line, or on two where it is too long for that.
fn two_lines(name: &str, room: f32, size: f32) -> (&str, Option<&str>) {
    let fits = |s: &str| words_width(s, size) <= room;
    if fits(name) {
        return (name, None);
    }
    match name.match_indices(' ').map(|(i, _)| i).take_while(|i| fits(&name[..*i])).last() {
        Some(i) => (&name[..i], Some(name[i..].trim_start())),
        None => (name, None),
    }
}

impl Start {
    pub fn canvas() -> (f32, f32) {
        (BODY.0 + 2.0 * ROOM, BODY.1 + 2.0 * ROOM)
    }

    /// Opened anew: from the top, with an empty field. It grows out of the
    /// dock, which is at `edge`.
    pub fn open(&mut self, edge: DockEdge) {
        *self = Self { ease: std::mem::take(&mut self.ease), come: Spring::at(0.0), edge, ..Default::default() };
        self.come.target = 1.0;
    }

    /// The body on its way: it keeps the side it grows from.
    fn body(&self) -> RectF {
        let k = self.come.value.max(0.0);
        let (long, high) = (lerp(0.72, 1.0, k), lerp(0.36, 1.0, k));
        let (w, h) = if self.edge == DockEdge::Bottom { (BODY.0 * long, BODY.1 * high) } else { (BODY.0 * high, BODY.1 * long) };
        let x = match self.edge {
            DockEdge::Bottom => (BODY.0 - w) / 2.0,
            DockEdge::Left => 0.0,
            DockEdge::Right => BODY.0 - w,
        };
        let y = if self.edge == DockEdge::Bottom { BODY.1 - h } else { (BODY.1 - h) / 2.0 };
        RectF::new(ROOM + x, ROOM + y, w, h)
    }

    pub fn query(&self) -> &str {
        &self.field.text
    }

    fn searching(&self) -> bool {
        !self.field.text.trim().is_empty()
    }

    fn listed<'m>(&self, m: &'m StartModel) -> Vec<&'m Answer> {
        if self.searching() { m.found.iter().collect() } else { m.pinned.iter().chain(&m.all).collect() }
    }

    fn item(&self, m: &StartModel, i: usize) -> Option<Answer> {
        self.listed(m).get(i).map(|a| (*a).clone())
    }

    fn high(&self, m: &StartModel) -> f32 {
        if self.searching() { m.found.len() as f32 * ROW_H } else { plan(m).high }
    }

    /// The `i`th thing's place, from the top of the list.
    fn place(&self, m: &StartModel, i: usize) -> RectF {
        let r = room();
        if self.searching() {
            return RectF::new(0.0, i as f32 * ROW_H, r.w, ROW_H - 4.0);
        }
        let w = r.w / COLS as f32;
        let n = m.pinned.len();
        let (i, top) = if i < n { (i, HEAD_H) } else { (i - n, plan(m).rest) };
        RectF::new((i % COLS) as f32 * w, top + (i / COLS) as f32 * TILE_H, w, TILE_H)
    }

    pub fn step(&mut self, dt: f32, cfg: &Config, moving: bool) -> bool {
        let on = moving && cfg.motion.enabled;
        if !on {
            self.come.jump(1.0);
        }
        let mut busy = self.come.run(dt, Feel::new(cfg.motion.speed * 1.1, cfg.motion.bounce * 0.7), 0.003);
        busy |= self.ease.step(dt, Feel::new(cfg.motion.speed * 1.3, 0.0), on);
        busy
    }

    pub fn restless(&self) -> bool {
        self.ease.restless()
    }

    pub fn frame(&mut self, m: &StartModel, cfg: &Config, t: &Theme, tr: Tr) -> StartFrame {
        let _ = cfg;
        let canvas = Self::canvas();
        let (pane, body) = (self.body(), RectF::new(ROOM, ROOM, BODY.0, BODY.1));
        let liquid = t.backdrop == Backdrop::Liquid;
        let radius = if liquid { t.radius.max(24.0) } else { t.radius.clamp(8.0, 32.0) };
        let (mut s, mut top, mut beads) = (Scene::default(), Scene::default(), Vec::new());
        s.body(pane, radius, t, 20.0);
        if liquid {
            // Full of small words: a little denser than the dock.
            s.fill(pane, radius, t.tint.alpha(if t.is_light() { 0.3 } else { 0.26 }));
        }
        self.hits.clear();
        let come = self.come.value.clamp(0.0, 1.0);
        // What it holds stays where it is while the pane grows around it.
        let grows = pane != body;
        if grows {
            s.push(pane, radius, come);
            top.push(pane, radius, come);
        }
        let over = |r: &RectF| self.pointer.is_some_and(|(x, y)| r.contains(x, y));

        // The field.
        let f = RectF::new(body.x + PAD, body.y + PAD - 2.0, body.w - 2.0 * PAD, FIELD);
        if liquid {
            s.fill(f, FIELD / 2.0, t.ink.fade(0.08));
            beads.push(Bead { rect: f.offset(-pane.x, -pane.y), radius: FIELD / 2.0 });
        } else {
            s.fill(f, (FIELD / 2.0).min(radius), t.ink.fade(0.1));
            s.stroke(f, (FIELD / 2.0).min(radius), 1.2, t.accent.alpha(0.5));
        }
        top.icon(Icon::Search, RectF::new(f.x + 14.0, f.y, 20.0, f.h), 18.0, t.accent);
        let words = RectF::new(f.x + 44.0, f.y, f.w - 64.0, f.h);
        if self.field.all && !self.field.is_empty() {
            top.fill(RectF::new(words.x - 4.0, words.cy() - 12.0, words.w + 8.0, 24.0), 6.0, t.accent.alpha(0.28));
        }
        top.cmds.push(Cmd::Field {
            text: self.field.text.clone(),
            caret: Some(self.field.caret),
            rect: words,
            style: TextStyle::new(15.0, 500),
            color: t.ink,
            caret_color: t.accent,
        });
        if self.field.is_empty() {
            top.text(tr.get("start.hint"), RectF { x: words.x + 5.0, ..words }, TextStyle::new(14.0, 400), t.dim());
        }
        self.hits.push((f, Spot::Field));

        // What is listed.
        let r = room();
        let most = (self.high(m) - r.h).max(0.0);
        self.down_to = self.down_to.clamp(0.0, most);
        let down = self.ease.to(key(("start-down", self.searching())), self.down_to).clamp(0.0, most + 40.0);
        top.push(RectF { x: r.x - 6.0, w: r.w + 12.0, ..r }, 0.0, come);
        let rise = (1.0 - come) * 22.0;
        let listed: Vec<Answer> = self.listed(m).into_iter().cloned().collect();
        if !self.searching() {
            let p = plan(m);
            let heading = |top: &mut Scene, y: f32, k: &'static str| {
                let at = RectF::new(r.x + 8.0, r.y + y - down + rise, r.w, HEAD_H - 8.0);
                if at.bottom() > r.y && at.y < r.bottom() {
                    top.text(tr.get(k), at, TextStyle::new(13.0, 700), t.dim());
                }
            };
            if p.pins > 0 {
                heading(&mut top, 0.0, "start.pinned");
            }
            heading(&mut top, p.rest - HEAD_H, "start.all");
        }
        for (i, a) in listed.iter().enumerate() {
            let p = self.place(m, i);
            let cell = p.offset(r.x, r.y - down);
            if cell.bottom() < r.y || cell.y > r.bottom() {
                continue;
            }
            // The rows further down follow a moment later.
            let late = ((cell.y - r.y) / r.h).clamp(0.0, 1.0) * 26.0 * (1.0 - come);
            let seen = cell.offset(0.0, rise + late);
            let heat = self.ease.glow(key(("start-heat", i)), over(&cell) && r.contains(cell.cx(), cell.cy().clamp(r.y, r.bottom() - 1.0))).clamp(0.0, 1.0);
            let on = self.ease.glow(key(("start-pick", i)), self.pick == Some(i)).clamp(0.0, 1.0);
            let sink = self.ease.glow(key(("start-sink", i)), self.pressed == Some(Spot::Item(i)) && over(&cell)).clamp(0.0, 1.0);
            let from = top.cmds.len();
            if self.searching() {
                self.row(&mut top, seen, a, m, t, tr, heat, on)
            } else {
                self.tile(&mut top, seen, a, m, t, heat, on)
            }
            // Tiles open one after the other, away from the corner.
            let after = if self.searching() { 0.0 } else { ((cell.x - r.x) / r.w * 0.3 + ((cell.y - r.y) / r.h).clamp(0.0, 1.0) * 0.35).clamp(0.0, 0.65) };
            let opens = smooth((come - after) / (1.0 - after));
            top.zoom(from, (1.0 - 0.06 * sink) * lerp(0.7, 1.0, opens), seen.cx(), seen.cy());
            // Only what is in sight can be clicked.
            let y = cell.y.max(r.y);
            let hit = RectF { y, h: (cell.bottom().min(r.bottom()) - y).max(0.0), ..cell };
            self.hits.push((hit, Spot::Item(i)));
        }
        if listed.is_empty() {
            let k = if self.searching() { "start.none" } else { "start.reading" };
            top.icon(if self.searching() { Icon::Search } else { Icon::Apps }, RectF::new(r.x, r.cy() - 46.0, r.w, 34.0), 30.0, t.ink.fade(0.35));
            top.text(tr.get(k), RectF::new(r.x, r.cy(), r.w, 20.0), TextStyle::new(13.5, 500).center(), t.dim());
        }
        top.pop();
        if most > 0.0 {
            let h = (r.h * r.h / (r.h + most)).max(28.0);
            let y = r.y + (r.h - h) * (down / most).clamp(0.0, 1.0);
            top.fill(RectF::new(body.right() - 11.0, y, 3.5, h), 1.75, t.ink.fade(0.28));
        }

        // Who is here, and the ways out.
        let foot = RectF::new(body.x, body.bottom() - FOOT, body.w, FOOT);
        s.fill(RectF::new(foot.x + PAD, foot.y, foot.w - 2.0 * PAD, 1.0), 0.5, t.ink.fade(0.12));
        let face = RectF::new(foot.x + PAD + 4.0, foot.cy() - 17.0, 34.0, 34.0);
        s.fill(face, 17.0, t.container);
        let first: String = m.user.chars().next().into_iter().flat_map(char::to_uppercase).collect();
        top.text(first, face, TextStyle::new(15.0, 700).center(), t.on_container);
        top.text(m.user.clone(), RectF::new(face.right() + 10.0, foot.y, 190.0, foot.h), TextStyle::new(13.5, 600), t.ink);
        let mut x = foot.right() - PAD - 36.0;
        let mut told = None;
        for (spot, icon, k) in
            Leave::ALL.into_iter().rev().map(|l| (Spot::Leave(l), l.icon(), l.key())).chain([(Spot::Settings, Icon::Settings, "start.settings")]).collect::<Vec<_>>()
        {
            let b = RectF::new(x, foot.cy() - 18.0, 36.0, 36.0);
            let heat = self.ease.glow(key(("start-foot", k)), over(&b)).clamp(0.0, 1.0);
            let sure = matches!(spot, Spot::Leave(l) if self.sure == Some(l));
            let armed = self.ease.glow(key(("start-sure", k)), sure).clamp(0.0, 1.0);
            if liquid {
                s.fill(b, 18.0, t.ink.fade(0.07 + 0.1 * heat).mix(DANGER, armed));
                beads.push(Bead { rect: b.offset(-pane.x, -pane.y), radius: 18.0 });
            } else {
                s.fill(b, 18.0_f32.min(radius), t.container.alpha(0.0).mix(t.container, heat).mix(DANGER, armed));
            }
            eager(icon, b, 17.0, t.ink.mix(Rgba::WHITE, armed), heat, &mut top);
            if heat > 0.02 || sure {
                told = Some((b, if sure { "start.sure" } else { k }, if sure { 1.0 } else { heat }));
            }
            self.hits.push((b, spot));
            x -= 42.0;
        }
        if let Some((b, k, heat)) = told {
            // Its name, left of the row, where there is room.
            let at = RectF::new(x - 150.0, b.y, 180.0, b.h);
            top.text(tr.get(k), at, TextStyle::new(12.0, 600).right(), t.dim().fade(heat));
        }
        if grows {
            s.pop();
            top.pop();
            // Only drops that lie on the glass by now bend it.
            beads.retain(|b| b.rect.x > 0.0 && b.rect.y > 0.0 && b.rect.right() < pane.w && b.rect.bottom() < pane.h);
        }
        let on = s.cmds.len();
        s.cmds.append(&mut top.cmds);
        StartFrame { scene: s, canvas, body: pane, radius, beads, pane: on }
    }

    fn picture(&self, s: &mut Scene, at: RectF, a: &Answer, m: &StartModel, t: &Theme) {
        match m.images.get(&a.target) {
            Some(l) if l.full => s.image(l.id, at.inset(at.w * 0.03), at.w * 0.22),
            Some(l) => s.image(l.id, at, 0.0),
            None if a.kind == Kind::App => {
                // Until its own icon has come.
                let first: String = a.name.chars().next().into_iter().flat_map(char::to_uppercase).collect();
                s.fill(at, at.w * 0.26, tint_of(&a.name));
                s.text(first, at, TextStyle::new(at.w * 0.46, 700).center(), Rgba::WHITE);
            }
            None => {
                let icon = match a.kind {
                    Kind::File => Icon::Note,
                    Kind::Folder => Icon::Folder,
                    Kind::Setting => Icon::Settings,
                    Kind::Sum => Icon::Plus,
                    _ => Icon::Search,
                };
                s.fill(at, at.w * 0.3, t.container);
                s.icon(icon, at, at.w * 0.56, t.on_container);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn tile(&self, s: &mut Scene, r: RectF, a: &Answer, m: &StartModel, t: &Theme, heat: f32, on: f32) {
        let card = r.inset(3.0);
        let lit = heat.max(on);
        if lit > 0.01 {
            s.fill(card, 14.0, t.ink.fade(0.1 * lit));
        }
        if on > 0.01 {
            s.stroke(card, 14.0, 1.5, t.accent.alpha(0.8 * on));
        }
        let pic = RectF::new(r.cx() - 20.0, r.y + 11.0, 40.0, 40.0);
        let from = s.cmds.len();
        self.picture(s, pic, a, m, t);
        s.zoom(from, 1.0 + 0.08 * heat, pic.cx(), pic.cy());
        let style = TextStyle::new(11.5, 500).center();
        let line = |n: f32| RectF::new(r.x + 5.0, r.y + 55.0 + 14.5 * n, r.w - 10.0, 16.0);
        let (first, second) = two_lines(&a.name, line(0.0).w, style.size);
        s.text(first, line(0.0), style, t.ink);
        if let Some(rest) = second {
            s.text(rest, line(1.0), style, t.ink);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn row(&self, s: &mut Scene, r: RectF, a: &Answer, m: &StartModel, t: &Theme, tr: Tr, heat: f32, on: f32) {
        let lit = (0.7 * heat).max(on);
        if lit > 0.01 {
            s.fill(r, 12.0, t.ink.fade(0.12 * lit));
        }
        let pic = RectF::new(r.x + 8.0, r.cy() - 15.0, 30.0, 30.0);
        self.picture(s, pic, a, m, t);
        let kind = tr.get(match a.kind {
            Kind::App => "find.app",
            Kind::File => "find.file",
            Kind::Folder => "find.folder",
            Kind::Setting => "find.setting",
            Kind::Sum => "find.sum",
            Kind::Web => "find.web",
        });
        let words = RectF::new(pic.right() + 12.0, r.y, r.w * 0.55, r.h);
        s.text(a.name.clone(), words, TextStyle::new(13.5, 600), t.ink);
        let about = if a.detail.is_empty() { kind.to_string() } else { a.detail.clone() };
        s.text(about, RectF::new(words.right() + 8.0, r.y, r.right() - words.right() - 20.0, r.h), TextStyle::new(12.0, 400).right(), t.dim());
    }

    // ---- The pointer and the keys ---------------------------------------

    pub fn pointer_moved(&mut self, x: f32, y: f32) {
        self.pointer = Some((x, y));
    }

    pub fn pointer_left(&mut self) {
        self.pointer = None;
        self.pressed = None;
    }

    fn spot(&self, x: f32, y: f32) -> Option<Spot> {
        self.hits.iter().rev().find(|(r, _)| r.contains(x, y)).map(|(_, s)| *s)
    }

    /// What is listed there, for its menu.
    pub fn item_at(&self, x: f32, y: f32, m: &StartModel) -> Option<Answer> {
        match self.spot(x, y)? {
            Spot::Item(i) => self.item(m, i),
            _ => None,
        }
    }

    pub fn over_button(&self) -> bool {
        self.pointer.and_then(|(x, y)| self.spot(x, y)).is_some_and(|s| s != Spot::Field)
    }

    pub fn press(&mut self, x: f32, y: f32) {
        self.pressed = self.spot(x, y);
    }

    /// A click that began and ended on the same thing.
    pub fn release(&mut self, x: f32, y: f32, m: &StartModel) -> Option<StartEffect> {
        let spot = self.pressed.take().filter(|p| self.spot(x, y) == Some(*p))?;
        if !matches!(spot, Spot::Leave(_)) {
            self.sure = None;
        }
        match spot {
            Spot::Field => None,
            Spot::Item(i) => self.item(m, i).map(StartEffect::Open),
            Spot::Settings => Some(StartEffect::Settings),
            Spot::Leave(l) if l.twice() && self.sure != Some(l) => {
                self.sure = Some(l);
                None
            }
            Spot::Leave(l) => Some(StartEffect::Leave(l)),
        }
    }

    pub fn wheel(&mut self, up: bool, m: &StartModel) {
        let most = (self.high(m) - room().h).max(0.0);
        self.down_to = (self.down_to + if up { -STEP } else { STEP }).clamp(0.0, most);
    }

    pub fn typed(&mut self, text: &str) -> Option<StartEffect> {
        self.field.insert(text, false);
        self.edited()
    }

    fn edited(&mut self) -> Option<StartEffect> {
        self.down_to = 0.0;
        self.sure = None;
        // The best answer is one Enter away.
        self.pick = self.searching().then_some(0);
        Some(StartEffect::Find(self.field.text.clone()))
    }

    pub fn key(&mut self, k: Key, m: &StartModel) -> Option<StartEffect> {
        let n = self.listed(m).len();
        match k {
            Key::Escape if !self.field.is_empty() => {
                self.field.take();
                return self.edited();
            }
            Key::Escape => return Some(StartEffect::Close),
            Key::Backspace => {
                self.field.backspace();
                return self.edited();
            }
            Key::Delete => {
                self.field.delete();
                return self.edited();
            }
            Key::SelectAll => self.field.all = true,
            Key::Home => self.field.home(),
            Key::End => self.field.end(),
            Key::Enter => return self.pick.and_then(|i| self.item(m, i)).map(StartEffect::Open),
            Key::Left if self.searching() => self.field.left(),
            Key::Right if self.searching() => self.field.right(),
            Key::Up | Key::Down | Key::Left | Key::Right | Key::Next | Key::Previous if n > 0 => {
                self.pick = Some(self.walk(k, m, n));
                self.follow(m);
            }
            _ => {}
        }
        None
    }

    /// Where a key goes from the chosen one. Between the pinned ones and the
    /// rest it stays in its column.
    fn walk(&self, k: Key, m: &StartModel, n: usize) -> usize {
        let Some(at) = self.pick.filter(|p| *p < n) else { return 0 };
        match k {
            Key::Left | Key::Previous => at.saturating_sub(1),
            Key::Right | Key::Next => (at + 1).min(n - 1),
            _ if self.searching() => {
                if k == Key::Down {
                    (at + 1).min(n - 1)
                } else {
                    at.saturating_sub(1)
                }
            }
            _ => {
                let here = self.place(m, at);
                let down = k == Key::Down;
                // The nearest one in the next row, by its middle.
                let far = |i: usize| {
                    let p = self.place(m, i);
                    ((p.y - here.y).abs() * 1000.0 + (p.x - here.x).abs()) as i64
                };
                (0..n).filter(|i| if down { self.place(m, *i).y > here.y + 1.0 } else { self.place(m, *i).y < here.y - 1.0 }).min_by_key(|i| far(*i)).unwrap_or(at)
            }
        }
    }

    /// The chosen one comes into sight.
    fn follow(&mut self, m: &StartModel) {
        let Some(p) = self.pick.map(|i| self.place(m, i)) else { return };
        let h = room().h;
        if p.y < self.down_to + HEAD_H {
            self.down_to = (p.y - HEAD_H).max(0.0);
        } else if p.bottom() > self.down_to + h {
            self.down_to = p.bottom() - h;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_names_go_on_in_a_second_line() {
        assert_eq!(two_lines("Notlar", 84.0, 11.5), ("Notlar", None));
        assert_eq!(two_lines("Hesap Makinesi", 84.0, 11.5), ("Hesap", Some("Makinesi")));
        assert_eq!(two_lines("Windows Media Player Legacy", 100.0, 11.5), ("Windows Media", Some("Player Legacy")));
        assert_eq!(two_lines("Donaudampfschifffahrt", 84.0, 11.5), ("Donaudampfschifffahrt", None));
        assert_eq!(two_lines("Üç Çok Uzun Ad", 60.0, 11.5).0, "Üç Çok");
    }
    use hdx_core::i18n::Lang;
    use hdx_core::theme::{Found, resolve};

    fn app(name: &str) -> Answer {
        Answer { kind: Kind::App, name: name.into(), detail: String::new(), target: format!("shell:AppsFolder\\{name}") }
    }

    fn model() -> StartModel {
        StartModel {
            pinned: (0..8).map(|i| app(&format!("Pin {i}"))).collect(),
            all: (0..50).map(|i| app(&format!("App {i:02}"))).collect(),
            user: "Kaymak".into(),
            ..Default::default()
        }
    }

    fn draw(s: &mut Start, m: &StartModel) -> StartFrame {
        let cfg = Config::default();
        let t = resolve(&cfg.appearance, &Found::default());
        for _ in 0..60 {
            s.step(0.05, &cfg, true);
            s.frame(m, &cfg, &t, Tr::new(Lang::Tr, ""));
        }
        s.frame(m, &cfg, &t, Tr::new(Lang::Tr, ""))
    }

    fn click(s: &mut Start, m: &StartModel, spot: Spot) -> Option<StartEffect> {
        let r = s.hits.iter().find(|(_, x)| *x == spot).unwrap().0;
        s.press(r.cx(), r.cy());
        s.release(r.cx(), r.cy(), m)
    }

    #[test]
    fn a_click_opens_and_only_what_is_in_sight_takes_it() {
        let (mut s, m) = (Start::default(), model());
        s.open(DockEdge::Bottom);
        let f = draw(&mut s, &m);
        assert_eq!(click(&mut s, &m, Spot::Item(0)), Some(StartEffect::Open(app("Pin 0"))));
        for (r, spot) in &s.hits {
            assert!(r.x >= f.body.x && r.right() <= f.body.right() && r.y >= f.body.y && r.bottom() <= f.body.bottom(), "{spot:?} {r:?}");
        }
        assert!(!s.hits.iter().any(|(_, x)| *x == Spot::Item(57)), "far down");
        (0..40).for_each(|_| s.wheel(false, &m));
        draw(&mut s, &m);
        assert_eq!(click(&mut s, &m, Spot::Item(57)), Some(StartEffect::Open(app("App 49"))));
    }

    #[test]
    fn typing_searches_and_enter_opens_the_best() {
        let (mut s, mut m) = (Start::default(), model());
        s.open(DockEdge::Bottom);
        draw(&mut s, &m);
        assert_eq!(s.typed("not"), Some(StartEffect::Find("not".into())));
        m.found = vec![app("Notlar"), app("Not Defteri")];
        assert_eq!(s.key(Key::Enter, &m), Some(StartEffect::Open(app("Notlar"))));
        s.key(Key::Down, &m);
        assert_eq!(s.key(Key::Enter, &m), Some(StartEffect::Open(app("Not Defteri"))));
        assert_eq!(s.key(Key::Escape, &m), Some(StartEffect::Find(String::new())), "first the field");
        assert_eq!(s.key(Key::Enter, &m), None, "nothing chosen, nothing opened");
        assert_eq!(s.key(Key::Escape, &m), Some(StartEffect::Close));
    }

    #[test]
    fn the_arrows_walk_through_the_tiles_and_keep_them_in_sight() {
        let (mut s, m) = (Start::default(), model());
        s.open(DockEdge::Bottom);
        draw(&mut s, &m);
        s.key(Key::Down, &m);
        assert_eq!(s.pick, Some(0));
        s.key(Key::Right, &m);
        s.key(Key::Down, &m);
        assert_eq!(s.pick, Some(7), "one row down, same column");
        s.key(Key::Down, &m);
        assert_eq!(s.pick, Some(8 + 1), "over the heading, same column");
        (0..30).for_each(|_| {
            s.key(Key::Down, &m);
        });
        draw(&mut s, &m);
        let p = s.pick.unwrap();
        assert!(p > 50 && s.hits.iter().any(|(r, x)| *x == Spot::Item(p) && r.h > 60.0));
    }

    #[test]
    fn switching_off_is_asked_twice_and_locking_once() {
        let (mut s, m) = (Start::default(), model());
        s.open(DockEdge::Bottom);
        draw(&mut s, &m);
        assert_eq!(click(&mut s, &m, Spot::Leave(Leave::Lock)), Some(StartEffect::Leave(Leave::Lock)));
        assert_eq!(click(&mut s, &m, Spot::Leave(Leave::Off)), None);
        assert_eq!(click(&mut s, &m, Spot::Leave(Leave::Restart)), None, "another one starts over");
        assert_eq!(click(&mut s, &m, Spot::Leave(Leave::Off)), None);
        assert_eq!(click(&mut s, &m, Spot::Leave(Leave::Off)), Some(StartEffect::Leave(Leave::Off)));
        s.open(DockEdge::Bottom);
        assert_eq!(s.sure, None);
    }

    #[test]
    fn it_comes_to_rest() {
        let (mut s, m, cfg) = (Start::default(), model(), Config::default());
        let t = resolve(&cfg.appearance, &Found::default());
        s.open(DockEdge::Bottom);
        let mut n = 0;
        while {
            s.frame(&m, &cfg, &t, Tr::new(Lang::Tr, ""));
            s.step(1.0 / 60.0, &cfg, true) || s.restless()
        } {
            n += 1;
            assert!(n < 200);
        }
        assert!(n > 5);
    }

    #[test]
    fn it_grows_out_of_the_dock_and_keeps_that_side() {
        let cfg = Config::default();
        let t = resolve(&cfg.appearance, &Found::default());
        let m = StartModel::default();
        for edge in [DockEdge::Bottom, DockEdge::Left, DockEdge::Right] {
            let mut s = Start::default();
            let whole = s.frame(&m, &cfg, &t, Tr::new(Lang::Tr, "")).body;
            s.open(edge);
            s.step(0.016, &cfg, true);
            let first = s.frame(&m, &cfg, &t, Tr::new(Lang::Tr, "")).body;
            assert!(first.w < whole.w && first.h < whole.h);
            let side = |r: RectF| match edge {
                DockEdge::Bottom => (r.bottom(), r.cx()),
                DockEdge::Left => (r.x, r.cy()),
                DockEdge::Right => (r.right(), r.cy()),
            };
            assert!((side(first).0 - side(whole).0).abs() < 0.01 && (side(first).1 - side(whole).1).abs() < 0.01, "{edge:?}");
            let mut n = 0;
            while s.step(0.016, &cfg, true) {
                let f = s.frame(&m, &cfg, &t, Tr::new(Lang::Tr, ""));
                assert!(f.body.x > 0.0 && f.body.y > 0.0 && f.body.right() < f.canvas.0 && f.body.bottom() < f.canvas.1, "it swings past inside its canvas");
                n += 1;
                assert!(n < 200);
            }
            assert_eq!(s.frame(&m, &cfg, &t, Tr::new(Lang::Tr, "")).body, whole);
        }
    }
}
