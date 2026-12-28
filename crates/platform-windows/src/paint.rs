//! Draws a `Scene` with Direct2D and DirectWrite.
//! Surface placement, text formats and gradients follow PixelPerch
//! `src/ui/painter.rs` (MIT).

use std::collections::HashMap;
use std::mem::ManuallyDrop;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use hdx_core::{RectF, Rgba};
use hdx_renderer::path::Seg;
use hdx_renderer::{Align, Cmd, Images, Paint, Path, Picture, TextStyle};
use windows::Foundation::Numerics::{Matrix3x2, Vector2};
use windows::Win32::Foundation::D2DERR_RECREATE_TARGET;
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BEZIER_SEGMENT, D2D1_COLOR_F, D2D1_COMPOSITE_MODE_SOURCE_OVER, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED,
    D2D1_FIGURE_END_OPEN, D2D1_FILL_MODE_WINDING, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_PROPERTIES1, D2D1_CAP_STYLE_ROUND, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_EXTEND_MODE_CLAMP,
    D2D1_GAMMA_2_2, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1, D2D1_LINE_JOIN_ROUND,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
    ID2D1Bitmap1, ID2D1Brush, ID2D1DeviceContext, ID2D1Factory, ID2D1Factory1, ID2D1Geometry, ID2D1GradientStopCollection, ID2D1PathGeometry, ID2D1RenderTarget, ID2D1StrokeStyle,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_HIT_TEST_METRICS, DWRITE_LINE_SPACING_METHOD_UNIFORM, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP, IDWriteFactory, IDWriteTextFormat,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::{DXGI_ERROR_DEVICE_HUNG, DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET};
use windows::core::{HSTRING, Interface, Result, w};

use crate::graphics::{Glass, How};
use crate::liquid::Liquid;

type FormatKey = (u32, u16, Align, bool, bool);

/// What a pane of liquid glass is cut to, if not to its shape, and how much of
/// it is to be seen.
#[derive(Clone, Copy)]
pub struct Cut<'a> {
    pub outline: Option<&'a Path>,
    pub seen: f32,
}

impl Cut<'_> {
    pub const WHOLE: Cut<'static> = Cut { outline: None, seen: 1.0 };
}

/// A soft layer: what it shows, at how many pixels to a unit.
pub struct Soft {
    pub cmds: Arc<Vec<Cmd>>,
    pub scale: f32,
    pub picture: ID2D1Bitmap1,
}

/// What outlives a single picture.
pub struct Resources {
    formats: HashMap<FormatKey, IDWriteTextFormat>,
    bitmaps: HashMap<u64, ID2D1Bitmap1>,
    /// The two ends of a gradient; the same few come back in every picture.
    stops: HashMap<(Rgba, Rgba), ID2D1GradientStopCollection>,
    pen: ID2D1StrokeStyle,
    font: String,
}

impl Resources {
    pub fn new(factory: &ID2D1Factory1) -> Result<Self> {
        let round = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            dashCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            miterLimit: 10.0,
            ..Default::default()
        };
        // The plain factory's overload.
        let plain: ID2D1Factory = factory.cast()?;
        // SAFETY: a plain COM call with a valid description.
        let pen = unsafe { plain.CreateStrokeStyle(&round, None)? };
        Ok(Self { formats: HashMap::new(), bitmaps: HashMap::new(), stops: HashMap::new(), pen, font: String::new() })
    }

    pub fn font(&self) -> &str {
        &self.font
    }

    pub fn set_font(&mut self, name: &str) {
        if name != self.font {
            self.font = name.into();
            self.formats.clear();
        }
    }
}

/// Whether the device is gone, with all that was made on it.
fn is_lost(e: &windows::core::Error) -> bool {
    [D2DERR_RECREATE_TARGET, DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET, DXGI_ERROR_DEVICE_HUNG].contains(&e.code())
}

enum Pushed {
    Clip,
    Layer,
}

pub struct Painter<'a> {
    ctx: &'a ID2D1DeviceContext,
    factory: &'a ID2D1Factory1,
    dwrite: &'a IDWriteFactory,
    res: &'a mut Resources,
    pushed: Vec<Pushed>,
    /// Only what reaches into this is drawn, in units; everything without it.
    pub only: Option<RectF>,
    /// The soft layers of the scene, drawn already.
    pub soft: &'a [Soft],
}

