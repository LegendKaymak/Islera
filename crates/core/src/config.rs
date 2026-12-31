//! The user's settings: one JSON file, every key optional. A file that can't
//! be read is put aside, never overwritten, and the last good copy is used.

use std::cell::Cell;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::geom::Anchor;
use crate::i18n::Lang;
use crate::theme::ThemeId;

pub const VERSION: u32 = 5;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub version: u32,
    pub general: General,
    pub island: Island,
    pub appearance: Appearance,
    pub motion: Motion,
    pub media: Media,
    pub copies: Copies,
    pub alerts: Alerts,
    pub strip: Strip,
    pub wallpapers: Wallpapers,
    pub weather: Weather,
    pub performance: Performance,
    pub dock: Dock,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    pub language: Lang,
    pub start_with_windows: bool,
    /// Ctrl+Alt+H opens and closes the island.
    pub hotkey: bool,
    pub clock_24h: bool,
    /// The welcome has been seen.
    pub welcomed: bool,
    /// The version that ran last: a new one says so, once.
    pub version: String,
    /// Fetch the logos of the pages on the AI tab.
    pub logos: bool,
    /// Ctrl+Alt+M mutes the microphone, and unmutes it.
    pub mic_key: bool,
    pub updates: Updates,
}

/// What happens when there is a newer version.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Updates {
    /// It goes in by itself while nobody is disturbed.
    #[default]
    Auto,
    /// It is told of; the user puts it in.
    Tell,
    /// Nobody looks.
    Off,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Screen {
    #[default]
    Primary,
    Cursor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Tab {
    Media,
    Search,
    Ai,
    Calendar,
    Todo,
    Notes,
    Home,
    System,
    Timers,
    Clipboard,
    Wallpapers,
    Shelf,
    Controls,
}

impl Tab {
    pub const ALL: [Tab; 13] =
        [Tab::Media, Tab::Search, Tab::Ai, Tab::Calendar, Tab::Todo, Tab::Notes, Tab::Home, Tab::System, Tab::Timers, Tab::Clipboard, Tab::Shelf, Tab::Wallpapers, Tab::Controls];
    /// Those that came with the second and the third version of the settings.
    const LATER: [(u32, Tab); 7] = [(2, Tab::Search), (2, Tab::Ai), (2, Tab::Todo), (2, Tab::Notes), (2, Tab::Clipboard), (3, Tab::Wallpapers), (4, Tab::Shelf)];

    pub fn key(self) -> &'static str {
        match self {
            Tab::Home => "tab.home",
            Tab::Media => "tab.media",
            Tab::Calendar => "tab.calendar",
            Tab::System => "tab.system",
            Tab::Timers => "tab.timers",
            Tab::Controls => "tab.controls",
            Tab::Search => "tab.search",
            Tab::Ai => "tab.ai",
            Tab::Todo => "tab.todo",
            Tab::Notes => "tab.notes",
            Tab::Clipboard => "tab.clipboard",
            Tab::Wallpapers => "tab.wallpapers",
            Tab::Shelf => "tab.shelf",
        }
    }
}

/// What sits at the top of the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Style {
    /// A pill that floats, always there.
    #[default]
    Island,
    /// Grown out of the screen's upper edge.
    Notch,
    /// A thin line that comes out when there is something to show, and goes
    /// back when there isn't.
    Hyper,
}

impl Style {
    pub const ALL: [Style; 3] = [Style::Island, Style::Notch, Style::Hyper];

