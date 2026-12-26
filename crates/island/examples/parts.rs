//! Whether a picture of which only the changed part is drawn again is the
//! same as one drawn as a whole: the island and the dock, moving.
//! `cargo run --release -p hdx-island --example parts -- <Inter font folder>`
use std::path::Path;

use hdx_core::config::Config;
use hdx_core::dock::{App, Window};
use hdx_core::i18n::{Lang, Tr};
use hdx_core::theme::{Found, resolve};
use hdx_island::{Dock, DockModel, Island, Model};
use hdx_media::Track;
use hdx_renderer::preview::{Fonts, draw};
use hdx_renderer::scene::changed;
use hdx_renderer::{Images, Scene};
use tiny_skia::Pixmap;

struct Shown {
    map: Pixmap,
    scene: Option<Scene>,
    parts: u32,
    share: f32,
    wrong: u32,
}

impl Shown {
    fn new((w, h): (f32, f32)) -> Self {
        Self { map: Pixmap::new(w.ceil() as u32, h.ceil() as u32).unwrap(), scene: None, parts: 0, share: 0.0, wrong: 0 }
    }

    fn show(&mut self, scene: Scene, fonts: &Fonts) {
        if self.scene.as_ref() == Some(&scene) {
            return;
        }
        let (w, h) = (self.map.width(), self.map.height());
        let mut whole = Pixmap::new(w, h).unwrap();
        draw(&scene, &Images::default(), fonts, &mut whole, 1.0);
        if let Some(r) = self.scene.as_ref().and_then(|o| changed(&o.cmds, &scene.cmds)) {
            let across = (r.x.floor() as i32 - 1).clamp(0, w as i32) as usize..(r.right().ceil() as i32 + 1).clamp(0, w as i32) as usize;
            let down = (r.y.floor() as i32 - 1).clamp(0, h as i32) as usize..(r.bottom().ceil() as i32 + 1).clamp(0, h as i32) as usize;
            self.parts += 1;
            self.share += (across.len() * down.len()) as f32 / (w * h) as f32;
            for y in down {
                let row = (y * w as usize + across.start) * 4..(y * w as usize + across.end.max(across.start)) * 4;
                self.map.data_mut()[row.clone()].copy_from_slice(&whole.data()[row]);
            }
            self.wrong += u32::from(self.map.data().iter().zip(whole.data()).any(|(a, b)| a.abs_diff(*b) > 1));
        }
        (self.map, self.scene) = (whole, Some(scene));
    }

    fn say(&self, what: &str) {
        println!("{what}: {} in part, {:.0}% of it on average, {} wrong", self.parts, self.share / self.parts.max(1) as f32 * 100.0, self.wrong);
        assert_eq!(self.wrong, 0);
    }
}

fn main() {
    let dir = std::env::args().nth(1).unwrap_or("/usr/share/fonts/opentype/inter".into());
    let fonts = Fonts::load(&[(400, &Path::new(&dir).join("Inter-Regular.otf")), (600, &Path::new(&dir).join("Inter-SemiBold.otf"))]).unwrap();
    let (mut c, tr) = (Config::default(), Tr::new(Lang::Tr, ""));
    c.dock.enabled = true;
    let t = resolve(&c.appearance, &Found::default());
    let mut m = Model { now: 1_000_000, ..Default::default() };
    m.track = Some(Track {
        app_id: "Spotify.exe".into(),
        title: "Gece Sürüşü".into(),
        artist: "Kaymak".into(),
        album: "Hyper".into(),
        playing: true,
        position_ms: 92_000,
        duration_ms: 214_000,
        updated_at_ms: m.now,
        rate: 1.0,
        can_seek: true,
        art: None,
    });
    let mut i = Island::default();
    let (mut rest, mut moves) = (Shown::new(Island::canvas(&c)), Shown::new(Island::canvas(&c)));
    for n in 0..600 {
        m.now += 16;
        if n >= 200 && n % 60 == 0 {
            i.toggle(&m, &c);
        }
        i.advance(&mut m, &c);
        i.step(0.016, &m, &c, &t, true);
        let s = i.frame(&m, &c, &t, tr).scene;
        if n < 200 { rest.show(s, &fonts) } else { moves.show(s, &fonts) }
    }
    rest.say("island with a song");
    moves.say("island opening and closing");

    let apps = (0..14)
        .map(|i| App { key: format!("a{i}"), name: format!("Uygulama {i}"), shortcut: None, icon_of: format!("a{i}"), windows: vec![Window::default()], pinned: true })
        .collect();
    let mut dm = DockModel { apps, now: 1_000, ..Default::default() };
    let mut d = Dock::default();
    d.enter(dm.now);
    let mut shown = Shown::new(Dock::canvas(&c, &dm));
    for n in 0..400 {
        dm.now += 16;
        d.pointer_moved(200.0 + (n * 3 % 700) as f32, Dock::canvas(&c, &dm).1 - 30.0);
        d.step(0.016, &c, true);
        shown.show(d.frame(&dm, &c, &t, tr).scene, &fonts);
    }
    shown.say("dock under the pointer");
}
