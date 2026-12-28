//! Liquid glass, after Apple's of iOS 27: a clear pane that diffuses what
//! lies behind its middle, bends it sharply and evenly all along the rim,
//! splits its colours a little there, and carries a bright rim of light
//! inside a thin dark edge.
//!
//! The optics (edge factor, dispersion, Fresnel and glare terms and their
//! default values) are adapted from liquid-glass-studio by Charles Yin (MIT,
//! `src/shaders/fragment-main.glsl`; see THIRD_PARTY_NOTICES.md). There they
//! run in a shader for every pixel; here they are worked out once for a size
//! and kept as pictures, which any renderer can feed to its own filters.

use hdx_core::RectF;

use crate::path::Shape;

/// How far the strongest bend reaches, in units. Offsets in `Maps::bend` run
/// from minus half of `SPAN` to plus half.
pub const REACH: f32 = 48.0;
pub const SPAN: f32 = 2.0 * REACH;
/// Red is bent this much more than green, and blue this much less.
pub const SPLIT: f32 = 0.07;
/// Even the rim isn't quite sharp, in units.
pub const FINE: f32 = 0.9;
/// Index of refraction.
const GLASS: f32 = 1.4;

/// A smaller piece of glass lying on the body: a button. Its corner is
/// counted from the body's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bead {
    pub rect: RectF,
    pub radius: f32,
}

/// What a body of one size needs, as rows of BGRA.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Maps {
    /// Red is sideways, green is down, the middle value is none.
    pub bend: Vec<u8>,
    /// White whose opacity says how much of the diffused picture shows: all
    /// in the middle, none at the edge. Premultiplied.
    pub soft: Vec<u8>,
    /// The light on the rim and the dark edge around it. Premultiplied.
    pub light: Vec<u8>,
}

/// The rim's width for a body `h` units high.
fn rim(h: f32) -> f32 {
    (h * 0.44).min(26.0)
}

/// The bend at `t` of the way across the rim, 1 at the edge.
fn bend(t: f32) -> f32 {
    let r = 1.0 - t.clamp(0.0, 1.0);
    let seen = (r * r).asin();
    let inside = (r * r / GLASS).asin();
    (seen - inside).tan() / 0.98
}

/// `bend` at every 256th of the way, worked out once.
fn table() -> &'static [f32] {
    static BEND: std::sync::OnceLock<Vec<f32>> = std::sync::OnceLock::new();
    BEND.get_or_init(|| (0..=256).map(|i| bend(i as f32 / 256.0)).collect())
}

/// Further inside than this, in units, there is no light.
const LIT: f32 = 1.2 / 0.185;

/// The distance to the edge (negative inside) and the way out, for a point
/// seen from the middle of a rounded rectangle of half size (`a`, `b`).
fn edge(x: f32, y: f32, a: f32, b: f32, r: f32) -> (f32, f32, f32) {
    let (qx, qy) = (x.abs() - (a - r), y.abs() - (b - r));
    let (sx, sy) = (x.signum(), y.signum());
    if qx > 0.0 && qy > 0.0 {
        let l = (qx * qx + qy * qy).sqrt().max(1e-4);
        (l - r, qx / l * sx, qy / l * sy)
    } else if qx > qy {
        (qx - r, sx, 0.0)
    } else {
        (qy - r, 0.0, sy)
    }
}

/// The same beside the screen's upper edge, `down` from it, where a hanging
/// body `h` high widens in a hollow quarter circle of `s`.
fn shoulder_edge(x: f32, down: f32, a: f32, h: f32, s: f32) -> (f32, f32, f32) {
    let (cx, cy) = (a + s - x.abs(), s - down);
    let far = cx.hypot(cy).max(1e-4);
    let d = if cx < 0.0 { s } else { s - far };
    if down - h > d { (down - h, 0.0, 1.0) } else { (d, cx / far * x.signum(), cy / far) }
}

/// A shift from -1 to 1 as a byte; its middle is none. Rounded by hand: `round`
/// is a call into the C library for every pixel.
fn code(v: f32) -> u8 {
    (128.0 + v * 127.5).clamp(0.0, 255.0) as u8
}

