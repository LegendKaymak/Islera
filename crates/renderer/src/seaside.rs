//! The desktop that stands in for the user's own wherever one is shown: a
//! small island in the evening sea. Flat shapes only, so it costs little and
//! is sharp at any size.

use std::sync::LazyLock;

use hdx_core::{RectF, Rgba};

use crate::path::Path;
use crate::scene::{Paint, Scene};

/// The picture's own units. What counts lies around its middle, so a narrow
/// piece of it still has the island and the sun.
const WIDE: f32 = 1600.0;
const HIGH: f32 = 900.0;
/// Where the sea meets the sky.
const LINE: f32 = 560.0;
const SUN: (f32, f32) = (1010.0, 486.0);

static CLOUDS: LazyLock<Path> = LazyLock::new(|| {
    Path::parse(
        "M 60 372 C 180 352 300 366 372 350 C 452 332 560 340 640 358 C 560 372 420 376 330 384 C 230 392 130 390 60 372 Z \
         M 1120 300 C 1230 280 1330 292 1420 276 C 1500 262 1580 270 1640 282 C 1560 300 1470 306 1380 314 C 1290 322 1190 318 1120 300 Z \
         M 700 438 C 800 428 900 434 980 426 C 920 444 800 450 700 438 Z",
    )
});
static COAST: LazyLock<Path> = LazyLock::new(|| {
    Path::parse(
        "M -40 561 L -40 498 C 60 470 130 486 210 468 C 300 448 350 492 430 508 C 500 522 540 548 620 561 Z \
         M 1180 561 C 1260 540 1330 536 1400 512 C 1470 488 1560 500 1640 478 L 1640 561 Z",
    )
});
/// The rock, the stone pines on it and the small house.
static ISLAND: LazyLock<Path> = LazyLock::new(|| {
    Path::parse(
        "M 520 586 C 548 560 566 566 590 540 C 612 516 640 520 664 500 C 700 470 748 478 782 492 C 816 506 830 530 862 540 C 896 550 906 572 940 586 Z \
         M 690 500 L 696 424 L 704 424 L 708 500 Z \
         M 742 500 L 750 396 L 760 396 L 762 500 Z \
         M 640 520 L 643 462 L 650 462 L 654 520 Z \
         M 622 424 C 640 396 672 388 700 392 C 732 396 752 408 764 426 C 740 436 720 430 700 434 C 672 440 646 436 622 424 Z \
         M 690 398 C 706 366 738 356 768 362 C 800 368 820 382 830 402 C 806 412 782 404 758 408 C 734 412 710 410 690 398 Z \
         M 604 466 C 614 446 636 440 656 444 C 674 448 684 456 690 468 C 674 476 660 470 646 474 C 630 478 614 474 604 466 Z \
         M 800 512 L 800 486 L 818 472 L 836 486 L 836 520 Z",
    )
});
static SHADOW: LazyLock<Path> = LazyLock::new(|| {
    Path::parse(
        "M 520 586 L 940 586 C 900 600 916 612 872 618 C 840 624 858 640 812 646 C 770 652 790 672 744 676 C 700 680 716 660 676 654 \
         C 640 648 652 632 612 624 C 576 616 590 600 520 586 Z",
    )
});
/// The near shore one looks from.
static SHORE: LazyLock<Path> = LazyLock::new(|| {
    Path::parse(
        "M -40 940 L -40 792 C 60 770 150 800 250 796 C 380 790 430 836 560 842 C 720 850 800 874 930 868 C 1080 860 1160 818 1290 806 \
         C 1400 796 1500 756 1640 764 L 1640 940 Z",
    )
});

/// How the picture lies on the screen: `k` units to one of its own, its
/// corner at (`x`, `y`).
#[derive(Clone, Copy)]
struct Lie {
    k: f32,
    x: f32,
    y: f32,
}

impl Lie {
    /// Large enough to cover `r`; the horizon lies a little below the middle.
    fn on(r: RectF) -> Lie {
        let k = (r.w / WIDE).max(r.h / HIGH);
        let spare = 1.0 - r.w / (WIDE * k);
        let x = r.cx() - WIDE / 2.0 * k + (WIDE / 2.0 - 850.0) * k * spare;
        Lie { k, x, y: (r.y + r.h * 0.66 - LINE * k).clamp(r.bottom() - HIGH * k, r.y) }
    }

    fn at(self, x: f32, y: f32) -> (f32, f32) {
        (self.x + x * self.k, self.y + y * self.k)
    }

    fn band(self, r: RectF, top: f32, low: f32) -> RectF {
        RectF::new(r.x, self.y + top * self.k, r.w, (low - top) * self.k)
    }

    fn down(self, top: f32, low: f32, a: u32, b: u32) -> Paint {
        Paint::Linear { from: self.at(0.0, top), to: self.at(0.0, low), a: Rgba::rgb(a), b: Rgba::rgb(b) }
    }
}

impl Scene {
    /// The evening sea, filling `r`.
    pub fn seaside(&mut self, r: RectF, radius: f32) {
        self.seaside_lying(r, radius, Lie::on(r));
    }

