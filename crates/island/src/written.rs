//! The tabs that are typed into: Search, To-dos, Notes and Clipboard, and
//! the AI shortcuts beside them.

use hdx_animation::key;
use hdx_core::calendar::Moment;
use hdx_core::config::{Config, Tab};
use hdx_core::field::Field;
use hdx_core::find::{plain, score, sum};
use hdx_core::links::{Link, suggested};
use hdx_core::lists::{Copied, Minute, minute};
use hdx_core::{RectF, Rgba};
use hdx_renderer::{Cmd, Icon, Path, Scene, TextStyle};

use crate::model::{Answer, Kind, Model};
use crate::motion::{eager, smooth};
use crate::view::{Action, Hit, Look, words_width};

/// The texts being typed, one for each tab that has a field.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Typing {
    /// The keys go to the open tab's field.
    pub on: bool,
    pub query: Field,
    pub task: Field,
    pub note: Field,
    pub filter: Field,
    /// A shortcut to add, while the form for it is open.
    pub link: Field,
    pub adding: bool,
    /// The weather's place, while it is typed on the Overview tab.
    pub place: Field,
    pub placing: bool,
    /// Why the last one wasn't taken, and how often that has happened.
    pub wrong: Option<(&'static str, u32)>,
    /// The open note, and whether `note` holds its text already.
    pub at: usize,
    pub loaded: bool,
    /// The chosen row, and the first one in sight.
    pub pick: usize,
    pub top: usize,
    /// The program whose end has to be confirmed.
    pub ending: Option<String>,
}

impl Typing {
    pub fn field(&self, tab: Tab) -> Option<&Field> {
        Some(match tab {
            Tab::Search => &self.query,
            Tab::Todo => &self.task,
            Tab::Notes => &self.note,
            Tab::Clipboard => &self.filter,
            Tab::Ai if self.adding => &self.link,
            Tab::Home if self.placing => &self.place,
            _ => return None,
        })
    }

    pub fn field_mut(&mut self, tab: Tab) -> Option<&mut Field> {
        Some(match tab {
            Tab::Search => &mut self.query,
            Tab::Todo => &mut self.task,
            Tab::Notes => &mut self.note,
            Tab::Clipboard => &mut self.filter,
            Tab::Ai if self.adding => &mut self.link,
            Tab::Home if self.placing => &mut self.place,
            _ => return None,
        })
    }

    /// Opens or closes the form for another shortcut, empty.
    pub fn form(&mut self, open: bool) {
        self.adding = open;
        self.link = Field::default();
        self.wrong = None;
        self.on = open;
    }

    /// Another note: its text is fetched with the next picture.
    pub fn go_to_note(&mut self, at: usize) {
        self.at = at;
        self.loaded = false;
    }

    pub fn load_note(&mut self, m: &Model) {
        self.at = self.at.min(m.lists.notes.len().saturating_sub(1));
        if !self.loaded {
            self.note = Field::of(m.lists.notes.get(self.at).cloned().unwrap_or_default());
            self.loaded = true;
        }
    }
}

/// What can be found for `query` among `all`: a sum's value first, then the
/// best names, and the web at the end.
pub fn find_in(query: &str, all: &[Answer]) -> Vec<Answer> {
    let q = plain(query.trim());
    if q.is_empty() {
        return Vec::new();
    }
    let mut best: Vec<(i32, &Answer)> = all
        .iter()
        .filter_map(|f| {
            // Programs and settings before files of the same name.
            let first = if matches!(f.kind, Kind::App | Kind::Setting) { 60 } else { 0 };
            Some((score(&q, &plain(&f.name))? + first, f))
        })
        .collect();
    best.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.len().cmp(&b.1.name.len())));
    let sum = sum(query).map(|v| {
        // Twelve digits: 0.1 + 0.2 is 0.3 here.
        let text = format!("{v:.10}");
        let text = text.trim_end_matches('0').trim_end_matches('.').to_string();
        let comma = query.contains(',');
        Answer { kind: Kind::Sum, name: if comma { text.replace('.', ",") } else { text }, detail: String::new(), target: String::new() }
    });
    let coded: String = query.trim().bytes().map(|b| if b.is_ascii_alphanumeric() { char::from(b).to_string() } else { format!("%{b:02X}") }).collect();
    let web = Answer { kind: Kind::Web, name: query.trim().into(), detail: String::new(), target: format!("https://www.google.com/search?q={coded}") };
    sum.into_iter().chain(best.into_iter().take(30).map(|(_, f)| f.clone())).chain([web]).collect()
}

