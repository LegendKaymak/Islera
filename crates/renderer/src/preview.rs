//! Scenes as pictures, without a screen or a graphics card. For tests and
//! for looking at layouts; the words are set in whatever font it is given,
//! so widths differ a little from Windows' own.

use crate::lens::Bead;
use std::sync::Arc;

use ab_glyph::{Font, FontVec, GlyphId, PxScale, ScaleFont, point};
use hdx_core::{RectF, Rgba};
use tiny_skia::{
    Color, FillRule, FilterQuality, GradientStop, LineCap, LineJoin, LinearGradient, Mask, Path as SkPath, PathBuilder, Pattern, Pixmap, PixmapPaint, PremultipliedColorU8,
    RadialGradient, Shader, SpreadMode, Stroke, Transform,
};

use crate::path::{Path, Seg, Shape};
use crate::scene::{Align, Cmd, Images, Paint, Scene, TextStyle};

pub struct Fonts {
    /// (weight, font), lightest first.
    faces: Vec<(u16, FontVec)>,
}

impl Fonts {
    /// Font files with their weights.
    pub fn load(files: &[(u16, &std::path::Path)]) -> Result<Self, String> {
        let faces = files
            .iter()
            .map(|(w, p)| {
                let data = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
                Ok((*w, FontVec::try_from_vec(data).map_err(|e| e.to_string())?))
            })
            .collect::<Result<_, String>>()?;
        Ok(Self { faces })
    }

    fn face(&self, weight: u16) -> &FontVec {
        &self.faces.iter().min_by_key(|(w, _)| w.abs_diff(weight)).expect("at least one font").1
    }
}

/// How far a string reaches.
fn width(f: &FontVec, px: f32, s: &str) -> f32 {
    let f = f.as_scaled(scale(f, px));
    let mut last: Option<GlyphId> = None;
    s.chars()
        .map(|c| {
            let g = f.glyph_id(c);
            let w = f.h_advance(g) + last.map_or(0.0, |l| f.kern(l, g));
            last = Some(g);
            w
        })
        .sum()
}

/// DirectWrite counts the em; ab_glyph the ascent and descent.
fn scale(f: &FontVec, em: f32) -> PxScale {
    PxScale::from(em * f.height_unscaled() / f.units_per_em().unwrap_or(1000.0))
}

fn color(c: Rgba) -> Color {
    Color::from_rgba8(c.0, c.1, c.2, c.3)
}

fn shader(p: &Paint) -> Shader<'static> {
    match *p {
        Paint::Solid(c) => Shader::SolidColor(color(c)),
        Paint::Linear { from, to, a, b } => LinearGradient::new(
            tiny_skia::Point::from_xy(from.0, from.1),
            tiny_skia::Point::from_xy(to.0, to.1),
            vec![GradientStop::new(0.0, color(a)), GradientStop::new(1.0, color(b))],
            SpreadMode::Pad,
            Transform::identity(),
        )
        .unwrap_or(Shader::SolidColor(color(a))),
        Paint::Glow { at, r, color: c } => RadialGradient::new(
            tiny_skia::Point::from_xy(at.0, at.1),
            tiny_skia::Point::from_xy(at.0, at.1),
            r,
            vec![GradientStop::new(0.0, color(c)), GradientStop::new(1.0, color(c.alpha(0.0)))],
            SpreadMode::Pad,
            Transform::identity(),
        )
        .unwrap_or(Shader::SolidColor(color(c.alpha(0.0)))),
    }
}

fn round_rect(r: RectF, radius: f32) -> Option<SkPath> {
    let rad = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    let k = rad * (1.0 - 0.552_285);
    let mut b = PathBuilder::new();
    let (l, t, rt, bt) = (r.x, r.y, r.right(), r.bottom());
    b.move_to(l + rad, t);
    b.line_to(rt - rad, t);
    b.cubic_to(rt - k, t, rt, t + k, rt, t + rad);
    b.line_to(rt, bt - rad);
    b.cubic_to(rt, bt - k, rt - k, bt, rt - rad, bt);
    b.line_to(l + rad, bt);
    b.cubic_to(l + k, bt, l, bt - k, l, bt - rad);
    b.line_to(l, t + rad);
    b.cubic_to(l, t + k, l + k, t, l + rad, t);
    b.close();
    b.finish()
}

