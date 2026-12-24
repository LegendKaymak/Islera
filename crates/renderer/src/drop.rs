//! A drop that parts from the end of a pill as water does: while they hold
//! together a neck is between them, hollowed by a circle that touches both.
//! It thins as they are drawn apart, until its two sides meet and it breaks;
//! what is left of it on either side is drawn in. All of it is made of arcs
//! that run into each other, and how deep a point lies inside is known
//! exactly: so the glass, its light, its edge and its shadow are of one piece.

use std::f32::consts::{FRAC_PI_2, PI};

use hdx_core::RectF;

use crate::path::{Path, Point, Seg};

/// The drop at the right end of a pill, on the pill's middle line. The pill's
/// end is half a circle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drop {
    /// Its middle, and its radius.
    pub x: f32,
    pub r: f32,
    /// A neck holds them together.
    pub joined: bool,
    /// The radius of the circles that hollow the neck, or what is left of it.
    pub hollow: f32,
}

/// How far a tip hollowed by circles of `f` stands from the middle of a
/// circle of `r`.
fn reach(r: f32, f: f32) -> f32 {
    (r * r + 2.0 * r * f).sqrt()
}

/// The hollow with which the neck between circles of `a` and `b` is as thin
/// as nothing when their middles are `far` apart.
pub fn breaks_at(a: f32, b: f32, far: f32) -> f32 {
    let (mut lo, mut hi) = (0.0, 200.0);
    for _ in 0..32 {
        let f = (lo + hi) / 2.0;
        if reach(a, f) + reach(b, f) < far { lo = f } else { hi = f }
    }
    (lo + hi) / 2.0
}

/// Where the circle of `f` lies that touches both others from outside, above
/// them: along the line from the first, and off it.
fn between(a: f32, b: f32, f: f32, far: f32) -> Option<(f32, f32)> {
    let along = (far * far + (a + f).powi(2) - (b + f).powi(2)) / (2.0 * far);
    let off = (a + f).powi(2) - along * along;
    (off > 0.0).then(|| (along, off.sqrt()))
}

/// An arc from angle `from` to `to`, going on from where the path is.
fn arc(out: &mut Vec<Seg>, (cx, cy): Point, r: f32, from: f32, to: f32) {
    let n = ((to - from).abs() / 0.8).ceil().max(1.0);
    let step = (to - from) / n;
    let k = 4.0 / 3.0 * (step / 4.0).tan() * r;
    for i in 0..n as usize {
        let (a, b) = (from + step * i as f32, from + step * (i + 1) as f32);
        let ((sa, ca), (sb, cb)) = (a.sin_cos(), b.sin_cos());
        out.push(Seg::Cubic((cx + r * ca - k * sa, cy + r * sa + k * ca), (cx + r * cb + k * sb, cy + r * sb - k * cb), (cx + r * cb, cy + r * sb)));
    }
}

/// The pill's outline up to its right end, which `end` draws from the top to
/// the bottom.
fn pill(out: &mut Vec<Seg>, p: RectF, radius: f32, r: f32, end: impl FnOnce(&mut Vec<Seg>)) {
    let left = radius.min(r);
    out.push(Seg::Move((p.x + left, p.y)));
    out.push(Seg::Line((p.right() - r, p.y)));
    end(out);
    out.push(Seg::Line((p.x + left, p.bottom())));
    arc(out, (p.x + left, p.bottom() - left), left, FRAC_PI_2, PI);
    out.push(Seg::Line((p.x, p.y + left)));
    arc(out, (p.x + left, p.y + left), left, PI, PI + FRAC_PI_2);
    out.push(Seg::Close);
}

impl Drop {
    pub fn rect(&self, pill: RectF) -> RectF {
        RectF::new(self.x - self.r, pill.cy() - self.r, 2.0 * self.r, 2.0 * self.r)
    }

    /// Of the pill and the drop, `grow` units outside of their edge; `radius`
    /// is that of the pill's left corners.
    pub fn outline(&self, body: RectF, radius: f32, grow: f32) -> Path {
        let p = body.inset(-grow);
        let (a, b) = (p.h / 2.0, self.r + grow);
        let (cy, x1) = (p.cy(), p.right() - a);
        let far = self.x - x1;
        let radius = (radius + grow).max(0.0);
        let mut out = Vec::with_capacity(32);
        // The drop is still inside.
        if b <= 0.0 || far + b <= a {
            pill(&mut out, p, radius, a, |o| arc(o, (x1, cy), a, -FRAC_PI_2, FRAC_PI_2));
            return Path(out);
        }
        // Grown until they overlap, what stood apart is of one piece too.
        let f = (self.hollow - grow).max(0.02);
        let neck = if self.joined || far < a + b { between(a, b, f, far).filter(|(along, off)| *off > f || *along > far) } else { None };
        if let Some((along, off)) = neck {
            let c = (x1 + along, off);
            let (t1, t2) = ((-off).atan2(along), (-off).atan2(along - far));
            pill(&mut out, p, radius, a, |o| {
                arc(o, (x1, cy), a, -FRAC_PI_2, t1);
                arc(o, (c.0, cy - c.1), f, t1 + PI, t2 + PI);
                arc(o, (self.x, cy), b, t2, -t2);
                arc(o, (c.0, cy + c.1), f, -(t2 + PI), -(t1 + PI));
                arc(o, (x1, cy), a, -t1, FRAC_PI_2);
            });
            return Path(out);
        }
        let tip = |r: f32| (reach(r, f), (-f).atan2(reach(r, f)));
        let (far, t) = tip(a);
        pill(&mut out, p, radius, a, |o| {
            arc(o, (x1, cy), a, -FRAC_PI_2, t);
            arc(o, (x1 + far, cy - f), f, t + PI, FRAC_PI_2);
            arc(o, (x1 + far, cy + f), f, -FRAC_PI_2, -(t + PI));
            arc(o, (x1, cy), a, -t, FRAC_PI_2);
        });
        let (far, t) = tip(b);
        let t = -PI - t;
        out.push(Seg::Move((self.x - far, cy)));
        arc(&mut out, (self.x - far, cy - f), f, FRAC_PI_2, t + PI);
        arc(&mut out, (self.x, cy), b, t, -t);
        arc(&mut out, (self.x - far, cy + f), f, -(t + PI), -FRAC_PI_2);
        out.push(Seg::Close);
        Path(out)
    }