fn color(c: Rgba) -> D2D1_COLOR_F {
    let f = |v: u8| f32::from(v) / 255.0;
    D2D1_COLOR_F { r: f(c.0), g: f(c.1), b: f(c.2), a: f(c.3) }
}

fn rect(r: RectF) -> D2D_RECT_F {
    D2D_RECT_F { left: r.x, top: r.y, right: r.right(), bottom: r.bottom() }
}

fn rounded(r: RectF, radius: f32) -> D2D1_ROUNDED_RECT {
    let radius = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    D2D1_ROUNDED_RECT { rect: rect(r), radiusX: radius, radiusY: radius }
}

fn v((x, y): (f32, f32)) -> Vector2 {
    Vector2 { x, y }
}

// SAFETY, for all of this: `ctx` is between BeginDraw and EndDraw (see
// `Canvas::draw`), every object drawn with comes from its device or factory,
// and every pointer is to a local that outlives its call.
impl<'a> Painter<'a> {
    /// The surface may be part of a larger one: `offset` is where ours
    /// starts. The scale is in the transform and not in the DPI, so text
    /// isn't rounded to another place each time (as PixelPerch found out).
    pub fn new(ctx: &'a ID2D1DeviceContext, factory: &'a ID2D1Factory1, dwrite: &'a IDWriteFactory, res: &'a mut Resources, scale: f32, offset: POINT) -> Result<Self> {
        unsafe {
            ctx.SetDpi(96.0, 96.0);
            ctx.SetTransform(&Matrix3x2 { m11: scale, m12: 0.0, m21: 0.0, m22: scale, m31: offset.x as f32, m32: offset.y as f32 });
            ctx.Clear(Some(&D2D1_COLOR_F::default()));
            // ClearType needs to know what is behind; here that is the desktop.
            ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        }
        Ok(Self { ctx, factory, dwrite, res, pushed: Vec::new(), only: None, soft: &[] })
    }

    pub fn scene(&mut self, cmds: &[Cmd], images: &Images) -> Result<()> {
        self.res.bitmaps.retain(|id, _| images.get(*id).is_some());
        // One thing that can't be drawn is left out; it is no reason to begin
        // everything anew, unless the graphics card itself is gone.
        let (only, mut left_out) = (self.only, 0_u32);
        let seen = cmds.iter().filter(|c| {
            let Some(only) = only else { return true };
            match c {
                // All that is within a cut is cut to it.
                Cmd::Push { .. } if left_out > 0 => left_out += 1,
                Cmd::Push { rect, .. } if !rect.touches(&only) => left_out = 1,
                Cmd::Pop if left_out > 0 => {
                    left_out -= 1;
                    return false;
                }
                _ => {}
            }
            left_out == 0 && c.reach().is_none_or(|r| r.touches(&only))
        });
        let drawn = seen.collect::<Vec<_>>().into_iter().try_for_each(|c| match self.cmd(c, images) {
            Err(e) if !is_lost(&e) => {
                static TOLD: AtomicBool = AtomicBool::new(false);
                if !TOLD.swap(true, Ordering::Relaxed) {
                    let mut what = format!("{c:?}");
                    what.truncate(what.char_indices().nth(160).map_or(what.len(), |(i, _)| i));
                    crate::log::write(&format!("left out of a picture ({e}): {what}"));
                }
                Ok(())
            }
            r => r,
        });
        // Whatever happened, the context goes back as it came.
        while !self.pushed.is_empty() {
            self.pop();
        }
        drawn
    }

