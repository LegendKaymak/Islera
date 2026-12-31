//! Everything the island can show.

use std::collections::{BTreeMap, HashMap, VecDeque};

use hdx_core::Rgba;
use hdx_core::calendar::{Date, Moment};
use hdx_core::lists::Lists;
use hdx_core::timers::{Countdown, Phase, Pomodoro, Stopwatch};
use hdx_media::Track;
use hdx_system_monitor::Monitor;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Battery {
    /// 0 to 100.
    pub percent: u8,
    pub plugged: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Volume {
    /// 0 to 1.
    pub level: f32,
    pub muted: bool,
}

impl Volume {
    /// Where one press of a volume key takes it: the next even percent, as
    /// Windows does it, and sound again if it was muted.
    pub fn stepped(self, up: bool) -> Volume {
        let now = (self.level.clamp(0.0, 1.0) * 100.0).round() as i32;
        let next = if up { now / 2 * 2 + 2 } else { (now + 1) / 2 * 2 - 2 }.clamp(0, 100);
        Volume { level: next as f32 / 100.0, muted: next == 0 }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TimerMode {
    #[default]
    Countdown,
    Stopwatch,
    Pomodoro,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timers {
    pub mode: TimerMode,
    pub countdown: Countdown,
    pub stopwatch: Stopwatch,
    pub pomodoro: Pomodoro,
}

impl Default for Timers {
    fn default() -> Self {
        Self { mode: TimerMode::Countdown, countdown: Countdown::new(5 * 60_000), stopwatch: Default::default(), pomodoro: Default::default() }
    }
}

use crate::told::Told;
use hdx_core::wallpapers::{Pick, Section};

/// The timer worth showing on the closed island.
#[derive(Clone, Debug, PartialEq)]
pub struct Live {
    pub text: String,
    /// 0 to 1; a stopwatch has no end.
    pub part: Option<f32>,
    /// Milliseconds to its end.
    pub left: Option<u64>,
}

impl Timers {
    pub fn running(&self) -> bool {
        self.countdown.running() || self.stopwatch.running() || self.pomodoro.count.running()
    }

    /// The running one that ends first; a stopwatch comes last.
    pub fn live(&self, now: u64) -> Option<Live> {
        use hdx_core::timers::{clock, clock_left};
        [&self.countdown, &self.pomodoro.count]
            .into_iter()
            .filter(|c| c.running())
            .min_by_key(|c| c.left(now))
            .map(|c| Live { text: clock_left(c.left(now)), part: Some(c.done(now)), left: Some(c.left(now)) })
            .or_else(|| self.stopwatch.running().then(|| Live { text: clock(self.stopwatch.elapsed(now)), part: None, left: None }))
    }
}

/// Something that shows itself for a moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Peek {
    Volume,
    Power,
    Track,
    TimerDone,
    PhaseDone(Phase),
    /// Another type was chosen: it shows what it does.
    Hello,
    /// A task is due.
    Reminder,
    Copied,
    /// What `Model::told` says.
    Told,
}

impl Peek {
    pub fn stays_ms(self) -> u64 {
        match self {
            Peek::Volume => 1_400,
            Peek::Power | Peek::Track | Peek::Hello => 2_600,
            Peek::TimerDone | Peek::PhaseDone(_) | Peek::Reminder => 8_000,
            Peek::Copied => 1_200,
            Peek::Told => 2_000,
        }
    }
}

/// The words of the song that plays.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lyrics {
    /// Title and artist they are for.
    pub song: (String, String),
    pub lines: Vec<hdx_core::lyrics::Line>,
    pub looking: bool,
}

impl Lyrics {
    pub fn are_for(&self, t: &Track) -> bool {
        self.song.0 == t.title && self.song.1 == t.artist
    }
}

/// A file on the shelf.
#[derive(Clone, Debug, PartialEq)]
pub struct Shelved {
    pub path: String,
    /// The shell's picture of it, in `Images`.
    pub image: Option<u64>,
    /// It isn't there any more.
    pub gone: bool,
}

impl Shelved {
    pub fn new(path: String) -> Self {
        Self { path, image: None, gone: false }
    }

    pub fn name(&self) -> &str {
        let p = self.path.trim_end_matches(['\\', '/']);
        p.rfind(['\\', '/']).map_or(p, |i| &p[i + 1..])
    }
}

/// The Wallpapers tab.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Walls {
    pub section: Section,
    pub pictures: Vec<Wall>,
    /// The card of the user's own wallpaper.
    pub yours: Option<u64>,
    /// What the desktop shows.
    pub current: Pick,
    /// What is being put up.
    pub busy: Option<Pick>,
    /// The list is being asked for.
    pub looking: bool,
    /// What went wrong last, as words to translate.
    pub said: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Wall {
    pub id: String,
    pub title: String,
    /// Its card's id in `Images`.
    pub image: Option<u64>,
}

/// Pictures a second, as they reach the screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frames {
    /// `None` until it is known, or where it can't be.
    pub now: Option<f32>,
    /// The last seconds, the newest at the end.
    pub past: VecDeque<f32>,
    /// Nobody counts here; there is no place for them then.
    pub uncounted: bool,
}

impl Frames {
    pub const PAST: usize = 24;

    pub fn push(&mut self, n: Option<f32>) {
        self.now = n;
        if let Some(n) = n {
            self.past.push_back(n);
            if self.past.len() > Self::PAST {
                self.past.pop_front();
            }
        }
    }
}

/// What a search found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    App,
    File,
    Folder,
    Setting,
    /// The value of a sum, to copy.
    Sum,
    Web,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub kind: Kind,
    pub name: String,
    /// Where a file lies; empty where the kind says enough.
    pub detail: String,
    /// What opens it; only the platform reads this.
    pub target: String,
}