fn sk_path(p: &Path) -> Option<SkPath> {
    let mut b = PathBuilder::new();
    for s in &p.0 {
        match *s {
            Seg::Move(p) => b.move_to(p.0, p.1),
            Seg::Line(p) => b.line_to(p.0, p.1),
            Seg::Cubic(x, y, z) => b.cubic_to(x.0, x.1, y.0, y.1, z.0, z.1),
            Seg::Close => b.close(),
        }
    }
    b.finish()
}

struct Layer {
    map: Pixmap,
    rect: RectF,
    radius: f32,
    opacity: f32,
}

/// Draws `scene` onto `onto`, whose corner is the scene's, at `scale`.
pub fn draw(scene: &Scene, images: &Images, fonts: &Fonts, onto: &mut Pixmap, scale: f32) {
    let (w, h) = (onto.width(), onto.height());
    let ts = Transform::from_scale(scale, scale);
    let mut layers: Vec<Layer> = Vec::new();
    let base = std::mem::replace(onto, Pixmap::new(1, 1).expect("a pixel"));
    layers.push(Layer { map: base, rect: RectF::default(), radius: 0.0, opacity: 1.0 });

    for cmd in &scene.cmds {
        let top = &mut layers.last_mut().expect("the base layer").map;
        let paint = |p: &Paint| tiny_skia::Paint { shader: shader(p), anti_alias: true, ..Default::default() };
        let pen = |width: f32| Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
        match cmd {
            Cmd::Fill { rect, radius, paint: p } => {
                if let Some(path) = round_rect(*rect, *radius) {
                    top.fill_path(&path, &paint(p), FillRule::Winding, ts, None);
                }
            }
            Cmd::Stroke { rect, radius, width, paint: p } => {
                if let Some(path) = round_rect(rect.inset(width / 2.0), radius - width / 2.0) {
                    top.stroke_path(&path, &paint(p), &pen(*width), ts, None);
                }
            }
            Cmd::FillPath { path, paint: p } => {
                if let Some(path) = sk_path(path) {
                    top.fill_path(&path, &paint(p), FillRule::Winding, ts, None);
                }
            }
            Cmd::StrokePath { path, width, paint: p } => {
                if let Some(path) = sk_path(path) {
                    top.stroke_path(&path, &paint(p), &pen(*width), ts, None);
                }
            }
            Cmd::Text { text, rect, style, color } => text_into(top, fonts, text, *rect, style, *color, scale),
            Cmd::Field { text, caret, rect, style, color, caret_color } => {
                // Near enough for pictures: no moving aside.
                for (i, line) in text.split('\n').enumerate() {
                    let high = style.size * 1.36;
                    let r = if style.wrap { RectF { y: rect.y + i as f32 * high, ..*rect } } else { *rect };
                    if !style.wrap || r.y + high <= rect.bottom() {
                        text_into(top, fonts, line, r, style, *color, scale);
                    }
                }
                if let Some(at) = caret {
                    let before = &text[..*at];
                    let line = before.matches('\n').count() as f32;
                    let x = rect.x + width(fonts.face(style.weight), style.size * scale, before.rsplit('\n').next().unwrap_or("")) / scale;
                    let y = if style.wrap { rect.y + (line + 0.5) * style.size * 1.33 } else { rect.cy() };
                    if let Some(path) = round_rect(RectF::new(x, y - style.size * 0.65, 1.6, style.size * 1.3), 0.8) {
                        top.fill_path(&path, &paint(&Paint::Solid(*caret_color)), FillRule::Winding, ts, None);
                    }
                }
            }
            Cmd::Image { id, rect, radius } => {
                let Some(pic) = images.get(*id).and_then(to_pixmap) else { continue };
                let k = (rect.w / pic.width() as f32).max(rect.h / pic.height() as f32);
                let (dx, dy) = (rect.cx() - pic.width() as f32 * k / 2.0, rect.cy() - pic.height() as f32 * k / 2.0);
                let shader = Pattern::new(pic.as_ref(), SpreadMode::Pad, FilterQuality::Bicubic, 1.0, Transform::from_row(k, 0.0, 0.0, k, dx, dy));
                if let Some(path) = round_rect(*rect, *radius) {
                    top.fill_path(&path, &tiny_skia::Paint { shader, anti_alias: true, ..Default::default() }, FillRule::Winding, ts, None);
                }
            }
            Cmd::Push { rect, radius, opacity } => {
                layers.push(Layer { map: Pixmap::new(w, h).expect("a layer"), rect: *rect, radius: *radius, opacity: *opacity });
            }
            Cmd::Soft { rect, cmds } => {
                let half = scale / 2.0;
                let mut m = Pixmap::new((rect.w * half).ceil() as u32, (rect.h * half).ceil() as u32).expect("a layer");
                let mut own = Scene { cmds: cmds.to_vec() };
                own.shift(0, -rect.x, -rect.y);
                draw(&own, images, fonts, &mut m, half);
                let how = PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() };
                top.draw_pixmap(0, 0, m.as_ref(), &how, Transform::from_row(2.0, 0.0, 0.0, 2.0, rect.x * scale, rect.y * scale), None);
            }
            Cmd::Pop => {
                if layers.len() < 2 {
                    continue;
                }
                let Some(l) = layers.pop() else { continue };
                let mut mask = Mask::new(w, h).expect("a mask");
                if let Some(path) = round_rect(l.rect, l.radius) {
                    mask.fill_path(&path, FillRule::Winding, true, ts);
                }
                let under = &mut layers.last_mut().expect("the layer under it").map;
                under.draw_pixmap(0, 0, l.map.as_ref(), &PixmapPaint { opacity: l.opacity, ..Default::default() }, Transform::identity(), Some(&mask));
            }
        }
    }
    assert_eq!(layers.len(), 1, "every Push needs its Pop");
    *onto = layers.remove(0).map;
}

