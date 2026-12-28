//! The windows of an app as cards above its button: a live picture of each,
//! its title and a cross. They come when the pointer rests on the button, go
//! on to the next one at once, and stay while the pointer is on them.
//!
//! The live pictures are the platform's. It puts them behind what is drawn
//! here (as PixelPerch, MIT, found out), so every card leaves a hole for its
//! picture; the hole's corners are round, and so the picture's.

use hdx_animation::{Eases, key};
use hdx_core::config::DockEdge;
use hdx_core::dock::{App, Window};
use hdx_core::theme::{Backdrop, DANGER, Theme};
use hdx_core::{RectF, Rgba};
use hdx_renderer::path::{Path, Shape};
use hdx_renderer::{Icon, Scene, TextStyle};

use crate::dock::DockModel;

/// A picture's box at full size, in units.
const PICTURE: (f32, f32) = (176.0, 99.0);
const TITLE: f32 = 26.0;
/// Inside a card around its picture, between cards, around them all.
const CARD: f32 = 6.0;
const GAP: f32 = 3.0;
const PAD: f32 = 6.0;
/// From the button to them.
const AWAY: f32 = 9.0;
/// Smaller than this part of their size they aren't made: fewer are shown.
const LEAST: f32 = 0.62;
/// How long the pointer rests before they come, and is away before they go.
const REST_MS: u64 = 380;
const LEAVE_MS: u64 = 260;
/// After a click on the button they don't come right back.
const AFTER_CLICK_MS: u64 = 1_200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Card {
    Focus(u64),
    Close(u64),
}

#[derive(Default)]
pub struct Cards {
    /// The app whose windows are shown.
    open: Option<String>,
    /// The app the pointer rests on, and since when.
    wait: Option<(String, u64)>,
    /// When the pointer was last on the button or on them.
    left: u64,
    /// What they show, also while they go.
    windows: Vec<Window>,
    /// The middle of the button along the dock while the pointer is on it.
    /// On the way to the cards the buttons shrink; the cards stay put.
    at: f32,
    on: bool,
    pub room: Option<RectF>,
    /// The pane they lie on, and its outline with the holes in it.
    pub pane: Option<(Shape, Path)>,
    hits: Vec<(RectF, Card)>,
    pub pressed: Option<Card>,
}

/// How large `n` cards are next to each other in `room`, and how many of
/// them fit.
fn fit(n: usize, one: f32, fixed: f32, room: f32) -> (f32, usize) {
    let each = |k: f32| one * k + fixed + GAP;
    let most = (((room + GAP) / each(LEAST)).floor() as usize).max(1);
    let n = n.min(most);
    (((room + GAP) / n as f32 - GAP - fixed).min(one).max(one * LEAST) / one, n)
}

/// `shape` as large as it goes in the middle of `r`.
fn fitted(shape: (f32, f32), r: RectF) -> RectF {
    let k = (r.w / shape.0.max(1.0)).min(r.h / shape.1.max(1.0));
    r.centered(shape.0 * k, shape.1 * k)
}

impl Cards {
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    pub fn shows(&self, app: &str) -> bool {
        self.open.as_deref() == Some(app)
    }

    pub fn hide(&mut self) {
        (self.open, self.wait, self.pressed) = (None, None, None);
    }

