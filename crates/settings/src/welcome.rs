//! The first start, as a short voyage: one sets sail at night, passes six
//! stops (the type of island, its colour, its look, how it moves, whether there
//! is a dock, how it behaves) and arrives in the morning. Every choice goes to
//! the live settings, so the real island at the top of the screen follows while
//! one chooses.
//!
//! The night behind it and the pill at the bottom right follow PixelPerch's
//! setup window (MIT; `src/setup/window.rs`); the sea is our own (`voyage`).

use hdx_animation::key;
use hdx_core::color::readable_on;
use hdx_core::config::{AccentSource, Pace};
use hdx_core::theme::{Backdrop, Found, Theme, ThemeId, resolve};
use hdx_core::{RectF, Rgba};
use hdx_island::theme_drop;
use hdx_renderer::{Icon, TextStyle};

use crate::pages::{Command, Row, look_rows, use_rows};
use crate::window::{Act, Draw, View, WINDOW, words_width};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The sea at night, before anything is asked.
    Sail,
    Style,
    Color,
    Look,
    Pace,
    /// Whether there is a dock below, in Windows' taskbar's place.
    Dock,
    Use,
    /// Morning, and all of it chosen.
    Arrive,
}

impl Step {
    pub const ALL: [Step; 8] = [Step::Sail, Step::Style, Step::Color, Step::Look, Step::Pace, Step::Dock, Step::Use, Step::Arrive];
    /// Those that ask something.
    const STOPS: [Step; 6] = [Step::Style, Step::Color, Step::Look, Step::Pace, Step::Dock, Step::Use];

    /// Nothing but the sea and a few words.
    pub fn at_sea(self) -> bool {
        matches!(self, Step::Sail | Step::Arrive)
    }

    fn words(self) -> (&'static str, &'static str) {
        match self {
            Step::Sail => ("wel.sail", "wel.sail.d"),
            Step::Style => ("wel.style", "wel.style.d"),
            Step::Color => ("wel.color", "wel.color.d"),
            Step::Look => ("wel.look", "wel.look.d"),
            Step::Pace => ("wel.pace", "wel.pace.d"),
            Step::Dock => ("wel.dock", "wel.dock.d"),
            Step::Use => ("wel.use", "wel.use.d"),
            Step::Arrive => ("wel.arrive", "wel.arrive.d"),
        }
    }

    /// Its short name, for the line of steps at the top.
    fn short(self) -> &'static str {
        match self {
            Step::Style => "wel.s.style",
            Step::Color => "wel.s.color",
            Step::Look => "wel.s.look",
            Step::Pace => "wel.s.pace",
            Step::Dock => "wel.s.dock",
            Step::Use => "wel.s.use",
            Step::Sail | Step::Arrive => "",
        }
    }

    fn away(self, by: isize) -> Option<Step> {
        Self::ALL.get((self as usize).checked_add_signed(by)?).copied()
    }

    /// The plain rows of this step, so that clicks find them.
    pub fn rows(self) -> Vec<Row> {
        match self {
            Step::Sail | Step::Style | Step::Color | Step::Pace | Step::Dock | Step::Arrive => Vec::new(),
            Step::Look => look_rows(),
            Step::Use => use_rows(),
        }
    }
}

/// The window's colours: always a night, with the chosen theme's accent.
pub fn night(t: &Theme) -> Theme {
    let sky = Rgba::rgb(0x0E0E14);
    let accent = readable_on(t.accent, sky);
    Theme { backdrop: Backdrop::Solid, tint: sky, wash: None, ink: Rgba::WHITE, accent, accent2: accent, radius: 28.0, ..*t }
}

const PAD: f32 = 44.0;
const FROM: f32 = 154.0;
/// The words over the open sea: left, top, width.
const AT_SEA: (f32, f32, f32) = (PAD + 10.0, 112.0, 520.0);

