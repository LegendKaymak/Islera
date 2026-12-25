//! What the first start sails through: a night at sea that turns into morning
//! while one goes from step to step, a small boat whose sail has the chosen
//! accent, and the island it comes to. Drawn with a few shapes, no pictures.

use std::f32::consts::TAU;

use hdx_core::{RectF, Rgba};
use hdx_renderer::path::{Seg, wave};
use hdx_renderer::{Paint, Path};

use crate::welcome::Step;
use crate::window::{Draw, WINDOW};

/// Where the water begins while the sea is all there is to see.
const OPEN_SEA: f32 = 470.0;
/// How much of the window's foot is water during the steps.
const FOOT: f32 = 84.0;
const STARS: u32 = 90;

fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

fn smooth(from: f32, to: f32, v: f32) -> f32 {
    let k = ((v - from) / (to - from)).clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

/// Night, the hour before dawn, morning.
fn hour(p: f32, night: u32, dawn: u32, day: u32) -> Rgba {
    let (night, dawn, day) = (Rgba::rgb(night), Rgba::rgb(dawn), Rgba::rgb(day));
    if p < 0.5 { night.mix(dawn, p * 2.0) } else { dawn.mix(day, p * 2.0 - 1.0) }
}

/// The same scattered number for the same `n`, 0 to 1.
fn scattered(n: u32) -> f32 {
    let n = n.wrapping_mul(0x9E37_79B1) ^ 0x5bd1_e995;
    let n = (n ^ (n >> 15)).wrapping_mul(0x85EB_CA6B);
    ((n ^ (n >> 13)) & 0xFFFF) as f32 / 65535.0
}

/// Water with a gently moving surface, down to the window's foot.
fn water(y: f32, height: f32, length: f32, phase: f32) -> Path {
    let (w, h) = WINDOW;
    let mut p = wave(-80.0, w + 80.0, y, height, length, phase);
    p.0.extend([Seg::Line((w + 80.0, h + 8.0)), Seg::Line((-80.0, h + 8.0)), Seg::Close]);
    p
}

/// A piece of a path, so wide and so high, moved to (`x`, `y`). A width below
/// nothing turns it round.
fn scaled(s: Seg, x: f32, y: f32, wide: f32, high: f32) -> Seg {
    let at = |p: (f32, f32)| (x + p.0 * wide, y + p.1 * high);
    match s {
        Seg::Move(p) => Seg::Move(at(p)),
        Seg::Line(p) => Seg::Line(at(p)),
        Seg::Cubic(a, b, c) => Seg::Cubic(at(a), at(b), at(c)),
        Seg::Close => Seg::Close,
    }
}

/// Fast at first, then gently to rest.
fn settle(k: f32) -> f32 {
    1.0 - (1.0 - k.clamp(0.0, 1.0)).powi(4)
}

/// Where the boat lies at a step while the sea is the window's foot, and while
/// it is all there is.
fn mooring(step: Step) -> f32 {
    match step {
        Step::Sail => 470.0,
        // By the landing stage.
        Step::Arrive => 398.0,
        _ => 74.0 + 726.0 * (step as usize as f32 - 1.0) / (Step::ALL.len() as f32 - 3.0),
    }
}

/// How far the voyage has come. It has a pace of its own: the sun doesn't rise
/// as fast as a button answers.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sea {
    at: Option<Step>,
    from: Option<Step>,
    /// Seconds since the window opened, and since the step was changed.
    pub begun: f32,
    pub here: f32,
    /// From night, 0, to morning, 1; and how open the sea is. Both with where
    /// they were when the step was changed.
    day: (f32, f32),
    open: (f32, f32),
    /// Where the boat is and how fast it goes.
    boat: f32,
    speed: f32,
    /// It sails out of sight before it comes in again on the left.
    leaves: bool,
    /// 1 when its bow points to the right, -1 to the left.
    bow: f32,
}

impl Sea {
    fn goal(step: Step) -> (f32, f32) {
        (step as usize as f32 / (Step::ALL.len() as f32 - 1.0), f32::from(step.at_sea()))
    }

    /// For those who want no motion: there already.
    pub fn still(step: Step) -> Self {
        let (day, open) = Self::goal(step);
        Self { at: Some(step), from: None, begun: 99.0, here: 99.0, day: (day, day), open: (open, open), boat: mooring(step), speed: 0.0, leaves: false, bow: 1.0 }
    }

    /// The step before this one, while its words are still going.
    pub fn left(&self) -> Option<(Step, f32)> {
        self.from.filter(|s| s.at_sea() && self.here < 0.28).map(|s| (s, self.here / 0.28))
    }

    pub fn step(&mut self, step: Step, dt: f32) {
        if self.at.is_none() {
            // The first picture of all: dark, the boat not in sight yet.
            *self = Self { begun: 0.0, here: 0.0, boat: -110.0, ..Self::still(step) };
        } else if self.at != Some(step) {
            let forward = self.at.is_some_and(|s| (s as usize) < step as usize);
            // Between the open sea and its small picture it doesn't slide
            // backwards: it goes on to the right and comes in from the left.
            self.leaves = forward && self.at.is_some_and(|s| s.at_sea()) != step.at_sea();
            (self.from, self.at, self.here) = (self.at, Some(step), 0.0);
            (self.day.1, self.open.1) = (self.day.0, self.open.0);
        }
        self.begun += dt;
        self.here += dt;
        let (day, open) = Self::goal(step);
        self.day.0 = mix(self.day.1, day, smooth(0.0, if step == Step::Arrive { 3.8 } else { 1.8 }, self.here));
        self.open.0 = mix(self.open.1, open, smooth(0.0, if step == Step::Arrive { 1.9 } else { 1.3 }, self.here));
        // A spring without a swing: it gathers way and loses it again.
        let (to, stiff) = if self.leaves { (WINDOW.0 + 420.0, 2.5) } else { (mooring(step), if self.here > 6.0 || !step.at_sea() { 2.6 } else { 1.35 }) };
        let pull = stiff * stiff * (to - self.boat) - 2.0 * stiff * self.speed;
        self.speed += pull * dt;
        self.boat += self.speed * dt;
        if self.boat > WINDOW.0 + 70.0 {
            (self.boat, self.speed, self.leaves) = (-70.0, 60.0, false);
        }
        let bow = if self.speed < -14.0 { -1.0 } else { 1.0 };
        self.bow += (bow - self.bow).clamp(-dt * 5.0, dt * 5.0);
    }
}

