//! Material 3 Expressive, drawn with the island's own scene: a loading sign
//! that changes shape as it turns, a wavy line for what is under way, a
//! thick slider with a gap round its handle, and a switch whose thumb grows.
//! Every theme draws with these; the M3 themes add their tonal colours.

use std::f32::consts::{PI, TAU};

use hdx_core::theme::Backdrop;
use hdx_core::{RectF, Rgba};
use hdx_renderer::path::wave;
use hdx_renderer::{Icon, Path, Scene};

use super::{Look, lerp, smooth};

/// The shapes the loading sign passes through: lobes and how deep they are.
/// A soft burst, a four-leaf clover, a pentagon, a pill, a sun, a cookie.
const SHAPES: [(f32, f32); 6] = [(10.0, 0.07), (4.0, 0.16), (5.0, 0.1), (2.0, 0.17), (8.0, 0.08), (6.0, 0.11)];
/// How long each shape is held and changed, in milliseconds.
const SHAPE_MS: u64 = 650;

/// The outline of the loading sign at `ms`, round `(cx, cy)`.
pub fn shape_at(cx: f32, cy: f32, r: f32, ms: u64) -> Path {
    // Twelve steps complete three quarter-turn cycles and two shape cycles.
    let ms = ms % (12 * SHAPE_MS);
    let step = (ms / SHAPE_MS) as usize;
    let k = (ms % SHAPE_MS) as f32 / SHAPE_MS as f32;
    // It rests on each shape a little, then springs to the next.
    let k = ease_spring(((k - 0.35) / 0.65).clamp(0.0, 1.0));
    let (n1, a1) = SHAPES[step % SHAPES.len()];
    let (n2, a2) = SHAPES[(step + 1) % SHAPES.len()];
    // A quarter turn per shape, and a steady turn under it.
    let turn = (step as f32 + k) * PI / 2.0 + TAU * ms as f32 / (12 * SHAPE_MS) as f32;
    let points: Vec<(f32, f32)> = (0..=72)
        .map(|i| {
            let th = i as f32 / 72.0 * TAU;
            let w = 1.0 + (1.0 - k) * a1 * (n1 * th).cos() + k * a2 * (n2 * th).cos();
            let rr = r * w / (1.0 + lerp(a1, a2, k));
            (cx + rr * (th + turn).cos(), cy + rr * (th + turn).sin())
        })
        .collect();
    Path::line(&points)
}

/// The first `part` of a circle from its top, as a wave `high` that goes
/// round. Whole waves fit into it, so a full one has no seam.
fn round_wave(cx: f32, cy: f32, r: f32, part: f32, high: f32, phase: f32) -> Path {
    if high <= 0.01 {
        return super::arc(cx, cy, r, 0.0, part);
    }
    let waves = (TAU * r / 34.0).round().max(6.0);
    let n = (waves * 12.0 * part).ceil().max(2.0) as usize;
    // It lies flat at its ends, unless it goes all the way round.
    let flat = 0.7 / waves;
    let points: Vec<(f32, f32)> = (0..=n)
        .map(|i| {
            let at = part * i as f32 / n as f32;
            let k = if part >= 1.0 { 1.0 } else { smooth(at.min(part - at) / flat.min(part / 2.0).max(1e-4)) };
            let r = r + high * k * (TAU * (at * waves - phase)).sin();
            let (y, x) = (at * TAU).sin_cos();
            (cx + y * r, cy - x * r)
        })
        .collect();
    Path::line(&points)
}

/// Past the end and back, as a spring lets go.
fn ease_spring(k: f32) -> f32 {
    if k <= 0.0 {
        return 0.0;
    }
    if k >= 1.0 {
        return 1.0;
    }
    1.0 - (-6.0 * k).exp() * (k * 9.0).cos()
}