impl Draw<'_> {
    pub fn welcome(&mut self, step: Step) {
        let t = self.t;
        let (w, h) = WINDOW;
        let all = RectF::new(0.0, 0.0, w, h);
        self.voyage();

        self.mark(RectF::new(PAD, 31.0, 40.0, 18.0));
        self.s.text(self.tr.get("wel.title"), RectF::new(PAD + 52.0, 26.0, 220.0, 28.0), TextStyle::new(14.0, 600), t.ink);
        if step.at_sea() {
            return self.at_sea(step);
        }
        if let Some((left, gone)) = self.sea.left() {
            self.words_leave(left, gone);
        }
        // Where one is, by name: done ones carry a tick, the next ones wait.
        let names: Vec<(Step, &str, f32)> = Step::STOPS.into_iter().map(|s| (s, self.tr.get(s.short()), 0.0)).collect();
        let widths: Vec<f32> = names.iter().map(|(_, n, _)| 26.0 + words_width(n) * 0.92 + 18.0).collect();
        let mut x = w - PAD - widths.iter().sum::<f32>() + 18.0;
        for ((s, name, _), wd) in names.into_iter().zip(widths) {
            let on = self.lit(("step", s as usize), s == step);
            let past = (s as usize) < step as usize;
            let c = (x + 9.0, 40.0);
            if past {
                self.s.circle(c.0, c.1, 9.0, t.ink.fade(0.18));
                self.s.icon(Icon::Check, RectF::new(c.0 - 7.0, c.1 - 7.0, 14.0, 14.0), 11.0, t.ink);
            } else {
                self.s.circle(c.0, c.1, 9.0, t.ink.fade(0.1).mix(t.accent, on));
                self.s.text(format!("{}", s as usize), RectF::new(c.0 - 9.0, c.1 - 9.0, 18.0, 18.0), TextStyle::new(11.0, 700).center(), t.dim().mix(t.on_accent(), on));
            }
            let ink = if past { t.dim() } else { t.faint().mix(t.ink, on) };
            self.s.text(name, RectF::new(x + 24.0, 30.0, wd - 26.0, 20.0), TextStyle::new(12.5, if s == step { 650 } else { 500 }), ink);
            x += wd;
        }
        // A hairline under the head; the foot is the sea.
        self.s.fill(RectF::new(0.0, 66.0, w, 1.0), 0.0, t.ink.fade(0.07));

        // The steps come in from the side one goes to.
        let comes = self.ease.from(key(("welcome", step as usize)), 0.0, 1.0).clamp(0.0, 1.0);
        let side = self.ease.to(key("welcome"), step as usize as f32) - step as usize as f32;
        if comes < 1.0 {
            self.s.push(all, 0.0, comes);
        }
        let from = self.s.cmds.len();
        let (title, note) = step.words();
        self.s.text(self.tr.get(title), RectF::new(PAD, 74.0, w - 2.0 * PAD, 38.0), TextStyle::new(28.0, 700), t.ink);
        self.s.text(self.tr.get(note), RectF::new(PAD, 113.0, w - 2.0 * PAD, 22.0), TextStyle::new(14.0, 400), t.dim());

        let area = RectF::new(PAD, FROM, w - 2.0 * PAD, h - FROM - 92.0);
        match step {
            Step::Style => self.styles(RectF { h: 384.0, ..area }, 262.0),
            Step::Color => self.colors(area),
            Step::Look => self.looks(area),
            Step::Pace => self.paces(area),
            Step::Dock => self.docks(area),
            Step::Use => {
                let mut y = area.y;
                for (i, row) in step.rows().iter().enumerate() {
                    if (row.when)(self.cfg) {
                        y = self.plain_row(i, row, RectF { y, ..area });
                    }
                }
                self.close_group(y);
            }
            Step::Sail | Step::Arrive => {}
        }

        if comes < 1.0 {
            self.s.shift(from, -side.clamp(-1.0, 1.0) * 46.0, 0.0);
            self.s.pop();
        }

        let y = h - 64.0;
        if let Some(to) = step.away(-1) {
            let label = self.tr.get("wel.back");
            let b = RectF::new(PAD - 14.0, y, words_width(label) + 52.0, 40.0);
            let from = self.s.cmds.len();
            let heat = self.heat("back", b);
            if heat > 0.0 {
                self.s.fill(b, 20.0, t.ink.fade(0.1 * heat));
            }
            self.s.icon(Icon::Left, RectF::new(b.x + 12.0, b.y, 16.0, b.h), 15.0, t.ink);
            self.s.text(label, RectF::new(b.x + 34.0, b.y, b.w - 40.0, b.h), TextStyle::new(14.0, 500), t.ink);
            self.dent(from, b);
            self.hit(b, Act::Step(to));
        }
        let label = self.tr.get("wel.next");
        let bw = words_width(label) + 64.0;
        self.onward(RectF::new(w - PAD - bw, y, bw, 40.0), label, step);
    }

    /// The button to the next step, or out of here.
    fn onward(&mut self, b: RectF, label: &str, step: Step) {
        let t = self.t;
        let from = self.s.cmds.len();
        let heat = self.heat(("next", step as usize), b);
        self.s.fill(b, b.h / 2.0, t.accent.mix(t.ink, 0.25 * heat));
        self.s.text(label, b, TextStyle::new(if b.h > 42.0 { 15.0 } else { 14.0 }, 700).center(), t.on_accent());
        self.dent(from, b);
        self.hit(b, step.away(1).map_or(Act::Run(Command::Done), Act::Step));
    }

    /// The words of the open sea as they go: up and out, quickly.
    fn words_leave(&mut self, step: Step, gone: f32) {
        let (title, note) = step.words();
        self.s.push(RectF::new(0.0, 0.0, WINDOW.0, WINDOW.1), 0.0, 1.0 - gone);
        let mut y = AT_SEA.1 - 26.0 * gone * gone;
        for words in self.tr.get(title).split('\n') {
            self.s.text(words, RectF::new(AT_SEA.0, y, AT_SEA.2, 60.0), TextStyle::new(50.0, 750), self.t.ink);
            y += 60.0;
        }
        self.s.text(self.tr.get(note), RectF::new(AT_SEA.0 + 2.0, y + 14.0, 440.0, 58.0), TextStyle::new(16.0, 450).wrapped(), self.t.ink.fade(0.82));
        self.s.pop();
    }

    /// Setting sail and arriving: a few large words that rise one line after
    /// the other out of the sea's quiet, and one button.
    fn at_sea(&mut self, step: Step) {
        let t = self.t;
        self.ease.to(key("welcome"), step as usize as f32);
        let (title, note) = step.words();
        let (x, mut y, wide) = AT_SEA;
        // The very first ones wait for the stars, the last ones for the sun.
        let begins = match step {
            Step::Arrive => 1.1,
            _ if self.sea.begun - self.sea.here < 0.01 => 0.9,
            _ => 0.25,
        };
        let here = self.sea.here;
        let mut nth = 0.0;
        let mut line = |me: &mut Self, h: f32, title: bool, draw: &mut dyn FnMut(&mut Self, RectF)| {
            let k = ((here - begins - nth * 0.17) / 0.95).clamp(0.0, 1.0);
            let k = 1.0 - (1.0 - k).powi(4);
            nth += if title { 1.0 } else { 1.5 };
            let r = RectF::new(x, y, wide, h);
            // Large words come up from behind an edge, small ones just rise.
            let cut = if title { RectF::new(x - 8.0, y - 4.0, wide + 60.0, h + 8.0) } else { RectF::new(0.0, 0.0, WINDOW.0, WINDOW.1) };
            me.s.push(cut, 0.0, (k * 1.4).min(1.0));
            let from = me.s.cmds.len();
            draw(me, r);
            me.s.shift(from, 0.0, if title { h * 0.95 } else { 20.0 } * (1.0 - k));
            me.s.pop();
            y += h;
        };
        for words in self.tr.get(title).split('\n') {
            line(self, 60.0, true, &mut |me, r| me.s.text(words, r, TextStyle::new(50.0, 750), t.ink));
        }
        line(self, 74.0, false, &mut |me, r| me.s.text(me.tr.get(note), RectF::new(r.x + 2.0, r.y + 14.0, 440.0, 58.0), TextStyle::new(16.0, 450).wrapped(), t.ink.fade(0.82)));
        if step == Step::Arrive {
            // What one has chosen on the way, one after the other.
            line(self, 44.0, false, &mut |me, r| {
                let mut cx = r.x;
                let c = me.cfg;
                let pace = Pace::of(c).map(Pace::key);
                let dock = if c.dock.enabled { "wel.dock.yes" } else { "wel.dock.no" };
                for (i, word) in [Some(c.island.style.key()), Some(c.appearance.theme.key()), pace, Some(dock)].into_iter().flatten().enumerate() {
                    let k = ((here - begins - 0.75 - 0.12 * i as f32) / 0.5).clamp(0.0, 1.0);
                    let k = 1.0 - (1.0 - k).powi(3);
                    let word = me.tr.get(word);
                    let b = RectF::new(cx, r.y + 6.0, words_width(word) + 26.0, 28.0);
                    let from = me.s.cmds.len();
                    me.s.fill(b, 14.0, Rgba::BLACK.alpha(0.24 * k));
                    me.s.text(word, b, TextStyle::new(12.5, 600).center(), t.ink.fade(k));
                    me.s.zoom(from, 0.8 + 0.2 * k, b.cx(), b.cy());
                    cx = b.right() + 8.0;
                }
            });
        }
        let label = self.tr.get(if step == Step::Arrive { "wel.arrive.go" } else { "wel.sail.go" });
        let bw = words_width(label) * 1.08 + 68.0;
        line(self, 70.0, false, &mut |me, r| {
            let b = RectF::new(r.x, r.y + 16.0, bw, 46.0);
            if let Some(to) = step.away(-1) {
                let back = me.tr.get("wel.back");
                let a = RectF::new(b.right() + 10.0, b.y + 3.0, words_width(back) + 36.0, 40.0);
                let heat = me.heat("back at sea", a);
                me.s.fill(a, 20.0, t.ink.fade(0.12 * heat));
                me.s.text(back, a, TextStyle::new(14.0, 600).center(), t.ink);
                me.hit(a, Act::Step(to));
            }
            me.onward(b, label, step);
        });
    }

    /// The island on a desk, as it is set now.
    fn stage(&mut self, r: RectF, k: f32, view: View) {
        self.desk(r, 18.0);
        let c = self.sample(|_| {});
        self.island_on(r, 18.0, k, &c, view, 1.0);
    }

    fn colors(&mut self, r: RectF) {
        let t = self.t;
        self.stage(RectF { h: 206.0, ..r }, 0.68, View::Open);
        const COLS: usize = 10;
        let (w, h) = (r.w / COLS as f32, 70.0);
        for (i, id) in ThemeId::ALL.into_iter().enumerate() {
            let cell = RectF::new(r.x + (i % COLS) as f32 * w, r.y + 218.0 + (i / COLS) as f32 * h, w, h - 2.0);
            let on = id == self.cfg.appearance.theme;
            let (lit, heat) = (self.lit(("theme", id.key()), on), self.heat(("theme", id.key()), cell));
            if lit.max(heat) > 0.0 {
                self.s.fill(cell.inset(2.0), 14.0, t.ink.fade((0.07 * heat).max(0.13 * lit)));
            }
            let look = resolve(&hdx_core::config::Appearance { theme: id, custom: self.cfg.appearance.custom.clone(), ..Default::default() }, &Found::default());
            theme_drop(cell.cx(), cell.y + 25.0, 15.0 * (1.0 + 0.08 * heat), &look, &mut self.s);
            if lit > 0.0 {
                let d = 30.0 + 8.0 * lit;
                self.s.stroke(RectF::new(cell.cx() - d / 2.0, cell.y + 25.0 - d / 2.0, d, d), d / 2.0, 2.0, t.accent.fade(lit));
            }
            self.s.text(
                self.tr.get(id.key()),
                RectF::new(cell.x + 2.0, cell.y + 45.0, w - 4.0, 18.0),
                TextStyle::new(12.0, if on { 600 } else { 500 }).center(),
                if on { t.ink } else { t.dim() },
            );
            self.hit(cell, Act::Theme(id));
        }
        // The accent from elsewhere, on one line.
        let y = r.y + 218.0 + 2.0 * h + 8.0;
        self.s.text(self.tr.get("set.accent"), RectF::new(r.x + 4.0, y, 160.0, 32.0), TextStyle::new(13.5, 500), t.ink);
        let list = [
            (AccentSource::Theme, "accent.theme"),
            (AccentSource::System, "accent.system"),
            (AccentSource::Wallpaper, "accent.wallpaper"),
            (AccentSource::Artwork, "accent.artwork"),
        ];
        let mut x = r.right();
        for (a, key_) in list.into_iter().rev() {
            let label = self.tr.get(key_);
            let bw = words_width(label) + 28.0;
            let b = RectF::new(x - bw, y, bw, 32.0);
            let on = a == self.cfg.appearance.accent;
            let (lit, heat) = (self.lit(("accent", key_), on), self.heat(("accent", key_), b));
            self.s.fill(b, 16.0, t.ink.fade(0.08 + 0.08 * heat).mix(t.accent, lit));
            self.s.text(label, b, TextStyle::new(12.5, 600).center(), t.ink.mix(t.on_accent(), lit));
            self.hit(b, Act::Accent(a));
            x = b.x - 6.0;
        }
    }

    /// Three ways to move, each shown by a small island that opens and
    /// closes the way that choice would make it.
    fn paces(&mut self, r: RectF) {
        let t = self.t;
        let now = Pace::of(self.cfg);
        let gap = 14.0;
        let w = (r.w - 2.0 * gap) / 3.0;
        for (i, pace) in Pace::ALL.into_iter().enumerate() {
            let c = RectF::new(r.x + i as f32 * (w + gap), r.y, w, 300.0);
            let on = self.lit(pace.key(), now == Some(pace));
            let heat = self.heat(pace.key(), c);
            let from = self.s.cmds.len();
            self.s.fill(c, 16.0, t.ink.fade(0.055 + 0.055 * on.max(heat)));
            let d = RectF::new(c.x + 6.0, c.y + 6.0, w - 12.0, 150.0);
            self.desk(d, 11.0);
            self.moving_pill(d, pace);
            let name = RectF::new(c.x + 16.0, d.bottom() + 14.0, w - 56.0, 22.0);
            self.s.text(self.tr.get(pace.key()), name, TextStyle::new(15.0, 700), t.ink);
            let dot = (c.right() - 25.0, name.cy());
            let round = RectF::new(dot.0 - 9.0, dot.1 - 9.0, 18.0, 18.0);
            if on < 1.0 {
                self.s.stroke(round, 9.0, 1.5, t.ink.fade(0.35));
            }
            if on > 0.0 {
                self.s.circle(dot.0, dot.1, 9.0 * on, t.accent);
                self.s.icon(Icon::Check, round, 13.0 * on, t.on_accent().fade(on));
            }
            let note = RectF::new(name.x, name.bottom() + 4.0, w - 30.0, c.bottom() - name.bottom() - 12.0);
            self.s.text(self.tr.get(pace.key_note()), note, TextStyle::new(12.5, 400).wrapped(), t.dim());
            if on > 0.0 {
                self.s.stroke(c, 16.0, 2.0, t.accent.fade(on));
            }
            self.dent(from, c);
            self.hit(c, Act::Pace(pace));
        }
        if now.is_none() {
            let y = r.y + 316.0;
            self.s.text(self.tr.get("wel.pace.own"), RectF::new(r.x + 4.0, y, r.w, 20.0), TextStyle::new(12.5, 400), t.dim());
        }
    }

    /// Windows' own taskbar or Islera's dock, each shown at the foot of a
    /// small desk, and what the dock takes.
    fn docks(&mut self, r: RectF) {
        let t = self.t;
        let gap = 14.0;
        let w = (r.w - gap) / 2.0;
        for (i, dock) in [false, true].into_iter().enumerate() {
            let c = RectF::new(r.x + i as f32 * (w + gap), r.y, w, 292.0);
            let (k, name, note) = if dock { ("dock", "wel.dock.yes", "wel.dock.yes.d") } else { ("bar", "wel.dock.no", "wel.dock.no.d") };
            let on = self.lit(("dock", k), dock == self.cfg.dock.enabled);
            let heat = self.heat(("dock", k), c);
            let from = self.s.cmds.len();
            self.s.fill(c, 16.0, t.ink.fade(0.055 + 0.055 * on.max(heat)));
            let d = RectF::new(c.x + 6.0, c.y + 6.0, w - 12.0, 176.0);
            self.desk(d, 11.0);
            let look = resolve(&self.cfg.appearance, self.found);
            if dock {
                // A little dock in the island's own colours.
                let b = RectF::new(d.cx() - 92.0, d.bottom() - 42.0, 184.0, 32.0);
                self.s.fill(b, 11.0, look.tint.alpha(0.86));
                self.s.stroke(b, 11.0, 1.0, look.ink.alpha(0.14));
                for (j, color) in [0x4C8DFF, 0x34C98A, 0xFFB340, 0xFF6B6B, 0xA777FF, 0x3CC8E8].into_iter().enumerate() {
                    self.s.fill(RectF::new(b.x + 9.0 + j as f32 * 28.5, b.y + 5.0, 22.0, 22.0), 6.5, Rgba::rgb(color));
                }
                self.s.fill(RectF::new(b.x + 16.0, b.bottom() - 4.0, 8.0, 2.0), 1.0, look.accent);
                let tag = RectF::new(d.right() - 58.0, d.y + 10.0, 48.0, 22.0);
                self.s.fill(tag, 11.0, t.accent);
                self.s.text(self.tr.get("wel.dock.beta"), tag, TextStyle::new(11.5, 700).center(), t.on_accent());
            } else {
                // Windows' bar, from edge to edge.
                self.s.push(d, 11.0, 1.0);
                let b = RectF::new(d.x, d.bottom() - 24.0, d.w, 24.0);
                self.s.fill(b, 0.0, Rgba::rgb(0x1C2027).alpha(0.92));
                for j in 0..6 {
                    let q = RectF::new(d.cx() - 63.0 + j as f32 * 21.5, b.y + 5.0, 14.0, 14.0);
                    self.s.fill(q, 3.5, if j == 0 { Rgba::rgb(0x3FA9F5) } else { Rgba::WHITE.alpha(0.34) });
                }
                self.s.fill(RectF::new(d.right() - 40.0, b.y + 8.0, 28.0, 3.0), 1.5, Rgba::WHITE.alpha(0.5));
                self.s.fill(RectF::new(d.right() - 34.0, b.y + 14.0, 22.0, 3.0), 1.5, Rgba::WHITE.alpha(0.34));
                self.s.pop();
            }
            let name_at = RectF::new(c.x + 16.0, d.bottom() + 13.0, w - 56.0, 22.0);
            self.s.text(self.tr.get(name), name_at, TextStyle::new(15.0, 700), t.ink);
            let dot = (c.right() - 25.0, name_at.cy());
            let round = RectF::new(dot.0 - 9.0, dot.1 - 9.0, 18.0, 18.0);
            if on < 1.0 {
                self.s.stroke(round, 9.0, 1.5, t.ink.fade(0.35));
            }
            if on > 0.0 {
                self.s.circle(dot.0, dot.1, 9.0 * on, t.accent);
                self.s.icon(Icon::Check, round, 13.0 * on, t.on_accent().fade(on));
            }
            let note_at = RectF::new(name_at.x, name_at.bottom() + 4.0, w - 30.0, c.bottom() - name_at.bottom() - 12.0);
            self.s.text(self.tr.get(note), note_at, TextStyle::new(12.5, 400).wrapped(), t.dim());
            if on > 0.0 {
                self.s.stroke(c, 16.0, 2.0, t.accent.fade(on));
            }
            self.dent(from, c);
            self.hit(c, Act::Dock(dock));
        }
        // That it is young and what it takes, said before it is chosen.
        let n = RectF::new(r.x, r.y + 306.0, r.w, 72.0);
        self.s.fill(n, 12.0, t.accent.fade(0.12));
        for (icon, key, y, h) in [(Icon::Info, "wel.dock.beta.d", 8.0, 28.0), (Icon::System, "wel.dock.memory", 36.0, 28.0)] {
            self.s.icon(icon, RectF::new(n.x + 14.0, n.y + y, 18.0, h), 16.0, t.accent);
            self.s.text(self.tr.get(key), RectF::new(n.x + 42.0, n.y + y, n.w - 56.0, h), TextStyle::new(12.5, 500), t.ink.fade(0.86));
        }
    }

    /// A pill that opens to an island and closes again, as `pace` moves it:
    /// past its mark and back for the fluid one, softly for the balanced one,
    /// in short plain steps for the light one.
    fn moving_pill(&mut self, d: RectF, pace: Pace) {
        let period = 2600_u64;
        let (fps, ms) = match pace {
            Pace::Fluid => (120.0, 520.0),
            Pace::Balanced => (60.0, 420.0),
            Pace::Light => (30.0, 220.0),
        };
        // The clock as that many pictures a second would see it.
        let tick = 1000.0 / fps;
        let at = ((self.model.now % period) as f32 / tick).floor() * tick;
        let half = period as f32 / 2.0;
        let (into, opening) = if at < half { (at, true) } else { (at - half, false) };
        let k = (into / ms).clamp(0.0, 1.0);
        let e = match pace {
            Pace::Fluid => 1.0 - (-6.5 * k).exp() * (k * 10.0).cos(),
            Pace::Balanced => 1.0 - (1.0 - k).powi(3),
            Pace::Light => k,
        };
        let open = if opening { e } else { 1.0 - e };
        let w = 64.0 + (d.w * 0.74 - 64.0) * open;
        let h = 22.0 + 48.0 * open;
        let p = RectF::new(d.cx() - w / 2.0, d.y + 14.0, w, h);
        self.s.fill(p, h.min(36.0) / 2.0 + 4.0 * open, Rgba::BLACK);
        let shown = ((open - 0.55) / 0.45).clamp(0.0, 1.0);
        if shown > 0.0 {
            let a = RectF::new(p.x + 12.0, p.y + 12.0, 30.0, 30.0);
            self.s.fill(a, 8.0, self.t.accent.fade(shown));
            self.s.fill(RectF::new(a.right() + 10.0, a.y + 5.0, (p.w * 0.38).max(10.0), 7.0), 3.5, Rgba::WHITE.alpha(0.85 * shown));
            self.s.fill(RectF::new(a.right() + 10.0, a.y + 18.0, (p.w * 0.24).max(8.0), 6.0), 3.0, Rgba::WHITE.alpha(0.45 * shown));
        } else {
            self.s.circle(p.right() - 12.0, p.cy(), 3.5, self.t.accent.fade(1.0 - open));
        }
    }

    fn looks(&mut self, r: RectF) {
        let left = RectF { w: 356.0, h: 190.0, ..r };
        self.stage(left, 0.59, View::Open);
        self.stage(RectF { y: left.bottom() + 14.0, h: 96.0, ..left }, 1.0, View::Out);
        let x = left.right() + 20.0;
        let mut y = r.y;
        for (i, row) in look_rows().into_iter().enumerate().filter(|(_, row)| (row.when)(self.cfg)) {
            // Half as wide, there is no room for notes.
            let short = Row { note: None, ..row };
            y = self.plain_row(i, &short, RectF::new(x, y, r.right() - x, 0.0));
        }
        self.close_group(y);
    }
}
