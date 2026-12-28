//! Every theme over a dark and a white desktop: draws the dock, its cards and
//! menus, the Start menu, the island and the settings, and measures whether
//! every word can be read:
//! `cargo run --release -p hdx-settings --example themes -- <out> [opacity] [win10|solid]`

use std::path::Path;

use hdx_core::config::{Config, Tab};
use hdx_core::dock::{App, Window};
use hdx_core::i18n::{Lang, Tr};
use hdx_core::jumps::{Group, How, Thing, Title};
use hdx_core::theme::{Backdrop, Found, Theme, ThemeId, desktop_theme};
use hdx_core::{RectF, Rgba};
use hdx_island::{Answer, Battery, Dock, DockModel, Island, Kind, Menu, MenuFacts, MenuOf, Model, Panel, PanelKind, PanelModel, Peek, Start, StartModel, Status, Volume};
use hdx_renderer::path::Shape;
use hdx_renderer::preview::{Fonts, draw, frost, refract, rim_light};
use hdx_renderer::{Cmd, Images, Scene};
use hdx_settings::{Page, Settings, WINDOW};
use tiny_skia::{Color, Pixmap};

const K: f32 = 1.5;

/// One surface as it is on the screen.
struct Seen {
    scene: Scene,
    canvas: (f32, f32),
    glass: Vec<Shape>,
    pane: usize,
}

fn painted(s: &Seen, t: &Theme, words: bool, desk: Rgba, images: &Images, fonts: &Fonts) -> Pixmap {
    let mut m = Pixmap::new((s.canvas.0 * K) as u32, (s.canvas.1 * K) as u32).unwrap();
    m.fill(Color::from_rgba8(desk.0, desk.1, desk.2, 255));
    for shape in &s.glass {
        match t.backdrop {
            Backdrop::Liquid => refract(&mut m, *shape, &[], t.soft, K),
            Backdrop::Blur => frost(&mut m, *shape, K, 16),
            _ => {}
        }
    }
    let keep = |c: &[Cmd]| Scene { cmds: c.iter().filter(|c| words || !matches!(c, Cmd::Text { .. })).cloned().collect() };
    let (pane, on) = s.scene.cmds.split_at(s.pane.min(s.scene.cmds.len()));
    draw(&keep(pane), images, fonts, &mut m, K);
    if t.backdrop == Backdrop::Liquid {
        s.glass.iter().for_each(|shape| rim_light(&mut m, *shape, &[], K));
    }
    draw(&keep(on), images, fonts, &mut m, K);
    m
}

