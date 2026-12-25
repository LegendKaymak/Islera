//! What the first start sails through: a night at sea that turns into morning
//! while one goes from step to step, a small boat whose sail has the chosen
//! accent, and the island it comes to. Drawn with a few shapes, no pictures.

use std::f32::consts::TAU;

use hdx_animation::key;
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

impl Draw<'_> {
    /// The sky, the sea and what is on it, as far as `step` has come.
    pub fn voyage(&mut self, step: Step) {
        let (w, h) = WINDOW;
        let far = Step::ALL.len() as f32 - 1.0;
        let p = self.ease.to(key("voyage"), step as usize as f32 / far).clamp(0.0, 1.0);
        let open = self.ease.to(key("open sea"), f32::from(step.at_sea())).clamp(0.0, 1.0);
        // At the end the boat lies by the island, at the start far from it.
        let there = smooth(0.4, 0.6, p);
        let sun = smooth(0.84, 1.0, p);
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
                let (x, sy, size) = (scattered(i * 3 + 1) * w, scattered(i * 3 + 2).powf(1.3) * (y - 30.0), scattered(i * 3 + 3));
                if x > 40.0 && x < 520.0 && sy > 105.0 && sy < 380.0 {
                    // Not between the words.
                    continue;
                }
                let twinkle = 0.62 + 0.38 * (t * (0.5 + size) + size * TAU * 4.0).sin();
                self.s.circle(x, sy, 0.6 + 0.9 * size * size, Rgba::WHITE.alpha((0.25 + 0.65 * size) * twinkle * night));
            }
            // Now and then one falls.
            let fall = (t + 7.0) % 11.0;
            if fall < 0.9 && open > 0.9 && self.cfg.motion.enabled {
                let k = fall / 0.9;
                let (x, sy) = (560.0 + 230.0 * k, 60.0 + 92.0 * k);
                let tail = 70.0 * (k * (1.0 - k) * 4.0);
                let (a, b) = ((x - tail * 0.93, sy - tail * 0.37), (x, sy));
                self.s.path(Path::line(&[a, b]), 1.6, Paint::Linear { from: a, to: b, a: Rgba::WHITE.alpha(0.0), b: Rgba::WHITE.alpha(0.9 * night * (1.0 - k)) });
            }
        }
        // The sun behind the island.
        let sun_x = 600.0;
        if sun > 0.0 {
            let sy = y + 40.0 - 96.0 * sun;
            self.s.circle(sun_x, sy, 330.0, Paint::Glow { at: (sun_x, sy), r: 330.0, color: Rgba::rgb(0xFFC58F).alpha(0.6 * sun) });
            self.s.circle(sun_x, sy, 36.0, Rgba::rgb(0xFFF0D2).alpha(sun));
        }
        // During the steps the sky steps back behind what is to be chosen.
        if open < 1.0 {
            self.s.fill(RectF::new(0.0, 0.0, w, h), 0.0, self.t.tint.alpha(0.7 * (1.0 - open)));
            let glow = 0.42 * p * (1.0 - open);
            self.s.fill(RectF::new(0.0, y - 90.0, w, 92.0), 0.0, Paint::Linear { from: (0.0, y - 90.0), to: (0.0, y), a: low.alpha(0.0), b: low.alpha(glow) });
        }

        // The island: a light far out at first, then hills.
        let size = mix(mix(0.07, 0.15, p), mix(0.17, 1.0, there), open);
        let x = mix(mix(880.0, 872.0, p), mix(800.0, 712.0, there), open);
        self.island_at_sea(x, y + 3.0 * size, size, p, t);

        // The sea, three swells deep.
        let dim = mix(0.5, 1.0, open);
        let deep = |k: f32| hour(p, 0x101A38, 0x2A2F5C, 0x9A6C80).mix(hour(p, 0x060917, 0x0E1431, 0x1D2F5E), k).mix(self.t.tint, 1.0 - dim);
        let depth = h - y;
        for (at, height, length, pace, color) in [(0.0, 1.2, 180.0, 0.05, deep(0.0)), (0.16, 2.2, 260.0, -0.035, deep(0.38)), (0.42, 3.4, 340.0, 0.028, deep(0.72))] {
            let top = y + depth * at;
            self.s.area(water(top, height * mix(0.6, 1.0, open), length, t * pace), color);
        }
        self.glints(if sun > 0.5 { sun_x } else { x }, y, depth, mix(0.4, 1.0, sun) * open, Rgba::rgb(0xFFDDA8), t);

        // The boat, on its way along the horizon.
        let way = ((p * far - 1.0) / (far - 2.0)).clamp(0.0, 1.0);
        let k = mix(0.6, mix(1.9, 1.15, there), open);
        let bx = mix(mix(74.0, 800.0, way), mix(470.0, 418.0, there), open);
        let by = y + mix(2.0, mix(26.0, 20.0, there), open);
        self.boat(bx, by, k, p, t);

        if sun > 0.4 {
            // Gulls over the shore.
            for (i, (gx, gy, g)) in [(520.0, 150.0, 1.0), (566.0, 126.0, 0.75), (498.0, 108.0, 0.6)].into_iter().enumerate() {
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

    /// Two hills, a beach and a lighthouse; `k` 1 is 470 wide.
    fn island_at_sea(&mut self, x: f32, y: f32, k: f32, p: f32, t: f32) {
        let part = |s: &str| Path::parse(s).placed(k, x, y);
        // The light goes round; far away it is a star that comes and goes.
        let turn = 0.5 + 0.5 * (t * 1.3).sin();
        let dark = 1.0 - smooth(0.75, 1.0, p);
        let (lx, ly) = (x + 97.0 * k, y - 99.0 * k);
        let reach = mix(14.0, 90.0, (k * 1.6).min(1.0)) * (0.65 + 0.35 * turn);
        self.s.circle(lx, ly, reach, Paint::Glow { at: (lx, ly), r: reach, color: Rgba::rgb(0xFFD08A).alpha(mix(0.18, 0.75 * (0.5 + 0.5 * turn), dark)) });
        self.s.area(part("M -150 6 C -112 -30 -92 -95 -40 -112 C 0 -125 20 -80 60 -60 C 110 -38 140 -20 175 6 Z"), hour(p, 0x111A36, 0x272C56, 0x565590));
        // The tower stands on the front hill, its roof in the chosen colour.
        self.s.area(part("M 88 -30 L 91 -92 L 103 -92 L 106 -30 Z"), hour(p, 0x3A4468, 0x767AA2, 0xFFF1E4));
        self.s.area(part("M 89.6 -62 L 90.4 -74 L 103.6 -74 L 104.4 -62 Z"), self.t.accent.mix(hour(p, 0x111A36, 0x272C56, 0x565590), 0.3 + 0.35 * dark));
        self.s.fill(RectF::new(x + 90.0 * k, y - 105.0 * k, 14.0 * k, 13.0 * k), 1.5 * k, Rgba::rgb(0xFFE2A8).mix(Rgba::rgb(0xFFFFFF), 0.4 * turn));
        self.s.area(part("M 86 -104 L 97 -116 L 108 -104 Z"), self.t.accent);
        self.s.area(part("M -215 6 C -170 -18 -140 -40 -95 -42 C -40 -45 0 -22 50 -34 C 110 -50 160 -30 215 6 Z"), hour(p, 0x0B1226, 0x1B2145, 0x2F3C6C));
        if k > 0.3 {
            // Cypresses, and a house with a light on.
            for (tx, ty, th) in [(-122.0, -34.0, 30.0), (-108.0, -38.0, 40.0), (-95.0, -39.0, 26.0), (22.0, -25.0, 34.0), (34.0, -28.0, 24.0), (150.0, -30.0, 28.0)] {
                // Slim at the top, full below.
                let (foot, wide) = (ty + 5.0, th * 0.17);
                let tree = Path(vec![
                    Seg::Move((tx, ty - th)),
                    Seg::Cubic((tx + wide * 0.5, ty - th * 0.75), (tx + wide * 1.5, ty - th * 0.2), (tx + wide * 0.5, foot)),
                    Seg::Line((tx - wide * 0.5, foot)),
                    Seg::Cubic((tx - wide * 1.5, ty - th * 0.2), (tx - wide * 0.5, ty - th * 0.75), (tx, ty - th)),
                    Seg::Close,
                ]);
                self.s.area(tree.placed(k, x, y), hour(p, 0x080D1D, 0x151A3A, 0x22305C));
            }
            self.s.area(part("M -62 -34 L -62 -52 L -49 -63 L -36 -52 L -36 -30 Z"), hour(p, 0x2A3354, 0x5C608C, 0xF6E3D6));
            self.s.fill(RectF::new(x - 53.0 * k, y - 49.0 * k, 8.0 * k, 9.0 * k), 1.5 * k, Rgba::rgb(0xFFC870));
        }
        self.s.area(part("M -238 6 C -200 -8 -120 -9 0 -8 C 120 -9 200 -8 238 6 Z"), hour(p, 0x1B2340, 0x5A5272, 0xEBB996));
    }

    /// A small sailing boat on the water at (`x`, `y`).
    fn boat(&mut self, x: f32, y: f32, k: f32, p: f32, t: f32) {
        let turn = 0.0075 * (t * 1.1).sin();
        let y = y + 1.3 * k * (t * 1.6).sin();
        let part = |s: &str| Path::parse(s).turned(turn, 0.0, 0.0).placed(k, x, y);
        // Its shadow on the water, and a wake.
        self.s.fill(RectF::new(x - 22.0 * k, y + 3.5 * k, 44.0 * k, 3.4 * k), 1.7 * k, Rgba::BLACK.alpha(0.22));
        self.s.fill(RectF::new(x - 47.0 * k, y + 2.6 * k, 26.0 * k, 1.1 * k), 0.6 * k, Rgba::WHITE.alpha(0.22));
        self.s.fill(RectF::new(x - 38.0 * k, y + 5.4 * k, 15.0 * k, 0.9 * k), 0.5 * k, Rgba::WHITE.alpha(0.16));
        self.s.path(part("M 0 -5 L 0 -42"), 1.3 * k, hour(p, 0xB9A58E, 0xCDB79F, 0x6E4B3C));
        let sail = Rgba::rgb(0xF6F1E8).mix(Rgba::rgb(0x8A93B8), 0.35 * (1.0 - p));
        self.s.area(part("M 1.8 -40 C 12 -31 18 -19 19 -9 L 1.8 -8 Z"), self.t.accent);
        self.s.area(part("M -1.8 -36 C -8 -26 -12 -17 -14.5 -9 L -1.8 -8 Z"), sail);
        self.s.area(part("M -19 -5.4 L 20 -5.4 C 17 1.5 13 4.6 7 4.6 L -8 4.6 C -14 4.6 -17.5 0.5 -19 -5.4 Z"), hour(p, 0x5B3A32, 0x74463A, 0x7C4436));
        self.s.path(part("M -18.4 -4.6 L 19.4 -4.6"), 1.3 * k, Rgba::rgb(0xF3E4D0).alpha(0.8));
        // A lantern at the bow while it is dark.
        let dark = 1.0 - smooth(0.5, 0.95, p);
        if dark > 0.01 {
            let (lx, ly) = (x + 16.0 * k, y - 8.5 * k);
            self.s.circle(lx, ly, 15.0 * k, Paint::Glow { at: (lx, ly), r: 15.0 * k, color: Rgba::rgb(0xFFC064).alpha(0.6 * dark) });
            self.s.circle(lx, ly, 1.7 * k, Rgba::rgb(0xFFE9BE).alpha(dark));
        }
    }
}