/// A program as the task list shows it: all its processes together.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Process {
    pub name: String,
    /// Percent of the whole processor.
    pub cpu: f32,
    pub memory: u64,
    /// Ending it would take Windows down or isn't allowed.
    pub fixed: bool,
}

/// A page's own sign, a picture in `Images`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Logo {
    pub id: u64,
    /// It fills its square; others lie on a white tile.
    pub full: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    /// What the last update brought.
    pub news: Vec<hdx_core::news::Brought>,
    /// A clock that never goes back, in milliseconds.
    pub now: u64,
    pub moment: Moment,
    pub track: Option<Track>,
    /// The decoded artwork's id in `Images`.
    pub art: Option<u64>,
    /// The colour that stands out in it.
    pub art_color: Option<Rgba>,
    /// `None` on a PC without one.
    pub battery: Option<Battery>,
    /// `None` without an output device.
    pub volume: Option<Volume>,
    /// Whether Windows says there is a way to the internet.
    pub online: bool,
    pub monitor: Monitor,
    /// Output level, newest last, 0 to 1. Empty while not measured.
    pub levels: VecDeque<f32>,
    pub timers: Timers,
    pub lists: Lists,
    /// The last task that came due.
    pub reminder: String,
    pub walls: Walls,
    pub weather: Option<hdx_core::weather::Report>,
    /// Why there is no weather, as words to translate.
    pub weather_said: Option<&'static str>,
    pub lyrics: Lyrics,
    pub shelf: Vec<Shelved>,
    /// Files are being dragged over the island.
    pub shelf_over: bool,
    /// A file being made into another format, and how far it has come.
    pub work: Option<(String, hdx_core::shelf::To, f32)>,
    /// What happened last on the shelf, as words to translate.
    pub shelf_said: Option<&'static str>,
    /// While a game is played under the strip.
    pub frames: Option<Frames>,
    /// What the machine told of itself last.
    pub told: Told,
    /// For what stands in the search field.
    pub found: Vec<Answer>,
    /// Copied texts, the newest first.
    pub copies: Vec<String>,
    /// The busiest first.
    pub processes: Vec<Process>,
    /// By host.
    pub logos: BTreeMap<String, Logo>,
    /// Programs' own icons, by what opens them.
    pub icons: HashMap<String, Logo>,
    /// The apps pinned to the dock, for the search before anything is typed.
    pub at_hand: Vec<(Answer, Option<Logo>)>,
    pub update: hdx_core::update::State,
}

impl Default for Model {
    fn default() -> Self {
        Self {
            news: Vec::new(),
            now: 0,
            moment: Moment { date: Date::new(2026, 1, 1), hour: 0, minute: 0, second: 0 },
            track: None,
            art: None,
            art_color: None,
            battery: None,
            volume: None,
            online: true,
            monitor: Monitor::default(),
            levels: VecDeque::new(),
            timers: Timers::default(),
            lists: Lists::default(),
            reminder: String::new(),
            frames: None,
            walls: Walls::default(),
            weather: None,
            weather_said: None,
            lyrics: Lyrics::default(),
            shelf: Vec::new(),
            shelf_over: false,
            work: None,
            shelf_said: None,
            told: Told::Nothing,
            found: Vec::new(),
            copies: Vec::new(),
            processes: Vec::new(),
            logos: BTreeMap::new(),
            icons: HashMap::new(),
            at_hand: Vec::new(),
            update: Default::default(),
        }
    }
}

impl Model {
    pub const LEVELS: usize = 48;
    pub const COPIES: usize = 50;

    /// A text was copied: it goes on top, once.
    pub fn push_copy(&mut self, text: String) {
        if text.trim().is_empty() {
            return;
        }
        self.copies.retain(|c| *c != text);
        self.copies.insert(0, text);
        self.copies.truncate(Self::COPIES);
    }

    pub fn push_level(&mut self, v: f32) {
        self.levels.push_back(v.clamp(0.0, 1.0));
        if self.levels.len() > Self::LEVELS {
            self.levels.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_volume_key_goes_to_the_next_even_percent() {
        let to = |level, up| (Volume { level, muted: true }.stepped(up).level * 100.0).round() as i32;
        assert_eq!([to(0.42, true), to(0.42, false), to(0.43, true), to(0.43, false)], [44, 40, 44, 42]);
        assert_eq!([to(1.0, true), to(0.01, false), to(0.0, false), to(0.0, true)], [100, 0, 0, 2]);
        assert!(!Volume { level: 0.5, muted: true }.stepped(true).muted, "a step is heard");
    }
}