    /// How deep a point lies inside the two of them (negative outside), and
    /// which way out is.
    pub fn depth(&self, body: RectF, radius: f32, x: f32, y: f32) -> (f32, f32, f32) {
        let (a, b, cy) = (body.h / 2.0, self.r, body.cy());
        let x1 = body.right() - a;
        let far = self.x - x1;
        let up = -(y - cy).abs();
        let side = if y < cy { 1.0 } else { -1.0 };
        let f = self.hollow.max(0.02);
        // In the hollow of a circle at `c`, whose way in is the way out.
        let hollow = |c: Point| {
            let (dx, dy) = (c.0 - x, c.1 - up);
            let l = dx.hypot(dy).max(1e-4);
            (l - f, dx / l, dy / l * side)
        };
        // Whether the point is in the corner at `at` between two others.
        let inside = |p: Point, q: Point, r: Point| {
            let turn = |a: Point, b: Point| (b.0 - a.0) * (up - a.1) - (b.1 - a.1) * (x - a.0);
            let (s, t, u) = (turn(p, q), turn(q, r), turn(r, p));
            (s >= 0.0 && t >= 0.0 && u >= 0.0) || (s <= 0.0 && t <= 0.0 && u <= 0.0)
        };
        if far + b > a {
            if self.joined {
                if let Some((along, off)) = between(a, b, f, far) {
                    let c = (x1 + along, -off);
                    if inside((x1, 0.0), c, (self.x, 0.0)) {
                        return hollow(c);
                    }
                }
            } else {
                for (at, tip) in [(x1, x1 + reach(a, f)), (self.x, self.x - reach(b, f))] {
                    if inside((at, 0.0), (tip, -f), (tip, 0.0)) {
                        return hollow((tip, -f));
                    }
                }
            }
        }
        let round = |cx: f32, r: f32| {
            let l = (x - cx).hypot(up).max(1e-4);
            (r - l, (x - cx) / l, up / l * side)
        };
        let left = radius.min(a);
        let flat = if x > x1 {
            round(x1, a)
        } else if x < body.x + left && up < left - a {
            let (dx, dy) = (x - body.x - left, up + a - left);
            let l = dx.hypot(dy).max(1e-4);
            (left - l, dx / l, dy / l * side)
        } else if x - body.x < a + up {
            (x - body.x, -1.0, 0.0)
        } else {
            (a + up, 0.0, -side)
        };
        let drop = round(self.x, b);
        if drop.0 > flat.0 { drop } else { flat }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PILL: RectF = RectF { x: 10.0, y: 8.0, w: 180.0, h: 34.0 };

    /// The outline's points are where nothing is deep and nothing outside.
    fn on_the_edge(d: Drop) {
        let lines = d.outline(PILL, 17.0, 0.0).lines();
        for line in &lines {
            for w in line.windows(2) {
                assert!((w[1].0 - w[0].0).hypot(w[1].1 - w[0].1) < 170.0);
            }
            for (x, y) in line {
                let depth = d.depth(PILL, 17.0, *x, *y).0;
                assert!(depth.abs() < 0.08, "{d:?} at {x} {y}: {depth}");
            }
        }
    }

    #[test]
    fn the_neck_thins_breaks_and_leaves_two() {
        let end = PILL.right() - 17.0;
        let f = breaks_at(17.0, 16.0, 45.0);
        assert!(f > 2.0);
        let mut last = f32::MAX;
        for far in [6.0, 14.0, 24.0, 33.0, 40.0, 44.9] {
            let d = Drop { x: end + far, r: 16.0, joined: true, hollow: f };
            on_the_edge(d);
            assert_eq!(d.outline(PILL, 17.0, 0.0).lines().len(), 1, "of one piece");
            if far > 20.0 {
                let neck = d.depth(PILL, 17.0, end + far * 0.51, PILL.cy()).0;
                assert!(neck < last && neck > 0.0, "{far}: {neck}");
                last = neck;
            }
        }
        assert!(last < 0.3, "as thin as a thread before it breaks");
        // Broken, both tips begin where the thread was, and are drawn in.
        for hollow in [f, f / 2.0, 0.0] {
            let d = Drop { x: end + 45.0, r: 16.0, joined: false, hollow };
            on_the_edge(d);
            assert_eq!(d.outline(PILL, 17.0, 0.0).lines().len(), 2);
        }
    }

    #[test]
    fn a_wide_outline_runs_around_both() {
        let d = Drop { x: PILL.right() + 26.0, r: 16.0, joined: false, hollow: 0.0 };
        assert_eq!(d.outline(PILL, 17.0, 2.0).lines().len(), 2);
        assert_eq!(d.outline(PILL, 17.0, 9.0).lines().len(), 1);
        // Inside the pill it is not there yet.
        let d = Drop { x: PILL.right() - 18.0, r: 16.0, joined: true, hollow: 5.0 };
        assert_eq!(d.outline(PILL, 17.0, 0.0).lines().len(), 1);
        on_the_edge(d);
    }
}
