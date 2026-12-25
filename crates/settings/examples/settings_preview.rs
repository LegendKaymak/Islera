//! Draws every settings page to a PNG file, without Windows.

use std::path::Path;

use hdx_core::calendar::{Date, Moment};
use hdx_core::config::{Config, Style};
use hdx_core::i18n::{Lang, Tr};
use hdx_core::theme::{Found, ThemeId};
use hdx_island::Model;
use hdx_renderer::Images;
use hdx_renderer::preview::{Fonts, cut_words, draw};
use hdx_settings::{Change, Key, Page, Settings, WINDOW};
use tiny_skia::Pixmap;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = Path::new(args.get(1).map_or("docs/pictures", String::as_str));
    let dir = Path::new(args.get(2).map_or("/usr/share/fonts/opentype/inter", String::as_str));
    std::fs::create_dir_all(out).unwrap();
    let files = [(400, "Inter-Regular.otf"), (500, "Inter-Medium.otf"), (600, "Inter-SemiBold.otf"), (700, "Inter-Bold.otf")].map(|(w, f)| (w, dir.join(f)));
    let fonts = Fonts::load(&files.iter().map(|(w, p)| (*w, p.as_path())).collect::<Vec<_>>()).unwrap();
    let model = Model { moment: Moment { date: Date::new(2026, 12, 17), hour: 21, minute: 47, second: 0 }, ..Default::default() };
    let with = |model: &Model, name: String, s: &mut Settings, c: &Config, lang: Lang| {
        let found = Found::default();
        let t = s.theme(c, &found);
        let scene = s.frame(c, &t, &found, model, Tr::new(lang, ""));
        let cut = cut_words(&scene, &fonts);
        if !cut.is_empty() {
            println!("{name}: {cut:?}");
        }
        let mut m = Pixmap::new((WINDOW.0 * 1.5) as u32, (WINDOW.1 * 1.5) as u32).unwrap();
        draw(&scene, &Images::default(), &fonts, &mut m, 1.5);
        m.save_png(out.join(format!("{name}.png"))).unwrap();
    };
    let shot = |name: String, s: &mut Settings, c: &Config, lang: Lang| with(&model, name, s, c, lang);
    for (lang, code) in [(Lang::Tr, "tr"), (Lang::En, "en")] {
        for page in Page::ALL {
            let mut c = Config::default();
            if lang == Lang::En {
                c.appearance.theme = ThemeId::Light;
            }
            let mut s = Settings::default();
            s.page = page;
            c.dock.enabled = page == Page::Dock;
            shot(format!("settings-{code}-{}", &page.key()[5..]), &mut s, &c, lang);
        }
        let mut m = model.clone();
        m.update = hdx_core::update::State::Ready("2.7.0".into());
        let mut s = Settings::default();
        s.page = Page::About;
        with(&m, format!("settings-{code}-newer"), &mut s, &Config::default(), lang);
        let mut c = Config::default();
        let mut s = Settings::default();
        s.start_welcome();
        shot(format!("intro-{code}"), &mut s, &c, lang);
        s.key(Key::Enter, &mut c);
        for (i, style) in [Style::Island, Style::Notch, Style::Hyper, Style::Island, Style::Island, Style::Island].into_iter().enumerate() {
            c.island.style = style;
            c.dock.enabled = i == 4 && lang == Lang::En;
            shot(format!("welcome-{code}-{}", i + 1), &mut s, &c, lang);
            if i == 5 {
                break;
            }
            // The last thing the keyboard reaches is the way on.
            s.key(Key::Previous, &mut c);
            if !matches!(s.key(Key::Enter, &mut c), Some(Change::Look | Change::Config)) {
                break;
            }
        }
    }
}
