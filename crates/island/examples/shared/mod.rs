//! What the pictures and the films are made of.

use hdx_core::RectF;
use hdx_core::theme::{Backdrop, Theme};
use hdx_renderer::lens::Bead;
use hdx_renderer::path::Shape;
use hdx_renderer::preview::{Fonts, draw, frost, refract, rim_light};
use hdx_renderer::{Images, Picture, Scene};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Transform};

/// A desktop with something to bend and to frost.
pub fn wallpaper(w: u32, h: u32) -> Pixmap {
    let mut m = Pixmap::new(w, h).unwrap();
    let mut s = Scene::default();
    s.seaside(RectF::new(0.0, 0.0, w as f32, h as f32), 0.0);
    draw(&s, &Images::default(), &Fonts::load(&[]).unwrap(), &mut m, 1.0);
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
