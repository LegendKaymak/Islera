//! The window of the right button's menu, on the dock and in the Start menu:
//! made when it is first asked for, kept hidden afterwards. What it holds and
//! how it looks is `hdx_island`'s `Menu`.

use std::time::{Duration, Instant};

use hdx_core::config::Config;
use hdx_core::i18n::Tr;
use hdx_core::jumps::Group;
use hdx_core::theme::{Backdrop, Found, Theme};
use hdx_core::{RectF, RectI};
use hdx_island::{CornerIcon, Key, Logo, Menu, MenuAt, MenuEffect, MenuFacts, MenuOf, menu_place};
use hdx_platform_windows::beat::Beat;
use hdx_platform_windows::desktop::Display;
use hdx_platform_windows::graphics::{Canvas, Glass, Graphics, How};
use hdx_platform_windows::liquid::{self, Liquid};
use hdx_platform_windows::log::Work;
use hdx_platform_windows::window::{self, Event, IslandWindows};
use hdx_platform_windows::{Handle, Result, log};
use hdx_renderer::path::Shape;
use hdx_renderer::{Images, Picture, Scene};

/// Between two looks at the screen behind it.
const LIQUID_MS: u64 = 50;
pub struct MenuPart {
    canvas: Canvas,
    liquid: Liquid,
    menu: Menu,
    /// The app's own list.
    pub jumps: Vec<Group>,
    /// Which menu this is; an answer for an older one is not for it.
    pub ticket: u64,
    facts: MenuFacts,
    drawn: Option<(Scene, (i32, i32), RectF)>,
    last: Instant,
    moving: bool,
    at: RectI,
    scale: f32,
    /// All of the screen it is on.
    screen: RectI,
    /// 0 gone to 1 there.
    reveal: f32,
    on: bool,
    /// Pictures of its own, to be let go of.
    own: Vec<u64>,
    sampling: hdx_core::sampling::Sampling,
    seen: Found,
    /// Had the keyboard before.
    before: Option<Handle>,
    /// Last, so that the canvas goes before its windows.
    windows: IslandWindows,
}

impl MenuPart {
    pub fn new(graphics: &Graphics) -> Result<Self> {
        let windows = IslandWindows::menu()?;
        let canvas = Canvas::new(graphics, windows.seen, (1, 1), Work::Menu)?;
        Ok(Self {
            canvas,
            liquid: Liquid::default(),
            menu: Menu::default(),
            jumps: Vec::new(),
            ticket: 0,
            facts: MenuFacts::default(),
            drawn: None,
            last: Instant::now(),
            moving: false,
            at: RectI::default(),
            scale: 1.0,
            screen: RectI::default(),
            reveal: 0.0,
            on: false,
            own: Vec::new(),
            sampling: Default::default(),
            seen: Found::default(),
            before: None,
            windows,
        })
    }

    pub fn owns(&self, h: Handle) -> bool {
        h == self.windows.felt || h == self.windows.seen
    }