fn byte(v: f32) -> u8 {
    (v * 255.0 + 0.5).clamp(0.0, 255.0) as u8
}

fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// (white, black) opacity at `d` units inside the edge, where the surface
/// looks towards (`nx`, `ny`), y down.
fn light(d: f32, nx: f32, ny: f32) -> (f32, f32) {
    // Strongest above, a little to the left, and again straight opposite.
    const TURN: (f32, f32) = (0.5, 0.866);
    let near = (1.2 - 0.185 * d).clamp(0.0, 1.0).powi(5);
    let (sin2, cos2) = (2.0 * nx * -ny, nx * nx - ny * ny);
    let wave = -(cos2 * TURN.1 + sin2 * TURN.0);
    let far = nx * -0.5 + ny * -0.866 < 0.0;
    let angle = ((0.5 + 0.5 * wave) * 1.2 * if far { 0.8 } else { 1.0 }).clamp(0.0, 1.0);
    // Held back by the dark edge outside it.
    let edge = smooth(0.35, 1.15, d);
    let white = (1.0 - (1.0 - near * 0.16) * (1.0 - near * angle * 0.92)) * edge;
    let black = 0.5 * (1.0 - edge) * (1.0 - 0.45 * angle);
    (white, black)
}

/// The maps for a body of `w` by `h` pixels at `scale` pixels to a unit. One
/// that hangs from the screen's edge has none there; its width includes a
/// `shoulder` on either side, which is glass of the same piece.
pub fn maps(w: u32, h: u32, scale: f32, radius: f32, shoulder: Option<f32>) -> Maps {
    let mut m = Maps::default();
    m.make(w, h, scale, radius, shoulder);
    m
}

/// The maps for a body of any shape.
pub fn of(w: u32, h: u32, scale: f32, shape: &Shape) -> Maps {
    let mut m = Maps::default();
    m.shape(w, h, scale, shape);
    m
}

impl Maps {
    /// As `make`, for a body from which a drop parts too.
    pub fn shape(&mut self, w: u32, h: u32, scale: f32, shape: &Shape) {
        let Some(drop) = shape.drop else { return self.make(w, h, scale, shape.radius, shape.shoulder) };
        let b = shape.bounds();
        let rim = rim(b.h);
        let strong = (rim / 26.0).max(0.3);
        let table = table();
        for (map, plain) in [(&mut self.bend, [0, 128, 128, 255]), (&mut self.soft, [255; 4]), (&mut self.light, [0; 4])] {
            map.resize((w * h) as usize * 4, 0);
            map.as_chunks_mut::<4>().0.fill(plain);
        }
        for i in 0..w * h {
            let (x, y) = (b.x + ((i % w) as f32 + 0.5) / scale, b.y + ((i / w) as f32 + 0.5) / scale);
            let (d, nx, ny) = drop.depth(shape.rect, shape.radius, x, y);
            let t = d / rim;
            if !(-2.0 / rim..1.0).contains(&t) {
                continue;
            }
            let at = i as usize * 4;
            let k = table[(t.max(0.0) * 256.0) as usize] * strong;
            self.bend[at + 1] = code(-ny * k);
            self.bend[at + 2] = code(-nx * k);
            self.soft[at..at + 4].fill(byte(smooth(0.15, 0.95, t)));
            if d < LIT {
                let (white, black) = light(d.max(0.0), nx, ny);
                self.light[at..at + 3].fill(byte(white));
                self.light[at + 3] = byte(white + black * (1.0 - white));
            }
        }
    }

