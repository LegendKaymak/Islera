//! What the pictures and the films are made of.

use hdx_core::theme::{Backdrop, Theme};
use hdx_renderer::lens::Bead;
use hdx_renderer::path::Shape;
use hdx_renderer::preview::{Fonts, draw, frost, refract, rim_light};
use hdx_renderer::{Images, Picture, Scene};
use tiny_skia::{Color, FillRule, GradientStop, LinearGradient, Paint, PathBuilder, Pixmap, Point, Rect, SpreadMode, Transform};

/// A desktop with something to bend and to frost.
pub fn wallpaper(w: u32, h: u32) -> Pixmap {
    let mut m = Pixmap::new(w, h).unwrap();
    let c = |v: u32| Color::from_rgba8((v >> 16) as u8, (v >> 8) as u8, v as u8, 255);
    let grad = |a, b, x: f32, y: f32| {
        LinearGradient::new(
            Point::from_xy(0.0, 0.0),
            Point::from_xy(x, y),
            vec![GradientStop::new(0.0, c(a)), GradientStop::new(1.0, c(b))],
            SpreadMode::Pad,
            Transform::identity(),
        )
        .unwrap()
    };
    let (fw, fh) = (w as f32, h as f32);
    let full = Rect::from_xywh(0.0, 0.0, fw, fh).unwrap();
    m.fill_rect(full, &Paint { shader: grad(0x2C6E8F, 0xE8A07A, fw, fh), ..Default::default() }, Transform::identity(), None);
    for (i, (col, y)) in [(0x1E4F6B, 0.45), (0x163B52, 0.62), (0x0F2A3C, 0.8)].into_iter().enumerate() {
        let mut p = PathBuilder::new();
        p.move_to(0.0, fh);
        p.line_to(0.0, fh * y);
        let s = i as f32 * 0.13;
        p.cubic_to(fw * (0.2 + s), fh * (y - 0.35), fw * (0.35 + s), fh * (y + 0.25), fw * (0.6 + s * 0.5), fh * (y - 0.05));
        p.cubic_to(fw * (0.8 + s * 0.3), fh * (y - 0.25), fw * 0.9, fh * (y + 0.1), fw, fh * (y - 0.08));
        p.line_to(fw, fh);
        p.close();
        m.fill_path(
            &p.finish().unwrap(),
            &Paint { shader: tiny_skia::Shader::SolidColor(c(col)), anti_alias: true, ..Default::default() },
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
    let mut p = PathBuilder::new();
    p.push_circle(fw * 0.72, fh * 0.3, fh * 0.11);
    m.fill_path(
        &p.finish().unwrap(),
        &Paint { shader: tiny_skia::Shader::SolidColor(c(0xFFE3B8)), anti_alias: true, ..Default::default() },
        FillRule::Winding,
        Transform::identity(),
        None,
    );
    m
}

/// The cover of a song that isn't one.
pub fn artwork() -> Picture {
    let n = 256u32;
    let mut m = Pixmap::new(n, n).unwrap();
    let c = |v: u32| Color::from_rgba8((v >> 16) as u8, (v >> 8) as u8, v as u8, 255);
    m.fill(c(0x1B1F4A));
    for (r, col) in [(118.0, 0xE4572E), (88.0, 0xF3A712), (58.0, 0xF7E7CE), (28.0, 0x1B1F4A)] {
        let mut p = PathBuilder::new();
        p.push_circle(128.0, 190.0, r);
        m.fill_path(
            &p.finish().unwrap(),
            &Paint { shader: tiny_skia::Shader::SolidColor(c(col)), anti_alias: true, ..Default::default() },
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
    Picture { width: n, height: n, bgra: m.data().as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0], p[3]]).collect() }
}

/// A pane as it is on Windows: what is behind it, bent or frosted, the pane,
/// the light on its rim, and what lies on it.
#[allow(dead_code)]
#[allow(clippy::too_many_arguments)]
pub fn show(m: &mut Pixmap, scene: &Scene, pane: usize, shape: Shape, beads: &[Bead], t: &Theme, images: &Images, fonts: &Fonts, k: f32) {
    if t.backdrop == Backdrop::Liquid {
        refract(m, shape, beads, t.soft, k);
    } else if t.backdrop == Backdrop::Blur {
        frost(m, shape, k, 22);
    }
    let (pane, on) = scene.cmds.split_at(pane);
    draw(&Scene { cmds: pane.to_vec() }, images, fonts, m, k);
    if t.backdrop == Backdrop::Liquid {
        rim_light(m, shape, beads, k);
    }
    draw(&Scene { cmds: on.to_vec() }, images, fonts, m, k);
}
