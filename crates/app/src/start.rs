//! The Start menu's window: made when it is first asked for, kept hidden
//! afterwards. What it does and how it looks is `hdx_island::start`.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use hdx_core::config::{Config, DockEdge};
use hdx_core::i18n::Tr;
use hdx_core::theme::{Backdrop, Found, Theme};
use hdx_core::{RectF, RectI};
use hdx_island::{Answer, Key, Start, StartEffect, StartModel};
use hdx_platform_windows::beat::Beat;
use hdx_platform_windows::desktop::Display;
use hdx_platform_windows::graphics::{Canvas, Glass, Graphics, How};
use hdx_platform_windows::liquid::{self, Liquid};
use hdx_platform_windows::log::Work;
use hdx_platform_windows::window::{self, Event, IslandWindows};
use hdx_platform_windows::{Handle, Post, Result, icons, log};
use hdx_renderer::path::Shape;
use hdx_renderer::{Images, Picture, Scene};

/// Between two looks at the screen behind it.
const LIQUID_MS: u64 = 50;
/// The icons' side in pixels: for 40 units at 200 %, and a little more.
pub const ICON_PX: u32 = 96;
/// Between the dock and the menu, in units.
const GAP: f32 = 10.0;

pub struct StartPart {
    canvas: Canvas,
    liquid: Liquid,
    start: Start,
    pub model: StartModel,
    drawn: Option<(Scene, (i32, i32))>,
    last: Instant,
    moving: bool,
    at: RectI,
    scale: f32,
    /// All of the screen it is on.
    screen: RectI,
    /// 0 gone to 1 there.
    reveal: f32,
    on: bool,
    asked: HashSet<String>,
    /// The pictures that are its own; the others are the dock's.
    own: HashSet<u64>,
    sampling: hdx_core::sampling::Sampling,
    seen: Found,
    /// Had the keyboard before.
    before: Option<Handle>,
    /// Last, so that the canvas goes before its windows.
    windows: IslandWindows,
}

impl StartPart {
    pub fn new(graphics: &Graphics) -> Result<Self> {
        let windows = IslandWindows::start()?;
        let canvas = Canvas::new(graphics, windows.seen, (1, 1), Work::Start)?;
        Ok(Self {
            canvas,
            liquid: Liquid::default(),
            start: Start::default(),
            model: StartModel::default(),
            drawn: None,
            last: Instant::now(),
            moving: false,
            at: RectI::default(),
            scale: 1.0,
            screen: RectI::default(),
            reveal: 0.0,
            on: false,
            asked: HashSet::new(),
            own: HashSet::new(),
            sampling: Default::default(),
            seen: Found::default(),
            before: None,
            windows,
        })
    }

    pub fn owns(&self, h: Handle) -> bool {
        h == self.windows.felt || h == self.windows.seen
    }

    pub fn is_open(&self) -> bool {
        self.on
    }

    /// Closed for a while: its picture and what lay behind it are let go of.
    pub fn rest(&mut self, g: &Graphics) -> Result<()> {
        self.drawn = None;
        self.liquid = Liquid::default();
        self.canvas.resize(g, (1, 1)).map(|_| ())
    }

    pub fn bright(&self) -> bool {
        self.seen.bright
    }

    pub fn query(&self) -> &str {
        self.start.query()
    }

    pub fn has_keyboard(&self) -> bool {
        self.windows.has_keyboard()
    }

    /// What is listed there on the screen, for its menu, with its picture.
    pub fn item_at(&self, x: i32, y: i32) -> Option<(Answer, Option<hdx_island::Logo>)> {
        let (u, v) = self.units(x, y);
        let a = self.start.item_at(u, v, &self.model)?;
        let logo = self.model.images.get(&a.target).copied();
        Some((a, logo))
    }

    /// Keeps it out of the pictures liquid glass takes of the screen.
    pub fn bend(&mut self, on: bool) -> bool {
        if !on {
            self.liquid = Liquid::default();
            self.sampling = Default::default();
            self.seen.bright = false;
            self.drawn = None;
        }
        liquid::hide_from_capture(self.windows.seen, on, "start")
    }