    /// As `maps`, in the memory that is here already: while the island opens,
    /// every picture needs new ones.
    pub fn make(&mut self, w: u32, h: u32, scale: f32, radius: f32, shoulder: Option<f32>) {
        let (uw, uh) = (w as f32 / scale, h as f32 / scale);
        let up = if shoulder.is_some() { radius.max(40.0) } else { 0.0 };
        let beside = shoulder.unwrap_or(0.0);
        let (a, b) = ((uw / 2.0 - beside).max(1.0), (uh + up) / 2.0);
        let r = radius.min(a).min(b);
        let hollow = beside.min(uh - r).max(0.0);
        let rim = rim(uh);
        let strong = (rim / 26.0).max(0.3);
        let table = table();

        let n = (w * h) as usize;
        let m = self;
        for (map, plain) in [(&mut m.bend, [0, 128, 128, 255]), (&mut m.soft, [255; 4]), (&mut m.light, [0; 4])] {
            map.resize(n * 4, 0);
            map.as_chunks_mut::<4>().0.fill(plain);
        }
        // Between the corners every row is like the one above it.
        let straight = b - r.max(rim) - 1.0;
        let mut like: Option<usize> = None;
        // Only the rim differs from that; it is as wide as the corners at most.
        let wide = ((r.max(rim) + beside + 1.0) * scale).ceil() as u32;
        for j in 0..h {
            let y = (j as f32 + 0.5) / scale + up - b;
            let down = (j as f32 + 0.5) / scale;
            // There is nothing to see above the screen, and blurred pictures fade
            // at their edge: below it, the glass looks a little further down.
            let least = if shoulder.is_some() { (3.5 - down) / (REACH * (1.0 + SPLIT)) } else { -1.0 };
            let all = y.abs() > b - rim - 1.0 || least > 0.0;
            let (left, right) = if 2 * wide >= w { (w, w) } else { (wide, w - wide) };
            let row = (w * 4) as usize;
            let at = j as usize * row;
            if !all && y.abs() < straight && down >= hollow {
                if let Some(from) = like {
                    let (l, r) = (left as usize * 4, right as usize * 4);
                    for map in [&mut m.bend, &mut m.soft, &mut m.light] {
                        map.copy_within(from..from + l, at);
                        map.copy_within(from + r..from + row, at + r);
                    }
                    continue;
                }
                like = Some(at);
            }
            // Between the corners a row is the same all along.
            let middle = (all && left < right).then_some(left);
            for i in (0..left).chain(middle).chain(right..w) {
                let x = (i as f32 + 0.5) / scale - uw / 2.0;
                let (d, nx, ny) = if down < hollow { shoulder_edge(x, down, a, uh, hollow) } else { edge(x, y, a, b, r) };
                let d = -d;
                if d < -2.0 {
                    // Outside; nothing of it is shown.
                    continue;
                }
                let t = d / rim;
                let at = ((j * w + i) * 4) as usize;
                if t >= 1.0 {
                    m.bend[at + 1] = code(least.max(0.0));
                    continue;
                }
                let k = table[(t.max(0.0) * 256.0) as usize] * strong;
                m.bend[at + 1] = code((-ny * k).max(least));
                m.bend[at + 2] = code(-nx * k);
                m.soft[at..at + 4].fill(byte(smooth(0.15, 0.95, t)));
                if d >= LIT {
                    continue;
                }
                let (white, black) = light(d.max(0.0), nx, ny);
                m.light[at..at + 3].fill(byte(white));
                m.light[at + 3] = byte(white + black * (1.0 - white));
            }
            if let Some(i) = middle {
                let (from, to) = (((j * w + i) * 4) as usize, ((j * w + right) * 4) as usize);
                for map in [&mut m.bend, &mut m.soft, &mut m.light] {
                    let one: [u8; 4] = std::array::from_fn(|c| map[from + c]);
                    map[from..to].as_chunks_mut::<4>().0.fill(one);
                }
            }
        }
    }

