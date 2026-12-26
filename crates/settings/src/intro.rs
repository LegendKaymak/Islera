//! What is seen once before the first start's steps: the Earth from above at
//! night, its cities lit, and the sun that comes up over the middle of its edge
//! while a few large words say that something new begins. Drawn with shapes, no
//! pictures; the steps themselves come after it, unchanged.

use std::f32::consts::TAU;

use hdx_core::color::readable_on;
use hdx_core::{RectF, Rgba};
use hdx_renderer::path::Seg;
use hdx_renderer::{Paint, Path, TextStyle};

use crate::welcome::{MARK, Step};
use crate::window::{Act, Draw, WINDOW, words_width};

const STARS: u32 = 130;
/// The Earth's radius: so large that only its upper edge is in the window.
const EARTH: f32 = 980.0;
/// The sun's.
const SUN: f32 = 33.0;
/// How far the sun draws back before it flies.
const DIP: f32 = 17.0;

fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

fn smooth(from: f32, to: f32, v: f32) -> f32 {
    let k = ((v - from) / (to - from)).clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

/// The same scattered number for the same `n`, 0 to 1.
fn scattered(n: u32) -> f32 {
    let n = n.wrapping_mul(0x9E37_79B1) ^ 0x5bd1_e995;
    let n = (n ^ (n >> 15)).wrapping_mul(0x85EB_CA6B);
    ((n ^ (n >> 13)) & 0xFFFF) as f32 / 65535.0
}

/// Fast at first, then gently to rest.
fn settle(k: f32) -> f32 {
    1.0 - (1.0 - k.clamp(0.0, 1.0)).powi(4)
}

/// When things happen, in seconds: the first words come and go, the last ones
/// come, and the button under them.
const FIRST: (f32, f32) = (0.8, 3.7);
const LAST: f32 = 4.2;
const BUTTON: f32 = 5.2;
/// How it gives way to the steps, in seconds: the sun has reached their mark and
/// they begin to open, they are open, all is over.
const OPENS: f32 = 0.94;
const OPENED: f32 = 1.7;
const LEAVES: f32 = 2.0;

/// How far it has come.
#[derive(Clone, Copy, Debug, Default)]
pub struct Intro {
    begun: f32,
    /// Seconds since somebody wanted to go on.
    gone: Option<f32>,
}

impl Intro {
    /// For those who want no motion: its last picture.
    pub fn still() -> Self {
        Self { begun: 60.0, gone: None }
    }

    pub fn leaves(&self) -> bool {
        self.gone.is_some()
    }

    pub fn leave(&mut self) {
        self.gone.get_or_insert(0.0);
    }

    /// `dt` seconds on; false when it is over.
    pub fn step(&mut self, dt: f32) -> bool {
        self.begun += dt;
        self.gone = self.gone.map(|g| g + dt);
        self.gone.is_none_or(|g| g < LEAVES)
    }

    /// How far the sun has come up, 0 to 1. It shows itself at about a third,
    /// just as the last words come.
    fn sun(&self) -> f32 {
        smooth(2.6, 7.8, self.begun)
    }

    /// How far the Earth has sunk away, and the sun has flown, 0 to 1.
    fn sunk(&self) -> f32 {
        smooth(0.05, 1.45, self.gone.unwrap_or(0.0))
    }

    fn flown(&self) -> f32 {
        smooth(0.17, OPENS + 0.03, self.gone.unwrap_or(0.0))
    }

    /// Before it flies the sun draws back a little, as one does for a leap.
    fn dip(&self) -> f32 {
        ((self.gone.unwrap_or(0.0) / 0.36).clamp(0.0, 1.0) * TAU / 2.0).sin()
    }

    /// The same, `ago` seconds earlier on the way out.
    fn before(&self, ago: f32) -> Self {
        Self { gone: self.gone.map(|g| g - ago), ..*self }
    }

    /// How fast everything falls behind, 1 at the fastest.
    fn rush(&self) -> f32 {
        ((self.sunk() - self.before(0.03).sunk()) / 0.0321).clamp(0.0, 1.0)
    }

    /// How high the Earth's edge stands, and the sun, as long as nobody leaves.
    fn edge_height(&self) -> f32 {
        // One rises a little oneself.
        mix(566.0, 486.0, smooth(0.0, 8.0, self.begun))
    }

    fn sun_height(&self) -> f32 {
        self.edge_height() + 76.0 - 128.0 * self.sun()
    }

    /// The first light along the edge, before the sun itself.
    fn dawn(&self) -> f32 {
        smooth(0.5, 4.6, self.begun)
    }
}

/// The Earth as one flies towards the morning: its ground comes over the edge
/// and passes below.
struct Globe {
    /// Where its edge is highest.
    top: f32,
    turned: f32,
}

impl Globe {
    /// Something `side` to the right and `down` before the edge, both in
    /// radians. What is still behind the edge lies on it.
    fn at(&self, side: f32, down: f32) -> (f32, f32) {
        (WINDOW.0 / 2.0 + EARTH * side.sin(), self.top + EARTH * (1.0 - side.cos() * down.max(0.0).cos()))
    }

    /// How far before the edge something is by now; it comes round again.
    fn down(&self, from: f32) -> f32 {
        (from + self.turned + 0.3).rem_euclid(1.3) - 0.3
    }

    /// A line along the edge, `out` outside of it.
    fn edge(&self, out: f32) -> Path {
        let line: Vec<_> = (-32..=32)
            .map(|i| {
                let a = i as f32 / 32.0 * 0.56;
                (WINDOW.0 / 2.0 + (EARTH + out) * a.sin(), self.top + EARTH - (EARTH + out) * a.cos())
            })
            .collect();
        Path::line(&line)
    }

    /// A closed shape with a ragged edge on the ground, added to `to`.
    fn patch(&self, to: &mut Path, (side, down): (f32, f32), (wide, long): (f32, f32), seed: u32) {
        let s = |n: u32| scattered(seed * 7 + n) * TAU;
        const POINTS: u32 = 64;
        for i in 0..POINTS {
            let a = i as f32 / POINTS as f32 * TAU;
            let rough = 1.0
                + 0.24 * (2.0 * a + s(1)).sin()
                + 0.17 * (3.0 * a + s(2)).sin()
                + 0.11 * (5.0 * a + s(3)).sin()
                + 0.06 * (9.0 * a + s(4)).sin()
                + 0.04 * (14.0 * a + s(5)).sin();
            let p = self.at(side + wide * rough * a.cos(), down + long * rough * a.sin());
            to.0.push(if i == 0 { Seg::Move(p) } else { Seg::Line(p) });
        }
        to.0.push(Seg::Close);
    }

    /// A cloud: puffs along a bent line, thick in the middle. `k` makes all of
    /// them larger or smaller.
    fn cloud(&self, to: &mut Path, (side, down): (f32, f32), (wide, thick): (f32, f32), k: f32, seed: u32) {
        let any = |n: u32| scattered(seed * 41 + n);
        let bend = (any(1) - 0.5) * 0.10;
        const PUFFS: u32 = 13;
        for i in 0..PUFFS {
            let u = (i as f32 + 0.8 * any(i * 3 + 5)) / PUFFS as f32 * 2.0 - 1.0;
            let fat = thick * (1.0 - 0.8 * u * u) * (0.55 + 0.75 * any(i * 3 + 6)) * k;
            let (cx, cy) = (side + wide * u, down + bend * u * u + thick * 1.1 * (any(i * 3 + 7) - 0.5));
            const POINTS: u32 = 14;
            for n in 0..POINTS {
                let a = n as f32 / POINTS as f32 * TAU;
                let p = self.at(cx + fat * 1.9 * a.cos(), cy + fat * a.sin());
                to.0.push(if n == 0 { Seg::Move(p) } else { Seg::Line(p) });
            }
            to.0.push(Seg::Close);
        }
    }
}

/// Land: where, how large.
const LAND: [((f32, f32), (f32, f32)); 13] = [
    ((-0.34, 0.12), (0.15, 0.12)),
    ((-0.24, 0.24), (0.10, 0.13)),
    ((-0.40, 0.36), (0.09, 0.10)),
    ((0.16, 0.30), (0.12, 0.10)),
    ((0.28, 0.22), (0.13, 0.11)),
    ((0.40, 0.34), (0.11, 0.12)),
    ((0.22, 0.46), (0.07, 0.10)),
    ((-0.10, 0.50), (0.10, 0.07)),
    ((-0.28, 0.66), (0.15, 0.10)),
    ((0.05, 0.80), (0.16, 0.11)),
    ((0.36, 0.74), (0.12, 0.10)),
    ((-0.05, 0.98), (0.13, 0.10)),
    ((0.03, 0.15), (0.035, 0.03)),
];

impl Draw<'_> {
    /// The whole of it, over everything drawn before.
    ///
    /// On leaving, the Earth sinks away while the sun flies up to the mark over
    /// the steps and becomes its dot; from there the steps open like an eye.
    pub fn intro(&mut self, at: Intro, step: Step) {
        self.sunrise(at);
        let Some(gone) = at.gone else { return self.intro_words(at, 0.0) };
        let words = smooth(0.0, 0.26, gone);
        if words < 1.0 {
            self.s.push(RectF::new(0.0, 0.0, WINDOW.0, WINDOW.1), 0.0, 1.0 - words);
            self.intro_words(at, words);
            self.s.pop();
        }
        if gone < OPENS {
            return;
        }
        let dot = self.dot();
        // As far as the corner that is furthest from the dot.
        let all = (WINDOW.0 - dot.0).hypot(WINDOW.1 - dot.1) + 8.0;
        let ring = |r: f32| RectF::new(dot.0 - r, dot.1 - r, 2.0 * r, 2.0 * r);
        let k = smooth(OPENS, OPENED, gone);
        let r = mix(4.0, all, k);
        self.s.push(ring(r), r, 1.0);
        self.s.fill(ring(r), 0.0, self.t.tint);
        // The steps come from a little nearer and swing into their place.
        let since = gone - OPENS;
        let from = self.s.cmds.len();
        self.welcome(step);
        self.s.zoom(from, 1.0 + 0.09 * (-5.4 * since).exp() * (8.5 * since).cos(), dot.0, dot.1);
        self.s.pop();
        self.opening(gone, k, r, all);
        self.sun_flies(at);
    }

    /// The light in which the steps open: its edge, an echo that follows over
    /// what is there already, and what springs from the dot.
    fn opening(&mut self, gone: f32, k: f32, r: f32, all: f32) {
        let (dot, accent) = (self.dot(), self.t.accent);
        let ring = |r: f32| RectF::new(dot.0 - r, dot.1 - r, 2.0 * r, 2.0 * r);
        let gold = Rgba::rgb(0xFFDFA8);
        // Gold on one side and the chosen colour on the other.
        let across = |r: f32, much: f32| Paint::Linear {
            from: (dot.0 + r * 0.95, dot.1),
            to: (dot.0 + r * 0.1, dot.1 + r),
            a: gold.mix(accent, 0.75 * k).alpha(much),
            b: accent.mix(gold, 0.35 * (1.0 - k)).alpha(much),
        };
        let shine = (1.0 - k).powf(0.7);
        let soft = self.s.cmds.len();
        for i in 0..22_u32 {
            let far = i as f32 / 21.0;
            let wide = 2.0 + 88.0 * far * far;
            let r = r + wide / 2.0;
            self.s.stroke(ring(r), r, wide, across(r, 0.055 * (1.0 - 0.6 * far) * shine));
        }
        self.s.soft(soft, RectF::new(0.0, 0.0, WINDOW.0, WINDOW.1));
        // Light splits a little at the edge.
        for (off, wide, color, much) in [(9.0, 1.4, 0x6FA8FF, 0.5), (4.5, 1.2, 0xFF8FC0, 0.45)] {
            let r = r + off * (0.4 + k);
            self.s.stroke(ring(r), r, wide, Rgba::rgb(color).alpha(much * shine));
        }
        self.s.stroke(ring(r + 2.4), r + 2.4, 2.6, across(r, 0.95 * shine));
        // The echo.
        let e = smooth(OPENS + 0.13, LEAVES, gone);
        if e > 0.0 {
            for (wide, much) in [(46.0, 0.035), (26.0, 0.05), (10.0, 0.08), (1.6, 0.4)] {
                let r = all * 0.82 * e + wide / 2.0;
                self.s.stroke(ring(r), r, wide, across(r, much * (1.0 - e).powf(1.3)));
            }
        }
        // The mark rings as the sun lands in it.
        let since = gone - OPENS;
        for late in [0.0, 0.14] {
            let u = ((since - late) / 0.6).clamp(0.0, 1.0);
            if u > 0.0 && u < 1.0 {
                let out = 16.0 * settle(u);
                self.s.stroke(MARK.inset(-out), MARK.h / 2.0 + out, 2.0 * (1.0 - u) + 0.4, accent.alpha(0.8 * (1.0 - u)));
            }
        }
        for i in 0..26_u32 {
            let life = 0.45 + 0.5 * scattered(i + 2100);
            let u = since / life;
            if u < 1.0 {
                let a = (i as f32 + scattered(i + 2140)) / 26.0 * TAU;
                let far = settle(u) * mix(34.0, 150.0, scattered(i + 2180));
                let color = gold.mix(accent, scattered(i + 2220)).alpha(1.0 - u);
                self.spark((dot.0 + a.cos() * far, dot.1 + a.sin() * far + 26.0 * u * u), (1.0 - 0.5 * u) * mix(1.0, 2.4, scattered(i + 2260)), i % 3 == 0, color);
            }
        }
    }

    /// A speck of light, some of them small stars.
    fn spark(&mut self, (x, y): (f32, f32), r: f32, star: bool, color: Rgba) {
        self.s.circle(x, y, r * 4.0, Paint::Glow { at: (x, y), r: r * 4.0, color: color.fade(0.35) });
        if star {
            let (l, c) = (r * 3.4, r * 0.55);
            let points = [(0.0, -l), (c, -c), (l, 0.0), (c, c), (0.0, l), (-c, c), (-l, 0.0), (-c, -c)];
            let mut p: Vec<Seg> = points.iter().enumerate().map(|(i, (px, py))| if i == 0 { Seg::Move((x + px, y + py)) } else { Seg::Line((x + px, y + py)) }).collect();
            p.push(Seg::Close);
            self.s.area(Path(p), color);
        } else {
            self.s.circle(x, y, r, color);
        }
    }

    /// The dot in the mark over the steps.
    fn dot(&self) -> (f32, f32, f32) {
        (MARK.right() - MARK.h / 2.0, MARK.cy(), MARK.h * 0.2)
    }

    /// Where the sun is on its way to the dot at `k` of it, and how large.
    fn flight(&self, from: f32, k: f32) -> (f32, f32, f32) {
        let dot = self.dot();
        let (a, b, c) = ((1.0 - k) * (1.0 - k), 2.0 * k * (1.0 - k), k * k);
        (WINDOW.0 / 2.0 * a + 372.0 * b + dot.0 * c, from * a + 6.0 * b + dot.1 * c, dot.2 + (SUN - dot.2) * (1.0 - k).powf(1.35))
    }

    /// The sun as it flies, with light trailing behind it and sparks that it
    /// sheds.
    fn sun_flies(&mut self, at: Intro) {
        let (k, gone) = (at.flown(), at.gone.unwrap_or(0.0));
        let from = at.sun_height();
        let (x, y, r) = self.flight(from, k);
        let (y, r) = (y + DIP * at.dip(), r * (1.0 + 0.1 * at.dip()));
        let land = readable_on(self.t.accent, Rgba::BLACK);
        let color = Rgba::rgb(0xFFFBF0).mix(land, smooth(0.7, 1.0, k));
        // Three veils, the inner ones shorter and brighter.
        for (ago, wide, much, near, far) in [(0.30, 1.5, 0.16, 0xFF9E78, 0xD873B8), (0.22, 1.0, 0.34, 0xFFC68A, 0xFF8E8E), (0.13, 0.55, 0.75, 0xFFF3D6, 0xFFB26B)] {
            let lag = at.before(ago).flown();
            if k - lag > 0.004 {
                self.veil(from, (k, lag), r * wide, (Rgba::rgb(near).mix(land, 0.5 * k * k).alpha(much), Rgba::rgb(far).alpha(0.0)));
            }
        }
        for i in 0..54_u32 {
            let born = mix(0.24, OPENS, (i as f32 + scattered(i + 1900)) / 54.0);
            let u = (gone - born) / mix(0.35, 0.85, scattered(i + 1700));
            if !(0.0..1.0).contains(&u) {
                continue;
            }
            let then = Intro { gone: Some(born), ..at }.flown();
            let (px, py, pr) = self.flight(from, then);
            let (a, v) = (scattered(i + 1740) * TAU, mix(14.0, 62.0, scattered(i + 1780)));
            let place = (px + a.cos() * (pr * 0.6 + v * settle(u)), py + a.sin() * (pr * 0.6 + v * settle(u)) + 58.0 * u * u);
            let blink = 0.7 + 0.3 * (gone * 26.0 + i as f32 * 1.7).sin();
            let color = Rgba::rgb(0xFFE7BE).mix(self.t.accent, then * scattered(i + 1820)).alpha((1.0 - u) * blink);
            self.spark(place, mix(0.8, 2.1, scattered(i + 1860)) * (1.0 - 0.4 * u), i % 4 == 0, color);
        }
        // Its light lands with it, swells once and goes.
        let landed = smooth(OPENS - 0.05, LEAVES, gone);
        let swell = ((gone - OPENS + 0.04) / 0.5).clamp(0.0, 1.0);
        let swell = 70.0 * (swell * TAU / 2.0).sin();
        for (wide, much) in [(5.0, 0.22), (3.6, 0.3), (2.4, 0.5), (1.6, 0.6)] {
            let glow = r * wide * mix(1.0, 3.2, k) + swell * wide / 5.0 + 24.0 * landed;
            self.s.circle(x, y, glow, Paint::Glow { at: (x, y), r: glow, color: Rgba::rgb(0xFFD9A4).mix(color, k).alpha(much * (1.0 - landed)) });
        }
        self.s.circle(x, y, r, color);
    }

    /// Light along the sun's way between two points of it, from full width to
    /// nothing.
    fn veil(&mut self, from: f32, (k, lag): (f32, f32), r: f32, (a, b): (Rgba, Rgba)) {
        const PIECES: i32 = 18;
        let mut sides = (Vec::new(), Vec::new());
        for i in 0..=PIECES {
            let u = i as f32 / PIECES as f32;
            let here = mix(k, lag, u);
            let (p, q) = (self.flight(from, here), self.flight(from, here + 0.004));
            let (dx, dy) = (q.0 - p.0, q.1 - p.1);
            let n = dx.hypot(dy).max(1e-4);
            let wide = r * 0.94 * (1.0 - u).powf(0.8);
            sides.0.push((p.0 - dy / n * wide, p.1 + dx / n * wide));
            sides.1.push((p.0 + dy / n * wide, p.1 - dx / n * wide));
        }
        sides.1.reverse();
        let mut tail: Vec<Seg> = sides.0.into_iter().chain(sides.1).enumerate().map(|(i, p)| if i == 0 { Seg::Move(p) } else { Seg::Line(p) }).collect();
        tail.push(Seg::Close);
        let (head, end) = (self.flight(from, k), self.flight(from, lag));
        self.s.area(Path(tail), Paint::Linear { from: (head.0, head.1), to: (end.0, end.1), a, b });
    }

    fn intro_words(&mut self, at: Intro, left: f32) {
        let t = self.t;
        let (middle, top, wide) = (WINDOW.0 / 2.0, 88.0, 720.0);
        let x = middle - wide / 2.0;
        // Large words rise from behind an edge, line after line, and leave over it.
        let title = |me: &mut Self, words: &str, from: f32, to: f32| {
            for (i, line) in words.split('\n').enumerate() {
                let late = 0.17 * i as f32;
                let comes = settle((at.begun - from - late) / 0.95);
                let goes = smooth(to + late * 0.6, to + late * 0.6 + 0.42, at.begun);
                if comes <= 0.0 || goes >= 1.0 {
                    continue;
                }
                let r = RectF::new(x, top + 60.0 * i as f32, wide, 60.0);
                me.s.push(RectF::new(x - 8.0, r.y - 4.0, wide + 16.0, 68.0), 0.0, (comes * 1.4).min(1.0) * (1.0 - goes));
                me.s.text(line, RectF { y: r.y + 57.0 * (1.0 - comes) - 57.0 * goes * goes, ..r }, TextStyle::new(52.0, 750).center(), t.ink);
                me.s.pop();
            }
        };
        title(self, self.tr.get("intro.first"), FIRST.0, FIRST.1);
        title(self, self.tr.get("intro.last"), LAST, f32::MAX);
        let rises = |me: &mut Self, from: f32, draw: &mut dyn FnMut(&mut Self)| {
            let k = settle((at.begun - from) / 0.9);
            if k > 0.0 {
                me.s.push(RectF::new(0.0, 0.0, WINDOW.0, WINDOW.1), 0.0, k);
                let first = me.s.cmds.len();
                draw(me);
                me.s.shift(first, 0.0, 20.0 * (1.0 - k) - 14.0 * left);
                me.s.pop();
            }
        };
        rises(self, LAST + 0.5, &mut |me| me.s.text(me.tr.get("intro.note"), RectF::new(x, top + 130.0, wide, 28.0), TextStyle::new(16.0, 450).center(), t.ink.fade(0.86)));
        let label = self.tr.get("intro.go");
        let bw = words_width(label) * 1.08 + 68.0;
        let b = RectF::new(middle - bw / 2.0, top + 180.0, bw, 46.0);
        rises(self, BUTTON, &mut |me| {
            let from = me.s.cmds.len();
            let heat = me.heat("intro go", b);
            me.s.fill(b, 23.0, t.accent.mix(t.ink, 0.25 * heat));
            me.s.text(label, b, TextStyle::new(15.0, 700).center(), t.on_accent());
            me.dent(from, b);
        });
        // Nobody has to wait for the button.
        let skip = smooth(0.8, 1.6, at.begun) * (1.0 - smooth(BUTTON - 0.2, BUTTON + 0.3, at.begun));
        let word = self.tr.get("intro.skip");
        let c = RectF::new(WINDOW.0 - 44.0 - words_width(word) - 34.0, 22.0, words_width(word) + 34.0, 36.0);
        if skip > 0.01 {
            let heat = self.heat("intro skip", c);
            self.s.fill(c, 18.0, t.ink.fade((0.1 + 0.1 * heat) * skip));
            self.s.text(word, c, TextStyle::new(13.5, 600).center(), t.ink.fade(0.9 * skip));
        }
        if !at.leaves() {
            self.hit(if at.begun < BUTTON { c } else { b }, Act::Begin);
        }
    }

    /// Space, the sun and the Earth before it.
    fn sunrise(&mut self, at: Intro) {
        let (w, h) = WINDOW;
        let (up, dawn, t) = (at.sun(), at.dawn(), at.begun);
        let x = w / 2.0;
        let globe = Globe { top: at.edge_height() + 330.0 * at.sunk(), turned: 0.012 * t };
        let top = globe.top;
        let flown = at.flown();
        let (sx, sun, _) = self.flight(at.sun_height(), flown);
        let sun = sun + DIP * at.dip();
        // How much of the sun is out, and the flash as it breaks over the edge.
        let out = smooth(top + SUN, top - SUN, sun);
        let flash = out * (1.0 - smooth(4.6, 7.6, t));
        let day = Rgba::rgb(0xFFE9C6);

        // Space, with a breath of blue towards the Earth.
        self.s.fill(
            RectF::new(0.0, 0.0, w, h),
            0.0,
            Paint::Linear {
                from: (0.0, 0.0),
                to: (0.0, top),
                a: Rgba::rgb(0x03040B).mix(Rgba::rgb(0x0A1330), up),
                b: Rgba::rgb(0x060A1A).mix(Rgba::rgb(0x1C3A78), 0.35 * dawn + 0.65 * up),
            },
        );
        self.stars(at);
        let all = RectF::new(0.0, 0.0, w, h);
        let soft = self.s.cmds.len();
        // What the sun lights up around it, warm near it and blue further out.
        for (r, color, much) in [
            (660.0, 0x3E7BE0, 0.10 * dawn + 0.22 * up),
            (450.0, 0xD873B8, 0.08 * dawn.powi(4) + 0.20 * out),
            (300.0, 0xFF9E78, 0.10 * dawn.powi(4) + 0.30 * out),
            (165.0, 0xFFD6A0, 0.55 * out),
            (84.0, 0xFFF6E0, 0.85 * out),
        ] {
            let much = much * (1.0 - flown);
            self.s.circle(sx, sun, r, Paint::Glow { at: (sx, sun), r, color: Rgba::rgb(color).alpha(much) });
        }
        // On leaving, space turns into the ground of the steps.
        if flown > 0.0 {
            self.s.fill(RectF::new(0.0, 0.0, w, h), 0.0, self.t.tint.alpha(0.42 * smooth(0.35, 1.0, flown)));
        }

        // The air: thin, blue, brightest where the sun is about to be.
        let spread = mix(150.0, 860.0, smooth(0.0, 1.0, 0.55 * dawn + 0.45 * up));
        let glow = |color: u32, much: f32, r: f32| Paint::Glow { at: (x, top), r, color: Rgba::rgb(color).alpha(much) };
        for i in 0..44_u32 {
            let k = i as f32 / 43.0;
            let thick = 2.0 + 74.0 * k * k * mix(0.5, 1.0, dawn);
            let color = if i < 11 { 0x9BD8FF } else { 0x3F86F0 };
            self.s.path(globe.edge(thick / 2.0), thick, glow(color, (0.024 + 0.034 * (1.0 - k)) * (0.12 + 0.88 * dawn), spread * (0.7 + 0.6 * scattered(i + 900))));
        }

        self.s.soft(soft, all);

        match at.gone {
            None => self.s.circle(x, sun, SUN, Rgba::rgb(0xFFFBF0)),
            // Later it is drawn over the steps.
            Some(g) if g < OPENS => self.sun_flies(at),
            Some(_) => {}
        }
        let soft = self.earth(&globe, at, spread);

        // Haze over the ground towards the edge, then the bright edge itself.
        for i in 0..12_u32 {
            let k = i as f32 / 11.0;
            let thick = 1.5 + 34.0 * k * k;
            self.s.path(globe.edge(-thick / 2.0), thick, glow(0x6FB8FF, 0.075 * (0.1 + 0.9 * dawn), spread * (0.7 + 0.6 * scattered(i + 950))));
        }
        self.s.soft(soft, all);
        self.s.path(globe.edge(0.0), 3.4, glow(0x7CC4FF, 0.12 + 0.6 * dawn, spread * 1.05));
        self.s.path(globe.edge(0.2), 1.6, glow(0xF2FBFF, 0.9 * dawn, spread * 0.8));
        // Red and gold right where it comes up.
        self.s.path(globe.edge(0.6), 3.6, glow(0xFFB26B, dawn * dawn, mix(60.0, 300.0, dawn)));

        // Its glare, over everything as in an eye.
        let (out, flash) = (out * (1.0 - flown).powi(2), flash * (1.0 - flown).powi(2));
        if out > 0.0 {
            let shown = sun.min(top - 2.0);
            let turn = 0.05 * (t * 0.35).sin();
            for i in 0..18_u32 {
                let a = i as f32 / 18.0 * TAU + turn;
                let long = [205.0, 120.0, 150.0][i as usize % 3] * (0.82 + 0.18 * (t * 0.8 + i as f32 * 1.9).sin()) * mix(0.45, 1.0, out) * (1.0 + 0.35 * flash);
                let tip = (sx + a.cos() * long, shown + a.sin() * long);
                let (ax, ay) = (-a.sin() * 2.0, a.cos() * 2.0);
                let ray = Path(vec![Seg::Move((sx + ax, shown + ay)), Seg::Line(tip), Seg::Line((sx - ax, shown - ay)), Seg::Close]);
                self.s.area(ray, Paint::Glow { at: (sx, shown), r: long, color: day.alpha(0.26 * out + 0.24 * flash) });
            }
            // A streak of light to both sides.
            for (long, thick, much) in [(430.0, 1.4, 0.5), (300.0, 4.0, 0.22), (170.0, 9.0, 0.14)] {
                let long = long * (0.7 + 0.5 * flash + 0.3 * out);
                self.s.fill(
                    RectF::new(sx - long, shown - thick / 2.0, long * 2.0, thick),
                    thick / 2.0,
                    Paint::Glow { at: (sx, shown), r: long, color: day.alpha(much * (0.45 * out + flash).min(1.0)) },
                );
            }
            let r = 60.0 + 90.0 * flash;
            self.s.circle(sx, shown, r, Paint::Glow { at: (sx, shown), r, color: Rgba::WHITE.alpha(0.55 * out + 0.35 * flash) });
        }
        // Out of the dark, once.
        let dark = 1.0 - smooth(0.0, 1.4, t);
        if dark > 0.0 {
            self.s.fill(RectF::new(0.0, 0.0, w, h), 0.0, Rgba::rgb(0x020308).alpha(dark));
        }
    }

    fn stars(&mut self, at: Intro) {
        let (w, t) = (WINDOW.0, at.begun);
        // They pale before the sun and don't quite go: this is space.
        let much = 1.0 - 0.72 * at.sun() * (1.0 - at.sunk());
        let (rush, goal) = (at.rush(), self.dot());
        for i in 0..STARS {
            let (x, y, size) = (scattered(i * 3 + 1) * w, scattered(i * 3 + 2) * (at.edge_height() + 70.0) + 3.0 * at.sun(), scattered(i * 3 + 3));
            if (190.0..750.0).contains(&x) && (90.0..330.0).contains(&y) {
                // Not between the words.
                continue;
            }
            // One flies towards the mark: they part before it, the near ones faster.
            let (dx, dy) = (x - goal.0, y - goal.1);
            let part = 1.0 + (0.15 + 0.9 * size) * at.sunk();
            let (x, y) = (goal.0 + dx * part, goal.1 + dy * part);
            let twinkle = 0.66 + 0.34 * (t * (0.5 + size) + size * TAU * 4.0).sin();
            let comes = smooth(0.0, 0.9, t - 0.2 - 1.7 * scattered(i + 500));
            let color = if i % 5 == 0 { Rgba::rgb(0xBFD4FF) } else { Rgba::WHITE };
            let (r, color) = (0.5 + 0.95 * size * size, color.alpha((0.22 + 0.68 * size) * twinkle * much * comes));
            // At speed they become lines.
            let long = (0.03 + 0.10 * size) * rush;
            if long > 0.004 {
                let back = (x - dx * long, y - dy * long);
                self.s.path(Path::line(&[back, (x, y)]), r * 1.7, Paint::Linear { from: back, to: (x, y), a: color.alpha(0.0), b: color });
            } else {
                self.s.circle(x, y, r, color);
            }
        }
        // More of them come into sight the faster it goes.
        if rush > 0.02 {
            for i in 0..96_u32 {
                let near = scattered(i + 1300);
                let a = mix(-0.12, 1.75, scattered(i + 1400));
                let way = (scattered(i + 1500) + (0.5 + 0.7 * near) * at.sunk()).fract();
                let far = 60.0 + 1080.0 * way.powf(1.7);
                let long = far * mix(0.10, 0.26, near) * rush;
                let (c, d) = (a.cos(), a.sin());
                let (back, tip) = ((goal.0 + c * (far - long), goal.1 + d * (far - long)), (goal.0 + c * far, goal.1 + d * far));
                let color = Rgba::rgb([0xFFFFFF, 0xBFD4FF, 0xFFE3BE, 0x8FB8FF][i as usize % 4]);
                // Faint where they begin and where they would come round again.
                let seen = smooth(0.0, 0.3, way) * (1.0 - smooth(0.9, 1.0, way));
                self.s.path(
                    Path::line(&[back, tip]),
                    (0.6 + 1.5 * near) * (0.4 + way),
                    Paint::Linear { from: back, to: tip, a: color.alpha(0.0), b: color.alpha((0.16 + 0.44 * near) * rush * seen) },
                );
            }
        }
        // Now and then one falls.
        let fall = (t + 6.4) % 9.0;
        if fall < 0.9 && t < 50.0 && !at.leaves() {
            let k = fall / 0.9;
            let (x, y) = (700.0 + 190.0 * k, 66.0 + 84.0 * k);
            let tail = 76.0 * (k * (1.0 - k) * 4.0);
            let (a, b) = ((x - tail * 0.915, y - tail * 0.404), (x, y));
            self.s.path(Path::line(&[a, b]), 1.6, Paint::Linear { from: a, to: b, a: Rgba::WHITE.alpha(0.0), b: Rgba::WHITE.alpha(0.9 * much * (1.0 - k)) });
        }
    }

    /// Sea, land, the lights of its cities where it is still night, clouds.
    /// Tells from which command on the clouds are.
    fn earth(&mut self, globe: &Globe, at: Intro, spread: f32) -> usize {
        let soft = self.s.cmds.len();
        let (up, dawn, t) = (at.sun(), at.dawn(), at.begun);
        let (x, top) = (WINDOW.0 / 2.0, globe.top);
        let light = |color: u32, much: f32, r: f32| Paint::Glow { at: (x, top - 10.0), r, color: Rgba::rgb(color).alpha(much) };
        // How far the day has come over the edge.
        let reach = mix(90.0, 640.0, up);
        self.s.circle(x, top + EARTH, EARTH, Rgba::rgb(0x040916));
        self.s.circle(x, top + EARTH, EARTH, light(0x1E63C4, 0.12 * dawn + 0.8 * up, reach * 1.15));
        self.s.circle(x, top + EARTH, EARTH, light(0x4FB4F2, 0.55 * up, reach * 0.62));

        // Shallow water round the land, the land, and its dry heights.
        let ground = |k: f32, seed: u32| {
            let mut all = Path::default();
            for (i, ((side, down), (wide, long))) in LAND.into_iter().enumerate() {
                globe.patch(&mut all, (side, globe.down(down)), (wide * k, long * k), i as u32 + seed);
            }
            all
        };
        self.s.area(ground(1.13, 3), light(0x5FD6E8, 0.34 * up, reach));
        let land = ground(1.0, 3);
        self.s.area(land.clone(), Rgba::rgb(0x0A1322));
        self.s.area(land.clone(), light(0x2C7F63, 0.95 * up, reach * 1.15));
        self.s.area(land, light(0x8CC27A, 0.65 * up, reach * 0.6));
        self.s.area(ground(0.58, 40), light(0xE2C78A, 0.55 * up, reach * 0.85));

        // The sun on the water below it.
        let shine = smooth(0.3, 0.9, up);
        self.s.circle(x, top + EARTH, EARTH, Paint::Glow { at: (x, top), r: 150.0, color: Rgba::rgb(0xFFE6BC).alpha(0.5 * shine) });
        self.s.soft(soft, RectF::new(0.0, 0.0, WINDOW.0, WINDOW.1));
        for i in 0..22_u32 {
            let k = (i as f32 + 0.5) / 22.0;
            let blink = 0.5 + 0.5 * (t * (0.8 + scattered(i + 40)) + scattered(i + 70) * TAU).sin();
            let long = mix(26.0, 9.0, k) * (0.5 + scattered(i + 11));
            let gx = x + (scattered(i + 23) - 0.5) * mix(150.0, 60.0, k);
            self.s.fill(RectF::new(gx - long / 2.0, top + 5.0 + 78.0 * k * k, long, 1.0 + 0.9 * k), 0.9, Rgba::rgb(0xFFF1D2).alpha(0.55 * blink * shine * (1.0 - 0.8 * k)));
        }

        // Cities, until the morning is there.
        let wakes = smooth(0.4, 2.4, t);
        for (i, ((side, down), (wide, long))) in LAND.into_iter().enumerate() {
            let down = globe.down(down);
            let mut before = None;
            for c in 0..6_u32 {
                let n = i as u32 * 97 + c * 13 + 1000;
                let (a, r) = (scattered(n) * TAU, 0.72 * scattered(n + 1).sqrt());
                let (cs, cd) = (side + wide * r * a.cos(), down + long * r * a.sin());
                let (px, py) = globe.at(cs, cd);
                // How dark it still is there, and it dims towards the edge.
                let far = ((px - x).powi(2) + (py - top).powi(2)).sqrt();
                let night = smooth(reach * 0.35, reach * 0.95, far + 40.0 * (1.0 - up)) * smooth(0.02, 0.12, cd) * wakes;
                if night > 0.02 && py < WINDOW.1 + 20.0 {
                    let big = 0.5 + scattered(n + 2);
                    let r = 12.0 * big;
                    self.s.circle(px, py, r, Paint::Glow { at: (px, py), r, color: Rgba::rgb(0xFFB45A).alpha(0.24 * night) });
                    for d in 0..11_u32 {
                        let m = n * 31 + d * 3;
                        let (a, r) = (scattered(m) * TAU, 0.026 * big * scattered(m + 1));
                        let (dx, dy) = globe.at(cs + r * a.cos(), cd + r * a.sin());
                        self.s.circle(dx, dy, 0.55 + 0.75 * scattered(m + 2) * (1.0 - r / 0.04), Rgba::rgb(0xFFD894).alpha(night * (0.45 + 0.55 * scattered(m + 2))));
                    }
                    // Roads to the one before.
                    if let Some((bs, bd)) = before {
                        for d in 1..12_u32 {
                            let k = d as f32 / 12.0;
                            let (dx, dy) = globe.at(mix(bs, cs, k) + 0.006 * (k * 9.0 + n as f32).sin(), mix(bd, cd, k));
                            self.s.circle(dx, dy, 0.5, Rgba::rgb(0xFFC97E).alpha(0.4 * night));
                        }
                    }
                }
                before = Some((cs, cd));
            }
        }

        let clouds = self.s.cmds.len();
        // Clouds, each layer smaller and brighter than the one below it, with a
        // shadow on the ground.
        for (k, shift, night, day) in [(1.15, 0.012, 0.0, 0.0), (1.0, 0.0, 0.07, 0.42), (0.66, -0.003, 0.06, 0.6)] {
            let mut puffs = Path::default();
            for i in 0..21_u32 {
                let m = i * 11 + 400;
                // They drift a little of their own.
                let side = (scattered(m) - 0.5) * 1.15 + 0.004 * t.min(60.0) * (0.3 + scattered(m + 3));
                let down = globe.down(i as f32 / 21.0 * 1.3 + 0.05 * scattered(m + 1)) + shift;
                let size = 0.5 + 0.8 * scattered(m + 2);
                globe.cloud(&mut puffs, (side, down), (0.12 * size, 0.017 * size), k, m);
            }
            if day == 0.0 {
                self.s.area(puffs, light(0x061430, 0.22 * up, reach));
                continue;
            }
            self.s.area(puffs.clone(), Rgba::rgb(0x8FA6D8).alpha(night));
            self.s.area(puffs.clone(), light(0xF7FAFF, day * up, spread.min(reach * 1.4)));
            self.s.area(puffs, light(0xFFC592, 0.4 * dawn, mix(60.0, 240.0, dawn)));
        }
        // Night keeps the lower corners.
        let foot = WINDOW.1 - 90.0;
        self.s.fill(
            RectF::new(0.0, foot, WINDOW.0, 90.0),
            0.0,
            Paint::Linear { from: (0.0, foot), to: (0.0, WINDOW.1), a: Rgba::rgb(0x03060F).alpha(0.0), b: Rgba::rgb(0x03060F).alpha(0.6) },
        );
        clouds
    }
}