/// The copies as they are listed: pinned ones first, then the others, only
/// those with `filter` in them. With each, whether it is pinned.
pub fn copies(m: &Model, filter: &str) -> Vec<(String, bool)> {
    let q = plain(filter.trim());
    let pins = &m.lists.pins;
    pins.iter()
        .map(|p| (p.clone(), true))
        .chain(m.copies.iter().filter(|c| !pins.contains(c)).map(|c| (c.clone(), false)))
        .filter(|(c, _)| q.is_empty() || plain(c).contains(&q))
        .collect()
}

const FIELD_H: f32 = 34.0;
const ROW: f32 = 30.0;

/// The height of an open tab's contents.
fn room(cfg: &Config) -> f32 {
    cfg.island.height - 62.0
}

/// How many rows a tab has, and how many are in sight.
pub fn rows(tab: Tab, cfg: &Config, m: &Model, w: &Typing) -> (usize, usize) {
    let fit = |h: f32| ((h / ROW) as usize).max(1);
    match tab {
        Tab::Search => (m.found.len(), fit(room(cfg) - FIELD_H - 6.0)),
        Tab::Todo => (m.lists.tasks.len(), fit(room(cfg) - FIELD_H - 6.0)),
        Tab::Clipboard => (copies(m, &w.filter.text).len(), fit(room(cfg) - FIELD_H - 6.0)),
        Tab::Notes => (m.lists.notes.len(), fit(room(cfg) - FIELD_H - 6.0)),
        Tab::Ai if !w.adding => ((m.lists.ai.len() + 1).div_ceil(columns(m)), AI_ROWS),
        Tab::Shelf => {
            let cols = crate::view::shelf_cols(cfg.island.width - 32.0);
            (m.shelf.len().div_ceil(cols), crate::view::shelf_rows(room(cfg)))
        }
        Tab::Wallpapers => {
            let g = crate::view::wall_grid(cfg.island.width - 32.0, room(cfg));
            ((m.walls.pictures.len() + 1).div_ceil(g.cols), g.fit)
        }
        _ => (0, 1),
    }
}

/// Rows of shortcuts in sight.
const AI_ROWS: usize = 2;

/// How many shortcuts stand side by side: as few as fill both rows.
pub fn columns(m: &Model) -> usize {
    (m.lists.ai.len() + 1).div_ceil(AI_ROWS).clamp(4, 7)
}

/// Moves the places from `first` on by `dy`, as their picture was. Those that
/// end up outside `r` can't be seen and can't be clicked.
pub(crate) fn follow(hits: &mut Vec<Hit>, first: usize, dy: f32, r: RectF) {
    if dy != 0.0 {
        let mut moved = hits.split_off(first);
        moved.iter_mut().for_each(|h| h.rect = h.rect.offset(0.0, dy));
        hits.extend(moved.into_iter().filter(|h| h.rect.cy() > r.y && h.rect.cy() < r.bottom()));
    }
}