    /// Lays `beads` on a body `w` by `h` pixels that was made already: each
    /// bends what the body shows once more along its own rim, and has its own
    /// light there. They lie on whole pixels, so that one of the same size is
    /// the same wherever it is, and is worked out only once.
    pub fn lay(&mut self, w: u32, h: u32, scale: f32, beads: &[Bead]) {
        PATCHES.with_borrow_mut(|known| {
            for b in beads {
                let r = b.rect;
                if r.w < 4.0 || r.h < 4.0 {
                    continue;
                }
                let half = |v: f32| (v * scale * 2.0).round() as u32;
                let like = (half(r.w), half(r.h), half(b.radius.min(r.w / 2.0).min(r.h / 2.0)), scale.to_bits());
                let i = known.iter().position(|p| p.like == like).unwrap_or_else(|| {
                    if known.len() >= PATCHES_KEPT {
                        known.remove(0);
                    }
                    known.push(Patch::new(like, scale));
                    known.len() - 1
                });
                // The one used last is the last to go.
                known[i..].rotate_left(1);
                if let Some(p) = known.last() {
                    let at = |middle: f32, long: u32| (middle * scale - long as f32 / 2.0).round() as i32;
                    self.put(w, h, p, at(r.cx(), p.w), at(r.cy(), p.h));
                }
            }
        });
    }

    fn put(&mut self, w: u32, h: u32, p: &Patch, x: i32, y: i32) {
        let (left, right) = ((-x).max(0), (w as i32 - x).min(p.w as i32));
        if left >= right {
            return;
        }
        for j in (-y).max(0)..(h as i32 - y).min(p.h as i32) {
            let from = (j * p.w as i32 + left) as usize;
            let to = (((y + j) * w as i32 + x + left) * 4) as usize;
            let n = (right - left) as usize;
            let bend = self.bend[to..to + n * 4].as_chunks_mut::<4>().0;
            let soft = self.soft[to..to + n * 4].as_chunks_mut::<4>().0;
            let light = self.light[to..to + n * 4].as_chunks_mut::<4>().0;
            for (((d, bend), soft), light) in p.px[from..from + n].iter().zip(bend).zip(soft).zip(light) {
                bend[1] = (i32::from(bend[1]) - i32::from(d.down)).clamp(0, 255) as u8;
                bend[2] = (i32::from(bend[2]) - i32::from(d.across)).clamp(0, 255) as u8;
                if d.keep != 255 {
                    soft.iter_mut().for_each(|v| *v = part(*v, d.keep));
                }
                if d.over != 0 {
                    for (v, top) in light.iter_mut().zip([d.white, d.white, d.white, d.over]) {
                        *v = top.saturating_add(part(*v, 255 - d.over));
                    }
                }
            }
        }
    }
}

/// `of` 255ths of `v`.
fn part(v: u8, of: u8) -> u8 {
    ((u32::from(v) * u32::from(of) + 127) / 255) as u8
}

/// What a bead does to one pixel of the body under it.
#[derive(Clone, Copy)]
struct Dot {
    across: i8,
    down: i8,
    /// How much of the diffused picture stays, and the light on it.
    keep: u8,
    white: u8,
    over: u8,
}

/// All of a bead of one size.
struct Patch {
    /// Width, height and radius in half pixels, and the scale.
    like: (u32, u32, u32, u32),
    w: u32,
    h: u32,
    px: Vec<Dot>,
}

/// A dock has some ten beads, and three of them grow under the pointer.
const PATCHES_KEPT: usize = 48;

thread_local! {
    static PATCHES: std::cell::RefCell<Vec<Patch>> = const { std::cell::RefCell::new(Vec::new()) };
}