    /// The desktop as liquid glass shows it, before anything else is drawn
    /// there; cut to `cut`, and only as much there as it says.
    pub fn liquid(&mut self, l: &mut Liquid, g: Glass, cut: Cut, scale: f32, offset: POINT) -> Result<()> {
        let How::Liquid { soft, fallback } = g.how else { return Ok(()) };
        let Some(seen) = l.layers(self.ctx, scale, g.shape, soft)? else {
            // A locked desktop or a failed capture must not expose unblurred text.
            let brush = self.brush(&Paint::Solid(fallback.alpha(1.0)))?;
            let r = g.shape.bounds();
            return self.within(g, cut, scale, offset, |ctx, at| unsafe {
                ctx.FillRectangle(&rect(RectF::new(at.x - 1.0, at.y - 1.0, r.w * scale + 2.0, r.h * scale + 2.0)), &brush);
            });
        };
        self.within(g, cut, scale, offset, |ctx, at| unsafe {
            ctx.DrawImage(&seen.clear, Some(&at), None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
            ctx.DrawImage(&seen.soft, Some(&at), None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
        })
    }

    /// The light on the glass's rim, over everything else.
    pub fn rim(&mut self, l: &Liquid, g: Glass, cut: Cut, scale: f32, offset: POINT) -> Result<()> {
        let Some(light) = l.rim() else { return Ok(()) };
        self.within(g, cut, scale, offset, |ctx, at| unsafe {
            ctx.DrawImage(light, Some(&at), None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
        })
    }

    /// Draws pictures that have the screen's size already, pixel for pixel,
    /// cut to the body's shape. They get told where its corner is.
    fn within(&mut self, g: Glass, cut: Cut, scale: f32, offset: POINT, pictures: impl FnOnce(&ID2D1DeviceContext, Vector2)) -> Result<()> {
        let r = g.shape.bounds();
        let own = g.shape.outline();
        let shape: ID2D1Geometry = match cut.outline.or(own.as_ref()) {
            Some(path) => self.geometry(path)?.cast()?,
            None => unsafe { self.factory.CreateRoundedRectangleGeometry(&rounded(r, g.shape.radius))?.cast()? },
        };
        unsafe {
            let mut how = D2D1_LAYER_PARAMETERS1 {
                contentBounds: rect(r),
                geometricMask: ManuallyDrop::new(Some(shape)),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: cut.seen,
                opacityBrush: ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS1_NONE,
            };
            self.ctx.PushLayer(&how, None);
            ManuallyDrop::drop(&mut how.geometricMask);
            let mut was = Matrix3x2::default();
            self.ctx.GetTransform(&mut was);
            self.ctx.SetTransform(&Matrix3x2 { m11: 1.0, m12: 0.0, m21: 0.0, m22: 1.0, m31: offset.x as f32, m32: offset.y as f32 });
            pictures(self.ctx, v(((r.x * scale).round(), (r.y * scale).round())));
            self.ctx.SetTransform(&was);
            self.ctx.PopLayer();
        }
        Ok(())
    }

    fn cmd(&mut self, c: &Cmd, images: &Images) -> Result<()> {
        // What grows out of nothing begins with words of no size, which
        // DirectWrite takes for a mistake.
        if let Cmd::Text { style, .. } | Cmd::Field { style, .. } = c
            && (style.size.is_nan() || style.size < 0.3)
        {
            return Ok(());
        }
        unsafe {
            match c {
                Cmd::Fill { rect: r, radius, paint } => {
                    let b = self.brush(paint)?;
                    if *radius > 0.0 { self.ctx.FillRoundedRectangle(&rounded(*r, *radius), &b) } else { self.ctx.FillRectangle(&rect(*r), &b) }
                }
                Cmd::Stroke { rect: r, radius, width, paint } => {
                    let b = self.brush(paint)?;
                    let half = width / 2.0;
                    self.ctx.DrawRoundedRectangle(&rounded(r.inset(half), radius - half), &b, *width, None);
                }
                Cmd::FillPath { path, paint } => {
                    let b = self.brush(paint)?;
                    self.ctx.FillGeometry(&self.geometry(path)?, &b, None);
                }
                Cmd::StrokePath { path, width, paint } => {
                    let b = self.brush(paint)?;
                    self.ctx.DrawGeometry(&self.geometry(path)?, &b, *width, &self.res.pen);
                }
                Cmd::Text { text, rect: r, style, color } => {
                    let b = self.brush(&Paint::Solid(*color))?;
                    let f = self.format(style)?;
                    let text: Vec<u16> = text.encode_utf16().collect();
                    self.ctx.DrawText(&text, &f, &rect(*r), &b, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, DWRITE_MEASURING_MODE_NATURAL);
                }
                Cmd::Field { text, caret, rect: r, style, color, caret_color } => {
                    let f = self.format(style)?;
                    let units: Vec<u16> = text.encode_utf16().collect();
                    // Long lines run on; the caret decides what is in sight.
                    let wide = if style.wrap { r.w } else { 100_000.0 };
                    let l = self.dwrite.CreateTextLayout(&units, &f, wide, r.h)?;
                    let (mut dx, mut dy, mut line) = (0.0, 0.0, None);
                    if let Some(at) = caret {
                        let at = text[..*at].encode_utf16().count() as u32;
                        let (mut x, mut y, mut m) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default());
                        l.HitTestTextPosition(at, false, &mut x, &mut y, &mut m)?;
                        dx = if style.wrap { 0.0 } else { (x + 3.0 - r.w).max(0.0) };
                        dy = if style.wrap { (y + m.height - r.h).max(0.0) } else { 0.0 };
                        let high = style.size * 1.3;
                        line = Some(RectF::new(r.x + x - dx, r.y + y - dy + (m.height - high) / 2.0, 1.6, high));
                    }
                    self.push(RectF { x: r.x - 2.0, w: r.w + 4.0, ..*r }, 0.0, 1.0)?;
                    let b = self.brush(&Paint::Solid(*color))?;
                    self.ctx.DrawTextLayout(v((r.x - dx, r.y - dy)), &l, &b, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
                    if let Some(c) = line {
                        let b = self.brush(&Paint::Solid(*caret_color))?;
                        self.ctx.FillRoundedRectangle(&rounded(c, 0.8), &b);
                    }
                    self.pop();
                }
                Cmd::Image { id, rect: r, radius } => {
                    let Some(p) = images.get(*id) else { return Ok(()) };
                    let bmp = self.bitmap(*id, p)?;
                    let k = (r.w / p.width as f32).max(r.h / p.height as f32);
                    // Cut by a round edge it reaches a little past it: its own
                    // edge is soft and would show as a pale seam.
                    let past = if *radius > 0.0 { 1.0 + 2.0 / r.w.min(r.h).max(8.0) } else { 1.0 };
                    let whole = r.centered(p.width as f32 * k * past, p.height as f32 * k * past);
                    self.push(*r, *radius, 1.0)?;
                    self.ctx.DrawBitmap(&bmp, Some(&rect(whole)), 1.0, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None, None);
                    self.pop();
                }
                Cmd::Push { rect, radius, opacity } => self.push(*rect, *radius, *opacity)?,
                Cmd::Pop => self.pop(),
                Cmd::Soft { rect: r, cmds } => {
                    let Some(s) = self.soft.iter().find(|s| Arc::ptr_eq(&s.cmds, cmds)) else { return Ok(()) };
                    let size = s.picture.GetPixelSize();
                    let to = RectF::new(r.x, r.y, size.width as f32 / s.scale, size.height as f32 / s.scale);
                    self.ctx.DrawBitmap(&s.picture, Some(&rect(to)), 1.0, D2D1_INTERPOLATION_MODE_LINEAR, None, None);
                }
            }
        }
        Ok(())
    }

    fn push(&mut self, r: RectF, radius: f32, opacity: f32) -> Result<()> {
        unsafe {
            if radius <= 0.0 && opacity >= 1.0 {
                self.ctx.PushAxisAlignedClip(&rect(r), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                self.pushed.push(Pushed::Clip);
                return Ok(());
            }
            let mask: ID2D1Geometry = self.factory.CreateRoundedRectangleGeometry(&rounded(r, radius))?.cast()?;
            let mut how = D2D1_LAYER_PARAMETERS1 {
                contentBounds: rect(r),
                geometricMask: ManuallyDrop::new(Some(mask)),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity,
                opacityBrush: ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS1_NONE,
            };
            self.ctx.PushLayer(&how, None);
            // The context holds its own reference now.
            ManuallyDrop::drop(&mut how.geometricMask);
            self.pushed.push(Pushed::Layer);
        }
        Ok(())
    }

    fn pop(&mut self) {
        unsafe {
            match self.pushed.pop() {
                Some(Pushed::Clip) => self.ctx.PopAxisAlignedClip(),
                Some(Pushed::Layer) => self.ctx.PopLayer(),
                None => {}
            }
        }
    }

    fn stops(&mut self, a: Rgba, b: Rgba) -> Result<ID2D1GradientStopCollection> {
        if let Some(s) = self.res.stops.get(&(a, b)) {
            return Ok(s.clone());
        }
        // Colours on their way somewhere pass through many.
        if self.res.stops.len() > 200 {
            self.res.stops.clear();
        }
        let ends = [D2D1_GRADIENT_STOP { position: 0.0, color: color(a) }, D2D1_GRADIENT_STOP { position: 1.0, color: color(b) }];
        // The render target's overload; the context's has more knobs.
        let target: &ID2D1RenderTarget = self.ctx;
        let s = unsafe { target.CreateGradientStopCollection(&ends, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)? };
        self.res.stops.insert((a, b), s.clone());
        Ok(s)
    }

    fn brush(&mut self, p: &Paint) -> Result<ID2D1Brush> {
        unsafe {
            match *p {
                Paint::Solid(c) => self.ctx.CreateSolidColorBrush(&color(c), None)?.cast(),
                Paint::Linear { from, to, a, b } => {
                    let stops = self.stops(a, b)?;
                    self.ctx.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: v(from), endPoint: v(to) }, None, &stops)?.cast()
                }
                Paint::Glow { at, r, color: c } => {
                    let stops = self.stops(c, c.alpha(0.0))?;
                    let shape = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: v(at), gradientOriginOffset: v((0.0, 0.0)), radiusX: r, radiusY: r };
                    self.ctx.CreateRadialGradientBrush(&shape, None, &stops)?.cast()
                }
            }
        }
    }

    fn geometry(&self, p: &Path) -> Result<ID2D1PathGeometry> {
        unsafe {
            let g: ID2D1PathGeometry = self.factory.cast::<ID2D1Factory>()?.CreatePathGeometry()?;
            let sink = g.Open()?;
            sink.SetFillMode(D2D1_FILL_MODE_WINDING);
            let mut open = false;
            for s in &p.0 {
                match *s {
                    Seg::Move(p) => {
                        if open {
                            sink.EndFigure(D2D1_FIGURE_END_OPEN);
                        }
                        sink.BeginFigure(v(p), D2D1_FIGURE_BEGIN_FILLED);
                        open = true;
                    }
                    Seg::Line(p) if open => sink.AddLine(v(p)),
                    Seg::Cubic(a, b, c) if open => sink.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v(a), point2: v(b), point3: v(c) }),
                    Seg::Close if open => {
                        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        open = false;
                    }
                    _ => {}
                }
            }
            if open {
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
            }
            sink.Close()?;
            Ok(g)
        }
    }

    fn format(&mut self, s: &TextStyle) -> Result<IDWriteTextFormat> {
        let key = ((s.size * 10.0) as u32, s.weight, s.align, s.wrap, s.display);
        if let Some(f) = self.res.formats.get(&key) {
            return Ok(f.clone());
        }
        // Words that are zoomed pass through many sizes.
        if self.res.formats.len() > 300 {
            self.res.formats.clear();
        }
        let family = match (self.res.font.as_str(), s.display) {
            // Windows 10 doesn't have the one below.
            ("", _) if crate::system::before_eleven() => "Segoe UI",
            ("", true) => "Segoe UI Variable Display",
            ("", false) => "Segoe UI Variable Text",
            (own, _) => own,
        };
        unsafe {
            let f = self.dwrite.CreateTextFormat(
                &HSTRING::from(family),
                None,
                DWRITE_FONT_WEIGHT(i32::from(s.weight)),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                s.size,
                w!(""),
            )?;
            f.SetTextAlignment(match s.align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            })?;
            if s.wrap {
                f.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
                // The same lines the layouts count with.
                f.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, s.size * 1.36, s.size * 1.08)?;
            } else {
                f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                let sign = self.dwrite.CreateEllipsisTrimmingSign(&f)?;
                f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &sign)?;
            }
            self.res.formats.insert(key, f.clone());
            Ok(f)
        }
    }

    fn bitmap(&mut self, id: u64, p: &Picture) -> Result<ID2D1Bitmap1> {
        if let Some(b) = self.res.bitmaps.get(&id) {
            return Ok(b.clone());
        }
        let how = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
            colorContext: ManuallyDrop::new(None),
        };
        // SAFETY: `bgra` holds `height` rows of `width * 4` bytes.
        let b = unsafe { self.ctx.CreateBitmap(D2D_SIZE_U { width: p.width, height: p.height }, Some(p.bgra.as_ptr().cast()), p.width * 4, &how)? };
        self.res.bitmaps.insert(id, b.clone());
        Ok(b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hdx_core::config::{Config, Tab};
    use hdx_core::dock::{App, Window};
    use hdx_core::i18n::{Lang, Tr};
    use hdx_core::theme::{Found, Theme, ThemeId, resolve};
    use hdx_island::{Dock, DockModel, Island, Model, Status};
    use windows::Win32::Graphics::Direct2D::Common::{D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT};
    use windows::Win32::Graphics::Direct2D::{
        D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1CreateFactory,
    };
    use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
    use windows::Win32::Graphics::DirectWrite::{DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory};
    use windows::Win32::Graphics::Dxgi::IDXGIDevice;

    /// A picture nobody sees, on this machine's own Direct2D.
    struct Easel {
        ctx: ID2D1DeviceContext,
        factory: ID2D1Factory1,
        dwrite: IDWriteFactory,
        res: Resources,
        images: Images,
        n: usize,
    }

    impl Easel {
        fn new() -> Self {
            let d3d = crate::graphics::d3d(None, D3D_DRIVER_TYPE_HARDWARE).or_else(|_| crate::graphics::d3d(None, D3D_DRIVER_TYPE_WARP)).expect("a device");
            // SAFETY: plain COM calls on this thread.
            unsafe {
                let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap();
                let ctx = factory.CreateDevice(&d3d.cast::<IDXGIDevice>().unwrap()).unwrap().CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE).unwrap();
                let how = D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                    bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                    ..Default::default()
                };
                let target = ctx.CreateBitmap(D2D_SIZE_U { width: 1400, height: 900 }, None, 0, &how).unwrap();
                ctx.SetTarget(&target);
                let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).unwrap();
                let res = Resources::new(&factory).unwrap();
                Self { ctx, factory, dwrite, res, images: Images::default(), n: 0 }
            }
        }

        /// Every command by itself, so that a wrong one can be named.
        fn paint(&mut self, what: &str, cmds: &[Cmd]) {
            self.n += 1;
            // SAFETY: BeginDraw and EndDraw are paired.
            unsafe {
                self.ctx.BeginDraw();
                let mut p = Painter::new(&self.ctx, &self.factory, &self.dwrite, &mut self.res, 1.0, POINT::default()).unwrap();
                for c in cmds {
                    // Wine lacks a few calls; Windows doesn't.
                    if let Err(e) = p.cmd(c, &self.images).or_else(|e| if e.code() == windows::Win32::Foundation::E_NOTIMPL { Ok(()) } else { Err(e) }) {
                        panic!("{what}, picture {}: {e}: {c:?}", self.n);
                    }
                }
                while !p.pushed.is_empty() {
                    p.pop();
                }
                self.ctx.EndDraw(None, None).unwrap_or_else(|e| panic!("{what}, picture {}: {e}", self.n));
            }
        }
    }

    fn themes() -> impl Iterator<Item = (Config, Theme)> {
        [ThemeId::LiquidGlass, ThemeId::HyperGlass, ThemeId::Expressive].into_iter().map(|id| {
            let mut cfg = Config::default();
            cfg.appearance.theme = id;
            cfg.dock.enabled = true;
            let t = resolve(&cfg.appearance, &Found::default());
            (cfg, t)
        })
    }

    const STEP: f32 = 1.0 / 60.0;

    #[test]
    fn every_picture_of_the_dock_can_be_drawn_from_its_first_on() {
        let mut e = Easel::new();
        let tr = Tr::new(Lang::Tr, "");
        for (cfg, t) in themes() {
            let app = |n: &str, ids: &[u64]| App {
                key: n.into(),
                name: n.into(),
                icon_of: n.into(),
                windows: ids.iter().map(|id| Window { id: *id, title: n.into(), ..Default::default() }).collect(),
                pinned: true,
                ..Default::default()
            };
            let mut m = DockModel { apps: vec![app("Dosyalar", &[1]), app("Notlar", &[2, 3]), app("Müzik", &[])], front: Some(1), now: 60_000, ..Default::default() };
            m.status = Some(Status::of(&Model { now: 1, online: true, ..Default::default() }, &cfg, tr));
            let mut d = Dock::default();
            d.enter(m.now);
            for i in 0..240 {
                m.now += 16;
                match i {
                    // An app comes, one calls, one leaves, a name is told.
                    60 => m.apps.push(app("Hesap", &[9])),
                    90 => m.calls = vec![3],
                    120 => drop(m.apps.remove(0)),
                    // The pointer rests there: the windows' cards open.
                    150 => {
                        let r = d.app_rect(0).unwrap();
                        d.pointer_moved(r.cx(), r.bottom() - 10.0);
                    }
                    _ => {}
                }
                d.step(STEP, &cfg, true);
                let f = d.frame(&m, &cfg, &t, tr);
                e.paint("dock", &f.scene.cmds);
            }
        }
    }

    #[test]
    fn every_picture_of_start_and_the_menus_can_be_drawn() {
        use hdx_core::config::DockEdge;
        use hdx_island::{Answer, Kind, Menu, MenuFacts, MenuOf, Start, StartModel};
        let mut e = Easel::new();
        let tr = Tr::new(Lang::Tr, "");
        for (cfg, t) in themes() {
            let one = |n: &str| Answer { kind: Kind::App, name: n.into(), detail: String::new(), target: n.into() };
            let m = StartModel { pinned: vec![one("Dosyalar"), one("Müzik")], all: ["Ayarlar", "Kamera", "Posta"].map(one).to_vec(), user: "Kaymak".into(), ..Default::default() };
            let mut s = Start::default();
            s.open(DockEdge::Bottom);
            for _ in 0..60 {
                s.step(STEP, &cfg, true);
                e.paint("Start", &s.frame(&m, &cfg, &t, tr).scene.cmds);
            }
            for of in [MenuOf::Dock, MenuOf::Tray, MenuOf::Start, MenuOf::Quick] {
                let mut menu = Menu::default();
                menu.open(of, &cfg, MenuFacts { battery: true, island: true }, tr);
                menu.room(menu.high(), true);
                for i in 0..40 {
                    let f = menu.frame(&t, tr);
                    menu.pointer_moved(f.body.cx(), f.body.y + f.body.h * i as f32 / 40.0);
                    menu.step(STEP, &cfg, true);
                    e.paint("a menu", &f.scene.cmds);
                }
            }
        }
    }

    #[test]
    fn every_picture_of_the_island_can_be_drawn() {
        let mut e = Easel::new();
        let tr = Tr::new(Lang::Tr, "");
        for (cfg, t) in themes() {
            let mut m = Model { now: 1_000_000, online: true, ..Default::default() };
            m.track = Some(hdx_media::Track { title: "Şarkı".into(), playing: true, duration_ms: 200_000, ..Default::default() });
            let mut i = Island::default();
            let mut play = |i: &mut Island, m: &mut Model, what: &str, n: usize| {
                for _ in 0..n {
                    m.now += 16;
                    i.step(STEP, m, &cfg, &t, true);
                    let f = i.frame(m, &cfg, &t, tr);
                    if let Some(p) = f.shape().outline() {
                        e.paint(what, &[Cmd::FillPath { path: p.into(), paint: Paint::Solid(Rgba::WHITE) }]);
                    }
                    e.paint(what, &f.scene.cmds);
                }
            };
            play(&mut i, &mut m, "closed", 5);
            m.timers.countdown.toggle(m.now);
            play(&mut i, &mut m, "a drop parts", 70);
            m.timers.countdown.reset();
            play(&mut i, &mut m, "a drop comes back", 50);
            for tab in Tab::ALL {
                i.show_tab(tab, &cfg);
                play(&mut i, &mut m, tab.key(), 24);
            }
            i.close();
            play(&mut i, &mut m, "closing", 50);
        }
    }
}