fn to_pixmap(p: &Arc<crate::scene::Picture>) -> Option<Pixmap> {
    let rgba = p.bgra.as_chunks::<4>().0.iter().flat_map(|c| [c[2], c[1], c[0], c[3]]).collect();
    Pixmap::from_vec(rgba, tiny_skia::IntSize::from_wh(p.width, p.height)?)
}

fn text_into(map: &mut Pixmap, fonts: &Fonts, text: &str, r: RectF, st: &TextStyle, c: Rgba, k: f32) {
    let f = fonts.face(st.weight);
    let px = st.size * k;
    let (w, line) = (r.w * k, px * 1.33);
    let mut lines: Vec<String> = Vec::new();
    if st.wrap {
        let mut cur = String::new();
        for word in text.split(' ') {
            let longer = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
            if width(f, px, &longer) > w && !cur.is_empty() {
                lines.push(std::mem::replace(&mut cur, word.to_string()));
            } else {
                cur = longer;
            }
        }
        lines.push(cur);
    } else if width(f, px, text) > w + 0.5 {
        let mut s: String = text.into();
        while !s.is_empty() && width(f, px, &format!("{}…", s.trim_end())) > w {
            s.pop();
        }
        lines.push(format!("{}…", s.trim_end()));
    } else {
        lines.push(text.into());
    }
    let sf = f.as_scaled(scale(f, px));
    let top = if st.wrap { r.y * k } else { r.cy() * k - line / 2.0 };
    for (i, s) in lines.iter().enumerate() {
        let lw = width(f, px, s);
        let mut x = r.x * k
            + match st.align {
                Align::Left => 0.0,
                Align::Center => (w - lw) / 2.0,
                Align::Right => w - lw,
            };
        let base = top + line * i as f32 + (line - (sf.ascent() - sf.descent())) / 2.0 + sf.ascent();
        let mut last = None;
        for ch in s.chars() {
            let g = sf.glyph_id(ch);
            x += last.map_or(0.0, |l| sf.kern(l, g));
            last = Some(g);
            if let Some(o) = f.outline_glyph(g.with_scale_and_position(scale(f, px), point(x, base))) {
                let b = o.px_bounds();
                let (mw, mh) = (map.width() as i32, map.height() as i32);
                let data = map.pixels_mut();
                o.draw(|gx, gy, cover| {
                    let (px, py) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
                    if px < 0 || py < 0 || px >= mw || py >= mh {
                        return;
                    }
                    let d = &mut data[(py * mw + px) as usize];
                    let a = cover.clamp(0.0, 1.0) * f32::from(c.3) / 255.0;
                    let over = |src: u8, dst: u8| (f32::from(src) * a + f32::from(dst) * (1.0 - a)).round() as u8;
                    let alpha = (255.0 * a + f32::from(d.alpha()) * (1.0 - a)).round() as u8;
                    let ch = |s, d| over(s, d).min(alpha);
                    *d = PremultipliedColorU8::from_rgba(ch(c.0, d.red()), ch(c.1, d.green()), ch(c.2, d.blue()), alpha).unwrap_or(*d);
                });
            }
            x += sf.h_advance(g);
        }
    }
}