impl Patch {
    fn new(like: (u32, u32, u32, u32), scale: f32) -> Self {
        let table = table();
        let unit = |halves: u32| halves as f32 / 2.0 / scale;
        let (a, c, radius) = (unit(like.0) / 2.0, unit(like.1) / 2.0, unit(like.2));
        let rim = (a.min(c) * 0.72).min(16.0);
        let strong = rim / 26.0;
        let (w, h) = (like.0.div_ceil(2) + 1, like.1.div_ceil(2) + 1);
        let mut px = Vec::with_capacity((w * h) as usize);
        for j in 0..h {
            for i in 0..w {
                let mut dot = Dot { across: 0, down: 0, keep: 255, white: 0, over: 0 };
                let (x, y) = ((i as f32 + 0.5 - w as f32 / 2.0) / scale, (j as f32 + 0.5 - h as f32 / 2.0) / scale);
                let (d, nx, ny) = edge(x, y, a, c, radius);
                let d = -d;
                // How much of this pixel the bead covers.
                let cover = (d * scale + 0.5).clamp(0.0, 1.0);
                let t = d / rim;
                if cover > 0.0 && t < 1.0 {
                    let k = table[(t.max(0.0) * 256.0) as usize] * strong * cover * 127.5;
                    (dot.across, dot.down) = ((nx * k).round() as i8, (ny * k).round() as i8);
                    // The rim is clear, as the body's is.
                    dot.keep = byte(1.0 - (1.0 - smooth(0.1, 0.9, t)) * 0.8 * cover);
                }
                if cover > 0.0 && d < LIT {
                    let (white, black) = light(d.max(0.0), nx, ny);
                    let (white, black) = (white * 0.85 * cover, black * 0.7 * cover);
                    (dot.white, dot.over) = (byte(white), byte(white + black * (1.0 - white)));
                }
                px.push(dot);
            }
        }
        Self { like, w, h, px }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(m: &[u8], w: u32, x: u32, y: u32) -> (i32, i32) {
        let p = ((y * w + x) * 4) as usize;
        (i32::from(m[p + 2]) - 128, i32::from(m[p + 1]) - 128)
    }

    #[test]
    fn the_middle_is_clear_and_the_rim_looks_inwards() {
        let m = maps(560, 260, 1.0, 34.0, None).bend;
        assert_eq!(at(&m, 560, 280, 130), (0, 0));
        assert!(at(&m, 560, 1, 130).0 > 45, "left rim: {:?}", at(&m, 560, 1, 130));
        assert!(at(&m, 560, 558, 130).0 < -45);
        assert!(at(&m, 560, 280, 1).1 > 45);
        assert!(at(&m, 560, 1, 130).0 > at(&m, 560, 12, 130).0, "it fades towards the middle");
    }

    #[test]
    fn a_notch_has_no_rim_at_the_top() {
        let m = maps(560, 260, 1.0, 34.0, Some(10.0));
        assert!((0..12).contains(&at(&m.bend, 560, 280, 0).1));
        assert!(at(&m.bend, 560, 280, 258).1 < -45);
        assert_eq!(m.light[280 * 4 + 3], 0);
    }

    #[test]
    fn a_shoulder_is_the_same_piece_of_glass() {
        let m = maps(560, 260, 1.0, 34.0, Some(10.0));
        let lit = |x: u32, y: u32| m.light[((y * 560 + x) * 4 + 3) as usize];
        // Just inside the right wall, and just inside the hollow above it.
        let (wall, hollow) = (lit(548, 14), lit(550, 3));
        assert!(wall > 20 && hollow > 20, "{wall} {hollow}");
        // No seam where one becomes the other.
        for y in 7..30 {
            assert!(lit(545, y).abs_diff(lit(545, y - 1)) < 12, "row {y}");
            let (a, b) = (at(&m.bend, 560, 545, y), at(&m.bend, 560, 545, y - 1));
            assert!((a.0 - b.0).abs() < 14 && (a.1 - b.1).abs() < 14, "row {y}: {a:?} {b:?}");
        }
        // Nothing from above the screen.
        for y in 0..12 {
            for x in 0..560 {
                let up = at(&m.bend, 560, x, y).1 as f32 * REACH * (1.0 + SPLIT) / 127.5;
                assert!(y as f32 + up >= -1.0, "{x},{y}: {up}");
            }
        }
    }

    #[test]
    fn nothing_is_taken_from_outside_the_body() {
        let (w, h) = (130u32, 32u32);
        let m = maps(w, h, 1.0, 16.0, None).bend;
        for y in 0..h {
            for x in 0..w {
                let (dx, dy) = at(&m, w, x, y);
                let far = REACH * (1.0 + SPLIT) / 127.5;
                let (sx, sy) = (x as f32 + dx as f32 * far, y as f32 + dy as f32 * far);
                assert!((-1.0..=w as f32 + 1.0).contains(&sx) && (-1.0..=h as f32 + 1.0).contains(&sy), "{x},{y}: {sx},{sy}");
            }
        }
    }

    #[test]
    fn a_bead_bends_and_shines_inside_its_own_edge_only() {
        let plain = maps(400, 46, 1.0, 23.0, None);
        let mut m = plain.clone();
        let r = RectF::new(150.0, 5.0, 36.0, 36.0);
        m.lay(400, 46, 1.0, &[Bead { rect: r, radius: 18.0 }]);
        assert_ne!(m, plain);
        for (y, x) in (0..46u32).flat_map(|y| (0..400u32).map(move |x| (y, x))) {
            let p = ((y * 400 + x) * 4) as usize;
            if !r.inset(-1.5).contains(x as f32, y as f32) {
                assert_eq!(m.light[p..p + 4], plain.light[p..p + 4], "{x},{y}");
                assert_eq!(m.bend[p..p + 4], plain.bend[p..p + 4], "{x},{y}");
            }
            assert!(m.light[p] <= m.light[p + 3], "never brighter than its opacity");
        }
        // Its left rim looks to the right, its right one to the left.
        assert!(at(&m.bend, 400, 152, 23).0 > 10 && at(&m.bend, 400, 183, 23).0 < -10);
    }

    #[test]
    fn used_memory_gives_the_same_maps() {
        let mut m = maps(580, 260, 1.5, 36.0, Some(10.0));
        for (w, h, shoulder) in [(400, 90, None), (840, 390, None), (580, 260, Some(10.0))] {
            m.make(w, h, 1.5, 36.0, shoulder);
            assert_eq!(m, maps(w, h, 1.5, 36.0, shoulder));
        }
    }

    #[test]
    fn the_light_is_brightest_above_and_lies_inside_a_dark_edge() {
        let (top, _) = light(1.4, 0.0, -1.0);
        let (bottom, _) = light(1.4, 0.0, 1.0);
        let (side, _) = light(1.4, 1.0, 0.0);
        assert!(top > bottom && bottom > side, "{top} {bottom} {side}");
        let (white, black) = light(0.1, 0.0, -1.0);
        assert!(black > 0.15 && white < 0.05);
        assert!(light(8.0, 0.0, -1.0).0 < 0.01);
    }

    #[test]
    fn colours_are_never_brighter_than_their_opacity() {
        let m = maps(200, 60, 1.5, 20.0, None);
        assert!(m.light.as_chunks::<4>().0.iter().all(|p| p[0] <= p[3]));
        let mid = (30 * 200 + 100) * 4;
        assert_eq!((m.soft[mid + 3], m.light[mid + 3]), (255, 0));
        assert!(m.soft[(30 * 200 + 1) * 4 + 3] < 10);
    }

    #[test]
    fn a_bead_is_the_same_wherever_it_lies_and_never_leaves_the_body() {
        let bead = |x: f32| Bead { rect: RectF::new(x, 6.0, 40.0, 40.0), radius: 20.0 };
        let shown = |x: f32| {
            let mut m = maps(400, 52, 1.0, 18.0, None);
            m.lay(400, 52, 1.0, &[bead(x)]);
            m
        };
        let (one, two) = (shown(100.0), shown(201.0));
        let spot = |m: &Maps, x: u32, y: u32| {
            let p = ((y * 400 + x) * 4) as usize;
            (m.bend[p..p + 4].to_vec(), m.soft[p], m.light[p + 3])
        };
        for (x, y) in [(101, 26), (120, 7), (120, 26), (110, 12), (138, 30)] {
            assert_eq!(spot(&one, x, y), spot(&two, x + 101, y), "{x} {y}");
        }
        // Its rim bends inwards, its middle does nothing.
        assert!(at(&one.bend, 400, 101, 26).0 > at(&one.bend, 400, 120, 26).0 + 20);
        let plain = maps(400, 52, 1.0, 18.0, None);
        assert_eq!(spot(&one, 120, 26), spot(&plain, 120, 26));
        // Half of it outside: the rest is there, nothing else happens.
        let edge = shown(-20.0);
        assert_eq!(edge.bend.len(), plain.bend.len());
        assert_ne!(edge, plain);
        assert_eq!(shown(-90.0), plain);
        assert_eq!(shown(600.0), plain);
    }
}
