//! The first start from its first picture to its last, without Windows: raw
//! RGB pictures, thirty a second, to standard output. For example into
//! `ffmpeg -f rawvideo -pix_fmt rgb24 -s 1410x990 -r 30 -i - voyage.mp4`.
//! With three numbers (from, to, every) only those pictures.

use std::io::Write;
use std::path::Path;

use hdx_core::calendar::{Date, Moment};
use hdx_core::config::Config;
use hdx_core::i18n::{Lang, Tr};
use hdx_core::theme::{Found, ThemeId};
use hdx_island::Model;
use hdx_renderer::Images;
use hdx_renderer::preview::{Fonts, draw};
use hdx_settings::{Key, Settings, WINDOW};
use tiny_skia::Pixmap;

const SCALE: f32 = 1.5;
/// Seconds at each step.
const STAY: [f32; 8] = [6.4, 2.6, 3.4, 1.9, 2.4, 2.2, 1.9, 8.2];

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = Path::new(args.get(1).map_or("/usr/share/fonts/opentype/inter", String::as_str));
    let number = |i: usize, or: usize| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(or);
    let (first, last, every) = (number(2, 0), number(3, usize::MAX), number(4, 1));
    let files = [(400, "Inter-Regular.otf"), (500, "Inter-Medium.otf"), (600, "Inter-SemiBold.otf"), (700, "Inter-Bold.otf")].map(|(w, f)| (w, dir.join(f)));
    let fonts = Fonts::load(&files.iter().map(|(w, p)| (*w, p.as_path())).collect::<Vec<_>>()).unwrap();
    let mut model = Model { moment: Moment { date: Date::new(2026, 12, 26), hour: 9, minute: 41, second: 0 }, now: 100_000, ..Default::default() };
    let (mut c, mut s, found) = (Config::default(), Settings::default(), Found::default());
    s.start_welcome();
    let mut out = std::io::stdout().lock();
    let mut m = Pixmap::new((WINDOW.0 * SCALE) as u32, (WINDOW.1 * SCALE) as u32).unwrap();
    let mut n = 0;
    for (i, stay) in STAY.into_iter().enumerate() {
        let frames = (stay * 30.0) as usize;
        for f in 0..frames {
            if i == 2 && f == 45 {
                c.appearance.theme = ThemeId::Sunset;
            }
            s.step(1.0 / 30.0, &c, true);
            model.now += 1000 / 30;
            let t = s.theme(&c, &found);
            let scene = s.frame(&c, &t, &found, &model, Tr::new(Lang::Tr, ""));
            if n >= first && n < last && (n - first) % every == 0 {
                m.fill(tiny_skia::Color::BLACK);
                draw(&scene, &Images::default(), &fonts, &mut m, SCALE);
                let rgb: Vec<u8> = m.data().chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
                out.write_all(&rgb).unwrap();
            }
            n += 1;
        }
        s.key(Key::Enter, &mut c);
    }
}
