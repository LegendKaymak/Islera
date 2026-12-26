//! Paths, and the light that runs along a rounded outline.

use std::f32::consts::{FRAC_PI_2, PI};

use hdx_core::RectF;

use crate::drop::Drop;

pub type Point = (f32, f32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    Move(Point),
    Line(Point),
    Cubic(Point, Point, Point),
    Close,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path(pub Vec<Seg>);

impl Path {
    /// `M x y L x y C x y x y x y Z`, absolute only, as the icons need.
    pub fn parse(s: &str) -> Path {
        let mut out = Vec::new();
        let mut words = s.split_ascii_whitespace();
        let num = |w: &mut std::str::SplitAsciiWhitespace| w.next().and_then(|n| n.parse::<f32>().ok()).unwrap_or(0.0);
        while let Some(op) = words.next() {
            let p = |w: &mut _| (num(w), num(w));
            out.push(match op {
                "M" => Seg::Move(p(&mut words)),
                "L" => Seg::Line(p(&mut words)),
                "C" => Seg::Cubic(p(&mut words), p(&mut words), p(&mut words)),
                _ => Seg::Close,
            });
        }
        Path(out)
    }

    pub fn circle(mut self, cx: f32, cy: f32, r: f32) -> Path {
        let k = r * 0.552_285;
        self.0.extend([
            Seg::Move((cx + r, cy)),
            Seg::Cubic((cx + r, cy + k), (cx + k, cy + r), (cx, cy + r)),
            Seg::Cubic((cx - k, cy + r), (cx - r, cy + k), (cx - r, cy)),
            Seg::Cubic((cx - r, cy - k), (cx - k, cy - r), (cx, cy - r)),
            Seg::Cubic((cx + k, cy - r), (cx + r, cy - k), (cx + r, cy)),
            Seg::Close,
        ]);
        self
    }

    /// Everything it stays within: its points, and the handles of its curves.
    pub fn bounds(&self) -> RectF {
        let points = self.0.iter().flat_map(|s| match *s {
            Seg::Move(p) | Seg::Line(p) => [p, p, p],
            Seg::Cubic(a, b, c) => [a, b, c],
            Seg::Close => [(f32::NAN, f32::NAN); 3],
        });
        // `min` and `max` pass over what is no number.
        let (mut l, mut t, mut r, mut b) = (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
        for (x, y) in points {
            (l, t, r, b) = (l.min(x), t.min(y), r.max(x), b.max(y));
        }
        if l > r { RectF::default() } else { RectF::new(l, t, r - l, b - t) }
    }

    /// A rounded rectangle; turned `back` it is a hole in what it is added to.
    pub fn rounded(r: RectF, radius: f32, back: bool) -> Path {
        let rad = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
        let k = rad * (1.0 - 0.552_285);
        let (l, t, rt, b) = (r.x, r.y, r.right(), r.bottom());
        // Each corner: where the curve begins, its two handles, its end.
        let corners = [
            [(rt - rad, t), (rt - k, t), (rt, t + k), (rt, t + rad)],
            [(rt, b - rad), (rt, b - k), (rt - k, b), (rt - rad, b)],
            [(l + rad, b), (l + k, b), (l, b - k), (l, b - rad)],
            [(l, t + rad), (l, t + k), (l + k, t), (l + rad, t)],
        ];
        let mut out = Vec::with_capacity(10);
        let mut corner = |c: [Point; 4], i: usize| {
            out.push(if i == 0 { Seg::Move(c[0]) } else { Seg::Line(c[0]) });
            out.push(Seg::Cubic(c[1], c[2], c[3]));
        };
        if back {
            corners.iter().rev().enumerate().for_each(|(i, c)| corner([c[3], c[2], c[1], c[0]], i));
        } else {
            corners.iter().enumerate().for_each(|(i, c)| corner(*c, i));
        }
        out.push(Seg::Close);
        Path(out)
    }

    pub fn line(points: &[Point]) -> Path {
        Path(points.iter().enumerate().map(|(i, p)| if i == 0 { Seg::Move(*p) } else { Seg::Line(*p) }).collect())
    }

    /// Each of its figures as short straight lines.
    pub fn lines(&self) -> Vec<Vec<Point>> {
        let mut out: Vec<Vec<Point>> = Vec::new();
        for s in &self.0 {
            match (*s, out.last_mut()) {
                (Seg::Move(p), _) => out.push(vec![p]),
                (Seg::Line(p), Some(l)) => l.push(p),
                (Seg::Cubic(a, b, c), Some(l)) => {
                    let from = l[l.len() - 1];
                    l.extend((1..=6).map(|i| first_part([from, a, b, c], i as f32 / 6.0)[3]));
                }
                _ => {}
            }
        }
        out
    }

    /// Every point moved to `k * p + (dx, dy)`.
    pub fn placed(&self, k: f32, dx: f32, dy: f32) -> Path {
        self.moved(|p| (p.0 * k + dx, p.1 * k + dy))
    }

    /// Turned around (`cx`, `cy`), clockwise; 1 is once around.
    pub fn turned(&self, turns: f32, cx: f32, cy: f32) -> Path {
        let (sin, cos) = (turns * 2.0 * PI).sin_cos();
        self.moved(|(x, y)| (cx + (x - cx) * cos - (y - cy) * sin, cy + (x - cx) * sin + (y - cy) * cos))
    }

    /// As far as a pen has come that draws every line at once: the first
    /// `part` (0 to 1) of each.
    pub fn drawn(&self, part: f32) -> Path {
        if part >= 1.0 {
            return self.clone();
        }
        let mut out = Vec::new();
        for line in self.0.split_inclusive(|s| *s == Seg::Close).flat_map(|l| l.chunk_by(|_, b| !matches!(b, Seg::Move(_)))) {
            let Some(Seg::Move(start)) = line.first().copied() else { continue };
            // Each stretch: its curve, from where it begins, and its length.
            let mut at = start;
            let stretches: Vec<([Point; 4], f32)> = line[1..]
                .iter()
                .map(|s| {
                    let c = match *s {
                        Seg::Move(p) | Seg::Line(p) => [at, at, p, p],
                        Seg::Cubic(a, b, c) => [at, a, b, c],
                        Seg::Close => [at, at, start, start],
                    };
                    at = c[3];
                    (c, length(&c))
                })
                .collect();
            let mut left = part.max(0.0) * stretches.iter().map(|s| s.1).sum::<f32>();
            if left <= 0.0 {
                continue;
            }
            out.push(Seg::Move(start));
            for (c, len) in stretches {
                let straight = c[0] == c[1] && c[2] == c[3];
                let k = (left / len.max(1e-6)).min(1.0);
                let cut = if k < 1.0 { first_part(c, k) } else { c };
                out.push(if straight { Seg::Line(if k < 1.0 { between(c[0], c[3], k) } else { c[3] }) } else { Seg::Cubic(cut[1], cut[2], cut[3]) });
                left -= len;
                if left <= 0.0 {
                    break;
                }
            }
        }
        Path(out)
    }

    fn moved(&self, f: impl Fn(Point) -> Point) -> Path {
        Path(
            self.0
                .iter()
                .map(|s| match *s {
                    Seg::Move(p) => Seg::Move(f(p)),
                    Seg::Line(p) => Seg::Line(f(p)),
                    Seg::Cubic(a, b, c) => Seg::Cubic(f(a), f(b), f(c)),
                    Seg::Close => Seg::Close,
                })
                .collect(),
        )
    }
}

fn between(a: Point, b: Point, k: f32) -> Point {
    (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k)
}

/// How long a curve is, about.
fn length(c: &[Point; 4]) -> f32 {
    if c[0] == c[1] && c[2] == c[3] {
        return (c[3].0 - c[0].0).hypot(c[3].1 - c[0].1);
    }
    let at: Vec<Point> = (0..=6).map(|i| first_part(*c, i as f32 / 6.0)[3]).collect();
    at.windows(2).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).sum()
}

/// A curve up to `k` of itself.
fn first_part([a, b, c, d]: [Point; 4], k: f32) -> [Point; 4] {
    let (ab, bc, cd) = (between(a, b, k), between(b, c, k), between(c, d, k));
    let (abc, bcd) = (between(ab, bc, k), between(bc, cd, k));
    [a, ab, abc, between(abc, bcd, k)]
}

/// The length of a rounded rectangle's outline.
pub fn outline_length(r: RectF, radius: f32) -> f32 {
    let rad = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    2.0 * (r.w + r.h) - 8.0 * rad + 2.0 * PI * rad
}

/// The point `at` units along the outline, clockwise from the top middle.
fn point_at(r: RectF, rad: f32, at: f32) -> Point {
    let (sw, sh, arc) = (r.w - 2.0 * rad, r.h - 2.0 * rad, FRAC_PI_2 * rad);
    let corner = |cx: f32, cy: f32, from: f32, d: f32| {
        let a = from + d / rad.max(1e-6);
        (cx + rad * a.cos(), cy + rad * a.sin())
    };
    let (l, t, rt, b) = (r.x + rad, r.y + rad, r.right() - rad, r.bottom() - rad);
    let mut d = at;
    for (i, len) in [sw / 2.0, arc, sh, arc, sw, arc, sh, arc, sw / 2.0].into_iter().enumerate() {
        if d <= len || i == 8 {
            return match i {
                0 => (r.cx() + d, r.y),
                1 => corner(rt, t, -FRAC_PI_2, d),
                2 => (r.right(), t + d),
                3 => corner(rt, b, 0.0, d),
                4 => (rt - d, r.bottom()),
                5 => corner(l, b, FRAC_PI_2, d),
                6 => (r.x, b - d),
                7 => corner(l, t, PI, d),
                _ => (l + d, r.y),
            };
        }
        d -= len;
    }
    (r.cx(), r.y)
}

/// The first `part` (0 to 1) of the outline, clockwise from the top middle.
pub fn outline_part(r: RectF, radius: f32, part: f32) -> Path {
    let part = part.clamp(0.0, 1.0);
    let rad = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    let total = outline_length(r, rad);
    if part <= 0.0 || total <= 0.0 {
        return Path::default();
    }
    let end = total * part;
    // Fine on the corners, and the joints of the straight sides exactly.
    let (sw, sh, arc) = (r.w - 2.0 * rad, r.h - 2.0 * rad, FRAC_PI_2 * rad);
    let mut stops = vec![0.0];
    let mut at = 0.0;
    for (len, round) in [(sw / 2.0, false), (arc, true), (sh, false), (arc, true), (sw, false), (arc, true), (sh, false), (arc, true), (sw / 2.0, false)] {
        let n = if round { (len / 1.5).ceil().max(1.0) as usize } else { 1 };
        stops.extend((1..=n).map(|i| at + len * i as f32 / n as f32));
        at += len;
    }
    let mut points: Vec<Point> = stops.iter().copied().take_while(|s| *s < end).map(|s| point_at(r, rad, s)).collect();
    points.push(point_at(r, rad, end));
    Path::line(&points)
}

/// The outline of a body hanging from the upper edge: square above, round
/// below, with a hollow quarter circle of `shoulder` beside it on each side.
pub fn hanging(r: RectF, radius: f32, shoulder: f32) -> Path {
    let rad = radius.min(r.w / 2.0).min(r.h).max(0.0);
    let s = shoulder.min(r.h - rad).max(0.0);
    let k = 1.0 - 0.552_285;
    let (l, t, rt, b) = (r.x, r.y, r.right(), r.bottom());
    Path(vec![
        Seg::Move((l - s, t)),
        Seg::Line((rt + s, t)),
        Seg::Cubic((rt + s * k, t), (rt, t + s * k), (rt, t + s)),
        Seg::Line((rt, b - rad)),
        Seg::Cubic((rt, b - rad * k), (rt - rad * k, b), (rt - rad, b)),
        Seg::Line((l + rad, b)),
        Seg::Cubic((l + rad * k, b), (l, b - rad * k), (l, b - rad)),
        Seg::Line((l, t + s)),
        Seg::Cubic((l, t + s * k), (l - s * k, t), (l - s, t)),
        Seg::Close,
    ])
}

/// The first `part` of a hanging body's free sides: from the left shoulder
/// down, along the bottom and up to the end of the right shoulder.
pub fn hanging_part(r: RectF, radius: f32, shoulder: f32, part: f32) -> Path {
    let part = part.clamp(0.0, 1.0);
    if part <= 0.0 {
        return Path::default();
    }
    let rad = radius.min(r.w / 2.0).min(r.h).max(0.0);
    let s = shoulder.min(r.h - rad).max(0.0);
    let mut all: Vec<Point> = Vec::new();
    let mut round = |cx: f32, cy: f32, rad: f32, from: f32, turn: f32| {
        let n = (FRAC_PI_2 * rad / 1.5).ceil().max(1.0) as usize;
        all.extend((0..=n).map(|i| {
            let a = from + turn * i as f32 / n as f32;
            (cx + rad * a.cos(), cy + rad * a.sin())
        }));
    };
    round(r.x - s, r.y + s, s, -FRAC_PI_2, FRAC_PI_2);
    round(r.x + rad, r.bottom() - rad, rad, PI, -FRAC_PI_2);
    round(r.right() - rad, r.bottom() - rad, rad, FRAC_PI_2, -FRAC_PI_2);
    round(r.right() + s, r.y + s, s, PI, FRAC_PI_2);
    let far = |a: Point, b: Point| (b.0 - a.0).hypot(b.1 - a.1);
    let mut left = part * all.windows(2).map(|w| far(w[0], w[1])).sum::<f32>();
    let mut points = vec![all[0]];
    for w in all.windows(2) {
        let d = far(w[0], w[1]);
        if d >= left {
            let t = left / d.max(1e-6);
            points.push((w[0].0 + (w[1].0 - w[0].0) * t, w[0].1 + (w[1].1 - w[0].1) * t));
            break;
        }
        left -= d;
        points.push(w[1]);
    }
    Path::line(&points)
}

/// The outline of a body: a rounded rectangle, or with a `shoulder` one that
/// hangs from the screen's upper edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub rect: RectF,
    pub radius: f32,
    pub shoulder: Option<f32>,
    /// What is about to part from its right end, or has.
    pub drop: Option<Drop>,
}

