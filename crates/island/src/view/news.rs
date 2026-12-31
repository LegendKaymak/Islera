//! What the last update brought, on an island of its own.

use hdx_animation::key;
use hdx_core::RectF;
use hdx_core::config::Config;
use hdx_renderer::{Icon, Scene, TextStyle};

use super::{Action, Hits, Look, PAD, words_width};
use crate::model::Model;

const HEAD: f32 = 46.0;
const WORDS: TextStyle = TextStyle::new(12.5, 400);
const LINE: f32 = 18.0;
/// Between two things, and before another version.
const GAP: (f32, f32) = (7.0, 12.0);
/// Where the words begin beside their dot, and what is kept for the bar.
const IN: f32 = 16.0;
const BAR: f32 = 14.0;

enum Row<'a> {
    Version(&'a str),
    /// A line of a thing, the first one with its dot.
    Words(String, bool),
}

/// `text` in lines that are no wider than `room`.
fn lines(text: &str, room: f32) -> Vec<String> {
    let mut all = vec![String::new()];
    for word in text.split_whitespace() {
        let last = all.last_mut().expect("there is one from the start");
        let longer = if last.is_empty() { word.to_string() } else { format!("{last} {word}") };
        if last.is_empty() || words_width(&longer, WORDS.size) <= room {
            *last = longer;
        } else {
            all.push(word.into());
        }
    }
    all
}

/// Every row with its place from the top, and how high they are together.
fn rows(m: &Model, w: f32) -> (Vec<(f32, Row<'_>)>, f32) {
    let (mut out, mut y) = (Vec::new(), 0.0);
    for b in &m.news {
        if y > 0.0 {
            y += GAP.1 - GAP.0;
        }
        out.push((y, Row::Version(&b.version)));
        y += LINE + GAP.0;
        for t in &b.things {
            for (i, l) in lines(t, w - IN - BAR).into_iter().enumerate() {
                out.push((y, Row::Words(l, i == 0)));
                y += LINE;
            }
            y += GAP.0;
        }
    }
    (out, (y - GAP.0).max(0.0))
}

fn list(r: RectF) -> RectF {
    RectF::new(r.x + PAD, r.y + HEAD, r.w - 2.0 * PAD, r.h - HEAD - 12.0)
}

/// How far down it can be read.
pub(crate) fn news_room(m: &Model, cfg: &Config) -> f32 {
    let at = list(RectF::new(0.0, 0.0, cfg.island.width, cfg.island.height));
    (rows(m, at.w).1 - at.h).max(0.0)
}

impl Look<'_> {
    pub(super) fn news(&self, r: RectF, s: &mut Scene, hits: &mut Hits) {
        let t = self.t;
        let head = RectF::new(r.x + PAD, r.y + 8.0, r.w - 2.0 * PAD, 30.0);
        s.icon(Icon::Spark, RectF { w: 20.0, ..head }, 19.0, t.accent);
        s.text(self.tr.get("news.title"), RectF::new(head.x + 28.0, head.y, head.w - 130.0, head.h), TextStyle::new(15.0, 700), t.ink);
        self.button(RectF::new(head.right() - 78.0, head.y, 78.0, head.h), None, self.tr.get("news.done"), true, Action::NewsDone, s, hits);

        let at = list(r);
        let (all, high) = rows(self.model, at.w);
        let room = (high - at.h).max(0.0);
        let read = self.ease.to(key("news"), self.read.min(room)).clamp(0.0, room);
        s.push(at, 0.0, 1.0);
        for (y, row) in all {
            let line = RectF::new(at.x, at.y + y - read, at.w - BAR, LINE);
            if line.bottom() < at.y || line.y > at.bottom() {
                continue;
            }
            match row {
                Row::Version(v) => s.text(format!("Islera {v}"), line, TextStyle::new(12.5, 700), t.accent),
                Row::Words(words, first) => {
                    if first {
                        s.circle(line.x + 5.0, line.cy() + 0.5, 2.2, t.accent);
                    }
                    s.text(words, RectF { x: line.x + IN, w: line.w - IN, ..line }, WORDS, t.ink);
                }
            }
        }
        s.pop();
        if room > 0.0 {
            // How far one is, and that there is more.
            let bar = RectF::new(at.right() - 4.0, at.y, 4.0, at.h);
            let part = (at.h / high * bar.h).max(24.0);
            s.fill(bar, 2.0, t.ink.fade(0.08));
            s.fill(RectF { y: bar.y + (bar.h - part) * read / room, h: part, ..bar }, 2.0, t.ink.fade(0.35));
        }
    }
}
