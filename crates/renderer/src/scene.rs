//! What a component looks like, as data.

use std::collections::HashMap;
use std::sync::Arc;

use hdx_core::theme::{Backdrop, Theme};
use hdx_core::{RectF, Rgba};

use crate::drop::Drop;
use crate::icons::Icon;
use crate::path::{Path, Point, hanging, hanging_part, outline_part};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paint {
    Solid(Rgba),
    Linear {
        from: Point,
        to: Point,
        a: Rgba,
        b: Rgba,
    },
    /// `color` in the middle, nothing `r` away from it.
    Glow {
        at: Point,
        r: f32,
        color: Rgba,
    },
}

impl From<Rgba> for Paint {
    fn from(c: Rgba) -> Self {
        Paint::Solid(c)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    pub size: f32,
    pub weight: u16,
    pub align: Align,
    /// Breaks into lines and starts at the top; otherwise one line in the
    /// middle of its rectangle, with … when it is too long.
    pub wrap: bool,
    /// The optical size for large words.
    pub display: bool,
}

impl TextStyle {
    pub const fn new(size: f32, weight: u16) -> Self {
        Self { size, weight, align: Align::Left, wrap: false, display: size >= 20.0 }
    }
    pub const fn center(self) -> Self {
        Self { align: Align::Center, ..self }
    }
    pub const fn right(self) -> Self {
        Self { align: Align::Right, ..self }
    }
    pub const fn wrapped(self) -> Self {
        Self { wrap: true, ..self }
    }
}

/// All in units; the renderer scales them to the screen.
#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    Fill {
        rect: RectF,
        radius: f32,
        paint: Paint,
    },
    /// An outline, `width` thick, just inside `rect`.
    Stroke {
        rect: RectF,
        radius: f32,
        width: f32,
        paint: Paint,
    },
    FillPath {
        path: Arc<Path>,
        paint: Paint,
    },
    /// Round ends and joints.
    StrokePath {
        path: Arc<Path>,
        width: f32,
        paint: Paint,
    },
    Text {
        text: String,
        rect: RectF,
        style: TextStyle,
        color: Rgba,
    },
    /// Text being typed. On one line it moves aside so that the caret stays in
    /// sight; with `style.wrap` it moves up.
    Field {
        text: String,
        /// In bytes; `None` while nobody types here.
        caret: Option<usize>,
        rect: RectF,
        style: TextStyle,
        color: Rgba,
        caret_color: Rgba,
    },
    /// A picture from `Images`, filling `rect`, cut where it is too long.
    Image {
        id: u64,
        rect: RectF,
        radius: f32,
    },
    /// Until the matching `Pop`: cut to this shape and drawn at `opacity`.
    Push {
        rect: RectF,
        radius: f32,
        opacity: f32,
    },
    Pop,
    /// Many soft things over each other within `rect`, such as light and
    /// haze: drawn at half the size and put in as one picture, which costs a
    /// quarter. Without words or pictures.
    Soft {
        rect: RectF,
        cmds: Arc<Vec<Cmd>>,
    },
}

impl Cmd {
    /// `k` times as large, its corner moved to (`x`, `y`).
    fn placed(&self, k: f32, x: f32, y: f32) -> Cmd {
        let rect = |r: &RectF| RectF::new(x + r.x * k, y + r.y * k, r.w * k, r.h * k);
        let at = |p: Point| (x + p.0 * k, y + p.1 * k);
        let paint = |p: &Paint| match *p {
            Paint::Solid(c) => Paint::Solid(c),
            Paint::Linear { from, to, a, b } => Paint::Linear { from: at(from), to: at(to), a, b },
            Paint::Glow { at: p, r, color } => Paint::Glow { at: at(p), r: r * k, color },
        };
        match self {
            Cmd::Fill { rect: r, radius, paint: p } => Cmd::Fill { rect: rect(r), radius: radius * k, paint: paint(p) },
            Cmd::Stroke { rect: r, radius, width, paint: p } => Cmd::Stroke { rect: rect(r), radius: radius * k, width: width * k, paint: paint(p) },
            Cmd::FillPath { path, paint: p } => Cmd::FillPath { path: Arc::new(path.placed(k, x, y)), paint: paint(p) },
            Cmd::StrokePath { path, width, paint: p } => Cmd::StrokePath { path: Arc::new(path.placed(k, x, y)), width: width * k, paint: paint(p) },
            Cmd::Text { text, rect: r, style, color } => Cmd::Text { text: text.clone(), rect: rect(r), style: TextStyle { size: style.size * k, ..*style }, color: *color },
            Cmd::Field { text, caret, rect: r, style, color, caret_color } => {
                Cmd::Field { text: text.clone(), caret: *caret, rect: rect(r), style: TextStyle { size: style.size * k, ..*style }, color: *color, caret_color: *caret_color }
            }
            Cmd::Image { id, rect: r, radius } => Cmd::Image { id: *id, rect: rect(r), radius: radius * k },
            Cmd::Push { rect: r, radius, opacity } => Cmd::Push { rect: rect(r), radius: radius * k, opacity: *opacity },
            Cmd::Pop => Cmd::Pop,
            Cmd::Soft { rect: r, cmds } => Cmd::Soft { rect: rect(r), cmds: Arc::new(cmds.iter().map(|c| c.placed(k, x, y)).collect()) },
        }
    }
}

