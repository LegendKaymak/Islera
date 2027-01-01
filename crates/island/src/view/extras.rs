//! The parts of the open island that came with 1.4: the weather on the
//! Overview tab, a song's words on the Media tab, and the Shelf tab.

use hdx_animation::key;
use hdx_core::calendar::day_short_key;
use hdx_core::shelf::{Kind, kind_of, offers};
use hdx_core::weather::{Report, Sky, degrees, fahrenheit};
use hdx_core::{RectF, Rgba};
use hdx_media::Track;
use hdx_renderer::{Icon, Scene, TextStyle};

use super::{Action, Hit, Hits, Look, words_width};
use crate::model::Shelved;
use crate::motion;

/// A tile on the shelf, and the room between tiles.
pub const SHELF_TILE: (f32, f32) = (92.0, 84.0);
pub const SHELF_GAP: f32 = 8.0;
/// The buttons above the tiles, and the row under them.
const SHELF_TOP: f32 = 32.0;
const SHELF_FOOT: f32 = 34.0;

/// How many tiles stand side by side in `w`.
pub fn shelf_cols(w: f32) -> usize {
    (((w + SHELF_GAP) / (SHELF_TILE.0 + SHELF_GAP)).floor() as usize).max(1)
}

/// How many rows of tiles are in sight in a tab `h` high.
pub fn shelf_rows(h: f32) -> usize {
    (((h - SHELF_TOP - SHELF_FOOT + SHELF_GAP) / (SHELF_TILE.1 + SHELF_GAP)).floor() as usize).max(1)
}

pub(crate) fn sky_icon(sky: Sky, day: bool) -> Icon {
    match sky {
        Sky::Clear if day => Icon::Sun,
        Sky::Clear => Icon::Moon,
        Sky::Partly | Sky::Cloudy => Icon::Cloud,
        Sky::Fog => Icon::Fog,
        Sky::Rain => Icon::Rain,
        Sky::Snow => Icon::Snow,
        Sky::Storm => Icon::Storm,
    }
}

fn file_icon(path: &str) -> Icon {
    match kind_of(path) {
        Some(Kind::Picture) => Icon::Picture,
        Some(Kind::Sound) => Icon::Media,
        Some(Kind::Video) => Icon::Play,
        None if !path.rsplit(['\\', '/']).next().unwrap_or("").contains('.') => Icon::Folder,
        None => Icon::Note,
    }
}