impl Look<'_> {
    /// The part still to come: the scheme's container for its own accent, a
    /// pale form of any other colour (a cover's, say), so the two match.
    fn rest(&self, color: Rgba) -> Rgba {
        // Glass shows what is behind it in what is still empty, too.
        if self.t.backdrop == Backdrop::Liquid {
            return self.t.ink.fade(0.2);
        }
        if color == self.t.accent { self.t.container } else { self.t.tint.alpha(1.0).mix(color, 0.3) }
    }

    /// Something is under way and how long it will take isn't known.
    pub(super) fn loading(&self, cx: f32, cy: f32, r: f32, color: Rgba, s: &mut Scene) {
        s.circle(cx, cy, r * 1.28, self.t.container);
        s.area(shape_at(cx, cy, r, self.model.now), color);
    }

    /// How far something has come, as Material 3's wavy line: a wave for
    /// what is done, a gap, the flat rest and a dot where it ends.
    pub(super) fn wavy(&self, r: RectF, part: f32, color: Rgba, moving: f32, s: &mut Scene) {
        let part = part.clamp(0.0, 1.0);
        let thick = r.h.clamp(3.0, 5.0);
        let y = r.cy();
        let (x0, x1) = (r.x + thick / 2.0, r.right() - thick / 2.0);
        let at = x0 + (x1 - x0) * part;
        let gap = if part == 0.0 { 0.0 } else { thick + 2.0 };
        if at > x0 + 0.5 {
            let high = lerp(0.0, thick * 0.27, moving.clamp(0.0, 1.0));
            s.path(wave(x0, at, y, high, 42.0, self.wave), thick, color);
        }
        if at + gap < x1 {
            s.path(Path::line(&[(at + gap, y), (x1, y)]), thick, self.rest(color));
            s.circle(x1, y, thick / 2.0, color);
        }
    }

    /// How far something has come, as a ring from its top: a wave for what is
    /// done, as high as it is `moving`, a gap at both of its ends, and the rest.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn ring(&self, cx: f32, cy: f32, r: f32, thick: f32, part: f32, color: Rgba, moving: f32, s: &mut Scene) {
        let part = part.clamp(0.0, 1.0);
        let rest = if color == self.t.accent { self.rest(color) } else { self.t.ink.fade(0.13) };
        // Round ends, and as much room between them as the lines have.
        let gap = (thick + thick.min(4.0)) / (TAU * r);
        if part < 1.0 {
            let (from, to) = if part > 0.0 { (part + gap, 1.0 - gap) } else { (0.0, 1.0) };
            if to > from {
                s.path(super::arc(cx, cy, r, from, to), thick, rest);
            }
        }
        if part > 0.0 {
            s.path(round_wave(cx, cy, r, part, thick * 0.3 * moving.clamp(0.0, 1.0), self.wave), thick, color);
        }
    }

    /// Material 3's slider: a thick track, the filled part and the rest kept
    /// apart by a gap round a tall thin handle.
    pub(super) fn thick_slider(&self, r: RectF, part: f32, color: Rgba, heat: f32, s: &mut Scene) {
        let part = part.clamp(0.0, 1.0);
        let h = lerp(12.0, 14.0, heat);
        let y = r.cy() - h / 2.0;
        let at = r.x + r.w * part;
        let gap = 4.0;
        let round = h / 2.0;
        if at - gap > r.x + 1.0 {
            s.fill(RectF::new(r.x, y, at - gap - r.x, h), round.min((at - gap - r.x) / 2.0), color);
        }
        if at + gap < r.right() - 1.0 {
            let w = r.right() - at - gap;
            s.fill(RectF::new(at + gap, y, w, h), round.min(w / 2.0), self.rest(color));
            s.circle(r.right() - h / 2.0, r.cy(), 2.0, color.fade(0.9));
        }
        let handle = lerp(3.0, 2.0, heat);
        s.fill(RectF::new(at - handle, r.cy() - 13.0, handle * 2.0, 26.0), handle, color);
    }

    /// Material 3's switch: the thumb is small while off, grows when on and
    /// carries a tick.
    pub(super) fn switch(&self, b: RectF, k: f32, s: &mut Scene) {
        let t = self.t;
        let track = t.container.mix(t.accent, k);
        s.fill(b, b.h / 2.0, if k < 0.5 { t.ink.fade(0.14).mix(track, k * 2.0) } else { track });
        if k < 0.5 {
            s.stroke(b, b.h / 2.0, 1.6, t.ink.fade(0.5 * (1.0 - k * 2.0)));
        }
        let d = lerp(b.h * 0.5, b.h - 6.0, k);
        let cx = lerp(b.x + b.h / 2.0, b.right() - b.h / 2.0, k);
        let thumb = t.ink.fade(0.6).mix(t.on_accent(), k);
        s.circle(cx, b.cy(), d / 2.0, thumb);
        if k > 0.5 {
            s.icon_drawn(Icon::Check, RectF::new(cx - d / 2.0, b.cy() - d / 2.0, d, d), d * 0.72, t.accent, smooth(k * 2.0 - 1.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hdx_renderer::path::Seg;

    fn bounds(p: &Path) -> RectF {
        let pts: Vec<(f32, f32)> =
            p.0.iter()
                .filter_map(|s| match s {
                    Seg::Move(p) | Seg::Line(p) => Some(*p),
                    _ => None,
                })
                .collect();
        let (x0, x1) = pts.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.0), b.max(p.0)));
        let (y0, y1) = pts.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
        RectF::new(x0, y0, x1 - x0, y1 - y0)
    }

    #[test]
    fn a_wave_round_a_circle_has_no_seam_and_lies_flat_at_its_ends() {
        let ends = |p: &Path| {
            let at = |s: &Seg| if let Seg::Move(p) | Seg::Line(p) = s { *p } else { panic!() };
            (at(&p.0[0]), at(p.0.last().unwrap()))
        };
        let far = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).hypot(a.1 - b.1);
        for phase in [0.0, 0.3, 0.8] {
            let (a, b) = ends(&round_wave(50.0, 50.0, 40.0, 1.0, 1.5, phase));
            assert!(far(a, b) < 0.01, "{phase}");
            let (a, b) = ends(&round_wave(50.0, 50.0, 40.0, 0.25, 1.5, phase));
            assert!(far(a, (50.0, 10.0)) < 0.01 && far(b, (90.0, 50.0)) < 0.01, "{a:?} {b:?}");
        }
        assert_eq!(round_wave(50.0, 50.0, 40.0, 1.0, 1.5, 0.0), round_wave(50.0, 50.0, 40.0, 1.0, 1.5, 0.0));
        let all = bounds(&round_wave(50.0, 50.0, 40.0, 1.0, 1.5, 0.4));
        assert!(all.x > 8.0 && all.right() < 92.0);
    }

    #[test]
    fn the_loading_sign_stays_in_its_circle_and_changes_shape() {
        assert_eq!(shape_at(0.0, 0.0, 20.0, 0), shape_at(0.0, 0.0, 20.0, SHAPE_MS * 12));
        let a = bounds(&shape_at(50.0, 50.0, 20.0, 0));
        assert!(a.x >= 29.0 && a.right() <= 71.0 && a.y >= 29.0 && a.bottom() <= 71.0, "{a:?}");
        let later = bounds(&shape_at(50.0, 50.0, 20.0, SHAPE_MS * 2));
        assert_ne!(a, later);
        assert!(ease_spring(0.5) > 1.0 || ease_spring(0.3) > 1.0, "it overshoots like a spring");
        assert_eq!(ease_spring(1.0), 1.0);
    }
}