/// The part of a picture in which `new` looks different from `old`; `None`
/// where that can't be said. What stands around it doesn't have to be drawn
/// again, nor shown again by the compositor.
pub fn changed(old: &[Cmd], new: &[Cmd]) -> Option<RectF> {
    let same = |a: &Cmd, b: &Cmd| a == b;
    let head = old.iter().zip(new).take_while(|(a, b)| same(a, b)).count();
    let (a, b) = (&old[head..], &new[head..]);
    let tail = a.iter().rev().zip(b.iter().rev()).take_while(|(a, b)| same(a, b)).count();
    let (a, b) = (&a[..a.len() - tail], &b[..b.len() - tail]);
    let mut all: Option<RectF> = None;
    for half in [a, b] {
        let mut open = 0_i32;
        for c in half {
            match c {
                // One that has changed takes along all it holds, and that is
                // cut to it.
                Cmd::Push { .. } => open += 1,
                Cmd::Pop => open -= 1,
                _ => {}
            }
            let Some(r) = c.reach() else { continue };
            all = Some(all.map_or(r, |u| u.union(&r)));
        }
        // The end of something that began in the part that is the same: what
        // follows belongs elsewhere now.
        if open < 0 {
            return None;
        }
    }
    all
}

impl Cmd {
    /// Everything it may draw on, generously; nothing for a `Pop`.
    pub fn reach(&self) -> Option<RectF> {
        Some(match self {
            Cmd::Fill { rect, .. } | Cmd::Stroke { rect, .. } | Cmd::Image { rect, .. } | Cmd::Push { rect, .. } | Cmd::Soft { rect, .. } => *rect,
            Cmd::FillPath { path, .. } => path.bounds(),
            Cmd::StrokePath { path, width, .. } => path.bounds().inset(-width),
            // Letters reach over their lines, and some over their place.
            Cmd::Text { rect, style, .. } | Cmd::Field { rect, style, .. } => rect.inset(-style.size),
            Cmd::Pop => return None,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub cmds: Vec<Cmd>,
}

impl Scene {
    pub fn clear(&mut self) {
        self.cmds.clear();
    }

    pub fn fill(&mut self, rect: RectF, radius: f32, paint: impl Into<Paint>) {
        self.cmds.push(Cmd::Fill { rect, radius, paint: paint.into() });
    }

    pub fn stroke(&mut self, rect: RectF, radius: f32, width: f32, paint: impl Into<Paint>) {
        self.cmds.push(Cmd::Stroke { rect, radius, width, paint: paint.into() });
    }

    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, paint: impl Into<Paint>) {
        self.fill(RectF::new(cx - r, cy - r, 2.0 * r, 2.0 * r), r, paint);
    }

    pub fn path(&mut self, path: Path, width: f32, paint: impl Into<Paint>) {
        self.cmds.push(Cmd::StrokePath { path: Arc::new(path), width, paint: paint.into() });
    }

    pub fn area(&mut self, path: Path, paint: impl Into<Paint>) {
        self.cmds.push(Cmd::FillPath { path: Arc::new(path), paint: paint.into() });
    }

    pub fn text(&mut self, text: impl Into<String>, rect: RectF, style: TextStyle, color: Rgba) {
        self.cmds.push(Cmd::Text { text: text.into(), rect, style, color });
    }

    /// `icon`, `size` wide, in the middle of `rect`.
    pub fn icon(&mut self, icon: Icon, rect: RectF, size: f32, color: Rgba) {
        self.sign(icon, icon.path(), rect, size, color);
    }

    /// How thick the lines of an icon `size` wide are.
    pub fn pen(size: f32) -> f32 {
        (size / 24.0 * 1.55).max(1.1)
    }

    /// The same, as far as a pen has drawn it: `part` of every line. One that
    /// is filled grows instead.
    pub fn icon_drawn(&mut self, icon: Icon, rect: RectF, size: f32, color: Rgba, part: f32) {
        if part >= 1.0 {
            self.icon(icon, rect, size, color);
        } else if icon.filled() {
            self.icon(icon, rect, size * (0.4 + 0.6 * part.max(0.0)), color.fade(part.max(0.0)));
        } else if part > 0.0 {
            self.sign(icon, &icon.path().drawn(part), rect, size, color);
        }
    }

    /// The same, turned around its middle; 1 is once around, clockwise.
    pub fn icon_turned(&mut self, icon: Icon, rect: RectF, size: f32, color: Rgba, turns: f32) {
        if turns == 0.0 {
            self.icon(icon, rect, size, color);
        } else {
            self.sign(icon, &icon.path().turned(turns, 12.0, 12.0), rect, size, color);
        }
    }

    fn sign(&mut self, icon: Icon, path: &Path, rect: RectF, size: f32, color: Rgba) {
        let at = rect.centered(size, size);
        let path = Arc::new(path.placed(size / 24.0, at.x, at.y));
        if icon.filled() {
            // The outline on top rounds the corners.
            self.cmds.push(Cmd::FillPath { path: path.clone(), paint: color.into() });
            self.cmds.push(Cmd::StrokePath { path, width: size / 24.0 * 2.0, paint: color.into() });
        } else {
            self.cmds.push(Cmd::StrokePath { path, width: Self::pen(size), paint: color.into() });
        }
    }

    pub fn image(&mut self, id: u64, rect: RectF, radius: f32) {
        self.cmds.push(Cmd::Image { id, rect, radius });
    }

    pub fn push(&mut self, rect: RectF, radius: f32, opacity: f32) {
        self.cmds.push(Cmd::Push { rect, radius, opacity });
    }

    /// What was drawn from the command `from` on becomes one soft layer.
    pub fn soft(&mut self, from: usize, rect: RectF) {
        let cmds = Arc::new(self.cmds.split_off(from));
        self.cmds.push(Cmd::Soft { rect, cmds });
    }

    pub fn pop(&mut self) {
        self.cmds.push(Cmd::Pop);
    }

    /// Puts all of `other` in, `k` times as large, its corner at (`x`, `y`).
    pub fn place(&mut self, other: &Scene, k: f32, x: f32, y: f32) {
        self.cmds.extend(other.cmds.iter().map(|c| c.placed(k, x, y)));
    }

    /// Moves what was drawn from the command `from` on.
    pub fn shift(&mut self, from: usize, dx: f32, dy: f32) {
        self.swell(from, 1.0, dx, dy);
    }

    /// Scales what was drawn from the command `from` on around (`cx`, `cy`).
    pub fn zoom(&mut self, from: usize, k: f32, cx: f32, cy: f32) {
        self.swell(from, k, cx - cx * k, cy - cy * k);
    }

    fn swell(&mut self, from: usize, k: f32, dx: f32, dy: f32) {
        if k != 1.0 || dx != 0.0 || dy != 0.0 {
            self.cmds[from..].iter_mut().for_each(|c| *c = c.placed(k, dx, dy));
        }
    }

    /// A soft shadow around `r`, outside it only: what lies under glass stays
    /// clean.
    pub fn shadow(&mut self, r: RectF, radius: f32, reach: f32, strength: f32) {
        if strength <= 0.0 {
            return;
        }
        let rings = reach.round().max(1.0) as i32;
        for i in 0..rings {
            let near = 1.0 - (i as f32 + 0.5) / rings as f32;
            let grow = i as f32 + 1.0;
            // Lower than the body, as if lit from above.
            let ring = RectF::new(r.x - grow, r.y - grow + grow * 0.18, r.w + 2.0 * grow, r.h + 2.0 * grow);
            // Wide rings that overlap: no seams between them.
            let width = grow.min(3.0);
            self.stroke(ring, radius + grow, width, Rgba::BLACK.alpha(strength * 0.4 * near * near / width));
        }
    }

    /// The body every Islera surface shares: shadow, tint, the light on
    /// its upper edge and its border.
    pub fn body(&mut self, r: RectF, radius: f32, t: &Theme, reach: f32) {
        self.shadow(r, radius, reach, t.shadow);
        match t.wash {
            Some(b) => self.fill(r, radius, Paint::Linear { from: (r.x, r.y), to: (r.right(), r.bottom()), a: t.tint, b }),
            None => self.fill(r, radius, t.tint),
        }
        if t.sheen > 0.0 && t.backdrop != Backdrop::Liquid {
            // Refraction at the rim: bright above, gone by the middle, a trace below.
            let lit = |k: f32| Rgba::WHITE.alpha((k * t.sheen).min(1.0));
            let depth = r.h.min(90.0);
            let light = if t.is_light() { 0.5 } else { 0.09 };
            self.fill(r, radius, Paint::Linear { from: (r.x, r.y), to: (r.x, r.y + depth), a: lit(light), b: lit(0.0) });
            self.stroke(r, radius, 1.0, Paint::Linear { from: (r.x, r.y), to: (r.x, r.y + r.h * 0.6), a: lit(0.42), b: lit(0.03) });
        }
        if t.backdrop == Backdrop::Liquid && t.sheen > 0.0 {
            // In small previews, where no lens is at work.
            let lit = |k: f32| Rgba::WHITE.alpha(k * t.sheen);
            self.stroke(r, radius, 1.2, Paint::Linear { from: (r.x, r.y), to: (r.x + r.w * 0.2, r.bottom()), a: lit(0.85), b: lit(0.12) });
            self.stroke(r, radius, 1.2, Paint::Linear { from: (r.cx(), r.bottom()), to: (r.cx(), r.y + r.h * 0.6), a: lit(0.7), b: lit(0.0) });
        }
        if t.border > 0.0 {
            self.stroke(r, radius, 1.0, t.ink.alpha(t.border));
        }
    }

    /// A button of liquid glass on a pane of it: a veil and the light on its
    /// rim. The bend, where there is one, is the lens's.
    pub fn drop(&mut self, r: RectF, radius: f32, t: &Theme, heat: f32) {
        self.fill(r, radius, t.ink.fade(if t.is_light() { 0.07 } else { 0.11 } + 0.09 * heat));
        let white = |k: f32| Rgba::WHITE.alpha(k);
        self.stroke(r, radius, 1.1, Paint::Linear { from: (r.x, r.y), to: (r.x + r.h * 0.35, r.bottom()), a: white(0.62), b: white(0.06) });
        self.stroke(r, radius, 1.1, Paint::Linear { from: (r.x, r.bottom()), to: (r.x, r.cy()), a: white(0.3), b: white(0.0) });
    }

    /// The light on the edge of a card of liquid glass: from above, and a
    /// trace of it from below. `k` is 1 for the strongest.
    pub fn rim(&mut self, r: RectF, radius: f32, k: f32) {
        let white = |a: f32| Rgba::WHITE.alpha((a * k).min(1.0));
        self.stroke(r, radius, 1.0, Paint::Linear { from: (r.x, r.y), to: (r.x + r.h * 0.3, r.bottom()), a: white(0.42), b: white(0.05) });
        self.stroke(r, radius, 1.0, Paint::Linear { from: (r.x, r.bottom()), to: (r.x, r.y + r.h * 0.55), a: white(0.2), b: white(0.0) });
    }

    /// The body of a notch: grown out of the upper edge, with a hollow
    /// `shoulder` on either side where it meets the edge.
    pub fn hanging_body(&mut self, r: RectF, radius: f32, shoulder: f32, t: &Theme, reach: f32) {
        // The shadow begins below the shoulders: under them, glass would look
        // darker than in the middle.
        if t.shadow > 0.0 {
            let above = RectF { y: r.y - radius, h: r.h + radius, ..r };
            let mut under = Scene::default();
            under.shadow(above, radius, reach, t.shadow);
            for c in under.cmds {
                if let Cmd::Stroke { rect, radius, width, paint: Paint::Solid(full) } = c {
                    let paint = Paint::Linear { from: (r.x, r.y + shoulder), to: (r.x, r.y + shoulder + 14.0), a: full.alpha(0.0), b: full };
                    self.cmds.push(Cmd::Stroke { rect, radius, width, paint });
                }
            }
        }
        let paint = match t.wash {
            Some(b) => Paint::Linear { from: (r.x, r.y), to: (r.right(), r.bottom()), a: t.tint, b },
            None => t.tint.into(),
        };
        self.area(hanging(r, radius, shoulder), paint);
        if t.backdrop == Backdrop::Liquid && t.sheen > 0.0 {
            let edge = hanging_part(RectF { y: r.y - 0.6, h: r.h, ..r.inset(0.6) }, radius - 0.6, shoulder + 0.6, 1.0);
            self.path(edge, 1.4, Paint::Linear { from: (r.x, r.bottom()), to: (r.x, r.y), a: Rgba::WHITE.alpha(0.8 * t.sheen), b: Rgba::WHITE.alpha(0.1 * t.sheen) });
        }
        if t.border > 0.0 {
            self.path(hanging_part(RectF { y: r.y - 0.5, h: r.h, ..r.inset(0.5) }, radius - 0.5, shoulder + 0.5, 1.0), 1.0, t.ink.alpha(t.border));
        }
    }

    /// The body with a drop that parts from it, as one: `body`'s shadow, light
    /// and border along the outline of both.
    pub fn parting_body(&mut self, r: RectF, radius: f32, d: Drop, t: &Theme, reach: f32) {
        if t.shadow > 0.0 {
            let rings = reach.round().max(1.0) as i32;
            for i in 0..rings {
                let near = 1.0 - (i as f32 + 0.5) / rings as f32;
                let grow = i as f32 + 1.0;
                let width = grow.min(3.0);
                let ring = d.outline(r, radius, grow - width / 2.0).placed(1.0, 0.0, grow * 0.18);
                self.path(ring, width, Rgba::BLACK.alpha(t.shadow * 0.4 * near * near / width));
            }
        }
        let all = RectF { w: (d.x + d.r).max(r.right()) - r.x, ..r };
        let outline = d.outline(r, radius, 0.0);
        let paint = match t.wash {
            Some(b) => Paint::Linear { from: (r.x, r.y), to: (all.right(), r.bottom()), a: t.tint, b },
            None => t.tint.into(),
        };
        self.area(outline.clone(), paint);
        let lit = |k: f32| Rgba::WHITE.alpha((k * t.sheen).min(1.0));
        let edge = |grow: f32| d.outline(r, radius, grow);
        if t.sheen > 0.0 && t.backdrop == Backdrop::Liquid {
            self.path(edge(-0.6), 1.2, Paint::Linear { from: (r.x, r.y), to: (r.x, r.bottom()), a: lit(0.8), b: lit(0.12) });
            self.path(edge(-0.6), 1.2, Paint::Linear { from: (r.x, r.bottom()), to: (r.x, r.y + r.h * 0.6), a: lit(0.7), b: lit(0.0) });
        } else if t.sheen > 0.0 {
            let light = if t.is_light() { 0.5 } else { 0.09 };
            self.area(outline, Paint::Linear { from: (r.x, r.y), to: (r.x, r.bottom()), a: lit(light), b: lit(0.0) });
            self.path(edge(-0.5), 1.0, Paint::Linear { from: (r.x, r.y), to: (r.x, r.y + r.h * 0.6), a: lit(0.42), b: lit(0.03) });
        }
        if t.border > 0.0 {
            self.path(edge(-0.5), 1.0, t.ink.alpha(t.border));
        }
    }

    /// The edge light: the first `part` of the outline, lit. On a notch
    /// (`shoulder`) it runs from one shoulder around to the other.
    pub fn edge_light(&mut self, r: RectF, radius: f32, part: f32, shoulder: Option<f32>, t: &Theme) {
        let line = r.inset(1.0);
        let path = Arc::new(match shoulder {
            Some(s) => hanging_part(RectF { y: r.y - 1.0, h: r.h, ..line }, radius - 1.0, s + 1.0, part),
            None => outline_part(line, radius - 1.0, part),
        });
        if path.0.is_empty() {
            return;
        }
        let paint = |k: f32| Paint::Linear { from: (r.x, r.y), to: (r.right(), r.bottom()), a: t.accent.alpha(k), b: t.accent2.alpha(k) };
        self.cmds.push(Cmd::StrokePath { path: path.clone(), width: 5.0, paint: paint(0.22) });
        self.cmds.push(Cmd::StrokePath { path, width: 1.8, paint: paint(1.0) });
    }
}

/// A decoded picture: premultiplied BGRA rows without gaps.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

impl Picture {
    /// Colours as this program has them: already mixed with their opacity. A
    /// picture with a colour stronger than its opacity isn't, and would get
    /// bright, ragged edges.
    pub fn mixed(mut self) -> Self {
        if self.bgra.as_chunks::<4>().0.iter().any(|p| p[0].max(p[1]).max(p[2]) > p[3]) {
            for p in self.bgra.as_chunks_mut::<4>().0.iter_mut() {
                let a = u16::from(p[3]);
                p[..3].iter_mut().for_each(|v| *v = ((u16::from(*v) * a + 127) / 255) as u8);
            }
        }
        self
    }

    /// Turned the way it was taken: a camera held upright keeps its rows lying
    /// and only notes how they are to be shown (Exif 274, 1 to 8).
    pub fn upright(self, how: u16) -> Self {
        let (w, h) = (self.width as usize, self.height as usize);
        if !(2..=8).contains(&how) || self.bgra.len() < w * h * 4 {
            return self;
        }
        let lying = how >= 5;
        let (nw, nh) = if lying { (h, w) } else { (w, h) };
        let mut bgra = vec![0; nw * nh * 4];
        for (y, row) in bgra.chunks_exact_mut(nw * 4).enumerate() {
            for (x, p) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                // Where what is shown at x, y was kept.
                let (fx, fy) = match how {
                    2 => (w - 1 - x, y),
                    3 => (w - 1 - x, h - 1 - y),
                    4 => (x, h - 1 - y),
                    5 => (y, x),
                    6 => (y, h - 1 - x),
                    7 => (w - 1 - y, h - 1 - x),
                    _ => (w - 1 - y, x),
                };
                p.copy_from_slice(&self.bgra[(fy * w + fx) * 4..][..4]);
            }
        }
        Self { width: nw as u32, height: nh as u32, bgra }
    }

    /// Without the plain grey Windows puts under some of the small pictures it
    /// keeps of programs' icons: what differs from the grey stays, as much as
    /// it does. Anything else comes back as it is.
    pub fn without_backing(mut self) -> Self {
        let (w, h) = (self.width as usize, self.height as usize);
        if w == 0 || h == 0 || self.bgra.len() != w * h * 4 {
            return self;
        }
        let at = |x: usize, y: usize| &self.bgra[(y * w + x) * 4..][..4];
        let back: [u8; 4] = at(0, 0).try_into().unwrap_or_default();
        let grey = back[0].max(back[1]).max(back[2]) - back[0].min(back[1]).min(back[2]) <= 4;
        if back[3] != 255 || !grey || [at(w - 1, 0), at(0, h - 1), at(w - 1, h - 1)].iter().any(|c| **c != back) {
            return self;
        }
        for p in self.bgra.as_chunks_mut::<4>().0.iter_mut() {
            // The least opacity that still gives its colour.
            let part = |i: usize| {
                let (v, b) = (f32::from(p[i]), f32::from(back[i]));
                (v - b).abs() / if v > b { 255.0 - b } else { b.max(1.0) }
            };
            let a = part(0).max(part(1)).max(part(2)).min(1.0);
            for i in 0..3 {
                p[i] = (f32::from(p[i]) - f32::from(back[i]) * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
            }
            p[3] = (a * 255.0).round() as u8;
        }
        self
    }

    /// Not larger than `most`, every new pixel the mean of those it covers.
    pub fn shrunk(self, most: u32) -> Self {
        let (w, h) = (self.width, self.height);
        if w.max(h) <= most || w == 0 || h == 0 {
            return self;
        }
        let k = most as f32 / w.max(h) as f32;
        let (nw, nh) = (((w as f32 * k).round() as u32).max(1), ((h as f32 * k).round() as u32).max(1));
        // One way after the other; the weights are the parts covered.
        let line = |src: &[f32], n: usize, to: usize, stride: usize, lines: usize, jump: usize, out: &mut [f32], (os, oj): (usize, usize)| {
            let step = n as f32 / to as f32;
            for l in 0..lines {
                for i in 0..to {
                    let (a, b) = (i as f32 * step, (i + 1) as f32 * step);
                    let mut sum = [0f32; 4];
                    for j in a as usize..(b.ceil() as usize).min(n) {
                        let part = (b.min(j as f32 + 1.0) - a.max(j as f32)).max(0.0);
                        let at = (l * jump + j * stride) * 4;
                        (0..4).for_each(|c| sum[c] += src[at + c] * part);
                    }
                    let at = (l * oj + i * os) * 4;
                    (0..4).for_each(|c| out[at + c] = sum[c] / step);
                }
            }
        };
        let (w, h, tw, th) = (w as usize, h as usize, nw as usize, nh as usize);
        let src: Vec<f32> = self.bgra.iter().map(|v| f32::from(*v)).collect();
        let mut wide = vec![0f32; tw * h * 4];
        line(&src, w, tw, 1, h, w, &mut wide, (1, tw));
        let mut out = vec![0f32; tw * th * 4];
        line(&wide, h, th, tw, tw, 1, &mut out, (tw, 1));
        Self { width: nw, height: nh, bgra: out.into_iter().map(|v| v.round() as u8).collect() }
    }

    /// Without the empty room around it, square: Windows hands small icons
    /// out in the middle of a large empty picture, and every icon has its own
    /// margin. Like this they are all as large as each other, and none is a
    /// few pixels blown up.
    pub fn trimmed(self) -> Self {
        let mut p = self.cropped();
        if p.unframe() { p.cropped() } else { p }
    }

    fn cropped(self) -> Self {
        let (w, h) = (self.width as usize, self.height as usize);
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        for (i, _) in self.bgra.as_chunks::<4>().0.iter().enumerate().filter(|(_, p)| p[3] > 12) {
            let (x, y) = (i % w, i / w);
            (x0, x1, y0, y1) = (x0.min(x), x1.max(x + 1), y0.min(y), y1.max(y + 1));
        }
        if x1 <= x0 {
            return self;
        }
        let side = (x1 - x0).max(y1 - y0) + 2;
        if w == h && side * 100 >= w * 97 {
            return self;
        }
        // The middle of what is there; outside the picture it is empty.
        let (left, top) = ((x0 + x1) as i64 / 2 - side as i64 / 2, (y0 + y1) as i64 / 2 - side as i64 / 2);
        let mut bgra = vec![0; side * side * 4];
        for y in 0..side {
            for x in 0..side {
                let (fx, fy) = (left + x as i64, top + y as i64);
                if (0..w as i64).contains(&fx) && (0..h as i64).contains(&fy) {
                    let (from, to) = ((fy as usize * w + fx as usize) * 4, (y * side + x) * 4);
                    bgra[to..to + 4].copy_from_slice(&self.bgra[from..from + 4]);
                }
            }
        }
        Self { width: side as u32, height: side as u32, bgra }
    }

    /// Windows draws a thin frame around a small icon it was asked for large:
    /// a line at the edge, nothing inside it, and the icon in the middle.
    /// True when there was one, which has been wiped off.
    fn unframe(&mut self) -> bool {
        const LINE: usize = 6;
        let (w, h) = (self.width as usize, self.height as usize);
        if w != h || w < 96 {
            return false;
        }
        // How far each point is from the nearest edge.
        let depth = |i: usize| (i % w).min(w - 1 - i % w).min(i / w).min(h - 1 - i / w);
        let (mut line, mut within) = (0, 0);
        for (i, _) in self.bgra.as_chunks::<4>().0.iter().enumerate().filter(|(_, p)| p[3] > 12) {
            match depth(i) {
                d if d < LINE => line += 1,
                d if d < w / 5 => within += 1,
                _ => {}
            }
        }
        // All around, but for its corners maybe.
        let framed = within == 0 && line >= 3 * w;
        if framed {
            for (_, p) in self.bgra.as_chunks_mut::<4>().0.iter_mut().enumerate().filter(|(i, _)| depth(*i) < LINE) {
                p.fill(0);
            }
        }
        framed
    }

    /// No corner is seen through: it needs no tile under it.
    pub fn fills_its_square(&self) -> bool {
        let (w, h) = (self.width as usize, self.height as usize);
        // A little inside: rounded corners of a logo are cut off anyway.
        let (x, y) = (w / 12, h / 12);
        let solid = |x: usize, y: usize| self.bgra.get((y * w + x) * 4 + 3).is_some_and(|a| *a > 240);
        w.abs_diff(h) <= 2 && [(x, y), (w - 1 - x, y), (x, h - 1 - y), (w - 1 - x, h - 1 - y)].into_iter().all(|(x, y)| solid(x, y))
    }
}

/// The pictures scenes name. Small and bounded: the oldest leaves.
#[derive(Default)]
pub struct Images {
    next: u64,
    kept: HashMap<u64, Arc<Picture>>,
    /// Logos: these stay.
    fixed: HashMap<u64, Arc<Picture>>,
    last: u64,
}

impl Images {
    const MAX: u64 = 4;

    pub fn add(&mut self, p: Picture) -> u64 {
        self.next += 1;
        self.kept.insert(self.next, Arc::new(p));
        let oldest = self.next.saturating_sub(Self::MAX);
        self.kept.retain(|id, _| *id > oldest);
        self.next
    }

    /// One that stays until the end.
    pub fn keep(&mut self, p: Picture) -> u64 {
        // Counted from the other end: `add` goes by how old a number is.
        self.last += 1;
        let id = u64::MAX - self.last;
        self.fixed.insert(id, Arc::new(p));
        id
    }

    pub fn remove(&mut self, id: u64) {
        self.fixed.remove(&id);
    }

    pub fn get(&self, id: u64) -> Option<&Arc<Picture>> {
        self.kept.get(&id).or_else(|| self.fixed.get(&id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_icon_loses_its_empty_room_and_keeps_its_pixels() {
        // Twelve pixels wide in the middle of 64.
        let mut p = Picture { width: 64, height: 64, bgra: vec![0; 64 * 64 * 4] };
        for (x, y) in (26..38).flat_map(|x| (28..36).map(move |y| (x, y))) {
            p.bgra[(y * 64 + x) * 4..][..4].copy_from_slice(&[10, 20, 30, 255]);
        }
        let t = p.clone().trimmed();
        assert_eq!((t.width, t.height), (14, 14));
        assert_eq!(t.bgra.as_chunks::<4>().0.iter().filter(|q| **q == [10, 20, 30, 255]).count(), 12 * 8);
        // In a frame, as Windows gives a small one that was asked for large.
        let n = 160;
        let mut framed = Picture { width: n, height: n, bgra: vec![0; (n * n * 4) as usize] };
        for (x, y) in (0..n).flat_map(|x| (0..n).map(move |y| (x, y))) {
            let depth = x.min(y).min(n - 1 - x).min(n - 1 - y);
            if (12..15).contains(&depth) || (64..96).contains(&x) && (66..94).contains(&y) {
                framed.bgra[((y * n + x) * 4) as usize..][..4].copy_from_slice(&[60, 60, 60, 90]);
            }
        }
        let t = framed.clone().trimmed();
        assert_eq!((t.width, t.height), (34, 34), "the frame has gone");
        // A tile that has a line around it and something in it keeps both.
        framed.bgra[((32 * n + 32) * 4) as usize..][..4].copy_from_slice(&[60, 60, 60, 90]);
        assert_eq!(framed.clone().trimmed().width, n - 24 + 2);
        // Nothing to cut, and nothing there at all.
        let full = Picture { width: 8, height: 8, bgra: vec![255; 256] };
        assert_eq!(full.clone().trimmed(), full);
        let none = Picture { width: 8, height: 8, bgra: vec![0; 256] };
        assert_eq!(none.clone().trimmed(), none);
    }

    #[test]
    fn a_picture_shrinks_to_the_mean_of_what_it_was() {
        let p = Picture { width: 4, height: 2, bgra: [[0u8, 0, 0, 255], [100, 0, 0, 255], [0, 200, 0, 0], [0, 100, 0, 0]].concat().repeat(2) };
        let s = p.clone().shrunk(2);
        assert_eq!((s.width, s.height), (2, 1));
        assert_eq!(s.bgra, [50, 0, 0, 255, 0, 150, 0, 0]);
        assert_eq!(p.clone().shrunk(4), p);
        let odd = Picture { width: 7, height: 7, bgra: vec![90; 7 * 7 * 4] }.shrunk(3);
        assert!(odd.bgra.iter().all(|v| *v == 90) && odd.width == 3);
    }

    #[test]
    fn a_photo_is_shown_the_way_it_was_taken() {
        // A letter F, three wide and four high, as a camera would keep it for
        // each of the eight ways; all of them show the same F.
        let picture =
            |rows: &[&str]| Picture { width: rows[0].len() as u32, height: rows.len() as u32, bgra: rows.iter().flat_map(|r| r.bytes()).flat_map(|b| [b, b, b, 255]).collect() };
        let f = picture(&["###", "#..", "##.", "#.."]);
        let kept: [&[&str]; 8] = [
            &["###", "#..", "##.", "#.."],
            &["###", "..#", ".##", "..#"],
            &["..#", ".##", "..#", "###"],
            &["#..", "##.", "#..", "###"],
            &["####", "#.#.", "#..."],
            &["#...", "#.#.", "####"],
            &["...#", ".#.#", "####"],
            &["####", ".#.#", "...#"],
        ];
        for (how, rows) in (1..).zip(kept) {
            assert_eq!(picture(rows).upright(how), f, "{how}");
        }
        assert_eq!(f.clone().upright(0), f);
        assert_eq!(f.clone().upright(99), f);
    }

    #[test]
    fn a_grey_backing_goes_and_the_sign_on_it_stays() {
        let grey = [30u8, 30, 29, 255];
        let mut px = grey.repeat(9);
        px[16..20].copy_from_slice(&[0, 255, 0, 255]);
        let p = |bgra: Vec<u8>| Picture { width: 3, height: 3, bgra };
        let out = p(px).without_backing();
        assert_eq!((&out.bgra[0..4], &out.bgra[16..20]), (&[0, 0, 0, 0][..], &[0, 255, 0, 255][..]));
        // Clear corners, or a tile with a colour: its own.
        let mut clear = grey.repeat(9);
        clear[3] = 0;
        let tile = [200u8, 80, 20, 255].repeat(9);
        assert_eq!(p(clear.clone()).without_backing().bgra, clear);
        assert_eq!(p(tile.clone()).without_backing().bgra, tile);
    }

    #[test]
    fn colours_are_mixed_with_their_opacity_once() {
        let raw = Picture { width: 1, height: 1, bgra: vec![200, 100, 0, 128] };
        let once = raw.mixed();
        assert_eq!(once.bgra, [100, 50, 0, 128]);
        assert_eq!(once.clone().mixed(), once);
    }

    #[test]
    fn pictures_are_bounded() {
        let mut i = Images::default();
        let p = Picture { width: 1, height: 1, bgra: vec![0; 4] };
        let ids: Vec<u64> = (0..10).map(|_| i.add(p.clone())).collect();
        assert!(i.get(ids[0]).is_none() && i.get(ids[9]).is_some());
        assert_eq!(i.kept.len(), 4);
        let logo = i.keep(p.clone());
        (0..10).for_each(|_| {
            i.add(p.clone());
        });
        assert!(i.get(logo).is_some());
    }

    #[test]
    fn equal_scenes_are_equal() {
        let build = || {
            let mut s = Scene::default();
            s.icon(Icon::Play, RectF::new(0.0, 0.0, 30.0, 30.0), 20.0, Rgba::WHITE);
            s.text("a", RectF::default(), TextStyle::new(12.0, 400), Rgba::WHITE);
            s
        };
        assert_eq!(build(), build());
    }

    #[test]
    fn only_what_changed_is_drawn_again() {
        let r = |x: f32| RectF::new(x, 0.0, 10.0, 10.0);
        let c = Rgba(1, 2, 3, 255);
        let mut a = Scene::default();
        a.fill(RectF::new(0.0, 0.0, 500.0, 100.0), 0.0, c);
        a.fill(r(50.0), 0.0, c);
        a.fill(r(400.0), 0.0, c);
        let mut b = a.clone();
        assert_eq!(changed(&a.cmds, &b.cmds), None);
        b.cmds[1] = Cmd::Fill { rect: r(60.0), radius: 0.0, paint: c.into() };
        assert_eq!(changed(&a.cmds, &b.cmds), Some(RectF::new(50.0, 0.0, 20.0, 10.0)));
        // More of it than before.
        b.cmds.insert(2, Cmd::Fill { rect: r(80.0), radius: 0.0, paint: c.into() });
        assert_eq!(changed(&a.cmds, &b.cmds), Some(RectF::new(50.0, 0.0, 40.0, 10.0)));
        // A cut that fades takes along what it holds.
        let within = |o: f32| [Cmd::Push { rect: RectF::new(0.0, 0.0, 300.0, 50.0), radius: 0.0, opacity: o }, a.cmds[1].clone(), Cmd::Pop];
        assert_eq!(changed(&within(1.0), &within(0.5)), Some(RectF::new(0.0, 0.0, 300.0, 50.0)));
        // One that ends elsewhere can't be told.
        let mut early = within(1.0).to_vec();
        early.swap(1, 2);
        assert_eq!(changed(&within(1.0), &early), None);
    }
}