/// The worst read words: how much they stand out from what is behind them.
fn worst(s: &Seen, under: &Pixmap) -> Vec<(f32, String)> {
    let mut out = Vec::new();
    // Opacity of the layers around a word counts too.
    let mut layers = vec![1.0f32];
    for c in &s.scene.cmds {
        match c {
            Cmd::Push { opacity, .. } => layers.push(layers.last().unwrap() * opacity),
            Cmd::Pop => {
                layers.pop();
            }
            Cmd::Text { text, rect, style, color } if !text.trim().is_empty() => {
                let w = (text.chars().count() as f32 * style.size * 0.5).min(rect.w);
                let x = match style.align {
                    hdx_renderer::Align::Left => rect.x,
                    hdx_renderer::Align::Center => rect.cx() - w / 2.0,
                    hdx_renderer::Align::Right => rect.right() - w,
                };
                let r = RectF::new(x, rect.cy() - style.size * 0.4, w, style.size * 0.8);
                let (mut sum, mut n) = ([0u64; 3], 0u64);
                for y in (r.y * K) as i32..(r.bottom() * K) as i32 {
                    for x in (r.x * K) as i32..(r.right() * K) as i32 {
                        if let Some(p) = (x >= 0 && y >= 0).then(|| under.pixel(x as u32, y as u32)).flatten() {
                            sum[0] += u64::from(p.red());
                            sum[1] += u64::from(p.green());
                            sum[2] += u64::from(p.blue());
                            n += 1;
                        }
                    }
                }
                if n == 0 {
                    continue;
                }
                let bed = Rgba((sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8, 255);
                let ink = bed.mix(color.alpha(1.0), f32::from(color.3) / 255.0 * layers.last().unwrap());
                out.push((ink.contrast(bed), text.clone()));
            }
            _ => {}
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

fn surfaces(c: &Config, t: &Theme, tr: Tr) -> Vec<(&'static str, Seen)> {
    let body = |rect, radius| Shape { rect, radius, shoulder: None, drop: None };
    let mut out = Vec::new();
    let win = |id, title: &str| Window { id, title: title.into(), program: r"C:\Notlar\notlar.exe".into(), ..Default::default() };
    let app = |name: &str, windows: Vec<Window>| App { key: name.into(), name: name.into(), shortcut: Some(format!("{name}.lnk")), icon_of: name.into(), windows, pinned: true };
    let notes = app("Notlar", vec![win(1, "Alışveriş"), win(2, "Oyun fikri")]);
    let model =
        Model { now: 1_000_000, battery: Some(Battery { percent: 82, plugged: false }), volume: Some(Volume { level: 0.46, muted: false }), online: true, ..Default::default() };
    // The dock with the cards of an app.
    let mut dm = DockModel { apps: vec![app("Dosyalar", vec![win(5, "Belgeler")]), notes.clone(), app("Müzik", vec![])], front: Some(1), now: 5_000, ..Default::default() };
    dm.status = Some(Status::of(&model, c, tr));
    let mut d = Dock::default();
    d.frame(&dm, c, t, tr);
    let r = d.app_rect(1).unwrap();
    d.pointer_moved(r.cx(), r.bottom() - 20.0);
    d.frame(&dm, c, t, tr);
    dm.now += 400;
    let mut f = d.frame(&dm, c, t, tr);
    for _ in 0..90 {
        d.step(1.0 / 60.0, c, true);
        f = d.frame(&dm, c, t, tr);
    }
    let glass = [Some(body(f.body, f.radius)), f.cards_glass.map(|g| g.0)].into_iter().flatten().collect();
    out.push(("dock", Seen { scene: f.scene, canvas: f.canvas, glass, pane: f.pane }));
    // The menus.
    let thing = |n: &str| Thing { name: n.into(), icon: None, file: None, item: None, how: How::Item(Vec::new()) };
    let jumps = [Group { title: Title::Recent, things: vec![thing("Bütçe 2027.xlsx")] }];
    for (name, of, lit) in [("menu-app", MenuOf::App(notes), 0.97), ("menu-dock", MenuOf::Dock, 0.5)] {
        let mut m = Menu::default();
        m.open(of, c, MenuFacts { battery: true, island: true }, tr);
        m.refill(&jumps, c, MenuFacts { battery: true, island: true }, tr);
        m.room(m.high(), true);
        let mut f = m.frame(t, tr);
        for _ in 0..80 {
            m.pointer_moved(f.body.cx(), f.body.y + f.body.h * lit);
            m.step(1.0 / 60.0, c, true);
            f = m.frame(t, tr);
        }
        out.push((name, Seen { scene: f.scene, canvas: m.canvas(), glass: vec![body(f.body, f.radius)], pane: f.pane }));
    }
    // The Start menu.
    let one = |n: &str| Answer { kind: Kind::App, name: n.into(), detail: String::new(), target: n.into() };
    let sm =
        StartModel { pinned: vec![one("Dosyalar"), one("Müzik")], all: ["Ayarlar", "Kamera", "Posta", "Saat"].map(one).to_vec(), user: "Kaymak".into(), ..Default::default() };
    let mut s = Start::default();
    s.pointer_moved(200.0, 200.0);
    let mut f = s.frame(&sm, c, t, tr);
    for _ in 0..60 {
        s.step(1.0 / 60.0, c, true);
        f = s.frame(&sm, c, t, tr);
    }
    out.push(("start", Seen { scene: f.scene, canvas: f.canvas, glass: vec![body(f.body, f.radius)], pane: f.pane }));
    // No hardware and no notification access are valid states on a desktop.
    let panel_model = PanelModel { volume: model.volume, switches: Some(Default::default()), denied: true, ..Default::default() };
    for (name, kind) in [("quick", PanelKind::Quick), ("notices", PanelKind::Notices)] {
        let mut panel = Panel::default();
        panel.open(kind);
        panel.step(1.0 / 60.0, c, false, &panel_model);
        let f = panel.frame(&panel_model, c, t, tr);
        out.push((name, Seen { scene: f.scene, canvas: f.canvas, glass: vec![body(f.body, f.radius)], pane: f.pane }));
    }
    // The island: closed with the volume, and open.
    let mut island = |name, tab: Option<Tab>| {
        let mut i = Island::default();
        match tab {
            Some(tab) => i.show_tab(tab, c),
            None => i.peek(Peek::Volume, model.now),
        }
        let mut f = i.frame(&model, c, t, tr);
        for _ in 0..200 {
            i.step(1.0 / 60.0, &model, c, t, true);
            f = i.frame(&model, c, t, tr);
        }
        let shape = f.shape();
        out.push((name, Seen { scene: f.scene, canvas: Island::canvas(c), glass: vec![shape], pane: usize::MAX }));
    };
    island("volume", None);
    island("home", Some(Tab::Home));
    island("controls", Some(Tab::Controls));
    island("timers", Some(Tab::Timers));
    island("search", Some(Tab::Search));
    // The settings, whose window is one pane.
    for (name, page) in [("set-dock", Page::Dock), ("set-look", Page::Appearance), ("set-alerts", Page::Alerts)] {
        let mut s = Settings::default();
        s.page = page;
        let found = Found::default();
        let mut t = s.theme(c, &found);
        if std::env::args().nth(3).is_some() {
            t.backdrop = Backdrop::Solid;
        }
        let scene = s.frame(c, &t, &found, &model, tr);
        out.push((name, Seen { scene, canvas: WINDOW, glass: vec![body(RectF::new(-1.0, -1.0, WINDOW.0 + 2.0, WINDOW.1 + 2.0), 0.0)], pane: usize::MAX }));
    }
    out
}

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "docs/themes".into());
    let out = Path::new(&out);
    std::fs::create_dir_all(out).unwrap();
    let fonts_dir = std::env::var("ISLERA_INTER").unwrap_or_else(|_| "/usr/share/fonts/opentype/inter".into());
    let dir = Path::new(&fonts_dir);
    let files = [(400, "Inter-Regular.otf"), (500, "Inter-Medium.otf"), (600, "Inter-SemiBold.otf"), (700, "Inter-Bold.otf")].map(|(w, f)| (w, dir.join(f)));
    let fonts = Fonts::load(&files.iter().map(|(w, p)| (*w, p.as_path())).collect::<Vec<_>>()).unwrap();
    let images = Images::default();
    let tr = Tr::new(Lang::Tr, "");
    // How much shows through, as the slider in the settings has it.
    let opacity: Option<f32> = std::env::args().nth(2).and_then(|o| o.parse().ok());
    let mut bad = 0;
    for id in ThemeId::ALL {
        let mut c = Config::default();
        c.appearance.theme = id;
        if let Some(o) = opacity {
            c.appearance.opacity = o;
        }
        c.dock.enabled = true;
        for (desk, bright) in [(Rgba::rgb(0x10151C), false), (Rgba::rgb(0xF6F7F9), true)] {
            // Liquid glass turns with what is behind it, as in the app.
            let mode = std::env::args().nth(3).unwrap_or_default();
            let t = desktop_theme(&c.appearance, &Found { bright: bright && id == ThemeId::LiquidGlass, ..Default::default() }, mode.is_empty(), mode != "solid");
            for (name, s) in surfaces(&c, &t, tr) {
                let under = painted(&s, &t, false, desk, &images, &fonts);
                // Days of the months around this one are pale on purpose.
                let least = |w: &str| if w.len() <= 2 && w.bytes().all(|b| b.is_ascii_digit()) { 2.0 } else { 3.0 };
                for (k, w) in worst(&s, &under).into_iter().filter(|(k, w)| *k < least(w)).take(4) {
                    bad += 1;
                    println!("{:<18} {:<6} {name:<10} {k:.1}  {w}", id.key().trim_start_matches("theme."), if bright { "white" } else { "dark" });
                }
                let shown = painted(&s, &t, true, desk, &images, &fonts);
                shown.save_png(out.join(format!("{}-{}-{name}.png", &id.key()[6..], if bright { "white" } else { "dark" }))).unwrap();
            }
        }
    }
    println!("{bad} words hard to read");
}