/// The text of `scene` that doesn't fit its rectangle, for layout tests.
pub fn cut_words(scene: &Scene, fonts: &Fonts) -> Vec<String> {
    scene
        .cmds
        .iter()
        .filter_map(|c| match c {
            Cmd::Text { text, rect, style, .. } if !style.wrap && width(fonts.face(style.weight), style.size, text) > rect.w + 0.5 => Some(text.clone()),
            _ => None,
        })
        .collect()
}

/// What liquid glass shows: `map` under `body`, diffused by `soft` units and
/// bent at its rim.
pub fn refract(map: &mut Pixmap, shape: Shape, beads: &[Bead], soft: f32, k: f32) {
    let body = shape.bounds();
    let (x0, y0) = ((body.x * k).round() as i32, (body.y * k).round() as i32);
    let (w, h) = ((body.w * k).round() as u32, (body.h * k).round() as u32);
    let mut m = crate::lens::of(w, h, k, &shape);
    m.lay(w, h, k, beads);
    let mut sharp = map.clone();
    frost(&mut sharp, shape, k, (crate::lens::FINE * k) as usize);
    // Three boxes of `r` come near a Gauss of the same width.
    frost(map, shape, k, (soft * k) as usize);
    let (mw, mh) = (map.width() as i32, map.height() as i32);
    let vivid = |c: [f32; 3]| {
        let grey = 0.213 * c[0] + 0.715 * c[1] + 0.072 * c[2];
        c.map(|v| (grey + (v - grey) * 1.35).clamp(0.0, 255.0))
    };
    let frosted = map.clone();
    let mut bent = Pixmap::new(mw as u32, mh as u32).expect("a layer");
    for i in 0..(w * h) as usize {
        let (x, y) = (x0 + (i as u32 % w) as i32, y0 + (i as u32 / w) as i32);
        if x < 0 || y < 0 || x >= mw || y >= mh {
            continue;
        }
        let o = &m.bend[i * 4..];
        let from = |split: f32| {
            let go = |v: u8| ((f32::from(v) - 128.0) / 255.0 * crate::lens::SPAN * split * k) as i32;
            let (sx, sy) = ((x + go(o[2])).clamp(0, mw - 1), (y + go(o[1])).clamp(0, mh - 1));
            sharp.pixels()[(sy * mw + sx) as usize]
        };
        let s = crate::lens::SPLIT;
        let clear = [f32::from(from(1.0 + s).red()), f32::from(from(1.0).green()), f32::from(from(1.0 - s).blue())];
        let f = frosted.pixels()[(y * mw + x) as usize];
        let much = f32::from(m.soft[i * 4 + 3]) / 255.0;
        let mixed = vivid(std::array::from_fn(|c| clear[c] + ([f.red(), f.green(), f.blue()][c] as f32 - clear[c]) * much));
        bent.pixels_mut()[(y * mw + x) as usize] = PremultipliedColorU8::from_rgba(mixed[0] as u8, mixed[1] as u8, mixed[2] as u8, 255).expect("opaque");
    }
    let Some(path) = outline(shape) else { return };
    let mut mask = Mask::new(mw as u32, mh as u32).expect("a mask");
    mask.fill_path(&path, FillRule::Winding, true, Transform::from_scale(k, k));
    map.draw_pixmap(0, 0, bent.as_ref(), &PixmapPaint::default(), Transform::identity(), Some(&mask));
}

