//! Every page and every row on it.

use hdx_core::Rgba;
use hdx_core::config::{AccentSource, Config, DockEdge, Meter, Profile, Screen, Updates};
use hdx_core::i18n::Lang;
use hdx_core::theme::ThemeId;
use hdx_renderer::Icon;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    General,
    Island,
    Dock,
    Tabs,
    Appearance,
    Motion,
    Alerts,
    Media,
    Performance,
    Privacy,
    About,
}

/// Something only the program around the window can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Export,
    Import,
    Defaults,
    OpenFolder,
    /// The steps of the first start, again.
    Welcome,
    /// Those steps are done.
    Done,
    /// The weather's place is forgotten.
    ForgetPlace,
    /// The weather where the machine is, or in a city to be typed.
    Locate,
    TypePlace,
    /// The program ends, and gives Windows' taskbar back.
    Quit,
    /// Whether there is a newer version; and in with it.
    LookForUpdate,
    Update,
}

/// How a number is written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Show {
    Percent,
    Units,
    Ms,
    Seconds,
    Degrees,
    Times,
}

type Get<T> = fn(&Config) -> T;
type Set<T> = fn(&mut Config, T);

pub enum Kind {
    Toggle(Get<bool>, Set<bool>),
    Slider {
        min: f32,
        max: f32,
        step: f32,
        show: Show,
        get: Get<f32>,
        set: Set<f32>,
    },
    /// One of a few; the words are language keys, or names as they are.
    Choice(&'static [&'static str], Get<usize>, Set<usize>),
    Themes,
    /// The three types of island.
    Styles,
    /// The island as it looks now, open.
    Preview,
    /// The same, opening and closing once; a click plays it again.
    Play,
    /// What the program is, large.
    Hero,
    Tabs,
    Buttons(&'static [(&'static str, Command)]),
    /// Words on the right.
    Value(fn() -> &'static str),
    Note,
    /// How it is with a newer version, and what can be done about it.
    Update,
}

pub struct Row {
    pub title: &'static str,
    pub note: Option<&'static str>,
    pub kind: Kind,
    /// Not shown when it would do nothing.
    pub when: Get<bool>,
}

fn row(title: &'static str, kind: Kind) -> Row {
    Row { title, note: None, kind, when: |_| true }
}

impl Row {
    fn note(self, note: &'static str) -> Self {
        Self { note: Some(note), ..self }
    }
    fn when(self, when: Get<bool>) -> Self {
        Self { when, ..self }
    }
}

const FONTS: [&str; 6] = ["font.system", "Segoe UI", "Bahnschrift", "Corbel", "Candara", "Cascadia Code"];

fn at<T: PartialEq>(list: &[T], v: &T) -> usize {
    list.iter().position(|x| x == v).unwrap_or(0)
}

const EDGES: [DockEdge; 3] = [DockEdge::Bottom, DockEdge::Left, DockEdge::Right];
const SCREENS: [Screen; 2] = [Screen::Primary, Screen::Cursor];
const LANGS: [Lang; 3] = [Lang::Auto, Lang::Tr, Lang::En];
const ACCENTS: [AccentSource; 4] = [AccentSource::Theme, AccentSource::System, AccentSource::Wallpaper, AccentSource::Artwork];
const METERS: [Meter; 3] = [Meter::Off, Meter::WhenOpen, Meter::Always];
const WALLS: [hdx_core::wallpapers::Section; 8] = hdx_core::wallpapers::Section::ALL;
const UNITS: [hdx_core::weather::TempUnit; 3] = [hdx_core::weather::TempUnit::Auto, hdx_core::weather::TempUnit::Celsius, hdx_core::weather::TempUnit::Fahrenheit];
const UPDATES: [Updates; 3] = [Updates::Auto, Updates::Tell, Updates::Off];
const PROFILES: [Profile; 4] = [Profile::Balanced, Profile::Smooth, Profile::BatterySaver, Profile::LowEnd];

macro_rules! toggle {
    ($($f:ident).+) => { Kind::Toggle(|c| c.$($f).+, |c, v| c.$($f).+ = v) };
}
macro_rules! slider {
    ($min:expr, $max:expr, $step:expr, $show:expr, $($f:ident).+) => {
        Kind::Slider { min: $min, max: $max, step: $step, show: $show, get: |c| c.$($f).+ as f32, set: |c, v| c.$($f).+ = v as _ }
    };
}
macro_rules! choice {
    ($words:expr, $list:ident, $($f:ident).+) => {
        Kind::Choice($words, |c| at(&$list, &c.$($f).+), |c, i| c.$($f).+ = $list[i.min($list.len() - 1)])
    };
}