    /// Opens next to the dock, whose body is `dock` on the screen.
    pub fn open(&mut self, dock: RectI, edge: DockEdge, display: Display) {
        self.start.open(edge);
        self.on = true;
        self.moving = true;
        self.drawn = None;
        let (w, h) = Start::canvas();
        let room = (w - hdx_island::START_BODY.0) / 2.0;
        let s = display.rect;
        let high = if edge == DockEdge::Bottom { (dock.top - s.top).max(1) } else { s.height() };
        let k = display.scale.min(s.width() as f32 / w).min(high as f32 / h).max(display.scale * 0.6);
        self.scale = k;
        self.screen = s;
        let px = |v: f32| (v * k).round() as i32;
        let (cw, ch) = (px(w), px(h));
        let (left, top) = match edge {
            DockEdge::Bottom => ((dock.left + dock.right - cw) / 2, dock.top - px(GAP) - ch + px(room)),
            DockEdge::Left => (dock.right + px(GAP) - px(room), (dock.top + dock.bottom - ch) / 2),
            DockEdge::Right => (dock.left - px(GAP) - cw + px(room), (dock.top + dock.bottom - ch) / 2),
        };
        // On the screen, whatever the dock's place.
        let left = left.clamp(s.left - px(room), (s.right - cw + px(room)).max(s.left - px(room)));
        let top = top.max(s.top - px(room));
        self.at = RectI { left, top, right: left + cw, bottom: top + ch };
        let body = RectI { left: left + px(room), top: top + px(room), right: left + cw - px(room), bottom: top + ch - px(room) };
        self.windows.opacity(0);
        self.reveal = 0.0;
        self.windows.place(self.at, body);
        self.windows.show(true);
        self.before = Some(self.windows.take_keyboard()).filter(|h| *h != self.windows.felt);
    }

    /// Closes; the keyboard goes back unless something else is to have it.
    pub fn close(&mut self, give_back: bool) {
        if !self.on {
            return;
        }
        self.on = false;
        self.moving = true;
        self.start.pointer_left();
        let before = self.before.take();
        if give_back
            && self.windows.has_keyboard()
            && let Some(h) = before
        {
            window::give_keyboard(h);
        }
    }

    fn units(&self, x: i32, y: i32) -> (f32, f32) {
        ((x - self.at.left) as f32 / self.scale, (y - self.at.top) as f32 / self.scale)
    }

    pub fn event(&mut self, e: Event) -> Option<StartEffect> {
        self.moving = true;
        // On its way out nothing is chosen twice, as by a double click.
        if !self.on {
            return None;
        }
        match e {
            Event::Move(x, y) => {
                let (u, v) = self.units(x, y);
                self.start.pointer_moved(u, v);
                window::set_hand(self.start.over_button());
            }
            Event::Leave | Event::Cancel => self.start.pointer_left(),
            Event::Press(x, y) => {
                let (u, v) = self.units(x, y);
                self.start.press(u, v);
            }
            Event::Release(x, y) => {
                let (u, v) = self.units(x, y);
                return self.start.release(u, v, &self.model);
            }
            Event::Wheel(up) => self.start.wheel(up, &self.model),
            Event::Deactivated => self.close(false),
            Event::Close => self.close(true),
            _ => {}
        }
        None
    }

    pub fn key(&mut self, k: Key) -> Option<StartEffect> {
        self.moving = true;
        if !self.on {
            return None;
        }
        self.start.key(k, &self.model)
    }

    pub fn typed(&mut self, text: &str) -> Option<StartEffect> {
        self.moving = true;
        self.start.typed(text)
    }

    pub fn found(&mut self, found: Vec<Answer>) {
        self.model.found = found;
        self.moving = true;
    }

    /// What is pinned to the dock, with the dock's pictures until its own
    /// have come.
    pub fn pinned(&mut self, all: Vec<(Answer, Option<hdx_island::Logo>)>) {
        let own = &self.own;
        self.model.images.retain(|_, l| own.contains(&l.id));
        for (a, l) in &all {
            if let Some(l) = l {
                self.model.images.entry(a.target.clone()).or_insert(*l);
            }
        }
        self.model.pinned = all.into_iter().map(|(a, _)| a).collect();
    }