impl Shape {
    /// Its outline, where it is more than a rounded rectangle.
    pub fn outline(&self) -> Option<Path> {
        let hangs = self.shoulder.map(|s| hanging(self.rect, self.radius, s));
        hangs.or_else(|| self.drop.map(|d| d.outline(self.rect, self.radius, 0.0)))
    }

    /// All of it, the shoulders too.
    pub fn bounds(&self) -> RectF {
        let s = self.shoulder.unwrap_or(0.0);
        let right = self.drop.map_or(self.rect.right(), |d| self.rect.right().max(d.x + d.r));
        RectF { x: self.rect.x - s, w: right - self.rect.x + 2.0 * s, ..self.rect }
    }
}

/// A gentle wave from `x0` to `x1` around `y`, flat at both ends, as
/// PixelPerch draws the played part of a song.
pub fn wave(x0: f32, x1: f32, y: f32, height: f32, length: f32, phase: f32) -> Path {
    use std::f32::consts::TAU;
    let width = x1 - x0;
    if width <= 0.0 || length <= 0.0 || height == 0.0 {
        return Path::line(&[(x0, y), (x1, y)]);
    }
    let phase = phase.rem_euclid(1.0);
    let taper = (length * 0.6).min(width * 0.5);
    let n = ((width / length * 8.0).ceil() as usize).max(4);
    let dx = width / n as f32;
    let mut path = Vec::with_capacity(n + 1);
    path.push(Seg::Move((x0, y)));
    let mut control = (x0 + dx / 3.0, y);
    // Cubic Hermite interpolation with a smoothstep envelope. The first
    // and last handles are horizontal even for fractional wavelengths.
    for i in 1..=n {
        let d = dx * i as f32;
        let (x, value, slope) = if i == n {
            (x1, y, 0.0)
        } else {
            let t = (d.min(width - d) / taper).clamp(0.0, 1.0);
            let envelope = t * t * (3.0 - 2.0 * t);
            let derivative = 6.0 * t * (1.0 - t) / taper * (width - 2.0 * d).signum();
            let (sin, cos) = (TAU * (d / length - phase)).sin_cos();
            (x0 + d, y + height * envelope * sin, height * (derivative * sin + envelope * TAU / length * cos))
        };
        let dy = slope * dx / 3.0;
        path.push(Seg::Cubic(control, (x - dx / 3.0, value - dy), (x, value)));
        control = (x + dx / 3.0, value + dy);
    }
    Path(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wave_closes_in_time_and_has_matching_endpoint_tangents() {
        for width in [0.7, 23.0, 137.5] {
            let frame = |phase| wave(4.0, 4.0 + width, 12.0, 1.5, 32.0, phase);
            assert_eq!(frame(0.0), frame(1.0));
            assert_ne!(frame(0.0), frame(0.25));
            for phase in [0.0, 0.3, 0.75, 1.0] {
                let Path(p) = frame(phase);
                let Seg::Cubic(a, _, _) = p[1] else { panic!() };
                let Seg::Cubic(_, b, end) = p[p.len() - 1] else { panic!() };
                assert_eq!(p[0], Seg::Move((4.0, 12.0)));
                assert_eq!(end, (4.0 + width, 12.0));
                assert_eq!((a.1, b.1), (12.0, 12.0));
            }
        }
    }

    const R: RectF = RectF::new(10.0, 20.0, 200.0, 60.0);

    #[test]
    fn the_light_starts_at_the_top_middle_and_comes_back_to_it() {
        for rad in [0.0, 12.0, 30.0, 99.0] {
            let Path(segs) = outline_part(R, rad, 1.0);
            let (Seg::Move(a), Seg::Line(b)) = (segs[0], segs[segs.len() - 1]) else { panic!() };
            assert!((a.0 - 110.0).abs() < 0.01 && (a.1 - 20.0).abs() < 0.01);
            assert!((a.0 - b.0).abs() < 0.05 && (a.1 - b.1).abs() < 0.05, "radius {rad}: {b:?}");
        }
    }

    #[test]
    fn half_the_light_ends_at_the_bottom_middle() {
        let Path(segs) = outline_part(R, 30.0, 0.5);
        let Some(Seg::Line(p)) = segs.last().copied() else { panic!() };
        assert!((p.0 - 110.0).abs() < 0.1 && (p.1 - 80.0).abs() < 0.1, "{p:?}");
        assert!(outline_part(R, 30.0, 0.0).0.is_empty());
    }

    #[test]
    fn it_never_leaves_the_outline() {
        for s in outline_part(R, 24.0, 1.0).0 {
            if let Seg::Move(p) | Seg::Line(p) = s {
                assert!(p.0 >= 9.99 && p.0 <= 210.01 && p.1 >= 19.99 && p.1 <= 80.01, "{p:?}");
            }
        }
    }

    #[test]
    fn the_light_of_a_notch_goes_down_along_and_up() {
        let at = |part| match hanging_part(R, 20.0, 0.0, part).0.last() {
            Some(Seg::Line(p)) => *p,
            s => panic!("{s:?}"),
        };
        let near = |a: Point, b: Point| (a.0 - b.0).abs() < 0.1 && (a.1 - b.1).abs() < 0.1;
        assert!(near(at(0.5), (110.0, 80.0)), "{:?}", at(0.5));
        assert!(near(at(1.0), (210.0, 20.0)), "{:?}", at(1.0));
        assert!(hanging_part(R, 20.0, 0.0, 0.0).0.is_empty());
    }

    #[test]
    fn a_pen_draws_every_line_at_once() {
        let two = Path::parse("M 0 0 L 10 0 L 10 10 M 5 5 L 5 9");
        assert_eq!(two.drawn(0.75).0, [Seg::Move((0.0, 0.0)), Seg::Line((10.0, 0.0)), Seg::Line((10.0, 5.0)), Seg::Move((5.0, 5.0)), Seg::Line((5.0, 8.0))]);
        assert!(two.drawn(0.0).0.is_empty());
        assert_eq!(two.drawn(1.0), two);
        // The side that closes a shape is drawn too, and half a circle is half.
        let square = Path::parse("M 0 0 L 4 0 L 4 4 L 0 4 Z").drawn(0.875);
        assert_eq!(square.0.last(), Some(&Seg::Line((0.0, 2.0))));
        let half = Path::default().circle(0.0, 0.0, 10.0).drawn(0.5);
        let Some(Seg::Cubic(.., end)) = half.0.last().copied() else { panic!() };
        assert!((end.0 + 10.0).abs() < 0.1 && end.1.abs() < 0.3, "{end:?}");
    }

    #[test]
    fn a_quarter_turn_takes_the_top_to_the_right() {
        let Seg::Move(p) = Path::parse("M 5 0").turned(0.25, 5.0, 5.0).0[0] else { panic!() };
        assert!((p.0 - 10.0).abs() < 1e-3 && (p.1 - 5.0).abs() < 1e-3, "{p:?}");
    }

    #[test]
    fn paths_are_read() {
        let p = Path::parse("M 1 2 L 3 4 C 1 1 2 2 3 3 Z");
        assert_eq!(p.0.len(), 4);
        assert_eq!(p.0[0], Seg::Move((1.0, 2.0)));
        assert_eq!(p.placed(2.0, 1.0, 0.0).0[1], Seg::Line((7.0, 8.0)));
    }
}