    pub fn key(self) -> &'static str {
        match self {
            Style::Island => "style.island",
            Style::Notch => "style.notch",
            Style::Hyper => "style.hyper",
        }
    }

    /// What it does, in words.
    pub fn key_note(self) -> &'static str {
        match self {
            Style::Island => "style.island.d",
            Style::Notch => "style.notch.d",
            Style::Hyper => "style.hyper.d",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Island {
    pub enabled: bool,
    pub style: Style,
    pub anchor: Anchor,
    pub screen: Screen,
    /// Distance from the screen's edge.
    pub gap: f32,
    pub width: f32,
    pub height: f32,
    /// Everything on it, larger or smaller.
    pub scale: f32,
    pub open_on_hover: bool,
    pub hover_delay_ms: u32,
    pub close_delay_ms: u32,
    pub hide_in_fullscreen: bool,
    /// What the closed island shows.
    pub show_battery: bool,
    /// A timer next to a song stands in a drop of its own beside the island.
    pub beside: bool,
    pub show_media: bool,
    pub show_seconds: bool,
    /// The light that runs along the edge as a track or timer goes on.
    pub edge_light: bool,
    pub volume_peek: bool,
    pub power_peek: bool,
    pub tabs: Vec<Tab>,
}

impl Island {
    /// Legacy anchor, gap and screen keys remain readable for old profiles.
    pub fn place(&self) -> Anchor {
        Anchor::TopCenter
    }

    /// How far from that edge: a notch touches it.
    pub fn away(&self) -> f32 {
        if self.style == Style::Notch { 0.0 } else { 8.0 }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AccentSource {
    #[default]
    Theme,
    System,
    Wallpaper,
    Artwork,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    pub theme: ThemeId,
    pub accent: AccentSource,
    pub blur: bool,
    /// 0 thin, 0.5 as the theme has it, 1 solid.
    pub opacity: f32,
    /// These four are factors; 1 is as the theme has it.
    pub corner_radius: f32,
    pub border: f32,
    pub shadow: f32,
    pub reflection: f32,
    /// Empty: Windows' own.
    pub font: String,
    pub custom: CustomTheme,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomTheme {
    pub tint_hue: f32,
    pub tint_saturation: f32,
    pub tint_lightness: f32,
    pub accent_hue: f32,
    pub blur: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockEdge {
    #[default]
    Bottom,
    Left,
    Right,
}

/// Dock preferences are local. Windows pins are never edited.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Dock {
    pub edge: DockEdge,
    pub screen: Screen,
    pub auto_hide: bool,
    pub previews: bool,
    pub pins: Vec<crate::dock::Pin>,
    pub unpinned: Vec<String>,
    pub order: Vec<String>,
    pub enabled: bool,
    /// Windows' taskbar is put away while the dock runs, and given back as
    /// it was whenever Islera stops; see `taskbar` on Windows.
    /// On unless switched off: the dock takes the taskbar's place. Saved under
    /// a new name, as before 2.0.1 a `false` was only the default.
    #[serde(rename = "replace_taskbar")]
    pub hide_taskbar: bool,
    /// A button's side, in units.
    pub size: f32,
    /// Buttons grow under the pointer.
    pub magnify: bool,
    /// Open apps that aren't pinned get a button too.
    pub show_running: bool,
    /// The clock, quick settings and the weather at the end of the dock.
    pub status: bool,
    /// The Start button opens Islera's own menu, not Windows'.
    pub own_start: bool,
    /// So do the quick settings and what the clock opens.
    pub own_panels: bool,
    /// Other programs' icons next to the clock, while Windows' taskbar is away.
    pub corner: bool,
    /// From the bottom of the screen, in units.
    pub gap: f32,
}

impl Default for Dock {
    fn default() -> Self {
        Self {
            enabled: false,
            hide_taskbar: true,
            size: 36.0,
            magnify: true,
            show_running: true,
            status: true,
            own_start: true,
            own_panels: true,
            corner: true,
            gap: 6.0,
            edge: DockEdge::Bottom,
            screen: Screen::Primary,
            auto_hide: false,
            previews: true,
            pins: Vec::new(),
            unpinned: Vec::new(),
            order: Vec::new(),
        }
    }
}

/// How the island moves, as the first start asks it: three ready mixes of
/// the motion and performance settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pace {
    /// Springy, at up to 120 pictures a second.
    Fluid,
    /// Soft and calm, at 60.
    Balanced,
    /// Short and plain, at 30; for batteries and older computers.
    Light,
}

impl Pace {
    pub const ALL: [Pace; 3] = [Pace::Fluid, Pace::Balanced, Pace::Light];

    pub fn key(self) -> &'static str {
        match self {
            Pace::Fluid => "pace.fluid",
            Pace::Balanced => "pace.balanced",
            Pace::Light => "pace.light",
        }
    }

    pub fn key_note(self) -> &'static str {
        match self {
            Pace::Fluid => "pace.fluid.d",
            Pace::Balanced => "pace.balanced.d",
            Pace::Light => "pace.light.d",
        }
    }

    fn parts(self) -> (f32, f32, bool, Profile) {
        match self {
            Pace::Fluid => (1.0, 0.65, true, Profile::Smooth),
            Pace::Balanced => (1.0, 0.35, true, Profile::Balanced),
            Pace::Light => (1.6, 0.0, false, Profile::BatterySaver),
        }
    }

    pub fn apply(self, c: &mut Config) {
        let (speed, bounce, alive, profile) = self.parts();
        c.motion = Motion { enabled: true, speed, bounce, alive };
        c.performance.profile = profile;
    }

    /// The mix the settings are now, if they are one.
    pub fn of(c: &Config) -> Option<Pace> {
        Pace::ALL.into_iter().find(|p| {
            let (speed, bounce, alive, profile) = p.parts();
            c.motion.enabled && (c.motion.speed - speed).abs() < 0.01 && (c.motion.bounce - bounce).abs() < 0.01 && c.motion.alive == alive && c.performance.profile == profile
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Motion {
    pub enabled: bool,
    /// 1 is the usual; higher is faster.
    pub speed: f32,
    /// 0 steady, 1 springy.
    pub bounce: f32,
    /// The closed island moves with the song, the clock and the timers.
    pub alive: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Meter {
    Off,
    WhenOpen,
    #[default]
    Always,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Media {
    pub track_peek: bool,
    pub meter: Meter,
    /// The song's words, fetched from LRCLIB.
    pub lyrics: bool,
}

/// What the Clipboard tab may remember.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Copies {
    pub keep: bool,
}

/// What the island shows for a moment as it happens.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alerts {
    /// Caps, Num and Scroll Lock.
    pub locks: bool,
    /// The keyboard writes another language.
    pub language: bool,
    /// The microphone is muted or hears again.
    pub microphone: bool,
    /// Sound goes to another device.
    pub output: bool,
    pub brightness: bool,
    /// Nearly empty, or full.
    pub battery: bool,
    pub drives: bool,
    pub internet: bool,
    /// Windows' own sign for the same thing stays away while ours is shown.
    pub only_ours: bool,
}

/// The weather on the Overview tab.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Weather {
    /// As the user typed it; nothing is asked while it is empty.
    pub place: String,
    pub unit: crate::weather::TempUnit,
}

/// Desktop pictures.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wallpapers {
    /// The section the tab shows, and the picture of the day comes from.
    pub section: crate::wallpapers::Section,
    /// A new picture every day.
    pub daily: bool,
}

/// The slim strip over a fullscreen game.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Strip {
    /// It comes by itself with a game.
    pub on: bool,
    pub fps: bool,
    pub cpu: bool,
    pub gpu: bool,
    pub memory: bool,
    /// Programs the user has called games, as `game::name_of` names them.
    pub games: Vec<String>,
}

impl Strip {
    /// Whether the machine has to be measured for it.
    pub fn measures(&self) -> bool {
        self.cpu || self.gpu || self.memory
    }
}

impl Default for Strip {
    fn default() -> Self {
        Self { on: true, fps: true, cpu: true, gpu: true, memory: true, games: Vec::new() }
    }
}

impl Default for Alerts {
    fn default() -> Self {
        Self { locks: true, language: true, microphone: true, output: true, brightness: true, battery: true, drives: true, internet: true, only_ours: true }
    }
}

impl Default for Copies {
    fn default() -> Self {
        Self { keep: true }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Profile {
    #[default]
    Balanced,
    /// Smoothest, whatever it costs.
    Smooth,
    BatterySaver,
    LowEnd,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Performance {
    pub profile: Profile,
    /// How often the System tab looks, in milliseconds.
    pub monitor_interval_ms: u32,
    /// Nothing is drawn and nothing measured until it is switched off.
    pub gaming_mode: bool,
}

impl Performance {
    /// The most pictures a second, while something moves. It is always a whole
    /// part of what the screen shows.
    pub fn fps(&self) -> u32 {
        match self.profile {
            Profile::Balanced => 144,
            Profile::Smooth => 500,
            Profile::BatterySaver | Profile::LowEnd => 30,
        }
    }
    /// The desktop's blur costs the most on weak graphics.
    pub fn allows_blur(&self) -> bool {
        self.profile != Profile::LowEnd
    }
    pub fn allows_meter(&self) -> bool {
        matches!(self.profile, Profile::Balanced | Profile::Smooth)
    }
    pub fn interval(&self) -> u32 {
        match self.profile {
            Profile::BatterySaver | Profile::LowEnd => self.monitor_interval_ms.max(3000),
            _ => self.monitor_interval_ms,
        }
    }
}

impl Config {
    /// Moving all the time is paid for with power, so saving turns it off.
    pub fn lives(&self) -> bool {
        self.motion.enabled && self.motion.alive && self.performance.allows_meter()
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: VERSION,
            general: Default::default(),
            island: Default::default(),
            appearance: Default::default(),
            motion: Default::default(),
            media: Default::default(),
            copies: Default::default(),
            alerts: Default::default(),
            strip: Default::default(),
            wallpapers: Default::default(),
            weather: Default::default(),
            performance: Default::default(),
            dock: Default::default(),
        }
    }
}

impl Default for General {
    fn default() -> Self {
        Self {
            language: Lang::Auto,
            start_with_windows: false,
            hotkey: true,
            clock_24h: true,
            welcomed: false,
            version: String::new(),
            logos: true,
            mic_key: true,
            updates: Updates::Auto,
        }
    }
}

impl Default for Island {
    fn default() -> Self {
        Self {
            enabled: true,
            style: Style::Island,
            anchor: Anchor::TopCenter,
            screen: Screen::Primary,
            gap: 8.0,
            width: 560.0,
            height: 260.0,
            scale: 1.0,
            open_on_hover: true,
            hover_delay_ms: 200,
            close_delay_ms: 350,
            hide_in_fullscreen: true,
            show_battery: false,
            beside: true,
            show_media: true,
            show_seconds: false,
            edge_light: false,
            volume_peek: true,
            power_peek: true,
            tabs: Tab::ALL.to_vec(),
        }
    }
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: ThemeId::HyperGlass,
            accent: AccentSource::Theme,
            blur: true,
            opacity: 0.5,
            corner_radius: 1.0,
            border: 1.0,
            shadow: 1.0,
            reflection: 1.0,
            font: String::new(),
            custom: Default::default(),
        }
    }
}

impl Default for CustomTheme {
    fn default() -> Self {
        Self { tint_hue: 205.0, tint_saturation: 0.3, tint_lightness: 0.14, accent_hue: 165.0, blur: true }
    }
}

impl Default for Motion {
    fn default() -> Self {
        Self { enabled: true, speed: 1.0, bounce: 0.35, alive: true }
    }
}

impl Default for Media {
    fn default() -> Self {
        Self { track_peek: true, meter: Meter::Always, lyrics: false }
    }
}

impl Default for Performance {
    fn default() -> Self {
        Self { profile: Profile::Balanced, monitor_interval_ms: 1000, gaming_mode: false }
    }
}

fn within(v: &mut f32, lo: f32, hi: f32, default: f32) {
    *v = if v.is_finite() { v.clamp(lo, hi) } else { default };
}

impl Config {
    /// Brings every value back into the range the program can draw.
    pub fn sanitize(&mut self) {
        self.general.version.truncate(self.general.version.char_indices().nth(20).map_or(usize::MAX, |(i, _)| i));
        let i = &mut self.island;
        within(&mut i.gap, 0.0, 80.0, 8.0);
        within(&mut i.width, 520.0, 760.0, 560.0);
        within(&mut i.height, 250.0, 380.0, 260.0);
        within(&mut i.scale, 0.8, 1.5, 1.0);
        i.hover_delay_ms = i.hover_delay_ms.min(2000);
        i.close_delay_ms = i.close_delay_ms.clamp(50, 5000);
        let mut seen = Vec::new();
        i.tabs.retain(|t| {
            !seen.contains(t) && {
                seen.push(*t);
                true
            }
        });
        if i.tabs.is_empty() {
            i.tabs.push(Tab::Media);
        }
        let d = &mut self.dock;
        within(&mut d.size, 32.0, 72.0, 36.0);
        within(&mut d.gap, 0.0, 40.0, 6.0);
        let a = &mut self.appearance;
        within(&mut a.opacity, 0.0, 1.0, 0.5);
        within(&mut a.corner_radius, 0.0, 1.5, 1.0);
        within(&mut a.border, 0.0, 3.0, 1.0);
        within(&mut a.shadow, 0.0, 2.0, 1.0);
        within(&mut a.reflection, 0.0, 1.5, 1.0);
        a.font = a.font.chars().filter(|c| !c.is_control()).take(64).collect();
        let c = &mut a.custom;
        within(&mut c.tint_hue, 0.0, 360.0, 205.0);
        within(&mut c.tint_saturation, 0.0, 1.0, 0.3);
        // Middle greys carry neither light nor dark words well.
        within(&mut c.tint_lightness, 0.0, 1.0, 0.14);
        if (0.28..0.82).contains(&c.tint_lightness) {
            c.tint_lightness = if c.tint_lightness < 0.55 { 0.28 } else { 0.82 };
        }
        within(&mut c.accent_hue, 0.0, 360.0, 165.0);
        within(&mut self.motion.speed, 0.25, 3.0, 1.0);
        within(&mut self.motion.bounce, 0.0, 1.0, 0.35);
        self.performance.monitor_interval_ms = self.performance.monitor_interval_ms.clamp(500, 10_000);
        self.strip.games.truncate(100);
        self.version = VERSION;
    }

    pub fn from_json(text: &str) -> Result<Config, String> {
        let text = text.trim_start_matches('\u{feff}');
        let mut c: Config = serde_json::from_str(text).or_else(|e| Self::what_fits(text).ok_or(e.to_string()))?;
        // Tabs that are new show up, each where it usually is.
        let new: Vec<Tab> = Tab::LATER.into_iter().filter(|(v, t)| c.version < *v && !c.island.tabs.contains(t)).map(|(_, t)| t).collect();
        {
            for t in new {
                let before = Tab::ALL.iter().position(|x| *x == t).unwrap_or(0);
                let at = Tab::ALL[..before].iter().rev().find_map(|b| c.island.tabs.iter().position(|x| x == b)).map_or(0, |i| i + 1);
                c.island.tabs.insert(at, t);
            }
        }
        // It had to be switched on by hand before.
        if c.version < 5 {
            c.strip.on = true;
        }
        c.sanitize();
        Ok(c)
    }

    /// One value that isn't known here, a newer version's theme say, must not
    /// cost all the others.
    fn what_fits(text: &str) -> Option<Config> {
        use serde_json::Value;
        let fits = |v: Value| serde_json::from_value::<Config>(v).is_ok();
        let mut all: serde_json::Map<String, Value> = serde_json::from_str(text).ok()?;
        all.retain(|section, v| match v {
            Value::Object(keys) => {
                keys.retain(|k, x| fits(serde_json::json!({ section: { k: x } })));
                true
            }
            v => fits(serde_json::json!({ section: v })),
        });
        serde_json::from_value(Value::Object(all)).ok()
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
}

/// Where the settings live, and how they get there and back.
pub struct Store {
    path: PathBuf,
    unread: Unread,
}

/// How the settings were found at start.
#[derive(Debug, PartialEq)]
pub enum Loaded {
    Fine,
    /// No file yet.
    First,
    /// The file was broken: the backup (or the defaults) is used and the
    /// broken one kept beside it.
    Recovered(String),
}

impl Store {
    pub fn new(dir: &Path) -> Self {
        Self { path: dir.join("config.json"), unread: Unread::default() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn backup(&self) -> PathBuf {
        self.path.with_extension("json.bak")
    }

    pub fn load(&self) -> (Config, Loaded) {
        let text = match self.unread.read(&self.path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return (Config::default(), Loaded::First),
            Err(e) => {
                let kept = std::fs::read_to_string(self.backup()).ok().and_then(|t| Config::from_json(&t).ok());
                return (kept.unwrap_or_default(), Loaded::Recovered(e.to_string()));
            }
        };
        match Config::from_json(&text) {
            Ok(c) => (c, Loaded::Fine),
            Err(e) => {
                let _ = std::fs::rename(&self.path, self.path.with_extension("json.bad"));
                let kept = std::fs::read_to_string(self.backup()).ok().and_then(|t| Config::from_json(&t).ok());
                (kept.unwrap_or_default(), Loaded::Recovered(e))
            }
        }
    }

    /// Writes whole or not at all; the last good file becomes the backup.
    pub fn save(&self, c: &Config) -> io::Result<()> {
        self.unread.set_aside(&self.path)?;
        write_whole(&self.path, &c.to_json())
    }
}

/// Remembers that a file is there but couldn't be read: locked, or without
/// the right to. Nothing may be written over it unseen.
#[derive(Default)]
pub(crate) struct Unread(Cell<bool>);

impl Unread {
    pub fn read(&self, path: &Path) -> io::Result<String> {
        let read = std::fs::read(path).map(|b| String::from_utf8_lossy(&b).into_owned());
        self.0.set(read.as_ref().is_err_and(|e| e.kind() != io::ErrorKind::NotFound));
        read
    }

    /// Before the first save: what couldn't be read is moved beside it. While
    /// that fails nothing is saved either.
    pub fn set_aside(&self, path: &Path) -> io::Result<()> {
        if self.0.get() {
            std::fs::rename(path, path.with_extension("json.unread"))?;
            self.0.set(false);
        }
        Ok(())
    }
}

/// Writes whole or not at all; what was there becomes the backup.
/// Never half a file: written beside, then put in its place.
pub fn write_whole(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text)?;
    if path.exists() {
        let _ = std::fs::copy(path, path.with_extension("json.bak"));
    }
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hdx-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn older_settings_get_the_new_tabs_once() {
        let c = Config::from_json(r#"{"version":1,"island":{"tabs":["media","calendar","controls"]}}"#).unwrap();
        use Tab::*;
        assert_eq!(c.island.tabs, [Media, Search, Ai, Calendar, Todo, Notes, Clipboard, Shelf, Wallpapers, Controls]);
        let two = Config::from_json(r#"{"version":2,"island":{"tabs":["media","controls"]}}"#).unwrap();
        assert_eq!(two.island.tabs, [Media, Shelf, Wallpapers, Controls]);
        let again = Config::from_json(r#"{"version":4,"island":{"tabs":["media"]},"strip":{"on":false}}"#).unwrap();
        assert_eq!(again.island.tabs, [Media]);
        assert!(again.strip.on, "the strip comes by itself now");
        assert!(!Config::from_json(r#"{"version":5,"strip":{"on":false}}"#).unwrap().strip.on);
    }

    #[test]
    fn settings_survive_a_round_trip() {
        let s = Store::new(&dir("trip"));
        assert_eq!(s.load(), (Config::default(), Loaded::First));
        let mut c = Config::default();
        c.island.anchor = Anchor::BottomCenter;
        c.appearance.theme = ThemeId::Aurora;
        s.save(&c).unwrap();
        assert_eq!(s.load(), (c, Loaded::Fine));
    }

    #[test]
    fn a_broken_file_is_kept_aside_and_the_backup_used() {
        let s = Store::new(&dir("broken"));
        let mut c = Config::default();
        c.island.gap = 20.0;
        s.save(&c).unwrap();
        s.save(&c).unwrap();
        std::fs::write(s.path(), "{ oops").unwrap();
        let (got, how) = s.load();
        assert_eq!(got, c);
        assert!(matches!(how, Loaded::Recovered(_)));
        assert_eq!(std::fs::read_to_string(s.path().with_extension("json.bad")).unwrap(), "{ oops");
    }

    #[test]
    fn one_wrong_value_costs_only_itself() {
        let c = Config::from_json(
            r#"{"version":5,"general":7,"appearance":{"theme":"from-the-future","blur":false},"island":{"gap":12,"style":3},"dock":{"enabled":true,"pins":"?"}}"#,
        )
        .unwrap();
        assert_eq!(c.appearance.theme, Config::default().appearance.theme);
        assert!(!c.appearance.blur && c.dock.enabled && c.dock.pins.is_empty());
        assert_eq!((c.island.gap, c.island.style, c.general), (12.0, Style::Island, General::default()));
        for none in ["", "{ oops", "7"] {
            assert!(Config::from_json(none).is_err(), "{none}");
        }
    }

    #[test]
    fn missing_and_unknown_keys_are_fine() {
        let c = Config::from_json(r#"{"island":{"gap":12},"from_the_future":1}"#).unwrap();
        assert_eq!(c.island.gap, 12.0);
        assert_eq!(c.island.width, Island::default().width);
    }

    #[test]
    fn wild_values_are_brought_back() {
        let c = Config::from_json(r#"{"island":{"gap":-5,"width":99999,"tabs":["media","media"]},"motion":{"speed":0},"performance":{"monitor_interval_ms":1}}"#).unwrap();
        assert_eq!((c.island.gap, c.island.width), (0.0, 760.0));
        assert_eq!(c.island.tabs, [Tab::Media]);
        assert_eq!((c.motion.speed, c.performance.monitor_interval_ms), (0.25, 500));
        assert_eq!(Config::from_json(r#"{"island":{"tabs":[]}}"#).unwrap().island.tabs, [Tab::Media]);
    }

    #[test]
    fn each_pace_is_found_again_and_the_usual_settings_are_balanced() {
        assert_eq!(Pace::of(&Config::default()), Some(Pace::Balanced));
        for p in Pace::ALL {
            let mut c = Config::default();
            p.apply(&mut c);
            assert_eq!(Pace::of(&c), Some(p));
        }
        let mut c = Config::default();
        c.motion.bounce = 0.5;
        assert_eq!(Pace::of(&c), None, "one's own mix is none of them");
    }
}