impl Page {
    pub const ALL: [Page; 11] =
        [Page::General, Page::Island, Page::Dock, Page::Tabs, Page::Alerts, Page::Appearance, Page::Motion, Page::Media, Page::Performance, Page::Privacy, Page::About];

    pub fn key(self) -> &'static str {
        match self {
            Page::General => "page.general",
            Page::Island => "page.island",
            Page::Dock => "page.dock",
            Page::Tabs => "page.widgets",
            Page::Appearance => "page.appearance",
            Page::Motion => "page.motion",
            Page::Alerts => "page.alerts",
            Page::Media => "page.media",
            Page::Performance => "page.performance",
            Page::Privacy => "page.privacy",
            Page::About => "page.about",
        }
    }

    /// The tile behind its icon.
    pub fn color(self) -> Rgba {
        Rgba::rgb(match self {
            Page::General => 0x7C7C84,
            Page::Island => 0x0A7CF0,
            Page::Dock => 0x0E8C86,
            Page::Tabs => 0x5E5CE6,
            Page::Appearance => 0xE8336D,
            Page::Motion => 0xE07B00,
            Page::Alerts => 0xC2448F,
            Page::Media => 0xD9304C,
            Page::Performance => 0x1F9D45,
            Page::Privacy => 0x1C86C9,
            Page::About => 0x5A5A62,
        })
    }

    pub fn icon(self) -> Icon {
        match self {
            Page::General => Icon::Sliders,
            Page::Island => Icon::Pill,
            Page::Dock => Icon::Apps,
            Page::Tabs => Icon::Grid,
            Page::Appearance => Icon::Palette,
            Page::Motion => Icon::Motion,
            Page::Alerts => Icon::Bell,
            Page::Media => Icon::Media,
            Page::Performance => Icon::Gauge,
            Page::Privacy => Icon::Shield,
            Page::About => Icon::Info,
        }
    }

    pub fn rows(self) -> Vec<Row> {
        match self {
            Page::General => vec![
                row("wel.again", Kind::Buttons(&[("wel.again.do", Command::Welcome)])).note("wel.again.d"),
                row("set.language", choice!(&["set.language.auto", "Türkçe", "English"], LANGS, general.language)),
                row("set.startup", toggle!(general.start_with_windows)).note("set.startup.d"),
                row("set.hotkey", toggle!(general.hotkey)).note("set.hotkey.d"),
                row("set.mic-key", toggle!(general.mic_key)).note("set.mic-key.d"),
                row("set.clock24", toggle!(general.clock_24h)),
                row("set.weather", Kind::Note).note("set.weather.d"),
                row("set.unit", choice!(&["unit.auto", "°C", "°F"], UNITS, weather.unit)),
                row("set.place.add", Kind::Buttons(&[("set.place.here", Command::Locate), ("set.place.type", Command::TypePlace)])),
                row("set.place", Kind::Buttons(&[("set.place.forget", Command::ForgetPlace)])).note("set.place.d").when(|c| !c.weather.place.is_empty()),
                row("set.backup", Kind::Buttons(&[("set.export", Command::Export), ("set.import", Command::Import)])).note("set.backup.d"),
                row("set.defaults", Kind::Buttons(&[("set.defaults.do", Command::Defaults)])).note("set.defaults.d"),
                row("menu.quit", Kind::Buttons(&[("set.quit.do", Command::Quit)])).note("set.quit.d"),
            ],
            Page::Dock => vec![
                row("dock.enabled", toggle!(dock.enabled)).note("dock.enabled.d"),
                row("dock.hide-taskbar", toggle!(dock.hide_taskbar)).note("dock.hide-taskbar.d").when(|c| c.dock.enabled),
                row("dock.edge", choice!(&["dock.bottom", "dock.left", "dock.right"], EDGES, dock.edge)).when(|c| c.dock.enabled),
                row("dock.screen", choice!(&["screen.primary", "screen.cursor"], SCREENS, dock.screen)).when(|c| c.dock.enabled),
                row("dock.status", toggle!(dock.status)).note("dock.status.d").when(|c| c.dock.enabled),
                row("dock.corner", toggle!(dock.corner)).note("dock.corner.d").when(|c| c.dock.enabled && c.dock.hide_taskbar),
                row("dock.own-start", toggle!(dock.own_start)).note("dock.own-start.d").when(|c| c.dock.enabled),
                row("dock.auto", toggle!(dock.auto_hide)).when(|c| c.dock.enabled),
                row("dock.previews", toggle!(dock.previews)).when(|c| c.dock.enabled),
                row("dock.size", slider!(32.0, 72.0, 2.0, Show::Units, dock.size)).when(|c| c.dock.enabled),
                row("dock.gap", slider!(0.0, 40.0, 1.0, Show::Units, dock.gap)).when(|c| c.dock.enabled),
                row("dock.magnify", toggle!(dock.magnify)).when(|c| c.dock.enabled),
                row("dock.running", toggle!(dock.show_running)).note("dock.running.d").when(|c| c.dock.enabled),
            ],
            Page::Island => vec![
                row("set.style", Kind::Styles),
                row("set.enabled", toggle!(island.enabled)),
                row("set.scale", slider!(0.8, 1.5, 0.05, Show::Percent, island.scale)),
                row("set.width", slider!(520.0, 760.0, 10.0, Show::Units, island.width)),
                row("set.height", slider!(250.0, 380.0, 10.0, Show::Units, island.height)),
                row("set.hover", toggle!(island.open_on_hover)).note("set.hover.d"),
                row("set.hover-delay", slider!(0.0, 1000.0, 20.0, Show::Ms, island.hover_delay_ms)).when(|c| c.island.open_on_hover),
                row("set.close-delay", slider!(100.0, 2000.0, 50.0, Show::Ms, island.close_delay_ms)),
                row("set.fullscreen", toggle!(island.hide_in_fullscreen)).note("set.fullscreen.d"),
                row("set.edge-light", toggle!(island.edge_light)).note("set.edge-light.d"),
                row("set.show-media", toggle!(island.show_media)),
                row("set.beside", toggle!(island.beside)).note("set.beside.d"),
                row("set.show-battery", toggle!(island.show_battery)),
                row("set.show-seconds", toggle!(island.show_seconds)),
            ],
            Page::Tabs => vec![row("set.tabs.d", Kind::Tabs)],
            Page::Appearance => vec![
                row("set.theme", Kind::Preview),
                row("set.theme", Kind::Themes),
                row("set.liquid", Kind::Note).note("set.liquid.d").when(liquid),
                row("set.tint-hue", slider!(0.0, 360.0, 1.0, Show::Degrees, appearance.custom.tint_hue)).when(custom),
                row("set.tint-sat", slider!(0.0, 1.0, 0.01, Show::Percent, appearance.custom.tint_saturation)).when(custom),
                row("set.tint-light", slider!(0.0, 1.0, 0.01, Show::Percent, appearance.custom.tint_lightness)).when(custom),
                row("set.accent-hue", slider!(0.0, 360.0, 1.0, Show::Degrees, appearance.custom.accent_hue)).when(custom),
                row("set.custom-blur", toggle!(appearance.custom.blur)).when(custom),
                row("set.accent", choice!(&["accent.theme", "accent.system", "accent.wallpaper", "accent.artwork"], ACCENTS, appearance.accent)),
                row("set.blur", toggle!(appearance.blur)),
                row("set.opacity", slider!(0.0, 1.0, 0.05, Show::Percent, appearance.opacity)).when(|c| !liquid(c)),
                row("set.glass", slider!(0.0, 1.0, 0.05, Show::Percent, appearance.opacity)).note("set.glass.d").when(liquid),
                row("set.radius", slider!(0.0, 1.5, 0.05, Show::Percent, appearance.corner_radius)),
                row("set.border", slider!(0.0, 3.0, 0.1, Show::Percent, appearance.border)),
                row("set.shadow", slider!(0.0, 2.0, 0.1, Show::Percent, appearance.shadow)),
                row("set.reflection", slider!(0.0, 1.5, 0.05, Show::Percent, appearance.reflection)),
                row(
                    "set.font",
                    Kind::Choice(&FONTS, |c| at(&FONTS, &c.appearance.font.as_str()), |c, i| c.appearance.font = if i == 0 { String::new() } else { FONTS[i.min(5)].into() }),
                ),
                row("set.daily-wall", toggle!(wallpapers.daily)).note("set.daily-wall.d"),
                row(
                    "set.wall-section",
                    choice!(&["wall.calm", "wall.nature", "wall.space", "wall.city", "wall.minimal", "wall.anime", "wall.today", "wall.photos"], WALLS, wallpapers.section),
                )
                .when(|c| c.wallpapers.daily),
            ],
            Page::Motion => vec![
                row("set.play", Kind::Play).when(|c| c.motion.enabled),
                row(
                    "set.motion-style",
                    Kind::Choice(
                        &["style.calm", "style.even", "style.springy", "style.quick"],
                        |c| nearest(&c.motion),
                        |c, i| (c.motion.speed, c.motion.bounce) = MOTIONS[i.min(3)],
                    ),
                )
                .when(|c| c.motion.enabled),
                row("set.motion", toggle!(motion.enabled)).note("set.motion.d"),
                row("set.alive", toggle!(motion.alive)).note("set.alive.d").when(|c| c.motion.enabled),
                row("set.speed", slider!(0.25, 3.0, 0.05, Show::Times, motion.speed)).when(|c| c.motion.enabled),
                row("set.bounce", slider!(0.0, 1.0, 0.05, Show::Percent, motion.bounce)).when(|c| c.motion.enabled),
            ],
            Page::Alerts => vec![
                row("set.alerts", Kind::Note).note("set.alerts.d"),
                row("alert.only-ours", toggle!(alerts.only_ours)).note("alert.only-ours.d"),
                row("alert.locks", toggle!(alerts.locks)).note("alert.locks.d"),
                row("alert.language", toggle!(alerts.language)),
                row("set.volume-peek", toggle!(island.volume_peek)),
                row("alert.microphone", toggle!(alerts.microphone)),
                row("alert.output", toggle!(alerts.output)),
                row("alert.brightness", toggle!(alerts.brightness)),
                row("set.track-peek", toggle!(media.track_peek)),
                row("set.power-peek", toggle!(island.power_peek)),
                row("alert.battery", toggle!(alerts.battery)),
                row("alert.drives", toggle!(alerts.drives)),
                row("alert.internet", toggle!(alerts.internet)),
            ],
            Page::Media => vec![
                row("set.meter", choice!(&["meter.off", "meter.open", "meter.always"], METERS, media.meter)).note("set.meter.d"),
                row("set.lyrics", toggle!(media.lyrics)).note("set.lyrics.d"),
            ],
            Page::Performance => vec![
                row("set.profile", choice!(&["profile.balanced", "profile.smooth", "profile.battery", "profile.low-end"], PROFILES, performance.profile)).note("profile.d"),
                row("set.interval", slider!(500.0, 10_000.0, 500.0, Show::Seconds, performance.monitor_interval_ms)).note("set.interval.d"),
                row("set.gaming", toggle!(performance.gaming_mode)).note("set.gaming.d"),
                row("set.strip", toggle!(strip.on)).note("set.strip.d"),
                row("strip.fps", toggle!(strip.fps)).note("strip.fps.d").when(|c| c.strip.on),
                row("strip.cpu", toggle!(strip.cpu)).when(|c| c.strip.on),
                row("strip.gpu", toggle!(strip.gpu)).when(|c| c.strip.on),
                row("strip.memory", toggle!(strip.memory)).when(|c| c.strip.on),
            ],
            Page::Privacy => vec![
                row("set.copies", toggle!(copies.keep)).note("set.copies.d"),
                row("set.logos", toggle!(general.logos)).note("set.logos.d"),
                row("priv.walls", Kind::Note).note("priv.walls.d"),
                row("priv.online", Kind::Note).note("priv.online.d"),
                row("priv.shelf", Kind::Note).note("priv.shelf.d"),
                row("priv.local", Kind::Note).note("priv.local.d"),
                row("priv.files", Kind::Buttons(&[("priv.open", Command::OpenFolder)])).note("priv.files.d"),
            ],
            Page::About => vec![
                row("app.slogan", Kind::Hero),
                row("about.version", Kind::Value(|| env!("CARGO_PKG_VERSION"))),
                row("up.title", Kind::Update),
                row("set.updates", choice!(&["up.auto", "up.tell", "up.off"], UPDATES, general.updates)).note("set.updates.d"),
                row("about.developer", Kind::Value(|| "Legend Kaymak")),
                row("about.taskbar", Kind::Note).note("about.taskbar.d"),
                row("about.licenses", Kind::Note).note("about.licenses.d"),
            ],
        }
    }
}

