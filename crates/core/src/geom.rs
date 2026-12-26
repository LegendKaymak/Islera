//! Rectangles, and where an island sits on a screen.

use serde::{Deserialize, Serialize};

/// Device-independent units, as floats.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl RectF {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w / 2.0
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h / 2.0
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    /// Smaller by `d` on every side (never below zero).
    pub fn touches(&self, o: &Self) -> bool {
        self.x < o.right() && o.x < self.right() && self.y < o.bottom() && o.y < self.bottom()
    }
    /// The smallest that holds both.
    pub fn union(&self, o: &Self) -> Self {
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        Self { x, y, w: self.right().max(o.right()) - x, h: self.bottom().max(o.bottom()) - y }
    }
    pub fn inset(&self, d: f32) -> Self {
        Self { x: self.x + d, y: self.y + d, w: (self.w - 2.0 * d).max(0.0), h: (self.h - 2.0 * d).max(0.0) }
    }
    pub fn offset(&self, dx: f32, dy: f32) -> Self {
        Self { x: self.x + dx, y: self.y + dy, ..*self }
    }
    /// A rectangle of `w` x `h` in the middle of this one.
    pub fn centered(&self, w: f32, h: f32) -> Self {
        Self { x: self.cx() - w / 2.0, y: self.cy() - h / 2.0, w, h }
    }
}

/// Physical screen pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RectI {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl RectI {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }
    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
}

/// The places an island can live.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Anchor {
    #[default]
    TopCenter,
    TopLeft,
    TopRight,
    BottomCenter,
    LeftEdge,
    RightEdge,
}

impl Anchor {
    pub const ALL: [Anchor; 6] = [Anchor::TopCenter, Anchor::TopLeft, Anchor::TopRight, Anchor::BottomCenter, Anchor::LeftEdge, Anchor::RightEdge];

    /// Where a body of `w` x `h` lies inside an area of `aw` x `ah`, `gap`
    /// away from the edge it belongs to.
    pub fn place(self, aw: f32, ah: f32, w: f32, h: f32, gap: f32) -> RectF {
        let (mid_x, mid_y) = ((aw - w) / 2.0, (ah - h) / 2.0);
        let (x, y) = match self {
            Anchor::TopCenter => (mid_x, gap),
            Anchor::TopLeft => (gap, gap),
            Anchor::TopRight => (aw - w - gap, gap),
            Anchor::BottomCenter => (mid_x, ah - h - gap),
            Anchor::LeftEdge => (gap, mid_y),
            Anchor::RightEdge => (aw - w - gap, mid_y),
        };
        RectF { x, y, w, h }
    }

    /// The place nearest to a point given as fractions of the screen, for
    /// dropping a dragged island.
    pub fn nearest(fx: f32, fy: f32) -> Anchor {
        let at = |a: Anchor| match a {
            Anchor::TopCenter => (0.5, 0.0),
            Anchor::TopLeft => (0.0, 0.0),
            Anchor::TopRight => (1.0, 0.0),
            Anchor::BottomCenter => (0.5, 1.0),
            Anchor::LeftEdge => (0.0, 0.5),
            Anchor::RightEdge => (1.0, 0.5),
        };
        let far = |a: &Anchor| {
            let (x, y) = at(*a);
            (x - fx).powi(2) + (y - fy).powi(2)
        };
        Anchor::ALL.into_iter().min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_growing_body_stays_at_its_anchor() {
        for (w, h) in [(100.0, 34.0), (560.0, 270.0)] {
            let r = Anchor::TopCenter.place(1000.0, 600.0, w, h, 8.0);
            assert_eq!((r.cx(), r.y), (500.0, 8.0));
            let r = Anchor::BottomCenter.place(1000.0, 600.0, w, h, 8.0);
            assert_eq!((r.cx(), r.bottom()), (500.0, 592.0));
            let r = Anchor::RightEdge.place(1000.0, 600.0, w, h, 8.0);
            assert_eq!((r.right(), r.cy()), (992.0, 300.0));
        }
    }

    #[test]
    fn a_dropped_island_goes_to_the_nearest_place() {
        assert_eq!(Anchor::nearest(0.45, 0.1), Anchor::TopCenter);
        assert_eq!(Anchor::nearest(0.05, 0.1), Anchor::TopLeft);
        assert_eq!(Anchor::nearest(0.95, 0.55), Anchor::RightEdge);
        assert_eq!(Anchor::nearest(0.5, 0.9), Anchor::BottomCenter);
    }
}