    /// A click was made on the button of `app`.
    pub fn clicked(&mut self, app: &App, now: u64) {
        if app.windows.len() < 2 {
            self.open = None;
            self.wait = Some((app.key.clone(), now + AFTER_CLICK_MS));
        }
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<Card> {
        // The cross lies on its card.
        self.hits.iter().rev().find(|(r, _)| r.contains(x, y)).map(|(_, c)| *c)
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        self.is_open() && self.room.is_some_and(|r| r.contains(x, y))
    }

    /// The app they are about.
    pub fn app<'m>(&self, m: &'m DockModel) -> Option<&'m App> {
        let k = self.open.as_deref()?;
        m.apps.iter().find(|a| a.key == k)
    }

    /// The pointer is on the button of `over`, or on none.
    pub fn follow(&mut self, over: Option<&App>, pointer: Option<(f32, f32)>, m: &DockModel) {
        let now = m.now;
        let over = over.filter(|a| !a.windows.is_empty());
        self.on = over.is_some();
        if self.open.is_some() && self.app(m).is_none_or(|a| a.windows.is_empty()) {
            self.open = None;
        }
        match (&self.open, over) {
            (Some(k), Some(a)) => {
                if *k != a.key {
                    self.open = Some(a.key.clone());
                }
                self.left = now;
            }
            (Some(_), None) => {
                // The way from the button to them counts too.
                if pointer.is_some_and(|(x, y)| self.contains(x, y)) || self.pressed.is_some() {
                    self.left = now;
                } else if now >= self.left + LEAVE_MS {
                    self.hide();
                }
            }
            (None, Some(a)) => match &self.wait {
                Some((k, since)) if *k == a.key => {
                    if now >= since + REST_MS {
                        self.open = Some(a.key.clone());
                        self.left = now;
                    }
                }
                _ => self.wait = Some((a.key.clone(), now)),
            },
            (None, None) => self.wait = None,
        }
        if let Some(a) = self.app(m)
            && self.windows != a.windows
        {
            self.windows = a.windows.clone();
        }
    }

    /// How long until something changes here by itself.
    pub fn due(&self, now: u64) -> Option<u64> {
        match (&self.open, &self.wait) {
            (Some(_), _) => (now > self.left).then(|| (self.left + LEAVE_MS).saturating_sub(now).max(1)),
            (None, Some((_, since))) => Some((since + REST_MS).saturating_sub(now).max(1)),
            _ => None,
        }
    }

    /// Draws them for the button at `button`, away from `across`, which is as
    /// far as a button can grow. Says where the pictures go, and how much of
    /// all of it is to be seen.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        s: &mut Scene,
        ease: &Eases,
        m: &DockModel,
        t: &Theme,
        button: Option<RectF>,
        across: f32,
        canvas: (f32, f32),
        edge: DockEdge,
        pointer: Option<(f32, f32)>,
    ) -> (Vec<(u64, RectF)>, f32) {
        self.hits.clear();
        let seen = ease.glow(key("cards"), self.is_open()).clamp(0.0, 1.0);
        if seen <= 0.01 || self.windows.is_empty() {
            (self.room, self.pane) = (None, None);
            return (Vec::new(), 0.0);
        }
        let side = edge != DockEdge::Bottom;
        if let Some(b) = button.filter(|_| self.on) {
            self.at = if side { b.cy() } else { b.cx() };
        }
        // Too many: those used last, in the order they have anyway.
        let long = if side { canvas.1 } else { canvas.0 } - 16.0 - 2.0 * PAD;
        let (one, fixed) = if side { (PICTURE.1, TITLE + CARD) } else { (PICTURE.0, 2.0 * CARD) };
        let (k, n) = fit(self.windows.len(), one, fixed, long);
        let mut list: Vec<&Window> = self.windows.iter().collect();
        if n < list.len() {
            let used = |id: u64| m.recent.iter().position(|r| *r == id).unwrap_or(usize::MAX);
            let mut last: Vec<u64> = list.iter().map(|w| w.id).collect();
            last.sort_by_key(|id| used(*id));
            last.truncate(n);
            list.retain(|w| last.contains(&w.id));
        }
        let pic = (PICTURE.0 * k, PICTURE.1 * k);
        let card = (pic.0 + 2.0 * CARD, TITLE + pic.1 + CARD);
        let all = |one: f32| n as f32 * (one + GAP) - GAP + 2.0 * PAD;
        let size = if side { (card.0 + 2.0 * PAD, all(card.1)) } else { (all(card.0), card.1 + 2.0 * PAD) };
        let along = self.at;
        let from = |middle: f32, long: f32, room: f32| (middle - long / 2.0).clamp(8.0, (room - long - 8.0).max(8.0));
        // It glides from one button to the next.
        let slip = (1.0 - seen) * 8.0;
        let r = match edge {
            DockEdge::Bottom => RectF::new(ease.to(key("cards-at"), from(along, size.0, canvas.0)), across - AWAY - size.1 + slip, size.0, size.1),
            DockEdge::Left => RectF::new(across + AWAY - slip, ease.to(key("cards-at"), from(along, size.1, canvas.1)), size.0, size.1),
            DockEdge::Right => RectF::new(across - AWAY - size.0 + slip, ease.to(key("cards-at"), from(along, size.1, canvas.1)), size.0, size.1),
        };
        self.room = Some(r);

        let liquid = t.backdrop == Backdrop::Liquid;
        let radius = if liquid { 20.0 } else { (t.radius * 0.5).clamp(8.0, 18.0) };
        let round = (radius - PAD).max(5.0);
        let places: Vec<(RectF, RectF)> = (0..n)
            .map(|i| {
                let i = i as f32;
                let c = if side {
                    RectF::new(r.x + PAD, r.y + PAD + i * (card.1 + GAP), card.0, card.1)
                } else {
                    RectF::new(r.x + PAD + i * (card.0 + GAP), r.y + PAD, card.0, card.1)
                };
                (c, RectF::new(c.x + CARD, c.y + TITLE, pic.0, pic.1))
            })
            .collect();
        // Only what is known to have a picture gets a hole for it.
        let holes: Vec<Option<RectF>> = list.iter().zip(&places).map(|(w, (_, p))| m.shapes.get(&w.id).filter(|_| !w.minimized).map(|shape| fitted(*shape, *p))).collect();
        let hole = |r: &RectF| Path::rounded(*r, round.min(8.0), true).0;

        s.push(RectF::new(0.0, 0.0, canvas.0, canvas.1), 0.0, seen);
        s.shadow(r, radius, 14.0, t.shadow);
        let mut pane = Path::rounded(r, radius, false);
        pane.0.extend(holes.iter().flatten().flat_map(hole));
        // Glass is laid under it by the platform; small words need it a
        // little denser than the dock is, as in the menus.
        self.pane = Some((Shape { rect: r, radius, shoulder: None, drop: None }, pane.clone()));
        if liquid {
            s.area(pane, t.tint.alpha(if t.is_light() { 0.34 } else { 0.3 }));
        } else {
            s.area(pane, t.tint.alpha(1.0).mix(t.ink, 0.06));
            s.stroke(r, radius, 1.0, t.ink.fade(0.12));
        }
        let over = |r: &RectF| pointer.is_some_and(|(x, y)| r.contains(x, y));
        let mut pictures = Vec::new();
        for ((w, (c, p)), hole_at) in list.iter().zip(&places).zip(&holes) {
            let heat = ease.glow(key(("card", w.id)), over(c)).clamp(0.0, 1.0);
            if heat > 0.01 {
                let mut bed = Path::rounded(*c, round, false);
                bed.0.extend(hole_at.iter().flat_map(hole));
                s.area(bed, t.ink.fade(0.1 * heat));
            }
            let front = Some(w.id) == m.front && !w.minimized;
            let x = RectF::new(c.right() - 24.0, c.y + 3.0, 20.0, 20.0);
            let title = RectF::new(c.x + CARD + 3.0, c.y, x.x - c.x - CARD - 6.0, TITLE);
            s.text(crate::view::caption(&w.title, title.w, 11.5), title, TextStyle::new(11.5, if front { 700 } else { 500 }), if front { t.ink } else { t.ink.fade(0.82) });
            let hot = ease.glow(key(("card-close", w.id)), over(&x)).clamp(0.0, 1.0);
            if hot > 0.01 {
                s.fill(x, 10.0, DANGER.fade(hot));
            }
            s.icon(Icon::Close, x, 11.0, t.dim().mix(Rgba::WHITE, hot).fade(0.45 + 0.55 * heat.max(hot)));
            if hole_at.is_none() {
                // Put away, or its picture is still coming.
                s.fill(*p, round.min(8.0), t.ink.fade(0.07));
                let sign = p.centered(34.0 * k, 34.0 * k);
                match self.open.as_ref().and_then(|_| self.app(m)).and_then(|a| m.images.get(&a.icon_of)) {
                    Some(l) => s.image(l.id, sign, if l.full { sign.w * 0.22 } else { 0.0 }),
                    None => s.icon(Icon::App, sign, 26.0 * k, t.faint()),
                }
            } else if front {
                s.stroke(hole_at.unwrap_or(*p).inset(-1.5), round.min(8.0) + 1.5, 1.5, t.accent.alpha(0.9));
            }
            if !w.minimized {
                pictures.push((w.id, hole_at.unwrap_or(*p)));
            }
            self.hits.push((*c, Card::Focus(w.id)));
            self.hits.push((x.inset(-2.0), Card::Close(w.id)));
        }
        s.pop();
        if !self.is_open() {
            // On their way out they take no clicks.
            self.hits.clear();
        }
        (pictures, seen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_windows_get_smaller_cards_and_then_fewer() {
        let (k, n) = fit(2, 176.0, 12.0, 670.0);
        assert_eq!((k, n), (1.0, 2));
        let (k, n) = fit(5, 176.0, 12.0, 670.0);
        assert!(n == 5 && (LEAST..1.0).contains(&k), "{k}");
        let (k, n) = fit(30, 176.0, 12.0, 670.0);
        assert!(n >= 5 && k >= LEAST - 1e-4);
        assert!(n as f32 * (176.0 * k + 12.0 + GAP) - GAP <= 670.5);
    }

    #[test]
    fn a_picture_keeps_its_shape() {
        let r = RectF::new(10.0, 20.0, 176.0, 99.0);
        assert_eq!(fitted((1920.0, 1080.0), r), r);
        let tall = fitted((500.0, 1000.0), r);
        assert!((tall.h - 99.0).abs() < 0.01 && (tall.w - 49.5).abs() < 0.01 && (tall.cx() - r.cx()).abs() < 0.01);
    }
}
