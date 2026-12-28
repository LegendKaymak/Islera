//! What the portable part of a picture costs:
//! `cargo run --release -p hdx-island --example bench`
use hdx_core::RectF;
use hdx_core::config::Config;
use hdx_core::dock::{App, Window};
use hdx_core::i18n::{Lang, Tr};
use hdx_core::theme::{Found, ThemeId, resolve};
use hdx_island::*;
use hdx_renderer::lens::{Bead, Maps};
use std::time::Instant;
fn time(name: &str, n: u32, mut f: impl FnMut(u32)) {
    for i in 0..n / 4 {
        f(i)
    }
    let t = Instant::now();
    for i in 0..n {
        f(i)
    }
    println!("{name}: {:.1} µs", t.elapsed().as_secs_f64() * 1e6 / f64::from(n));
}
fn main() {
    let mut m = Maps::default();
    time("maps island open 700x325", 400, |i| m.make(700 + i % 7, 325, 1.25, 30.0, None));
    let beads: Vec<Bead> = (0..8).map(|i| Bead { rect: RectF::new(10.0 + i as f32 * 60.0, 5.0, 36.0, 36.0), radius: 18.0 }).collect();
    time("maps dock 1100x58", 400, |i| {
        m.make(1100 + i % 7, 58, 1.25, 18.0, None);
        m.lay(1100 + i % 7, 58, 1.25, &beads)
    });
    let mut n = Maps::default();
    n.make(1100, 58, 1.25, 18.0, None);
    time("only the beads", 400, |_| n.lay(1100, 58, 1.25, &beads));
    let mut c = Config::default();
    c.appearance.theme = ThemeId::LiquidGlass;
    c.dock.enabled = true;
    let t = resolve(&c.appearance, &Found::default());
    let tr = Tr::new(Lang::Tr, "");
    let apps: Vec<App> = (0..14)
        .map(|i| App { key: format!("a{i}"), name: format!("Uygulama {i}"), shortcut: None, icon_of: format!("a{i}"), windows: vec![Window::default()], pinned: true })
        .collect();
    // With their pictures, as it is a moment after the start.
    let images = apps.iter().enumerate().map(|(i, a)| (a.icon_of.clone(), Logo { id: i as u64, full: i % 2 == 0 })).collect();
    let dm = DockModel { apps, images, ..Default::default() };
    let mut d = Dock::default();
    d.pointer_moved(400.0, 100.0);
    time("dock frame", 4000, |_| {
        d.step(0.008, &c, true);
        std::hint::black_box(d.frame(&dm, &c, &t, tr));
    });
    let model = Model::default();
    let mut i = Island::default();
    time("island closed frame", 4000, |_| {
        i.step(0.008, &model, &c, &t, true);
        std::hint::black_box(i.frame(&model, &c, &t, tr));
    });
    i.toggle(&model, &c);
    time("island open frame", 4000, |_| {
        i.step(0.008, &model, &c, &t, true);
        std::hint::black_box(i.frame(&model, &c, &t, tr));
    });
    // What a look at the screen costs besides the copy itself.
    let px = vec![7u8; 700 * 325 * 4];
    time("hash of 700x325", 400, |_| {
        let (mut s, mut l) = (1u64, 0u64);
        for p in px.as_chunks::<4>().0.iter().step_by(7) {
            s = (s ^ u64::from(u32::from_le_bytes([p[0], p[1], p[2], 0]))).wrapping_mul(0x0100_0000_01b3);
            l += u64::from(p[0]) + 6 * u64::from(p[1]);
        }
        std::hint::black_box((s, l));
    });
}