impl Look<'_> {
    /// The place to type in, with a hint while it is empty.
    pub(crate) fn field(&self, r: RectF, icon: Icon, hint: &str, s: &mut Scene, hits: &mut Vec<Hit>) {
        let t = self.t;
        let on = self.typing.on;
        let lit = self.ease.glow(key(("field", self.tab.key())), on).clamp(0.0, 1.0);
        self.pane(r, 12.0, t.ink.fade(0.075 + 0.045 * lit.max(self.heat(r))), s);
        if lit > 0.0 {
            s.stroke(r, 12.0, 1.2, t.accent.alpha(0.55 * lit));
        }
        s.icon(icon, RectF::new(r.x + 10.0, r.y, 18.0, r.h), 16.0, t.dim().mix(t.accent, lit));
        let Some(f) = self.typing.field(self.tab) else { return };
        let words = RectF::new(r.x + 36.0, r.y, r.w - 48.0, r.h);
        let style = TextStyle::new(13.5, 500);
        if f.all && !f.is_empty() {
            s.fill(RectF::new(words.x - 4.0, words.cy() - 11.0, words.w + 8.0, 22.0), 5.0, t.accent.alpha(0.28));
        }
        s.cmds.push(Cmd::Field { text: f.text.clone(), caret: on.then_some(f.caret), rect: words, style, color: t.ink, caret_color: t.accent });
        if f.is_empty() {
            s.text(hint, RectF { x: words.x + 5.0, w: words.w - 5.0, ..words }, TextStyle::new(13.0, 400), t.dim());
        }
        hits.push(Hit { rect: r, action: Action::Field, slider: false });
    }

    fn quiet(&self, r: RectF, icon: Icon, words: &str, s: &mut Scene) {
        s.icon(icon, RectF::new(r.x, r.cy() - 34.0, r.w, 30.0), 28.0, self.t.ink.fade(0.35));
        s.text(words, RectF::new(r.x + 12.0, r.cy() + 4.0, r.w - 24.0, 20.0), TextStyle::new(13.0, 500).center(), self.t.dim());
    }

    /// Rows `top..` of `n` under `r.y`; `draw` gets the row and its number.
    /// A row is known by its `name`: it glides to its new place when the
    /// order changes, and what can be clicked on it goes along. `draw` gets a
    /// key that no other row has. A bed lies under the one that is `picked`.
    #[allow(clippy::too_many_arguments)]
    fn list(
        &self,
        r: RectF,
        tab: Tab,
        picked: Option<usize>,
        name: impl Fn(usize) -> u64,
        s: &mut Scene,
        hits: &mut Vec<Hit>,
        mut draw: impl FnMut(RectF, usize, u64, &mut Scene, &mut Vec<Hit>),
    ) {
        let (n, fit) = rows(tab, self.cfg, self.model, self.typing);
        let high = r.h / fit as f32;
        let top = self.typing.top.min(n.saturating_sub(fit));
        let scroll = self.ease.to(key(("scroll", tab.key())), top as f32);
        // Two rows of the same words are still two rows.
        let mut known: Vec<u64> = Vec::with_capacity(fit);
        let mut at = Vec::with_capacity(fit);
        for i in top..(top + fit).min(n) {
            let mut k = key(("row", tab.key(), name(i)));
            while known.contains(&k) {
                k = key((k, "again"));
            }
            known.push(k);
            at.push(self.ease.to(k, i as f32));
        }
        let moves = scroll != top as f32 || at.iter().enumerate().any(|(i, at)| *at != (top + i) as f32);
        if moves {
            s.push(RectF { x: r.x - 2.0, w: r.w + 4.0, ..r }, 0.0, 1.0);
        }
        if let Some(p) = picked.filter(|p| *p < n) {
            let y = self.ease.to(key(("pick", tab.key())), p as f32) - scroll;
            if y > -1.0 && y < fit as f32 {
                let from = s.cmds.len();
                s.fill(RectF::new(r.x, r.y + y * high, r.w, high - 2.0), 9.0, self.t.ink.fade(0.13));
                self.land(s, from, 1);
            }
        }
        for (i, at) in at.into_iter().enumerate() {
            let from = s.cmds.len();
            let row = RectF::new(r.x, r.y + i as f32 * high, r.w, high - 2.0);
            let heat = self.heat(row);
            if heat > 0.0 && picked != Some(top + i) {
                s.fill(row, 9.0, self.t.ink.fade(0.08 * heat));
            }
            let first = hits.len();
            draw(row, top + i, known[i], s, hits);
            let dy = (at - scroll - i as f32) * high;
            s.shift(from, 0.0, dy);
            follow(hits, first, dy, r);
            self.land(s, from, i + 1);
        }
        if moves {
            s.pop();
        }
        self.thumb(r, n, fit, scroll, s);
    }

    /// Where one is in a list that is longer than its room.
    fn thumb(&self, r: RectF, n: usize, fit: usize, scroll: f32, s: &mut Scene) {
        if n > fit {
            let h = (r.h * fit as f32 / n as f32).max(16.0);
            let y = r.y + (r.h - h) * (scroll / (n - fit) as f32).clamp(0.0, 1.0);
            s.fill(RectF::new(r.right() + 5.0, y, 3.0, h), 1.5, self.t.ink.fade(0.3));
        }
    }

    /// Where the field is, and the room for rows under it.
    fn halves(r: RectF) -> (RectF, RectF) {
        (RectF { h: FIELD_H, ..r }, RectF::new(r.x, r.y + FIELD_H + 6.0, r.w, r.h - FIELD_H - 6.0))
    }

    // ---- Search ---------------------------------------------------------

    /// The dock's pinned apps, one click away before anything is typed. Gives
    /// the room that is left under them.
    fn at_hand(&self, r: RectF, s: &mut Scene, hits: &mut Vec<Hit>) -> RectF {
        let t = self.t;
        const HIGH: f32 = 70.0;
        const MOST: usize = 8;
        let all = &self.model.at_hand;
        if all.is_empty() || r.h < HIGH + 74.0 {
            return r;
        }
        let gap = 6.0;
        let n = all.len().min(MOST);
        let w = ((r.w - gap * (n - 1) as f32) / n as f32).min(74.0);
        // Fewer than fit stand in the middle.
        let x0 = r.x + (r.w - n as f32 * (w + gap) + gap) / 2.0;
        for (i, (a, logo)) in all.iter().take(n).enumerate() {
            let c = RectF::new(x0 + i as f32 * (w + gap), r.y + 2.0, w, HIGH);
            let from = s.cmds.len();
            let heat = self.heat(c);
            s.fill(c, 14.0, t.ink.fade(0.045 + 0.075 * heat));
            let d = 32.0 * (1.0 + 0.1 * heat);
            let at = RectF::new(c.cx() - d / 2.0, c.y + 25.0 - d / 2.0, d, d);
            crate::dock::picture(s, at, &a.name, *logo);
            s.text(a.name.as_str(), RectF::new(c.x + 3.0, c.bottom() - 23.0, c.w - 6.0, 16.0), TextStyle::new(10.5, 600).center(), t.dim().mix(t.ink, heat));
            let sink = self.sink(c);
            s.zoom(from, 1.0 - 0.06 * sink, c.cx(), c.cy());
            self.land(s, from, i);
            hits.push(Hit { rect: c, action: Action::AtHand(i), slider: false });
        }
        RectF::new(r.x, r.y + HIGH + 4.0, r.w, r.h - HIGH - 4.0)
    }

    pub fn search(&self, r: RectF, s: &mut Scene, hits: &mut Vec<Hit>) {
        let t = self.t;
        let (head, body) = Self::halves(r);
        self.field(head, Icon::Search, self.tr.get("find.hint"), s, hits);
        if self.typing.query.text.trim().is_empty() {
            let from = s.cmds.len();
            let body = self.at_hand(body, s, hits);
            let first = s.cmds.len();
            let alone = first == from;
            if alone {
                self.quiet(RectF { h: body.h - 14.0, ..body }, Icon::Search, self.tr.get("find.empty"), s);
            } else {
                s.text(self.tr.get("find.empty"), RectF::new(body.x, body.cy() - 6.0, body.w, 20.0), TextStyle::new(13.0, 600).center(), t.dim());
            }
            s.text(self.tr.get("find.keys"), RectF::new(body.x, body.cy() + 20.0, body.w, 18.0), TextStyle::new(12.0, 400).center(), t.dim());
            return self.land(s, first, if alone { 1 } else { 5 });
        }
        self.list(
            body,
            Tab::Search,
            Some(self.typing.pick),
            |i| i as u64,
            s,
            hits,
            |r, i, _, s, hits| {
                let f = &self.model.found[i];
                let icon = match f.kind {
                    Kind::App => Icon::App,
                    Kind::File => Icon::Note,
                    Kind::Folder => Icon::Folder,
                    Kind::Setting => Icon::Settings,
                    Kind::Sum => Icon::Plus,
                    Kind::Web => Icon::Search,
                };
                let sign = RectF::new(r.x + 9.0, r.cy() - 10.0, 20.0, 20.0);
                match self.model.icons.get(&f.target).filter(|_| f.kind == Kind::App) {
                    Some(l) => s.image(l.id, sign, if l.full { 5.0 } else { 0.0 }),
                    None => s.icon(icon, sign, 16.0, if f.kind == Kind::App { t.accent } else { t.dim() }),
                }
                let detail = match f.kind {
                    Kind::App => self.tr.get("find.app"),
                    Kind::Setting => self.tr.get("find.setting"),
                    Kind::Sum => self.tr.get("find.sum"),
                    Kind::Web => self.tr.get("find.web"),
                    Kind::File | Kind::Folder => &f.detail,
                };
                let name = if f.kind == Kind::Sum { format!("= {}", f.name) } else { f.name.clone() };
                let side = r.w * 0.36;
                s.text(name, RectF::new(r.x + 38.0, r.y, r.w - side - 56.0, r.h), TextStyle::new(13.0, 600), t.ink);
                s.text(detail, RectF::new(r.right() - side - 10.0, r.y, side, r.h), TextStyle::new(11.5, 400).right(), t.dim());
                hits.push(Hit { rect: r, action: Action::Found(i), slider: false });
            },
        );
    }

    // ---- AI -------------------------------------------------------------

    /// A page's logo, or its first letter until there is one.
    fn logo(&self, link: &Link, r: RectF, s: &mut Scene) {
        let radius = r.w * 0.28;
        let here = self.model.logos.get(link.host());
        let come = self.ease.to(key(("logo", link.host())), f32::from(here.is_some())).clamp(0.0, 1.0);
        if come < 1.0 {
            let color = link.color();
            s.fill(r, radius, color);
            let first: String = match link.name.chars().next() {
                Some('i') if self.tr.is_turkish() => "İ".into(),
                c => c.into_iter().flat_map(char::to_uppercase).collect(),
            };
            s.text(first, r, TextStyle::new(r.w * 0.5, 700).center(), if color.contrast(Rgba::WHITE) > 2.4 { Rgba::WHITE } else { Rgba::BLACK });
        }
        if let Some(l) = here {
            if come < 1.0 {
                s.push(r, radius, come);
            }
            if l.full {
                s.image(l.id, r, radius);
            } else {
                s.fill(r, radius, Rgba::WHITE);
                s.image(l.id, r.inset(r.w * 0.16), r.w * 0.06);
            }
            if come < 1.0 {
                s.pop();
            }
        }
    }

    /// A card that rises to the pointer and gives way when pressed.
    fn tile(&self, c: RectF, i: usize, s: &mut Scene, draw: impl FnOnce(&mut Scene)) {
        let from = s.cmds.len();
        let heat = self.heat(c);
        self.pane(c, 18.0, self.t.card().mix(self.t.card_hover(), heat), s);
        draw(s);
        s.zoom(from, 1.0 + 0.025 * heat - 0.06 * self.sink(c), c.cx(), c.cy());
        self.land(s, from, i);
    }

    pub fn ai(&self, r: RectF, s: &mut Scene, hits: &mut Vec<Hit>) {
        // The form and the shortcuts give way to each other.
        let comes = self.enter(("ai", self.typing.adding));
        let from = s.cmds.len();
        if comes < 1.0 {
            s.push(RectF::new(r.x - 8.0, r.y - 4.0, r.w + 16.0, r.h + 8.0), 0.0, comes);
        }
        if self.typing.adding {
            self.ai_form(r, s, hits)
        } else {
            self.ai_links(r, s, hits)
        }
        if comes < 1.0 {
            s.zoom(from + 1, 0.96 + 0.04 * comes, r.cx(), r.cy());
            s.pop();
        }
    }

    fn ai_links(&self, r: RectF, s: &mut Scene, hits: &mut Vec<Hit>) {
        let t = self.t;
        let links = &self.model.lists.ai;
        let gap = 10.0;
        let cols = columns(self.model);
        let (n, fit) = rows(Tab::Ai, self.cfg, self.model, self.typing);
        let (w, h) = ((r.w - (cols - 1) as f32 * gap) / cols as f32, (r.h - gap) / fit as f32);
        let top = self.typing.top.min(n.saturating_sub(fit));
        let scroll = self.ease.to(key("scroll ai"), top as f32);
        let moves = scroll != top as f32;
        if moves {
            s.push(r.inset(-3.0), 0.0, 1.0);
        }
        let (first, places) = (s.cmds.len(), hits.len());
        let d = (h * 0.46).min(w * 0.5);
        for (i, at) in (top * cols..((top + fit) * cols).min(links.len() + 1)).enumerate() {
            let c = RectF::new(r.x + (i % cols) as f32 * (w + gap), r.y + (i / cols) as f32 * (h + gap), w, h);
            let sign = RectF::new(c.cx() - d / 2.0, c.cy() - d / 2.0 - 9.0, d, d);
            let words = RectF::new(c.x + 4.0, sign.bottom() + 6.0, c.w - 8.0, 16.0);
            let style = TextStyle::new(if cols > 5 { 10.5 } else { 12.0 }, 600).center();
            let Some(link) = links.get(at) else {
                self.tile(c, i, s, |s| {
                    let heat = self.heat(c);
                    s.stroke(sign, d * 0.28, 1.4, t.ink.fade(0.3 + 0.3 * heat));
                    s.icon(Icon::Plus, sign, d * 0.5 * (1.0 + 0.15 * heat), t.ink.fade(0.7 + 0.3 * heat));
                    s.text(self.tr.get("ai.add"), words, style, t.dim().mix(t.ink, heat));
                });
                hits.push(Hit { rect: c, action: Action::AiNew, slider: false });
                continue;
            };
            let x = RectF::new(c.right() - 25.0, c.y + 1.0, 24.0, 24.0);
            let over = self.ease.glow(key(("remove", &link.url)), self.over(c)).clamp(0.0, 1.0);
            self.tile(c, i, s, |s| {
                self.logo(link, sign, s);
                s.text(link.name.as_str(), words, style, t.ink);
                if over > 0.0 {
                    let heat = self.heat(x);
                    s.circle(x.cx(), x.cy(), 9.0 * over, t.ink.fade((0.1 + 0.15 * heat) * over));
                    s.icon(Icon::Close, x, 9.0, t.ink.fade((0.6 + 0.4 * heat) * over));
                }
            });
            hits.push(Hit { rect: c, action: Action::Ai(at), slider: false });
            // Only where the pointer shows it: a finger would hit it unseen.
            if self.over(c) {
                hits.push(Hit { rect: x, action: Action::AiRemove(at), slider: false });
            }
        }
        if moves {
            let dy = (top as f32 - scroll) * (h + gap);
            s.shift(first, 0.0, dy);
            follow(hits, places, dy, r);
            s.pop();
        }
        self.thumb(r, n, fit, scroll, s);
    }

    fn ai_form(&self, r: RectF, s: &mut Scene, hits: &mut Vec<Hit>) {
        let t = self.t;
        let mut x = r.right();
        for (name, action) in [("ai.cancel", Action::AiCancel), ("ai.add", Action::AiAdd)] {
            let label = self.tr.get(name);
            let w = 34.0 + 7.4 * label.chars().count() as f32;
            x -= w;
            self.button(RectF::new(x, r.y, w, FIELD_H), None, label, action == Action::AiAdd, action, s, hits);
            x -= 8.0;
        }
        let from = s.cmds.len();
        self.field(RectF::new(r.x, r.y, x - r.x, FIELD_H), Icon::Plus, self.tr.get("ai.hint"), s, hits);
        let mut note = ("ai.about", t.dim());
        if let Some((why, times)) = self.typing.wrong {
            note = (why, t.warn());
            // It shakes its head.
            let p = self.enter(("wrong", times));
            s.shift(from, (p * std::f32::consts::TAU * 3.0).sin() * (1.0 - p) * 6.0, 0.0);
        }
        s.text(self.tr.get(note.0), RectF::new(r.x + 4.0, r.y + FIELD_H + 5.0, r.w - 8.0, 18.0), TextStyle::new(12.0, 500), note.1);

        let more = suggested(&self.model.lists.ai);
        if more.is_empty() {
            return;
        }
        let y = r.y + FIELD_H + 32.0;
        let gap = 8.0;
        let (w, h) = ((r.w - 3.0 * gap) / 4.0, ((r.bottom() - y - 2.0 * gap) / 3.0).min(40.0));
        for (i, link) in more.iter().take(12).enumerate() {
            let c = RectF::new(r.x + (i % 4) as f32 * (w + gap), y + (i / 4) as f32 * (h + gap), w, h);
            let from = s.cmds.len();
            let heat = self.heat(c);
            self.pane(c, 12.0, t.card().mix(t.card_hover(), heat), s);
            self.logo(link, RectF::new(c.x + 8.0, c.cy() - 11.0, 22.0, 22.0), s);
            s.text(link.name.as_str(), RectF::new(c.x + 37.0, c.y, c.w - 42.0, c.h), TextStyle::new(12.0, 600), t.ink);
            s.zoom(from, 1.0 + 0.02 * heat - 0.05 * self.sink(c), c.cx(), c.cy());
            hits.push(Hit { rect: c, action: Action::AiSuggested(i), slider: false });
        }
    }

    // ---- To-dos ---------------------------------------------------------

    /// "18:00", "Yarın 09:00", "20 Ara".
    fn due(&self, d: Minute) -> String {
        use hdx_core::calendar::month_key;
        let today = self.model.moment.date;
        let day = d.div_euclid(1440);
        let m = d.rem_euclid(1440) as u32;
        let clock = Moment { hour: m / 60, minute: m % 60, second: 0, ..self.model.moment }.clock(self.cfg.general.clock_24h, false);
        match day - today.days() {
            0 => clock,
            1 => format!("{} {clock}", self.tr.get("todo.tomorrow")),
            -1 => format!("{} {clock}", self.tr.get("todo.yesterday")),
            away => {
                // Walk there: it is never far.
                let mut date = today;
                for _ in 0..away.unsigned_abs().min(4000) {
                    date = if away > 0 { date.next() } else { date.before() };
                }
                let month: String = self.tr.get(month_key(date.month)).chars().take(3).collect();
                if self.tr.is_turkish() { format!("{} {month} {clock}", date.day) } else { format!("{month} {} {clock}", date.day) }
            }
        }
    }

    pub fn todo(&self, r: RectF, s: &mut Scene, hits: &mut Vec<Hit>) {
        let t = self.t;
        let (mut head, body) = Self::halves(r);
        let tasks = &self.model.lists.tasks;
        if tasks.iter().any(|t| t.done) {
            let label = self.tr.get("todo.clear");
            let b = RectF::new(head.right() - 112.0, head.y, 112.0, head.h);
            self.button(b, None, label, false, Action::TasksClear, s, hits);
            head.w -= 120.0;
        }
        self.field(head, Icon::Plus, self.tr.get("todo.hint"), s, hits);
        if tasks.is_empty() {
            return self.quiet(body, Icon::Tasks, self.tr.get("todo.none"), s);
        }
        let now = minute(&self.model.moment);
        self.list(
            body,
            Tab::Todo,
            None,
            |i| key(&tasks[i].text),
            s,
            hits,
            |r, i, k, s, hits| {
                let task = &tasks[i];
                let done = self.ease.to(key(("done", k)), f32::from(task.done)).clamp(0.0, 1.0);
                let tick = RectF::new(r.x + 6.0, r.y, 28.0, r.h);
                let (cx, cy) = (tick.cx(), tick.cy());
                if done < 1.0 {
                    s.stroke(RectF::new(cx - 8.5, cy - 8.5, 17.0, 17.0), 8.5, 1.6, t.ink.fade(0.5).mix(t.accent, self.heat(tick)));
                }
                if done > 0.0 {
                    s.circle(cx, cy, 8.5 * done, t.accent.fade(0.75));
                    s.icon_drawn(Icon::Check, tick, 12.0, t.on_accent(), smooth(done * 1.6 - 0.6));
                }
                if task.done && done < 1.0 {
                    // Done: a little burst around the tick.
                    let (near, far) = (9.0 + 3.0 * done, 9.0 + 8.0 * smooth(done));
                    for i in 0..8 {
                        let (y, x) = ((i as f32 + 0.5) * std::f32::consts::FRAC_PI_4).sin_cos();
                        s.path(Path::line(&[(cx + x * near, cy + y * near), (cx + x * far, cy + y * far)]), 1.6, t.accent.fade(1.0 - done));
                    }
                }
                hits.push(Hit { rect: tick, action: Action::TaskDone(i), slider: false });
                let x = RectF::new(r.right() - 32.0, r.y, 28.0, r.h);
                let heat = self.heat(x);
                eager(Icon::Close, x, 12.0, t.ink.fade(0.4 + 0.6 * heat), heat, s);
                hits.push(Hit { rect: x, action: Action::TaskRemove(i), slider: false });
                let late = !task.done && task.due.is_some_and(|d| d < now);
                if let Some(d) = task.due {
                    let color = if late { t.warn() } else { t.accent };
                    s.text(self.due(d), RectF::new(x.x - 126.0, r.y, 120.0, r.h), TextStyle::new(12.0, 600).right(), if task.done { t.faint() } else { color });
                }
                let words = RectF::new(tick.right() + 6.0, r.y, r.w - 46.0 - 36.0 - if task.due.is_some() { 126.0 } else { 0.0 }, r.h);
                s.text(task.text.as_str(), words, TextStyle::new(13.5, 500), t.ink.mix(t.faint(), done));
                if done > 0.0 {
                    // A line is drawn through it, about as long as its words.
                    let long = (words_width(&task.text, 13.5) * 0.94).min(words.w);
                    s.fill(RectF::new(words.x, words.cy(), long * smooth(done), 1.2), 0.6, t.faint());
                }
            },
        );
    }

    // ---- Notes ----------------------------------------------------------

    pub fn notes(&self, r: RectF, s: &mut Scene, hits: &mut Vec<Hit>) {
        let t = self.t;
        let notes = &self.model.lists.notes;
        let side = RectF { w: (r.w * 0.36).clamp(176.0, 212.0), ..r };
        let (head, body) = Self::halves(side);
        self.button(head, Some(Icon::Plus), self.tr.get("note.new"), false, Action::NoteNew, s, hits);
        self.list(
            RectF { w: side.w - 8.0, ..body },
            Tab::Notes,
            Some(self.typing.at),
            |i| i as u64,
            s,
            hits,
            |r, i, _, s, hits| {
                let first = notes[i].lines().find(|l| !l.trim().is_empty());
                let words = RectF::new(r.x + 10.0, r.y, r.w - 18.0, r.h);
                s.text(
                    crate::view::caption(first.unwrap_or(self.tr.get("note.empty")).trim(), words.w, 12.5),
                    words,
                    TextStyle::new(12.5, 500),
                    if first.is_some() { t.ink } else { t.faint() },
                );
                hits.push(Hit { rect: r, action: Action::Note(i), slider: false });
            },
        );

        let from = s.cmds.len();
        let page = RectF::new(side.right() + 10.0, r.y, r.w - side.w - 10.0, r.h);
        self.pane(page, 16.0, t.card(), s);
        let on = self.typing.on;
        let lit = self.ease.glow(key("page"), on).clamp(0.0, 1.0);
        if lit > 0.0 {
            s.stroke(page, 16.0, 1.2, t.accent.alpha(0.5 * lit));
        }
        let trash = RectF::new(page.right() - 36.0, page.y + 6.0, 28.0, 28.0);
        let words = RectF::new(page.x + 14.0, page.y + 12.0, page.w - 28.0 - 28.0, page.h - 24.0);
        let f = &self.typing.note;
        if f.all && !f.is_empty() {
            s.fill(words.inset(-4.0), 8.0, t.accent.alpha(0.2));
        }
        s.cmds.push(Cmd::Field {
            text: f.text.clone(),
            caret: on.then_some(f.caret),
            rect: words,
            style: TextStyle::new(13.5, 400).wrapped(),
            color: t.ink,
            caret_color: t.accent,
        });
        if f.is_empty() {
            s.text(self.tr.get("note.hint"), RectF { x: words.x + 5.0, ..words }, TextStyle::new(13.5, 400).wrapped(), t.dim());
        }
        // The bin first in the list of places: it lies on the page.
        if !notes.is_empty() {
            let left = RectF { w: page.w - 40.0, ..page };
            hits.push(Hit { rect: left, action: Action::Field, slider: false });
            self.icon_button(trash, Icon::Trash, 16.0, Action::NoteRemove, s, hits);
        } else {
            hits.push(Hit { rect: page, action: Action::Field, slider: false });
        }
        self.land(s, from, 2);
    }

    // ---- Clipboard ------------------------------------------------------

    pub fn clipboard(&self, r: RectF, s: &mut Scene, hits: &mut Vec<Hit>) {
        let t = self.t;
        let (head, body) = Self::halves(r);
        self.field(head, Icon::Search, self.tr.get("clip.hint"), s, hits);
        let all = copies(self.model, &self.typing.filter.text);
        if all.is_empty() {
            let key = match (self.cfg.copies.keep, self.typing.filter.is_empty()) {
                (_, false) => "find.none",
                (true, true) => "clip.none",
                (false, true) => "clip.off",
            };
            return self.quiet(body, Icon::Clip, self.tr.get(key), s);
        }
        self.list(
            body,
            Tab::Clipboard,
            self.typing.on.then_some(self.typing.pick),
            |i| key(&all[i].0),
            s,
            hits,
            |r, i, k, s, hits| {
                let (text, pinned) = &all[i];
                let words = RectF { w: r.w - 68.0, ..r };
                // One line of it is enough to know it by.
                let line: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(160).collect();
                // What it is, at a glance.
                let sign = RectF::new(r.x + 7.0, r.cy() - 11.0, 22.0, 22.0);
                let kind = Copied::of(text);
                let icon = match kind {
                    Copied::Link => Icon::Link,
                    Copied::Mail => Icon::Mail,
                    Copied::Path => Icon::Folder,
                    Copied::Number => Icon::Hash,
                    Copied::Text | Copied::Colour(_) => Icon::Quote,
                };
                if let Copied::Colour(c) = kind {
                    s.fill(sign.inset(1.0), 6.0, c.alpha(1.0));
                    s.stroke(sign.inset(1.0), 6.0, 1.0, t.ink.fade(0.3));
                } else {
                    s.fill(sign, 7.0, t.ink.fade(0.07));
                    s.icon(icon, sign, 13.0, if kind == Copied::Text { t.dim() } else { t.accent });
                }
                s.text(line, RectF::new(r.x + 38.0, r.y, words.w - 44.0, r.h), TextStyle::new(13.0, 500), t.ink);
                hits.push(Hit { rect: words, action: Action::Copy(i), slider: false });
                let pin = RectF::new(r.right() - 64.0, r.y, 30.0, r.h);
                s.icon(Icon::Pin, pin, 14.0, t.ink.fade(0.4 + 0.6 * self.heat(pin)).mix(t.accent, self.ease.to(key(("pin", k)), f32::from(*pinned))));
                hits.push(Hit { rect: pin, action: Action::CopyPin(i), slider: false });
                let x = RectF::new(r.right() - 32.0, r.y, 30.0, r.h);
                s.icon(Icon::Close, x, 12.0, t.ink.fade(0.4 + 0.6 * self.heat(x)));
                hits.push(Hit { rect: x, action: Action::CopyRemove(i), slider: false });
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_come_before_files_and_the_web_is_last() {
        let f = |kind, name: &str| Answer { kind, name: name.into(), detail: String::new(), target: String::new() };
        let all = [f(Kind::File, "spotify.txt"), f(Kind::App, "Spotify"), f(Kind::App, "Steam")];
        let found = find_in("spot", &all);
        assert_eq!(found.iter().map(|f| f.kind).collect::<Vec<_>>(), [Kind::App, Kind::File, Kind::Web]);
        assert_eq!(find_in("ş&b", &all)[0].target, "https://www.google.com/search?q=%C5%9F%26b");
        assert_eq!(find_in("12,5*2", &all)[0].name, "25");
        assert_eq!(find_in("0,1+0,2", &all)[0].name, "0,3");
        assert!(find_in("  ", &all).is_empty());
    }

    #[test]
    fn pinned_copies_are_on_top_and_listed_once() {
        let mut m = Model::default();
        ["bir", "iki", "üç", "iki"].into_iter().for_each(|c| m.push_copy(c.into()));
        m.lists.pins.push("bir".into());
        let names = |f: &str| copies(&m, f).into_iter().map(|c| c.0).collect::<Vec<_>>();
        assert_eq!(names(""), ["bir", "iki", "üç"]);
        assert_eq!(names("uc"), ["üç"]);
    }
}