    /// The programs, and icons for those that have none yet.
    pub fn programs(&mut self, all: Vec<Answer>, post: &Post) {
        if all == self.model.all && !self.asked.is_empty() {
            return;
        }
        let new: Vec<String> = all.iter().map(|a| a.target.clone()).filter(|t| !self.asked.contains(t)).collect();
        self.model.all = all;
        self.moving = true;
        if !new.is_empty() {
            self.asked.extend(new.iter().cloned());
            icons::for_start(post.clone(), new, ICON_PX);
        }
    }

    /// Keeps it, and says what it is known by.
    pub fn picture(&mut self, of: String, p: Picture, images: &mut Images) -> hdx_island::Logo {
        let full = p.fills_its_square();
        let id = images.keep(p);
        self.own.insert(id);
        let l = hdx_island::Logo { id, full };
        if let Some(old) = self.model.images.insert(of, l).filter(|l| self.own.remove(&l.id)) {
            images.remove(old.id);
        }
        self.moving |= self.on;
        l
    }

    /// Lets go of its pictures, before it is dropped.
    pub fn release_images(&mut self, images: &mut Images) {
        self.model.images.clear();
        for id in self.own.drain() {
            images.remove(id);
        }
        self.asked.clear();
    }

    /// Draws a frame when one is due; when the next one is.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, g: &mut Graphics, images: &Images, cfg: &Config, theme: &Theme, tr: Tr, beat: Beat, now: u64) -> Result<Option<Duration>> {
        if !self.on && self.reveal == 0.0 {
            self.windows.show(false);
            self.moving = false;
            return Ok(None);
        }
        let since = self.last.elapsed();
        if self.moving {
            if !beat.due(since) {
                return Ok(Some(Duration::ZERO));
            }
            log::pace(since, beat.frame);
        }
        let dt = if self.moving { beat.step(since).min(0.05) } else { beat.period.as_secs_f32() };
        self.last = Instant::now();
        self.moving = self.start.step(dt, cfg, cfg.motion.enabled);

        let to = f32::from(self.on);
        // There in a tenth of a second, gone a little sooner.
        let step = if cfg.motion.enabled { dt * if self.on { 9.0 } else { 13.0 } } else { 1.0 };
        self.reveal = if self.reveal < to { (self.reveal + step).min(to) } else { (self.reveal - step).max(to) };
        self.moving |= self.reveal != to;

        let f = self.start.frame(&self.model, cfg, theme, tr);
        let k = self.scale;
        let size = (self.at.width(), self.at.height());
        if self.canvas.resize(g, size)? {
            self.drawn = None;
        }
        let shape = Shape { rect: f.body, radius: f.radius, shoulder: None, drop: None };
        let bent = theme.backdrop == Backdrop::Liquid;
        let behind = bent && {
            let b: RectF = shape.bounds();
            let px = |v: f32| (v * k).round() as i32;
            let r = RectI { left: self.at.left + px(b.x), top: self.at.top + px(b.y), right: self.at.left + px(b.x + b.w), bottom: self.at.top + px(b.y + b.h) };
            let changed = self.liquid.follow(&mut self.sampling, r, self.screen, now, LIQUID_MS);
            self.moving |= self.seen.see(self.liquid.light);
            changed
        };
        if behind || self.drawn.as_ref().is_none_or(|(s, z)| *s != f.scene || *z != size) {
            let glass = matches!(theme.backdrop, Backdrop::Blur | Backdrop::Liquid).then_some(Glass {
                shape,
                how: if bent { How::Liquid { soft: theme.soft, fallback: theme.tint } } else { How::Blurred },
                pane: f.pane,
            });
            self.liquid.beads = f.beads;
            self.canvas.draw(g, &f.scene, images, k, glass, &mut self.liquid)?;
            self.drawn = Some((f.scene, size));
        }
        self.windows.opacity((255.0 * self.reveal).round() as u8);
        if !self.on && self.reveal == 0.0 {
            // Gone at once: the part that takes the pointer must not stay.
            self.windows.show(false);
            self.moving = false;
            return Ok(None);
        }
        self.moving |= self.start.restless();
        Ok(if self.moving { Some(Duration::ZERO) } else { bent.then(|| Duration::from_millis(self.sampling.remaining(now).max(1))) })
    }

    /// Above the dock.
    pub fn raise(&self) {
        if self.on {
            self.windows.raise();
        }
    }
}