    pub fn has_keyboard(&self) -> bool {
        self.windows.has_keyboard()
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

    pub fn of(&self) -> &MenuOf {
        self.menu.of()
    }

    /// Keeps it out of the pictures liquid glass takes of the screen.
    pub fn bend(&mut self, on: bool) -> bool {
        if !on {
            self.liquid = Liquid::default();
            self.sampling = Default::default();
            self.seen.bright = false;
            self.drawn = None;
        }
        liquid::hide_from_capture(self.windows.seen, on, "menu")
    }

    #[allow(clippy::too_many_arguments)]
    pub fn open(&mut self, of: MenuOf, logo: Option<Logo>, at: MenuAt, display: Display, facts: MenuFacts, cfg: &Config, tr: Tr, images: &mut Images) {
        self.release_images(images);
        self.jumps.clear();
        self.ticket += 1;
        self.facts = facts;
        self.menu.open(of, cfg, facts, tr);
        let (canvas, most, up) = menu_place(at, self.menu.high(), display.rect, display.scale);
        self.menu.room(most, up);
        self.menu.logo = logo;
        (self.at, self.scale, self.screen) = (canvas, display.scale, display.rect);
        (self.on, self.moving, self.drawn, self.reveal) = (true, true, None, 0.0);
        self.windows.opacity(0);
        // Nothing of it takes the pointer before the first picture.
        self.windows.place(canvas, RectI { left: canvas.left, top: canvas.top, right: canvas.left + 1, bottom: canvas.top + 1 });
        self.windows.show(true);
        self.windows.raise();
        let before = self.windows.take_keyboard();
        if before != self.windows.felt {
            self.before = Some(before);
        }
    }

    /// The app's list has come.
    pub fn listed(&mut self, jumps: Vec<Group>, cfg: &Config, tr: Tr) {
        self.jumps = jumps;
        self.refill(cfg, tr);
    }

    /// Shows how the switches stand now.
    pub fn refill(&mut self, cfg: &Config, tr: Tr) {
        self.menu.refill(&self.jumps, cfg, self.facts, tr);
        self.moving = true;
    }

    /// The programs' icons are others now: shown, if it shows them.
    pub fn icons(&mut self, now: Vec<CornerIcon>, cfg: &Config, tr: Tr) {
        if self.menu.icons(now) {
            self.refill(cfg, tr);
        }
    }

    pub fn picture(&mut self, at: (usize, usize), p: Picture, images: &mut Images) {
        let full = p.fills_its_square();
        let id = images.keep(p);
        self.own.push(id);
        self.menu.pictures.insert(at, Logo { id, full });
        self.moving = true;
    }

    /// Closes; the keyboard goes back unless something else is to have it.
    pub fn close(&mut self, give_back: bool) {
        if !self.on {
            return;
        }
        self.on = false;
        self.moving = true;
        self.menu.pointer_left();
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

    pub fn event(&mut self, e: Event) -> Option<MenuEffect> {
        self.moving = true;
        // On its way out nothing is chosen twice, as by a double click.
        if !self.on {
            return None;
        }
        match e {
            Event::Move(x, y) => {
                let (u, v) = self.units(x, y);
                self.menu.pointer_moved(u, v);
                window::set_hand(self.menu.over_button());
            }
            Event::Leave | Event::Cancel => self.menu.pointer_left(),
            Event::Press(x, y) => {
                let (u, v) = self.units(x, y);
                self.menu.press(u, v);
            }
            Event::Release(x, y) => {
                let (u, v) = self.units(x, y);
                return self.menu.release(u, v);
            }
            Event::Context(x, y) => {
                let (u, v) = self.units(x, y);
                return self.menu.context(u, v);
            }
            Event::Wheel(up) => self.menu.wheel(up),
            Event::Deactivated => self.close(false),
            Event::Close => self.close(true),
            _ => {}
        }
        None
    }

    pub fn key(&mut self, k: Key) -> Option<MenuEffect> {
        self.moving = true;
        if !self.on {
            return None;
        }
        self.menu.key(k)
    }

    /// Lets go of its pictures.
    pub fn release_images(&mut self, images: &mut Images) {
        self.menu.pictures.clear();
        self.menu.logo = None;
        for id in self.own.drain(..) {
            images.remove(id);
        }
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
        if self.moving && self.drawn.is_some() {
            if !beat.due(since) {
                return Ok(Some(Duration::ZERO));
            }
            log::pace(since, beat.frame);
        }
        let dt = if self.moving { beat.step(since).min(0.05) } else { beat.period.as_secs_f32() };
        self.last = Instant::now();
        self.moving = self.menu.step(dt, cfg, cfg.motion.enabled);

        // There in a twelfth of a second, gone a little sooner.
        let to = f32::from(self.on);
        let step = if cfg.motion.enabled { dt * if self.on { 12.0 } else { 15.0 } } else { 1.0 };
        self.reveal = if self.reveal < to { (self.reveal + step).min(to) } else { (self.reveal - step).max(to) };
        self.moving |= self.reveal != to;

        let f = self.menu.frame(theme, tr);
        let k = self.scale;
        let px = |v: f32| (v * k).round() as i32;
        let size = (self.at.width(), self.at.height());
        if self.canvas.resize(g, size)? {
            self.drawn = None;
        }
        let shape = Shape { rect: f.body, radius: f.radius, shoulder: None, drop: None };
        let bent = theme.backdrop == Backdrop::Liquid;
        let on_screen = |b: RectF| RectI { left: self.at.left + px(b.x), top: self.at.top + px(b.y), right: self.at.left + px(b.right()), bottom: self.at.top + px(b.bottom()) };
        let behind = bent && {
            let r = on_screen(shape.bounds());
            let changed = self.liquid.follow(&mut self.sampling, r, self.screen, now, LIQUID_MS);
            self.moving |= self.seen.see(self.liquid.light);
            changed
        };
        if behind || self.drawn.as_ref().is_none_or(|(s, z, b)| *s != f.scene || *z != size || *b != f.body) {
            let glass = matches!(theme.backdrop, Backdrop::Blur | Backdrop::Liquid).then_some(Glass {
                shape,
                how: if bent { How::Liquid { soft: theme.soft, fallback: theme.tint } } else { How::Blurred },
                pane: f.pane,
            });
            self.liquid.beads.clear();
            self.canvas.draw(g, &f.scene, images, k, glass, &mut self.liquid)?;
            self.drawn = Some((f.scene, size, f.body));
        }
        self.windows.place(self.at, on_screen(f.body));
        self.windows.opacity((255.0 * self.reveal).round() as u8);
        if !self.on && self.reveal == 0.0 {
            // Gone at once: the part that takes the pointer must not stay.
            self.windows.show(false);
            self.moving = false;
            return Ok(None);
        }
        self.moving |= self.menu.restless();
        Ok(if self.moving { Some(Duration::ZERO) } else { bent.then(|| Duration::from_millis(self.sampling.remaining(now).max(1))) })
    }

    /// Above the dock and the Start menu.
    pub fn raise(&self) {
        if self.on {
            self.windows.raise();
        }
    }
}