impl Draw<'_> {
    /// The sky, the sea and what is on it, as far as one has come.
    pub fn voyage(&mut self) {
        let (w, h) = WINDOW;
        let sea = self.sea;
        let (p, open) = (sea.day.0, sea.open.0);
        // At the end the island is near, at the start far out.
        let there = smooth(0.4, 0.6, p);
        let sun = smooth(0.86, 1.0, p);
        // A clock that stands still for those who want no motion.
        let t = if self.cfg.motion.enabled { (self.model.now % 1_800_000) as f32 / 1000.0 } else { 2.0 };
        let y = mix(h - FOOT, OPEN_SEA, open);

        // The sky, in two stretches so that words stay easy to read above.
        let (top, middle, low) = (hour(p, 0x070A18, 0x111B3D, 0x274680), hour(p, 0x0E1530, 0x2B3263, 0x70699F), hour(p, 0x1A2549, 0x5B4F80, 0xF5AE84));
        let bend = y * 0.6;
        self.s.fill(RectF::new(0.0, 0.0, w, bend + 1.0), 0.0, Paint::Linear { from: (0.0, 0.0), to: (0.0, bend), a: top, b: middle });
        self.s.fill(RectF::new(0.0, bend, w, y - bend + 20.0), 0.0, Paint::Linear { from: (0.0, bend), to: (0.0, y), a: middle, b: low });
        let night = (1.0 - p * 1.25).max(0.0) * mix(0.25, 1.0, open);
        if night > 0.01 {
            for i in 0..STARS {
                // They pass slowly overhead as one goes.
                let (x, sy, size) = ((scattered(i * 3 + 1) * w - p * 160.0).rem_euclid(w), scattered(i * 3 + 2).powf(1.3) * (y - 30.0), scattered(i * 3 + 3));
                if x > 40.0 && x < 520.0 && sy > 105.0 && sy < 380.0 {
                    // Not between the words.
                    continue;
                }
                let twinkle = 0.62 + 0.38 * (t * (0.5 + size) + size * TAU * 4.0).sin();
                self.s.circle(
                    x,
                    sy,
                    0.6 + 0.9 * size * size,
                    Rgba::WHITE.alpha((0.25 + 0.65 * size) * twinkle * night * smooth(0.0, 0.9, sea.begun - 0.2 - 1.7 * scattered(i + 500))),
                );
            }
            // Now and then one falls.
            let fall = (sea.begun + 5.5) % 9.0;
            if fall < 0.9 && sea.begun < 90.0 && open > 0.9 && self.cfg.motion.enabled {
                let k = fall / 0.9;
                let (x, sy) = (560.0 + 230.0 * k, 60.0 + 92.0 * k);
                let tail = 70.0 * (k * (1.0 - k) * 4.0);
                let (a, b) = ((x - tail * 0.93, sy - tail * 0.37), (x, sy));
                self.s.path(Path::line(&[a, b]), 1.6, Paint::Linear { from: a, to: b, a: Rgba::WHITE.alpha(0.0), b: Rgba::WHITE.alpha(0.9 * night * (1.0 - k)) });
            }
        }
        // The moon, until morning.
        let moon = (1.0 - p * 2.4).max(0.0) * open * smooth(0.5, 2.2, sea.begun);
        if moon > 0.01 {
            let (mx, my) = (742.0, 150.0 + 260.0 * p + 16.0 * (1.0 - settle(sea.begun / 3.0)));
            for (r, much) in [(230.0, 0.12), (110.0, 0.2)] {
                self.s.circle(mx, my, r, Paint::Glow { at: (mx, my), r, color: Rgba::rgb(0xA9BCFF).alpha(much * moon) });
            }
            self.s.circle(mx, my, 27.0, Rgba::rgb(0xEEF1FF).alpha(moon));
            for (dx, dy, r) in [(-9.0, -6.0, 6.0), (8.0, 4.0, 4.5), (-3.0, 11.0, 3.4), (9.0, -11.0, 2.6)] {
                self.s.circle(mx + dx, my + dy, r, Rgba::rgb(0xC9D1EE).alpha(0.7 * moon));
            }
        }
        // The sun behind the island.
        let sun_x = 582.0;
        if sun > 0.0 {
            let sy = y + 44.0 - 132.0 * sun;
            self.s.circle(sun_x, sy, 330.0, Paint::Glow { at: (sun_x, sy), r: 330.0, color: Rgba::rgb(0xFFC58F).alpha(0.6 * sun) });
            self.s.circle(sun_x, sy, 36.0, Rgba::rgb(0xFFF0D2).alpha((sun * 3.0).min(1.0)));
            // Thin clouds that take its colour.
            for (cx, cy, long, pace) in [(690.0, 206.0, 150.0, 2.6), (868.0, 148.0, 118.0, 1.7), (628.0, 262.0, 92.0, 3.3)] {
                let cx = cx + 26.0 * (1.0 - sun) + 12.0 * (t * pace * 0.04).sin();
                let color = Rgba::rgb(0xFFE3D2).alpha(0.26 * sun * open);
                self.s.fill(RectF::new(cx - long / 2.0, cy, long, 9.0), 4.5, color);
                self.s.fill(RectF::new(cx - long * 0.24, cy - 6.5, long * 0.52, 9.0), 4.5, color);
                self.s.fill(RectF::new(cx - long * 0.05, cy + 6.0, long * 0.7, 6.0), 3.0, color);
            }
        }
        // During the steps the sky steps back behind what is to be chosen.
        if open < 1.0 {
            self.s.fill(RectF::new(0.0, 0.0, w, h), 0.0, self.t.tint.alpha(0.7 * (1.0 - open)));
            let glow = 0.42 * p * (1.0 - open);
            self.s.fill(RectF::new(0.0, y - 90.0, w, 92.0), 0.0, Paint::Linear { from: (0.0, y - 90.0), to: (0.0, y), a: low.alpha(0.0), b: low.alpha(glow) });
        }

        // The island: a light far out at first, then hills.
        let size = mix(mix(0.07, 0.15, p), mix(0.19, 1.0, there), open);
        let x = mix(mix(880.0, 872.0, p), mix(800.0, 700.0, there), open);
        self.island_at_sea(x, y + 3.0 * size, size, p, t, smooth(1.9, 3.0, sea.begun));

        // The sea, three swells deep.
        let dim = mix(0.5, 1.0, open);
        let deep = |k: f32| hour(p, 0x101A38, 0x2A2F5C, 0x9A6C80).mix(hour(p, 0x060917, 0x0E1431, 0x1D2F5E), k).mix(self.t.tint, 1.0 - dim);
        let depth = h - y;
        for (at, height, length, pace, color) in [(0.0, 1.2, 180.0, 0.05, deep(0.0)), (0.16, 2.2, 260.0, -0.035, deep(0.38)), (0.42, 3.4, 340.0, 0.028, deep(0.72))] {
            let top = y + depth * at;
            self.s.area(water(top, height * mix(0.6, 1.0, open), length, t * pace), color);
        }
        if size > 0.21 {
            self.mirrored(x, y, size, p, t);
        }
        if moon > 0.01 {
            self.glints(742.0, y, depth, 0.8 * moon, Rgba::rgb(0xC4D0FF), t);
        }
        self.glints(sun_x, y, depth, sun * open, Rgba::rgb(0xFFDDA8), t);

        // The boat, on its way along the horizon.
        let k = mix(0.44, mix(1.55, 1.0, there), open);
        let by = y + mix(2.0, mix(26.0, 13.0, there), open);
        self.boat(sea.boat, by, k, p, t);
        // Out of the dark, once.
        let dark = 1.0 - smooth(0.0, 1.5, sea.begun);
        if dark > 0.0 {
            self.s.fill(RectF::new(0.0, 0.0, w, h), 0.0, Rgba::rgb(0x05060E).alpha(dark));
        }

        if sun > 0.4 {
            // Gulls over the shore.
            for (i, (gx, gy, g)) in [(520.0, 150.0, 1.0), (566.0, 126.0, 0.75), (498.0, 108.0, 0.6)].into_iter().enumerate() {
                // They come in from the right.
                let gx = gx + 190.0 * (1.0 - settle((sun - 0.4) / 0.6));
                let (gx, gy) = (gx + 14.0 * (t * 0.23 + i as f32).sin(), gy + 5.0 * (t * 0.4 + i as f32 * 2.0).sin());
                let flap = 3.0 + 2.6 * (t * 4.2 + i as f32 * 1.7).sin();
                let wings =
                    Path(vec![Seg::Move((-11.0, -flap)), Seg::Cubic((-7.0, -flap - 2.5), (-3.0, -2.0), (0.0, 0.0)), Seg::Cubic((3.0, -2.0), (7.0, -flap - 2.5), (11.0, -flap))]);
                self.s.path(wings.placed(g, gx, gy), 1.6 * g, Rgba::WHITE.alpha(0.75 * smooth(0.4, 1.0, sun) * open));
            }
        }
    }

    /// Light on the water under what shines.
    fn glints(&mut self, x: f32, y: f32, depth: f32, much: f32, color: Rgba, t: f32) {
        if much <= 0.01 {
            return;
        }
        for i in 0..18_u32 {
            let k = (i as f32 + 0.5) / 18.0;
            let blink = 0.5 + 0.5 * (t * (0.7 + scattered(i + 40)) + scattered(i + 70) * TAU).sin();
            let wide = mix(10.0, 64.0, k) * (0.5 + 0.7 * scattered(i + 11)) * (0.7 + 0.3 * blink) * mix(0.45, 1.0, much);
            let gx = x + (scattered(i + 23) - 0.5) * 70.0 * k;
            self.s.fill(RectF::new(gx - wide / 2.0, y + 5.0 + depth * 0.8 * k * k.sqrt(), wide, 1.8 + 1.4 * k), 1.6, color.alpha(0.62 * blink * much * (1.0 - k * 0.65)));
        }
    }

    /// Mountains, a village, palms on the beach, a landing stage and a
    /// lighthouse on its rock; `k` 1 is 480 wide. Far out only its outline.
    #[allow(clippy::too_many_arguments)]
    fn island_at_sea(&mut self, x: f32, y: f32, k: f32, p: f32, t: f32, lamp: f32) {
        let part = |s: &str| Path::parse(s).placed(k, x, y);
        // A paint that changes from `a` at the height `from` to `b` at `to`.
        let fall = |from: f32, to: f32, a: Rgba, b: Rgba| Paint::Linear { from: (x, y + from * k), to: (x, y + to * k), a, b };
        let near = k > 0.21;
        // The lamp goes round; far away it is a star that comes and goes.
        let turn = 0.5 + 0.5 * (t * 1.3).sin();
        let dark = 1.0 - smooth(0.75, 1.0, p);
        let (lx, ly) = (x + 151.0 * k, y - 99.5 * k);
        let reach = mix(14.0, 84.0, (k * 1.6).min(1.0)) * (0.65 + 0.35 * turn);
        let warm = Rgba::rgb(0xFFD08A);
        self.s.circle(lx, ly, reach, Paint::Glow { at: (lx, ly), r: reach, color: warm.alpha(mix(0.18, 0.75 * (0.5 + 0.5 * turn), dark) * lamp) });
        // Its two beams, seen from the side as they pass.
        let beam = (t * 0.65).cos();
        let bright = 0.34 * dark * lamp * beam.abs();
        if bright > 0.01 {
            let long = mix(60.0, 250.0, (k * 1.4).min(1.0)) * beam;
            for to in [long, -long] {
                let wide = 2.0 + to.abs() * 0.085;
                let cone = Path(vec![Seg::Move((lx, ly - 1.0)), Seg::Line((lx + to, ly - wide)), Seg::Line((lx + to, ly + wide)), Seg::Line((lx, ly + 1.0)), Seg::Close]);
                self.s.area(cone, Paint::Linear { from: (lx, ly), to: (lx + to, ly), a: warm.alpha(bright), b: warm.alpha(0.0) });
            }
        }

        // The mountains: one far back, one before it with a side in the light.
        self.s.area(
            part("M 8 6 C 44 -26 62 -64 90 -73 C 116 -80 134 -46 164 -25 C 184 -12 198 -4 208 6 Z"),
            fall(-76.0, 0.0, hour(p, 0x18223F, 0x3A3E70, 0x8E86B4), hour(p, 0x121A34, 0x2C3160, 0xB08FA8)),
        );
        self.s.area(
            part("M -128 6 C -100 -18 -84 -58 -54 -94 C -42 -108 -30 -114 -20 -111 C -6 -107 4 -84 22 -72 C 40 -60 52 -62 70 -44 C 92 -24 120 -10 150 6 Z"),
            fall(-112.0, 0.0, hour(p, 0x1B2648, 0x474A80, 0xA991B8), hour(p, 0x111933, 0x2B3060, 0x6A6796)),
        );
        self.s.area(
            part("M -20 -111 C -6 -107 4 -84 22 -72 C 40 -60 52 -62 70 -44 C 92 -24 120 -10 150 6 L 16 6 C 6 -16 20 -34 6 -52 C -4 -66 0 -82 -20 -111 Z"),
            fall(-111.0, 0.0, hour(p, 0x111A34, 0x31366A, 0x5F5C93), hour(p, 0x0E152B, 0x23284F, 0x4C5287)),
        );
        if near {
            // Snow on the summit.
            self.s.area(part("M -43 -106 C -36 -112 -28 -113.4 -20 -111 C -12 -109 -6 -100 0 -92 C -5 -95 -8 -92 -12 -96 C -16 -90 -20 -98 -25 -93 C -30 -97 -34 -92 -39 -97 C -44 -92 -50 -95 -56 -91 C -51 -97 -48 -102 -43 -106 Z"), hour(p, 0x6C7AA6, 0x9FA3CC, 0xFFEFE6));
        }

        // The rock the lighthouse stands on.
        self.s.area(
            part("M 112 6 C 114 -12 119 -30 133 -37 C 144 -42 160 -43 169 -38 C 183 -31 190 -12 206 6 Z"),
            fall(-42.0, 4.0, hour(p, 0x1D2745, 0x4A4C7C, 0x93809B), hour(p, 0x0E152B, 0x23284F, 0x4B4A78)),
        );
        if near {
            self.s.area(
                part("M 151 -41 C 160 -43 164 -41 169 -38 C 183 -31 190 -12 206 6 L 166 6 C 160 -8 168 -18 160 -26 C 156 -32 158 -36 151 -41 Z"),
                hour(p, 0x0D1429, 0x23284F, 0x5B567F).alpha(0.75),
            );
            self.s.path(part("M 126 -26 C 133 -22 136 -14 134 -5"), 1.2 * k, hour(p, 0x0D1429, 0x23284F, 0x5B567F).alpha(0.6));
        }
        self.lighthouse(x, y, k, p, turn);

        // Green hills down to the beach.
        self.s.area(
            part("M -196 6 C -166 -18 -134 -44 -100 -48 C -62 -52 -32 -30 10 -33 C 46 -36 74 -46 100 -40 C 124 -34 134 -14 140 6 Z"),
            fall(-50.0, 0.0, hour(p, 0x111B33, 0x2A3A5E, 0x5E9A86), hour(p, 0x0B1226, 0x1C2648, 0x2F6A6C)),
        );
        if near {
            // Woods along the ridge, each tree with a side in the light.
            for (tx, ty, r) in [
                (-136.0, -36.0, 6.0),
                (-126.0, -42.0, 8.0),
                (-113.0, -47.0, 9.5),
                (-99.0, -50.0, 8.0),
                (-87.0, -50.0, 9.0),
                (-74.0, -47.0, 7.0),
                (-64.0, -43.0, 6.0),
                (52.0, -39.0, 6.0),
                (62.0, -43.0, 8.0),
                (74.0, -46.0, 9.0),
                (87.0, -45.0, 7.5),
                (98.0, -41.0, 6.0),
            ] {
                let (cx, cy) = (x + tx * k, y + ty * k);
                self.s.circle(cx, cy, r * k, hour(p, 0x0A1124, 0x1B2747, 0x2A625F));
                self.s.circle(cx - r * 0.24 * k, cy - r * 0.26 * k, r * 0.62 * k, hour(p, 0x101A33, 0x27365A, 0x4B8B7A));
            }
        }
        self.s.area(
            part("M -226 6 C -186 -8 -146 -25 -102 -25 C -54 -25 -22 -14 28 -16 C 76 -18 112 -12 152 6 Z"),
            fall(-26.0, 4.0, hour(p, 0x152039, 0x33466A, 0x7FB08A), hour(p, 0x0D152A, 0x233253, 0x4A8A7A)),
        );
        if near {
            self.village(x, y, k, p);
        }
        // The beach, darker where the water reaches.
        self.s.area(
            part("M -244 6 C -216 -8 -160 -12.5 -84 -11.5 C 10 -10 84 -12 160 6 Z"),
            fall(-12.0, 4.0, hour(p, 0x2A3250, 0x7B6C84, 0xFFDDB2), hour(p, 0x1D2440, 0x55506F, 0xDDA98A)),
        );
        if near {
            self.landing(x, y, k, p);
            for (px, h, lean) in [(-178.0, 43.0, -9.0), (-163.0, 32.0, 8.0), (-198.0, 27.0, -6.0), (101.0, 35.0, 7.0), (114.0, 25.0, -6.0)] {
                self.palm(x + px * k, y - 6.5 * k, k, (h, lean + 0.9 * (t * 0.9 + px).sin()), p);
            }
            // Boulders at the foot of the rock.
            for (bx, w, h) in [(176.0, 26.0, 9.0), (196.0, 20.0, 7.0), (122.0, 17.0, 6.5)] {
                let stone = Path::parse("M -0.5 0.4 C -0.5 -0.5 -0.25 -1 0.05 -1 C 0.36 -1 0.5 -0.4 0.5 0.4 Z");
                let stone = Path(stone.0.into_iter().map(|s| scaled(s, x + bx * k, y, w * k, h * k)).collect());
                self.s.area(stone, fall(-h, 2.0, hour(p, 0x27304E, 0x54527F, 0xA28CA2), hour(p, 0x0F162C, 0x272B54, 0x514E7B)));
            }
        }
    }

    /// The tower: gallery, lantern and a roof in the chosen colour.
    fn lighthouse(&mut self, x: f32, y: f32, k: f32, p: f32, turn: f32) {
        let part = |s: &str| Path::parse(s).placed(k, x, y);
        let across = |a: Rgba, b: Rgba| Paint::Linear { from: (x + 142.0 * k, y), to: (x + 161.0 * k, y), a, b };
        let dim = hour(p, 0x141D38, 0x343868, 0x6D6A98);
        let roof = self.t.accent.mix(dim, 0.45 * (1.0 - p));
        self.s.area(part("M 141 -36 L 144.6 -92 L 157.4 -92 L 161 -36 Z"), across(hour(p, 0x6E7AA0, 0xB9B4CF, 0xFFFAF3), hour(p, 0x39446A, 0x7F7DA8, 0xD9C3C6)));
        for band in ["M 142.2 -55 L 143.05 -68 L 158.95 -68 L 159.8 -55 Z", "M 143.8 -80 L 144.4 -89 L 157.6 -89 L 158.2 -80 Z"] {
            self.s.area(part(band), across(roof, roof.mix(dim, 0.35)));
        }
        if k > 0.21 {
            self.s.fill(RectF::new(x + 148.6 * k, y - 45.0 * k, 5.0 * k, 9.0 * k), 2.4 * k, dim);
            self.s.fill(RectF::new(x + 149.6 * k, y - 76.5 * k, 3.0 * k, 4.6 * k), 1.4 * k, hour(p, 0xFFCF80, 0xFFCF80, 0x6D6A98));
        }
        // The lantern, and the gallery with its rail round it.
        self.s.fill(RectF::new(x + 145.8 * k, y - 104.0 * k, 10.4 * k, 9.6 * k), 1.0 * k, Rgba::rgb(0xFFE2A8).mix(Rgba::WHITE, 0.5 * turn));
        self.s.fill(RectF::new(x + 150.4 * k, y - 104.0 * k, 1.2 * k, 9.6 * k), 0.0, dim);
        self.s.fill(RectF::new(x + 141.6 * k, y - 95.4 * k, 18.8 * k, 3.4 * k), 1.0 * k, dim);
        self.s.path(part("M 142.4 -99.4 L 159.6 -99.4"), 0.7 * k, dim);
        self.s.area(part("M 143.6 -103.4 C 144.4 -110 148.6 -114 151 -114 C 153.4 -114 157.6 -110 158.4 -103.4 Z"), across(roof, roof.mix(dim, 0.3)));
        self.s.circle(x + 151.0 * k, y - 115.6 * k, 1.7 * k, roof);
    }

    /// A few houses on the slope over the beach, with their lights on.
    fn village(&mut self, x: f32, y: f32, k: f32, p: f32) {
        let red = hour(p, 0x3E3348, 0x8A5262, 0xE07A5C);
        let own = self.t.accent.mix(hour(p, 0x2A3354, 0x5C608C, 0xFFFFFF), 0.4 * (1.0 - p));
        let glow = hour(p, 0xFFC76B, 0xFFCB78, 0xFFDFA0);
        let walls = (hour(p, 0x4B5678, 0x9791B4, 0xFFF3E6), hour(p, 0x343E60, 0x716E9A, 0xE8CBC0));
        for (hx, foot, w, h, roof, windows) in [
            (-86.0, -21.0, 19.0, 13.0, red, 2),
            (-30.0, -14.0, 17.0, 12.0, red, 2),
            (-60.0, -17.0, 22.0, 17.0, own, 2),
            (-6.0, -11.5, 20.0, 15.0, own.mix(red, 0.75), 2),
            (22.0, -11.0, 15.0, 11.0, red, 1),
        ] {
            let (l, top) = (hx - w / 2.0, foot - h);
            let at = |px: f32, py: f32| (x + px * k, y + py * k);
            let (a, b) = (at(l, 0.0), at(l + w, 0.0));
            self.s.fill(RectF::new(x + l * k, y + top * k, w * k, (h + 5.0) * k), 0.6 * k, Paint::Linear { from: a, to: b, a: walls.0, b: walls.1 });
            // The roof stands out over the walls on both sides.
            let ridge = top - w * 0.42;
            let tiles = Path(vec![
                Seg::Move(at(l - 2.4, top + 1.2)),
                Seg::Line(at(hx - w * 0.2, ridge)),
                Seg::Line(at(hx + w * 0.2, ridge)),
                Seg::Line(at(l + w + 2.4, top + 1.2)),
                Seg::Close,
            ]);
            self.s.area(tiles, Paint::Linear { from: a, to: b, a: roof, b: roof.mix(hour(p, 0x141D38, 0x343868, 0x7A4A62), 0.35) });
            self.s.fill(RectF::new(x + (hx + w * 0.2) * k, y + (ridge - 1.6) * k, 2.6 * k, 5.0 * k), 0.4 * k, walls.1);
            for i in 0..windows {
                let wx = hx + if windows == 1 { -3.6 } else { mix(-w * 0.3, w * 0.12, i as f32) - 0.4 };
                self.s.fill(RectF::new(x + wx * k, y + (top + h * 0.3) * k, 3.4 * k, 4.0 * k), 0.6 * k, glow);
            }
            self.s.fill(RectF::new(x + (hx + w * 0.24) * k, y + (foot - 5.6) * k, 3.2 * k, 6.6 * k), 0.8 * k, hour(p, 0x222B49, 0x4D4C78, 0x8A5A58));
        }
    }

    /// Where a boat can lie: planks on posts, with a lantern at the end.
    fn landing(&mut self, x: f32, y: f32, k: f32, p: f32) {
        let wood = hour(p, 0x3B3A50, 0x75606F, 0xB0785A);
        let shade = hour(p, 0x23243A, 0x4C4159, 0x764C48);
        for px in [-262.0, -246.0, -230.0, -214.0] {
            self.s.fill(RectF::new(x + px * k, y - 13.0 * k, 2.6 * k, 22.0 * k), 0.8 * k, shade);
        }
        self.s.fill(RectF::new(x - 266.0 * k, y - 12.0 * k, 74.0 * k, 3.0 * k), 0.8 * k, wood);
        self.s.fill(RectF::new(x - 266.0 * k, y - 9.6 * k, 74.0 * k, 1.1 * k), 0.3 * k, shade);
        self.s.path(Path::line(&[(x - 260.6 * k, y - 12.0 * k), (x - 260.6 * k, y - 25.0 * k), (x - 257.4 * k, y - 25.0 * k)]), 1.1 * k, shade);
        let (lx, ly) = (x - 257.0 * k, y - 22.4 * k);
        self.s.circle(lx, ly, 13.0 * k, Paint::Glow { at: (lx, ly), r: 13.0 * k, color: Rgba::rgb(0xFFC064).alpha(mix(0.6, 0.35, p)) });
        self.s.circle(lx, ly, 1.8 * k, Rgba::rgb(0xFFE3AE));
    }

    /// A palm with its foot at (`x`, `y`), so high and so far bent.
    fn palm(&mut self, x: f32, y: f32, k: f32, (high, lean): (f32, f32), p: f32) {
        let top = (x + lean * k, y - high * k);
        let trunk = Path(vec![Seg::Move((x, y + 2.0 * k)), Seg::Cubic((x - lean * 0.25 * k, y - high * 0.4 * k), (x + lean * 0.35 * k, y - high * 0.75 * k), top)]);
        self.s.path(trunk, 2.3 * k, hour(p, 0x232B47, 0x54496A, 0x8D6250));
        let (back, front) = (hour(p, 0x0B1226, 0x1F2D4E, 0x2C6B62), hour(p, 0x15203A, 0x31466A, 0x4F9A7C));
        let size = k * (0.55 + high / 90.0);
        for (i, turn) in [-0.19, -0.08, 0.03, 0.13].into_iter().enumerate() {
            for side in [1.0, -1.0] {
                let leaf = Path::parse("M 0 0 C 6 -7 16 -7 23 3 C 15 -2.4 7 -1.6 0 0 Z").turned(turn, 0.0, 0.0);
                self.s.area(Path(leaf.0.into_iter().map(|s| scaled(s, top.0, top.1, side * size, size)).collect()), if i % 2 == 0 { back } else { front });
            }
        }
        for (dx, dy) in [(-1.6, 1.8), (1.4, 2.0)] {
            self.s.circle(top.0 + dx * k, top.1 + dy * k, 1.5 * k, hour(p, 0x1B2039, 0x46385A, 0x7A4A3C));
        }
    }

    /// What stands on the shore, once more in the water, broken by the swell.
    fn mirrored(&mut self, x: f32, y: f32, k: f32, p: f32, t: f32) {
        let color = hour(p, 0x0C1329, 0x23284F, 0x4B4C80);
        for i in 0..9_u32 {
            let d = (i as f32 + 0.5) / 9.0;
            let wide = 400.0 * (1.0 - d * 0.72) * (0.9 + 0.1 * (t * 0.9 + i as f32 * 1.9).sin()) * k;
            let at = x + (-14.0 + 9.0 * (t * 0.6 + i as f32 * 2.3).sin()) * k;
            self.s.fill(RectF::new(at - wide / 2.0, y + (4.0 + 50.0 * d) * k, wide, 3.6 * k), 1.8 * k, color.alpha(0.34 * (1.0 - d)));
        }
        // Foam where the water meets the sand.
        for (from, to, down, phase) in [(-226.0, 150.0, 3.0, 0.0), (-176.0, 40.0, 9.5, 0.1), (168.0, 214.0, 3.4, 0.2)] {
            let breath = 0.5 + 0.5 * (t * 0.8 + phase * 6.0).sin();
            self.s.path(
                wave(x + (from - 4.0 * breath) * k, x + (to + 4.0 * breath) * k, y + (down + breath) * k, 0.9 * k, 34.0 * k, t * 0.06 + phase),
                1.3 * k,
                Rgba::WHITE.alpha((0.2 + 0.24 * p) * (0.6 + 0.4 * breath)),
            );
        }
    }

    /// A wooden sailing boat on the water at (`x`, `y`): main sail in the chosen
    /// colour, jib, cabin and a pennant.
    fn boat(&mut self, x: f32, y: f32, k: f32, p: f32, t: f32) {
        let Sea { speed, bow, .. } = self.sea;
        // It lifts its bow as it gathers way, and turns round to go back.
        let turn = 0.0075 * (t * 1.1).sin() - (speed / 420.0).clamp(-1.0, 1.0) * 0.013;
        let y = y + 1.3 * k * (t * 1.6).sin();
        let wide = if bow.abs() < 0.12 { 0.12 } else { bow };
        let part = |s: &str| Path(Path::parse(s).turned(turn * bow.signum(), 0.0, 0.0).0.into_iter().map(|s| scaled(s, x, y, wide * k, k)).collect());
        let fall = |from: f32, to: f32, a: Rgba, b: Rgba| Paint::Linear { from: (x, y + from * k), to: (x, y + to * k), a, b };
        let across = |from: f32, to: f32, a: Rgba, b: Rgba| Paint::Linear { from: (x + from * wide * k, y), to: (x + to * wide * k, y), a, b };
        let way = (speed.abs() / 150.0).min(2.4);
        let behind = if speed < 0.0 { 1.0 } else { -1.0 };
        let sail = self.t.accent;
        let cloth = Rgba::rgb(0xFFF8EC).mix(Rgba::rgb(0x8E98C0), 0.4 * (1.0 - p));

        // The sails once more in the water, and the shadow under the hull.
        for i in 0..6_u32 {
            let d = i as f32 / 6.0;
            let long = (34.0 - 22.0 * d) * (0.86 + 0.14 * (t * 1.7 + i as f32 * 1.6).sin());
            let at = x + (-3.0 * bow + 3.4 * (t * 1.2 + i as f32 * 2.1).sin()) * k;
            self.s.fill(RectF::new(at - long / 2.0 * k, y + (9.0 + 26.0 * d) * k, long * k, 2.3 * k), 1.1 * k, sail.mix(cloth, 0.35).alpha(0.26 * (1.0 - d)));
        }
        self.s.fill(RectF::new(x - 27.0 * k, y + 3.6 * k, 54.0 * k, 4.2 * k), 2.1 * k, Rgba::rgb(0x070A18).alpha(0.3));
        // The wake: longer the faster it goes.
        for (off, down, long, thick, much) in [(24.0, 2.6, 24.0, 1.3, 0.3), (19.0, 5.6, 16.0, 1.1, 0.22), (30.0, 8.6, 12.0, 0.9, 0.15)] {
            let long = long * (0.75 + 1.15 * way) * (0.94 + 0.06 * (t * 5.0 + down).sin());
            let (a, b) = (x + behind * off * k, x + behind * (off + long) * k);
            let color = Rgba::WHITE.alpha(much * (0.75 + 0.5 * way).min(1.6));
            self.s.path(Path::line(&[(a, y + down * k), (b, y + down * k)]), thick * k, Paint::Linear { from: (a, y), to: (b, y), a: color, b: color.alpha(0.0) });
        }

        // Mast, bowsprit and the ropes that hold them.
        let wood = hour(p, 0xA48C78, 0xC4A68C, 0x8A5A42);
        self.s.path(part("M 18 -9 L 35 -14"), 1.5 * k, wood);
        self.s.path(part("M 1 -8 L 1 -60"), 1.5 * k, wood);
        let rope = hour(p, 0xC9CFE6, 0xDAD4E2, 0x6B4A48).alpha(0.55);
        self.s.path(part("M 1 -58.5 L 34.4 -13.8"), 0.5 * k, rope);
        self.s.path(part("M 1 -58.5 L -24.6 -9.4"), 0.5 * k, rope);
        // The sails fill with the wind; seams and a shaded edge give them a shape.
        let full = 1.0 + 0.3 * way.min(1.5) + 0.05 * (t * 2.3).sin();
        let main = |dx: f32| format!("M -0.6 -56 C {} -45 {} -29 -23 -16.6 C -15 {} -7 {} -0.6 -17.4 Z", -7.5 * full + dx, -17.5 * full + dx, -14.6 + full, -15.4 + full);
        self.s.area(part(&main(0.0)), across(-24.0, 0.0, sail.mix(Rgba::rgb(0x2A1D45), 0.3), sail.mix(Rgba::WHITE, 0.16)));
        let seam = Rgba::WHITE.alpha(0.3);
        for line in ["M -0.8 -46 C -4 -44.6 -7 -44.4 -9 -44.8", "M -0.8 -36 C -6 -34 -11 -33.8 -15 -34.4", "M -0.8 -26 C -7 -23.8 -14 -23.6 -19.4 -24.6"] {
            self.s.path(part(line), 0.55 * k, seam);
        }
        self.s.area(
            part(&format!("M 2.6 -52 C {} -41 {} -26 32.6 -14.4 C 22 {} 11 -14.6 4 -18 C {} -29 5.4 -41 2.6 -52 Z", 11.0 * full, 21.0 * full, -13.4 + full, 7.6 * full)),
            across(3.0, 30.0, cloth, cloth.mix(hour(p, 0x4C5788, 0x8D7FA6, 0xE9B79C), 0.42)),
        );
        self.s.path(part("M 5.6 -34 C 10 -31.4 15 -30.6 19.4 -31"), 0.5 * k, Rgba::rgb(0x6D7199).alpha(0.3));
        self.s.path(part("M 5.6 -25 C 12 -21.6 19 -21 25.6 -22"), 0.5 * k, Rgba::rgb(0x6D7199).alpha(0.3));
        self.s.path(part("M 0.6 -16.2 L -23.6 -15.4"), 1.2 * k, wood);
        // The pennant at the masthead.
        let (f, g) = (1.7 * (t * 4.6).sin(), 1.7 * (t * 4.6 - 1.3).sin());
        self.s.area(part(&format!("M 1 -63.6 C -4 {} -8 {} -14.5 {} C -8 {} -4 {} 1 -58.6 Z", -65.0 + f, -61.6 - f, -61.6 + g, -59.4 - f, -60.6 + f)), sail);
        self.s.circle(x + 1.0 * wide * k + 60.0 * k * (turn * bow.signum() * TAU).sin(), y - 63.8 * k, 1.1 * k, wood);

        // The cabin, with its light on until morning.
        self.s.area(part("M -14.6 -6 L -13 -13.4 L 3.4 -13.4 L 6.4 -6 Z"), fall(-14.0, -6.0, hour(p, 0xA9AFC8, 0xD8CFDB, 0xFFF6EA), hour(p, 0x737CA0, 0xA99DB8, 0xE6CDBE)));
        self.s.path(part("M -14.4 -13.6 L 4.6 -13.6"), 1.5 * k, hour(p, 0x5C3A35, 0x7D4C42, 0xA8614A));
        for px in [-9.6, -4.2, 1.2] {
            let hole = Path::default().circle(px, -9.8, 1.45).turned(turn * bow.signum(), 0.0, 0.0);
            self.s.area(Path(hole.0.into_iter().map(|s| scaled(s, x, y, wide * k, k)).collect()), hour(p, 0xFFCE7A, 0xFFD48C, 0x55618E));
        }
        // The hull: planks, a painted keel and a pale rail along the deck.
        self.s.area(
            part("M -26 -9.6 C -12 -6.2 8 -5.8 27 -11.6 C 25 -4 20 3.2 12.4 5.4 L -14.4 5.4 C -21 4.2 -25 -2 -26 -9.6 Z"),
            fall(-10.0, 5.0, hour(p, 0x7A4B3C, 0x9A5B46, 0xB9694A), hour(p, 0x3F2527, 0x5A3030, 0x743C31)),
        );
        self.s.area(part("M -21.8 0.8 C -10 2.6 8 2.6 19 0 C 17 2.8 15 4.7 12.4 5.4 L -14.4 5.4 C -17.6 4.8 -20.2 3 -21.8 0.8 Z"), sail.mix(Rgba::rgb(0x141B36), 0.55));
        for line in ["M -24.9 -5.6 C -11 -2.6 9 -2.4 24.8 -7", "M -23.4 -2.2 C -11 0.4 9 0.4 22.4 -3.2"] {
            self.s.path(part(line), 0.55 * k, Rgba::rgb(0x2B1518).alpha(0.38));
        }
        self.s.path(part("M -26 -9.6 C -12 -6.2 8 -5.8 27 -11.6"), 1.5 * k, hour(p, 0xC7C3CC, 0xE6D6CB, 0xFFF1DD));
        // Water that the bow pushes up.
        if way > 0.12 {
            let much = (way * 0.5).min(0.7);
            self.s.path(part("M 16 5.4 C 20 2.4 24 2.2 29 5.6"), 1.5 * k, Rgba::WHITE.alpha(much));
            self.s.path(part("M 8 7 C 14 5.4 24 5.6 32 8.2"), 1.0 * k, Rgba::WHITE.alpha(much * 0.6));
        }
        // A lantern at the stern while it is dark.
        let dark = 1.0 - smooth(0.5, 0.95, p);
        self.s.path(part("M -23.4 -9.6 L -23.4 -16"), 0.8 * k, wood);
        let (lx, ly) = (x - 23.4 * wide * k, y - 17.4 * k);
        if dark > 0.01 {
            self.s.circle(lx, ly, 17.0 * k, Paint::Glow { at: (lx, ly), r: 17.0 * k, color: Rgba::rgb(0xFFC064).alpha(0.6 * dark) });
        }
        self.s.circle(lx, ly, 1.7 * k, Rgba::rgb(0xFFE9BE).mix(wood, 0.6 * (1.0 - dark)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sail(sea: &mut Sea, step: Step, seconds: f32) {
        for _ in 0..(seconds * 60.0) as usize {
            sea.step(step, 1.0 / 60.0);
            assert!(sea.boat.is_finite() && (-130.0..WINDOW.0 + 80.0).contains(&sea.boat), "{step:?} {sea:?}");
            assert!((0.0..=1.0).contains(&sea.day.0) && (0.0..=1.0).contains(&sea.open.0));
        }
    }

    #[test]
    fn however_one_hurries_the_boat_gets_where_one_is() {
        let mut sea = Sea::default();
        for step in Step::ALL {
            sail(&mut sea, step, 0.15);
        }
        for step in Step::ALL.into_iter().rev().chain(Step::ALL) {
            sail(&mut sea, step, 0.4);
        }
        for step in Step::ALL.into_iter().chain(Step::ALL.into_iter().rev()) {
            sail(&mut sea, step, 9.0);
            let there = Sea::still(step);
            assert!((sea.boat - there.boat).abs() < 1.5, "{step:?}: {} for {}", sea.boat, there.boat);
            assert_eq!((sea.day.0, sea.open.0, sea.bow), (there.day.0, there.open.0, 1.0));
        }
    }
}