impl Look<'_> {
    pub(super) fn temperature(&self, celsius: f32, w: &Report) -> String {
        degrees(celsius, fahrenheit(self.cfg.weather.unit, &w.country))
    }

    /// No weather, and none on its way: no place is known, or it failed.
    pub(super) fn no_sky(&self) -> bool {
        self.model.weather.is_none() && (self.cfg.weather.place.is_empty() || self.model.weather_said.is_some())
    }

    /// The weather in the corner of the clock card `c`. Returns whether the
    /// card's lower half is taken by the place being typed.
    pub(super) fn weather_corner(&self, c: RectF, s: &mut Scene, hits: &mut Hits) -> bool {
        let t = self.t;
        let m = self.model;
        if self.typing.placing {
            let f = RectF::new(c.x - 4.0, c.bottom() - 34.0, c.w - 26.0, 34.0);
            self.field(f, Icon::Search, self.tr.get("wx.hint"), s, hits);
            self.icon_button(RectF::new(f.right() + 3.0, f.y + 2.0, 30.0, 30.0), Icon::Check, 18.0, Action::PlaceSet, s, hits);
            let here = RectF::new(c.x - 4.0, f.y - 33.0, c.w + 8.0, 27.0);
            self.button(here, Some(Icon::Place), self.tr.get("wx.use-here"), false, Action::PlaceHere, s, hits);
            return true;
        }
        // The button under the date asks for a place then.
        if self.no_sky() {
            return false;
        }
        let spot = RectF::new(c.right() - 58.0, c.y - 4.0, 62.0, 46.0);
        let heat = self.heat(spot);
        if heat > 0.0 {
            s.fill(spot, 10.0, t.ink.fade(0.07 * heat));
        }
        match &m.weather {
            Some(w) => {
                let icon = sky_icon(w.sky, w.is_day);
                let color = if matches!(w.sky, Sky::Clear) && w.is_day { Rgba::rgb(0xFFC446) } else { t.ink.fade(0.85) };
                motion::sky(icon, RectF::new(spot.right() - 30.0, spot.y + 2.0, 24.0, 22.0), 20.0, color, self.life, s);
                self.words("temp", &self.temperature(w.now, w), RectF::new(spot.x, spot.y + 24.0, spot.w - 6.0, 18.0), TextStyle::new(14.0, 700).right(), t.ink, s);
            }
            None => {
                let ink = if m.weather_said.is_some() { t.faint() } else { t.dim() };
                s.icon(Icon::Cloud, RectF::new(spot.right() - 30.0, spot.y + 4.0, 24.0, 22.0), 20.0, ink.mix(t.accent, heat));
                s.icon(Icon::Plus, RectF::new(spot.right() - 18.0, spot.y + 22.0, 14.0, 14.0), 11.0, t.accent);
            }
        }
        hits.push(Hit { rect: spot, action: Action::Place, slider: false });
        false
    }

    /// The next days: their name, their sky, their warmest and coldest.
    pub(super) fn days_ahead(&self, c: RectF, s: &mut Scene) {
        let t = self.t;
        let Some(w) = &self.model.weather else { return };
        let shown = 1.0 - self.weather_shown(c);
        if shown < 0.02 {
            return;
        }
        let n = w.days.len().saturating_sub(1).min(3);
        let wide = c.w / n.max(1) as f32;
        for (i, d) in w.days.iter().skip(1).take(n).enumerate() {
            let r = RectF::new(c.x + i as f32 * wide, c.bottom() - 48.0, wide, 50.0);
            s.text(self.tr.get(day_short_key(d.date.weekday())), RectF { h: 13.0, ..r }, TextStyle::new(10.5, 600).center(), t.dim().fade(shown));
            motion::sky(sky_icon(d.sky, true), RectF::new(r.x, r.y + 14.0, r.w, 18.0), 16.0, t.ink.fade(0.9 * shown), self.life, s);
            let warm = format!("{} {}", self.temperature(d.high, w), self.temperature(d.low, w));
            s.text(warm, RectF::new(r.x - 2.0, r.y + 34.0, r.w + 4.0, 14.0), TextStyle::new(10.5, 700).center(), t.ink.fade(shown));
        }
    }

    /// No place is known yet, or it went wrong: said plainly, with the way
    /// to put it right.
    pub(super) fn ask_weather(&self, c: RectF, s: &mut Scene, hits: &mut Hits) {
        let words = self.model.weather_said.map_or("", |k| self.tr.get(k));
        if !words.is_empty() {
            s.text(words, RectF::new(c.x, c.bottom() - 48.0, c.w, 16.0), TextStyle::new(11.0, 600), self.t.dim());
        }
        let b = RectF::new(c.x - 4.0, c.bottom() - 28.0, c.w + 8.0, 28.0);
        self.button(
            b,
            Some(if words.is_empty() { Icon::Plus } else { Icon::Place }),
            self.tr.get(if words.is_empty() { "wx.add" } else { "wx.change" }),
            false,
            Action::Place,
            s,
            hits,
        );
    }

    /// What the weather is and where, in place of the year when the corner
    /// is pointed at; why there is none when it failed.
    pub(super) fn weather_shown(&self, c: RectF) -> f32 {
        let spot = RectF::new(c.right() - 58.0, c.y - 4.0, 62.0, 46.0);
        self.ease.glow(key("weather-line"), self.heat(spot) > 0.5).clamp(0.0, 1.0)
    }

    pub(super) fn weather_line(&self, c: RectF, s: &mut Scene) {
        let m = self.model;
        let shown = self.weather_shown(c);
        let words = match (&m.weather, m.weather_said) {
            (Some(w), _) => {
                let place = if w.place.is_empty() { self.tr.get("wx.here") } else { &w.place };
                let mut x = format!("{}, {place}", self.tr.get(w.words));
                if let Some(d) = w.days.first() {
                    x += &format!("\n↑ {}  ↓ {}", self.temperature(d.high, w), self.temperature(d.low, w));
                }
                x
            }
            (None, Some(k)) => self.tr.get(k).to_string(),
            (None, None) => self.tr.get("wx.add").to_string(),
        };
        if shown < 0.02 {
            return;
        }
        let y = c.bottom() - 40.0;
        let r = RectF::new(c.x - 6.0, y - 4.0, c.w + 12.0, 48.0);
        s.fill(r, 10.0, self.t.card().alpha(shown));
        s.text(words, RectF::new(c.x, y, c.w, 40.0), TextStyle::new(11.5, 600).wrapped(), self.t.ink.fade(shown));
    }

    /// The song's words beside the cover, the line being sung in the middle.
    pub(super) fn lyrics(&self, words: RectF, track: &Track, part: Option<f32>, accent: Rgba, s: &mut Scene) {
        let t = self.t;
        let l = &self.model.lyrics;
        let mid = words.cy();
        self.words("title", self.title(), RectF { y: mid - 44.0, h: 18.0, ..words }, TextStyle::new(12.5, 700), t.dim(), s);
        let lines = if l.are_for(track) { &l.lines[..] } else { &[] };
        if lines.is_empty() {
            let looking = l.looking || !l.are_for(track);
            let k = if looking { "lyrics.looking" } else { "lyrics.none" };
            let x = if looking {
                self.loading(words.x + 11.0, mid + 2.0, 9.0, accent, s);
                30.0
            } else {
                0.0
            };
            s.text(self.tr.get(k), RectF { x: words.x + x, y: mid - 16.0, h: 40.0, w: words.w - x }, TextStyle::new(13.0, 500).wrapped(), t.dim());
            return;
        }
        let ms = part.map_or(0, |p| (p as f64 * track.duration_ms as f64) as u64);
        let now = hdx_core::lyrics::current(lines, ms);
        let at = |i: Option<usize>| i.and_then(|i| lines.get(i)).map_or("", |l| l.text.as_str());
        let before = now.and_then(|i| i.checked_sub(1));
        let after = now.map_or(Some(0), |i| Some(i + 1));
        let sung = at(now);
        self.words("lyric-before", at(before), RectF { y: mid - 24.0, h: 16.0, ..words }, TextStyle::new(11.5, 500), t.faint(), s);
        self.words("lyric-now", if sung.is_empty() { "♪" } else { sung }, RectF { y: mid - 7.0, h: 24.0, ..words }, TextStyle::new(15.5, 700), accent, s);
        self.words("lyric-after", at(after), RectF { y: mid + 18.0, h: 16.0, ..words }, TextStyle::new(12.0, 500), t.dim(), s);
    }

    pub(super) fn shelf(&self, r: RectF, s: &mut Scene, hits: &mut Hits) {
        let t = self.t;
        let m = self.model;
        let from = s.cmds.len();
        // Pictures of the screen on the left, emptying on the right.
        let mut x = r.x;
        for (icon, k, part) in [(Icon::Camera, "shelf.shot", false), (Icon::Crop, "shelf.region", true)] {
            let label = self.tr.get(k);
            let b = RectF::new(x, r.y, words_width(label, 12.5) + 50.0, 26.0);
            self.button(b, Some(icon), label, !part, Action::Shot(part), s, hits);
            x = b.right() + 6.0;
        }
        if !m.shelf.is_empty() {
            let label = self.tr.get("shelf.clear");
            let w = words_width(label, 12.5) + 50.0;
            self.button(RectF::new(r.right() - w, r.y, w, 26.0), Some(Icon::Trash), label, false, Action::ShelfClear, s, hits);
        }
        self.land(s, from, 0);

        let room = RectF::new(r.x, r.y + SHELF_TOP, r.w, r.h - SHELF_TOP - SHELF_FOOT);
        // Only whole rows are in sight.
        let fit = shelf_rows(r.h);
        let grid = RectF { h: (fit as f32 * (SHELF_TILE.1 + SHELF_GAP) - SHELF_GAP).min(room.h.max(SHELF_TILE.1)), ..room };
        let over = self.ease.glow(key("shelf-over"), m.shelf_over).clamp(0.0, 1.0);
        if over > 0.01 {
            s.fill(room.inset(-4.0), 14.0, t.accent.alpha(0.12 * over));
            s.stroke(room.inset(-4.0), 14.0, 1.6, t.accent.alpha(0.7 * over));
        }
        if m.shelf.is_empty() {
            let from = s.cmds.len();
            let grid = room;
            s.icon(Icon::Tray, RectF::new(grid.x, grid.cy() - 34.0, grid.w, 34.0), 30.0, t.ink.fade(0.35).mix(t.accent, over));
            let k = if m.shelf_over { "shelf.drop" } else { "shelf.empty" };
            s.text(self.tr.get(k), RectF::new(grid.x, grid.cy() + 6.0, grid.w, 20.0), TextStyle::new(13.0, 600).center(), t.dim());
            s.text(self.tr.get("shelf.empty.d"), RectF::new(grid.x + 20.0, grid.cy() + 28.0, grid.w - 40.0, 18.0), TextStyle::new(11.5, 400).center(), t.faint());
            self.land(s, from, 1);
        } else {
            self.tiles(grid, s, hits);
        }
        // Right under the tiles, so that what is chosen and what can be done with it are close.
        let y = if m.shelf.is_empty() { r.bottom() - SHELF_FOOT + 6.0 } else { (grid.bottom() + 12.0).min(r.bottom() - SHELF_FOOT + 6.0) };
        self.shelf_foot(RectF::new(r.x, y, r.w, SHELF_FOOT - 6.0), s, hits);
    }

    fn tiles(&self, grid: RectF, s: &mut Scene, hits: &mut Hits) {
        let t = self.t;
        let m = self.model;
        let (tw, th) = SHELF_TILE;
        let cols = shelf_cols(grid.w);
        let fit = shelf_rows(grid.h + SHELF_TOP + SHELF_FOOT + 0.5);
        // The tiles sit in the middle of the room they leave.
        let x0 = grid.x + (grid.w - cols as f32 * (tw + SHELF_GAP) + SHELF_GAP) / 2.0;
        let rows = m.shelf.len().div_ceil(cols);
        let top = self.typing.top.min(rows.saturating_sub(fit));
        let y0 = grid.y - self.ease.to(key("shelf-top"), top as f32) * (th + SHELF_GAP);
        s.push(grid.inset(-3.0), 0.0, 1.0);
        for (i, f) in m.shelf.iter().enumerate() {
            let cell = RectF::new(x0 + (i % cols) as f32 * (tw + SHELF_GAP), y0 + (i / cols) as f32 * (th + SHELF_GAP), tw, th);
            if cell.bottom() < grid.y + 1.0 || cell.y > grid.bottom() - 1.0 {
                continue;
            }
            let from = s.cmds.len();
            let picked = self.shelf_pick == Some(i);
            let on = self.ease.to(key(("shelf-on", f.path.as_str())), f32::from(picked)).clamp(0.0, 1.0);
            let heat = self.heat(cell);
            s.fill(cell, 12.0, t.ink.fade(0.05 + 0.06 * heat).mix(t.accent.alpha(0.22), on));
            if on > 0.01 {
                s.stroke(cell, 12.0, 1.5, t.accent.alpha(0.8 * on));
            }
            self.shelved(cell, f, s);
            self.dent(s, from, cell);
            self.land(s, from, 1 + i % 9);
            hits.push(Hit { rect: super::tile_hit(cell, grid), action: Action::ShelfPick(i.min(usize::from(u16::MAX)) as u16), slider: false });
        }
        s.pop();
        if rows > fit {
            let k = top as f32 / (rows - fit) as f32;
            let bar = (grid.h * fit as f32 / rows as f32).max(18.0);
            s.fill(RectF::new(grid.right() + 4.0, grid.y + (grid.h - bar) * k, 3.0, bar), 1.5, t.ink.fade(0.25));
        }
    }

    fn shelved(&self, cell: RectF, f: &Shelved, s: &mut Scene) {
        let t = self.t;
        let pic = RectF::new(cell.cx() - 24.0, cell.y + 8.0, 48.0, 48.0);
        match f.image {
            Some(id) => s.image(id, pic, 8.0),
            None => s.icon(file_icon(&f.path), pic, 30.0, t.dim()),
        }
        let ink = if f.gone { t.faint() } else { t.ink };
        let mut name = f.name().to_string();
        if words_width(&name, 11.0) > cell.w - 14.0 {
            let (stem, ext) = name.rsplit_once('.').map_or((name.as_str(), ""), |(stem, ext)| (stem, ext));
            let suffix = if !ext.is_empty() && ext.chars().count() <= 5 { format!("….{ext}") } else { "…".into() };
            let mut short = stem.to_string();
            while !short.is_empty() && words_width(&short, 11.0) + words_width(&suffix, 11.0) > cell.w - 21.0 {
                short.pop();
            }
            name = short + &suffix;
        }
        s.text(name, RectF::new(cell.x + 6.0, cell.bottom() - 24.0, cell.w - 12.0, 18.0), TextStyle::new(11.0, 600).center(), ink);
        if f.gone {
            s.fill(RectF::new(cell.x + 12.0, cell.bottom() - 15.5, cell.w - 24.0, 1.2), 0.6, t.faint());
        }
        if let Some((path, ..)) = &self.model.work
            && *path == f.path
        {
            s.fill(pic, 8.0, Rgba::BLACK.alpha(0.45));
            self.loading(pic.cx(), pic.cy(), 11.0, self.t.accent, s);
        }
    }

    /// Under the tiles: what can be done with the one chosen, how far a file
    /// has come, or what happened last.
    fn shelf_foot(&self, r: RectF, s: &mut Scene, hits: &mut Hits) {
        let t = self.t;
        let m = self.model;
        let from = s.cmds.len();
        if let Some((path, to, part)) = &m.work {
            let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
            let label = self.tr.get("shelf.making").replace("%s", name).replace("%t", to.label());
            s.text(label, RectF::new(r.x, r.y, r.w - 60.0, 14.0), TextStyle::new(11.5, 600), t.dim());
            s.text(self.tr.percent(part * 100.0), RectF::new(r.right() - 56.0, r.y, 56.0, 14.0), TextStyle::new(11.5, 700).right(), t.ink);
            self.bar(RectF::new(r.x, r.y + 20.0, r.w, 5.0), *part, t.accent, s);
            self.land(s, from, 9);
            return;
        }
        let picked = self.shelf_pick.and_then(|i| m.shelf.get(i));
        let Some(f) = picked.filter(|f| !f.gone) else {
            let k = m.shelf_said.unwrap_or(if picked.is_some() { "shelf.gone" } else { "shelf.hint" });
            s.text(self.tr.get(k), RectF::new(r.x, r.y, r.w, r.h), TextStyle::new(11.5, 500).center(), t.dim());
            if picked.is_some() {
                let label = self.tr.get("shelf.remove");
                let w = words_width(label, 12.5) + 50.0;
                self.button(RectF::new(r.right() - w, r.y, w, 26.0), Some(Icon::Close), label, false, Action::ShelfRemove, s, hits);
            }
            self.land(s, from, 9);
            return;
        };
        // From the right: remove, show; the formats fill what is left.
        let mut right = r.right();
        for (icon, action) in [(Icon::Close, Action::ShelfRemove), (Icon::Folder, Action::ShelfReveal)] {
            let b = RectF::new(right - 30.0, r.y, 30.0, 26.0);
            self.icon_button(b, icon, 16.0, action, s, hits);
            right = b.x - 2.0;
        }
        let can = offers(&f.path);
        if can.is_empty() {
            s.text(self.tr.get("shelf.cannot"), RectF::new(r.x, r.y, right - r.x - 8.0, 26.0), TextStyle::new(11.5, 500), t.dim());
        } else {
            let lead = self.tr.get("shelf.to");
            s.text(lead, RectF::new(r.x, r.y, 70.0, 26.0), TextStyle::new(11.5, 600), t.dim());
            let mut x = r.x + words_width(lead, 11.5) + 8.0;
            for to in can {
                let w = words_width(to.label(), 11.5) + 18.0;
                if x + w > right - 6.0 {
                    break;
                }
                let c = RectF::new(x, r.y + 2.0, w, 22.0);
                let heat = self.heat(c);
                s.fill(c, 11.0, t.ink.fade(0.08 + 0.08 * heat).mix(t.accent, 0.5 * heat));
                s.text(to.label(), c, TextStyle::new(11.5, 700).center(), t.ink);
                hits.push(Hit { rect: c, action: Action::ShelfConvert(to), slider: false });
                x = c.right() + 5.0;
            }
        }
        self.land(s, from, 9);
    }
}