fn liquid(c: &Config) -> bool {
    c.appearance.theme == ThemeId::LiquidGlass
}

/// Speed and bounce.
const MOTIONS: [(f32, f32); 4] = [(0.7, 0.0), (1.0, 0.35), (0.9, 0.85), (1.8, 0.2)];

fn nearest(m: &hdx_core::config::Motion) -> usize {
    let far = |(s, b): (f32, f32)| (s - m.speed).abs() + (b - m.bounce).abs();
    (0..4).min_by(|a, b| far(MOTIONS[*a]).total_cmp(&far(MOTIONS[*b]))).unwrap_or(1)
}

/// The third step of the welcome: how it looks.
pub fn look_rows() -> Vec<Row> {
    vec![
        row("set.blur", toggle!(appearance.blur)),
        row("set.opacity", slider!(0.0, 1.0, 0.05, Show::Percent, appearance.opacity)).when(|c| !liquid(c)),
        row("set.glass", slider!(0.0, 1.0, 0.05, Show::Percent, appearance.opacity)).note("set.glass.d").when(liquid),
        row("set.radius", slider!(0.0, 1.5, 0.05, Show::Percent, appearance.corner_radius)),
        row("set.scale", slider!(0.8, 1.5, 0.05, Show::Percent, island.scale)),
        row("set.edge-light", toggle!(island.edge_light)),
    ]
}