    /// The same with the island far to the right, which leaves the left side
    /// calm enough for words.
    pub fn seaside_aside(&mut self, r: RectF, radius: f32) {
        let k = (r.w * 1.84 / WIDE).max(r.h / HIGH);
        self.seaside_lying(r, radius, Lie { k, x: r.x, y: (r.y + r.h * 0.8 - LINE * k).clamp(r.bottom() - HIGH * k, r.y) });
    }

    fn seaside_lying(&mut self, r: RectF, radius: f32, l: Lie) {
        let Lie { k, x, y } = l;
        let put = |s: &mut Scene, p: &Path, c: Rgba| s.area(p.placed(k, x, y), c);
        self.push(r, radius, 1.0);
        self.sky(r, l);
        put(self, &CLOUDS, Rgba::rgb(0xD79A86).alpha(0.42));
        let (sx, sy) = l.at(SUN.0, SUN.1);
        self.circle(sx, sy, 46.0 * k, Rgba::rgb(0xFFF0CF));
        put(self, &COAST, Rgba::rgb(0x8A7C86));
        self.fill(l.band(r, LINE, HIGH), 0.0, l.down(LINE, 800.0, 0xB98C7C, 0x12344A));
        // The sun on the water, broken by the waves.
        for (i, (dx, wide)) in [(0.0, 74.0), (6.0, 58.0), (-9.0, 66.0), (4.0, 44.0), (-5.0, 52.0), (10.0, 34.0), (-4.0, 38.0), (3.0, 22.0)].into_iter().enumerate() {
            let far = i as f32;
            let (cx, cy) = l.at(SUN.0 + dx, LINE + 10.0 + far * (13.0 + far * 1.9));
            let (w, h) = (wide * 2.0 * k, (4.0 + far * 0.8) * k);
            self.fill(RectF::new(cx - w / 2.0, cy, w, h), h / 2.0, Rgba::rgb(0xFFE2B0).alpha(0.86 - far * 0.085));
        }
        put(self, &SHADOW, Rgba::rgb(0x1A3546).alpha(0.62));
        put(self, &ISLAND, Rgba::rgb(0x17303F));
        let (wx, wy) = l.at(812.0, 494.0);
        self.fill(RectF::new(wx, wy, 10.0 * k, 12.0 * k), 0.0, Rgba::rgb(0xFFD58C));
        put(self, &SHORE, Rgba::rgb(0x0C2230));
        self.pop();
    }

    fn sky(&mut self, r: RectF, l: Lie) {
        self.fill(r, 0.0, Rgba::rgb(0x1B3D5C));
        self.fill(l.band(r, 0.0, 300.0), 0.0, l.down(0.0, 300.0, 0x1B3D5C, 0x6F7C8C));
        self.fill(l.band(r, 299.0, LINE), 0.0, l.down(299.0, LINE, 0x6F7C8C, 0xF4B477));
        self.fill(l.band(r, 0.0, LINE), 0.0, Paint::Glow { at: l.at(SUN.0, SUN.1), r: 430.0 * l.k, color: Rgba::rgb(0xFFD08A).alpha(0.62) });
    }

    /// What frosted glass over `seaside(r)` shows within `pane`: its colours
    /// without an edge, as nothing is blurred in a preview.
    pub fn seaside_frosted(&mut self, r: RectF, pane: RectF, radius: f32) {
        let l = Lie::on(r);
        self.push(r, 0.0, 1.0);
        self.push(pane, radius, 1.0);
        self.sky(pane, l);
        let (from, to) = (LINE - 110.0, LINE + 90.0);
        self.fill(l.band(pane, from, to), 0.0, l.down(from, to, 0xC99B7E, 0x8C7476));
        self.fill(l.band(pane, to, HIGH), 0.0, l.down(to, 800.0, 0x8C7476, 0x12344A));
        for (x, y, wide, much) in [(735.0, 470.0, 260.0, 0.66), (700.0, 590.0, 300.0, 0.60)] {
            self.fill(pane, 0.0, Paint::Glow { at: l.at(x, y), r: wide * l.k, color: Rgba::rgb(0x17303F).alpha(much) });
        }
        self.fill(pane, 0.0, Paint::Glow { at: l.at(SUN.0, SUN.1), r: 210.0 * l.k, color: Rgba::rgb(0xFFE0AE).alpha(0.7) });
        self.pop();
        self.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Cmd;

    #[test]
    fn it_covers_any_rectangle() {
        for (w, h) in [(630.0, 180.0), (116.0, 62.0), (250.0, 280.0), (1600.0, 900.0), (900.0, 1600.0)] {
            let (mut s, r) = (Scene::default(), RectF::new(20.0, 30.0, w, h));
            s.seaside(r, 12.0);
            assert!(matches!(s.cmds.first(), Some(Cmd::Push { rect, .. }) if *rect == r) && s.cmds.last() == Some(&Cmd::Pop));
            // The sea goes down to the rectangle's foot, the sky up to its top.
            let (mut top, mut low) = (f32::INFINITY, f32::NEG_INFINITY);
            for c in &s.cmds[2..] {
                if let Cmd::Fill { rect, .. } = c {
                    (top, low) = (top.min(rect.y), low.max(rect.bottom()));
                }
            }
            assert!(top <= r.y + 0.5 && low >= r.bottom() - 0.5, "{w}x{h}: {top} to {low}");
        }
    }
}