/// The light on the rim, over everything else.
pub fn rim_light(map: &mut Pixmap, shape: Shape, beads: &[Bead], k: f32) {
    let body = shape.bounds();
    let (w, h) = ((body.w * k).round() as u32, (body.h * k).round() as u32);
    let mut m = crate::lens::of(w, h, k, &shape);
    m.lay(w, h, k, beads);
    let light = m.light;
    let Some(p) = tiny_skia::IntSize::from_wh(w, h).and_then(|s| Pixmap::from_vec(light, s)) else { return };
    let Some(path) = outline(shape) else { return };
    let mut mask = Mask::new(map.width(), map.height()).expect("a mask");
    mask.fill_path(&path, FillRule::Winding, true, Transform::from_scale(k, k));
    map.draw_pixmap((body.x * k).round() as i32, (body.y * k).round() as i32, p.as_ref(), &PixmapPaint::default(), Transform::identity(), Some(&mask));
}

fn outline(s: Shape) -> Option<SkPath> {
    s.outline().map_or_else(|| round_rect(s.rect, s.radius), |p| sk_path(&p))
}

/// What glass shows: `map` under `shape`, blurred by `reach` pixels.
pub fn frost(map: &mut Pixmap, shape: Shape, k: f32, reach: usize) {
    let (w, h) = (map.width() as usize, map.height() as usize);
    let mut src: Vec<[f32; 3]> = map.pixels().iter().map(|p| [f32::from(p.red()), f32::from(p.green()), f32::from(p.blue())]).collect();
    for _ in 0..3 {
        for across in [true, false] {
            let (outer, inner, step, jump) = if across { (h, w, 1, w) } else { (w, h, w, 1) };
            let mut out = src.clone();
            for o in 0..outer {
                let at = |i: usize| o * jump + i * step;
                let mut sum = [0f32; 3];
                let take = |sum: &mut [f32; 3], i: usize, sign: f32| (0..3).for_each(|c| sum[c] += sign * src[at(i)][c]);
                let n = (2 * reach + 1) as f32;
                (0..2 * reach + 1).for_each(|i| take(&mut sum, i.saturating_sub(reach).min(inner - 1), 1.0));
                for i in 0..inner {
                    out[at(i)] = sum.map(|s| s / n);
                    take(&mut sum, i.saturating_sub(reach), -1.0);
                    take(&mut sum, (i + reach + 1).min(inner - 1), 1.0);
                }
            }
            src = out;
        }
    }
    let data = src.iter().flat_map(|p| [p[0] as u8, p[1] as u8, p[2] as u8, 255]).collect();
    let Some(blurred) = tiny_skia::IntSize::from_wh(w as u32, h as u32).and_then(|s| Pixmap::from_vec(data, s)) else { return };
    let Some(path) = outline(shape) else { return };
    let mut mask = Mask::new(w as u32, h as u32).expect("a mask");
    mask.fill_path(&path, FillRule::Winding, true, Transform::from_scale(k, k));
    map.draw_pixmap(0, 0, blurred.as_ref(), &PixmapPaint::default(), Transform::identity(), Some(&mask));
}