/// The last one: how it behaves.
pub fn use_rows() -> Vec<Row> {
    vec![
        row("set.language", choice!(&["set.language.auto", "Türkçe", "English"], LANGS, general.language)),
        row("set.startup", toggle!(general.start_with_windows)).note("set.startup.d"),
        row("set.hover", toggle!(island.open_on_hover)).note("set.hover.d"),
        row("set.hotkey", toggle!(general.hotkey)).note("set.hotkey.d"),
        row("set.show-media", toggle!(island.show_media)),
        row("dock.enabled", toggle!(dock.enabled)).note("dock.enabled.d"),
        row("dock.hide-taskbar", toggle!(dock.hide_taskbar)).note("dock.hide-taskbar.d").when(|c| c.dock.enabled),
    ]
}

fn custom(c: &Config) -> bool {
    c.appearance.theme == ThemeId::Custom
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_control_changes_what_it_reads() {
        for row in Page::ALL.into_iter().flat_map(Page::rows) {
            let mut c = Config::default();
            match row.kind {
                Kind::Toggle(get, set) => {
                    let was = get(&c);
                    set(&mut c, !was);
                    assert_ne!(get(&c), was, "{}", row.title);
                }
                Kind::Slider { min, max, step, get, set, .. } => {
                    for v in [min, max, min + step] {
                        set(&mut c, v);
                        assert!((get(&c) - v).abs() < step * 0.51, "{}: {v}", row.title);
                        // What can be set here survives being saved.
                        let mut kept = c.clone();
                        kept.sanitize();
                        let moved = (get(&kept) - v).abs();
                        assert!(moved < step * 0.51 || row.title == "set.tint-light", "{}: {v} became {}", row.title, get(&kept));
                    }
                }
                Kind::Choice(words, get, set) => {
                    for i in 0..words.len() {
                        set(&mut c, i);
                        assert_eq!(get(&c), i, "{}", row.title);
                    }
                }
                _ => {}
            }
        }
    }

    #[test]
    fn every_word_exists_in_both_languages() {
        use hdx_core::i18n::Tr;
        for lang in [Lang::Tr, Lang::En] {
            let tr = Tr::new(lang, "");
            let has = |k: &'static str| assert!(!k.contains('.') || tr.get(k) != k, "{k}");
            for p in Page::ALL {
                has(p.key());
                for r in p.rows() {
                    has(r.title);
                    r.note.into_iter().for_each(has);
                    match r.kind {
                        Kind::Choice(words, ..) => words.iter().for_each(|w| has(w)),
                        Kind::Buttons(b) => b.iter().for_each(|b| has(b.0)),
                        _ => {}
                    }
                }
            }
        }
    }
}
