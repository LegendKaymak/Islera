//! What the user writes down: tasks, notes and pinned copies. One JSON file
//! beside the settings.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::Rgba;
use crate::calendar::{Date, Moment};
use crate::config::Unread;
use crate::links::{self, Link};

/// What a copied text is, for the sign in front of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Copied {
    Link,
    Mail,
    Colour(Rgba),
    Path,
    Number,
    Text,
}

impl Copied {
    pub fn of(text: &str) -> Self {
        let t = text.trim();
        if t.is_empty() || t.len() > 2_000 || t.contains(['\n', '\t']) {
            return Copied::Text;
        }
        let low = t.get(..12.min(t.len())).unwrap_or(t).to_ascii_lowercase();
        let one = !t.contains(char::is_whitespace);
        if one && (low.starts_with("http://") || low.starts_with("https://") || low.starts_with("www.")) {
            return Copied::Link;
        }
        if let Some(c) = colour(t) {
            return Copied::Colour(c);
        }
        let b = t.as_bytes();
        if t.starts_with(r"\\") || b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/') {
            return Copied::Path;
        }
        // Somebody, one @, and a place with a dot in it.
        if one
            && let Some((who, place)) = t.split_once('@')
            && !who.is_empty()
            && !place.contains('@')
            && place.split_once('.').is_some_and(|(a, z)| !a.is_empty() && z.len() > 1)
        {
            return Copied::Mail;
        }
        if t.len() <= 32 && t.contains(|c: char| c.is_ascii_digit()) && t.chars().all(|c| c.is_ascii_digit() || " .,+-*/()%€$₺£:".contains(c)) {
            return Copied::Number;
        }
        Copied::Text
    }
}

/// `#RGB`, `#RRGGBB`, `#RRGGBBAA`, or `rgb(…)` with three or four numbers.
fn colour(t: &str) -> Option<Rgba> {
    if let Some(h) = t.strip_prefix('#') {
        let long: String = if h.len() == 3 && h.is_ascii() { h.chars().flat_map(|c| [c, c]).collect() } else { h.into() };
        return Rgba::parse(&format!("#{long}"));
    }
    let low = t.to_ascii_lowercase();
    let inside = low.strip_prefix("rgba(").or_else(|| low.strip_prefix("rgb("))?.strip_suffix(')')?;
    let mut n = inside.split([',', ' ']).filter(|p| !p.is_empty()).map(|p| p.parse::<f32>().ok());
    let mut next = || n.next()?.filter(|v| (0.0..=255.0).contains(v)).map(|v| v as u8);
    Some(Rgba(next()?, next()?, next()?, 255))
}

/// Minutes since 1970 on the wall clock.
pub type Minute = i64;

pub fn minute(m: &Moment) -> Minute {
    m.date.days() * 1440 + i64::from(m.hour * 60 + m.minute)
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Task {
    pub text: String,
    pub due: Option<Minute>,
    pub done: bool,
    /// It has been said already that it is due.
    pub told: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lists {
    pub tasks: Vec<Task>,
    pub notes: Vec<String>,
    pub pins: Vec<String>,
    /// The AI shortcuts.
    pub ai: Vec<Link>,
}

impl Default for Lists {
    fn default() -> Self {
        Self { tasks: Vec::new(), notes: Vec::new(), pins: Vec::new(), ai: links::first() }
    }
}

impl Lists {
    /// Open tasks first, the next due on top; done ones last.
    pub fn sort(&mut self) {
        self.tasks.sort_by_key(|t| (t.done, t.due.is_none(), t.due));
    }

    /// The first task that is due and hasn't been told yet, marked as told.
    pub fn take_due(&mut self, now: Minute) -> Option<String> {
        let t = self.tasks.iter_mut().find(|t| !t.done && !t.told && t.due.is_some_and(|d| d <= now))?;
        t.told = true;
        Some(t.text.clone())
    }

    /// Minutes until the next one is due.
    pub fn next_due(&self, now: Minute) -> Option<i64> {
        self.tasks.iter().filter(|t| !t.done && !t.told).filter_map(|t| t.due).map(|d| (d - now).max(0)).min()
    }
}

pub struct Shelf {
    path: PathBuf,
    unread: Unread,
}

impl Shelf {
    pub fn new(dir: &Path) -> Self {
        Self { path: dir.join("lists.json"), unread: Unread::default() }
    }

    /// What was kept. A file that can't be read or understood is put aside,
    /// not overwritten, and its backup is used.
    pub fn load(&self) -> Lists {
        let kept = || std::fs::read_to_string(self.path.with_extension("json.bak")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let mut l: Lists = match self.unread.read(&self.path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|_| {
                let _ = std::fs::rename(&self.path, self.path.with_extension("json.bad"));
                kept()
            }),
            Err(_) => kept(),
        };
        l.ai.retain_mut(Link::tidy);
        l
    }

    pub fn save(&self, l: &Lists) -> io::Result<()> {
        self.unread.set_aside(&self.path)?;
        crate::config::write_whole(&self.path, &serde_json::to_string_pretty(l).unwrap_or_default())
    }
}

fn day_named(w: &str, today: Date) -> Option<i64> {
    const DAYS: [&[&str]; 7] = [
        &["pazartesi", "monday", "mon"],
        &["salı", "tuesday", "tue"],
        &["çarşamba", "wednesday", "wed"],
        &["perşembe", "thursday", "thu"],
        &["cuma", "friday", "fri"],
        &["cumartesi", "saturday", "sat"],
        &["pazar", "sunday", "sun"],
    ];
    match w {
        "bugün" | "today" => return Some(0),
        "yarın" | "tomorrow" => return Some(1),
        _ => {}
    }
    let day = DAYS.iter().position(|names| names.contains(&w))?;
    // "Friday" on a Friday is the next one.
    Some((day as i64 - today.weekday() as i64 - 1).rem_euclid(7) + 1)
}

/// "18:30", "18.30", "6pm", "6:30pm".
fn clock(w: &str) -> Option<u32> {
    let (digits, shift) = match (w.strip_suffix("pm"), w.strip_suffix("am")) {
        (Some(d), _) => (d, Some(12)),
        (_, Some(d)) => (d, Some(0)),
        _ => (w, None),
    };
    let (h, m) = match digits.split_once([':', '.']) {
        Some((h, m)) if m.len() == 2 => (h, m.parse().ok()?),
        None if shift.is_some() => (digits, 0),
        _ => return None,
    };
    let mut h: u32 = h.parse().ok()?;
    if let Some(s) = shift {
        if !(1..=12).contains(&h) {
            return None;
        }
        h = h % 12 + s;
    }
    (h < 24 && m < 60).then_some(h * 60 + m)
}

fn minutes_in(unit: &str) -> Option<i64> {
    Some(match unit {
        "dk" | "dakika" | "min" | "mins" | "minute" | "minutes" => 1,
        "sa" | "saat" | "h" | "hour" | "hours" => 60,
        "gün" | "day" | "days" => 1440,
        _ => return None,
    })
}

/// Takes the time out of what was written: "Kirayı öde yarın 18:00" is
/// "Kirayı öde", due tomorrow at six. A day alone means nine in the morning;
/// a time alone means today, or tomorrow when it has passed.
pub fn task_from(text: &str, now: &Moment) -> Task {
    let words: Vec<&str> = text.split_whitespace().collect();
    let low: Vec<String> = words.iter().map(|w| w.trim_end_matches([',', ';']).replace('I', "ı").replace('İ', "i").to_lowercase()).collect();
    // "İ" and "I" the English way too: "IN 5 MIN".
    let is = |i: usize, list: &[&str]| low.get(i).is_some_and(|w| list.contains(&w.as_str()) || list.contains(&w.replace('ı', "i").as_str()));
    let mut gone = vec![false; words.len()];
    let (mut day, mut time, mut after) = (None, None, None);
    let today = minute(&Moment { hour: 0, minute: 0, second: 0, ..*now });
    for i in 0..words.len() {
        if gone[i] {
            continue;
        }
        // "10 dk sonra", "in 10 min"
        if let (Ok(n), Some(unit)) = (low[i].parse::<i64>(), low.get(i + 1).and_then(|u| minutes_in(u).or_else(|| minutes_in(&u.replace('ı', "i"))))) {
            let turkish = is(i + 2, &["sonra"]);
            let english = i > 0 && is(i - 1, &["in"]);
            if (turkish || english) && (1..10_000).contains(&n) {
                after = Some(n * unit);
                let from = if english { i - 1 } else { i };
                gone[from..=(i + 1 + usize::from(turkish))].fill(true);
                continue;
            }
        }
        if time.is_none() {
            // "saat 18", "at 18"
            let hour = low[i].parse::<u32>().ok().filter(|h| *h < 24 && i > 0 && is(i - 1, &["saat", "at"])).map(|h| h * 60);
            if let Some(t) = clock(&low[i]).or(hour) {
                time = Some(t);
                gone[i] = true;
                if i > 0 && is(i - 1, &["saat", "at"]) {
                    gone[i - 1] = true;
                }
                continue;
            }
        }
        if day.is_none()
            && let Some(d) = day_named(&low[i], now.date)
        {
            day = Some(d);
            gone[i] = true;
            if i > 0 && is(i - 1, &["on"]) {
                gone[i - 1] = true;
            }
            if is(i + 1, &["günü"]) {
                gone[i + 1] = true;
            }
        }
    }
    let at = minute(now);
    let due = match (after, day, time) {
        (Some(n), ..) => Some(at + n),
        (_, Some(d), t) => Some(today + d * 1440 + i64::from(t.unwrap_or(9 * 60))),
        (_, None, Some(t)) => {
            let t = today + i64::from(t);
            Some(if t > at { t } else { t + 1440 })
        }
        _ => None,
    };
    let left: Vec<&str> = words.iter().zip(&gone).filter(|(_, g)| !**g).map(|(w, _)| *w).collect();
    // Nothing but a time: the words stay, so that the task says something.
    let text = if left.is_empty() { words.join(" ") } else { left.join(" ") };
    // "today" in the afternoon is not overdue at once.
    let told = due.is_some_and(|d| d <= at);
    Task { text, due, done: false, told }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Thursday, 17 December 2026, 18:40.
    fn now() -> Moment {
        Moment { date: Date::new(2026, 12, 17), hour: 18, minute: 40, second: 5 }
    }

    fn read(s: &str) -> (String, Option<i64>) {
        let t = task_from(s, &now());
        (t.text, t.due.map(|d| d - minute(&now())))
    }

    #[test]
    fn times_are_taken_out_of_the_words() {
        assert_eq!(read("Kirayı öde yarın 18:00"), ("Kirayı öde".into(), Some(1440 - 40)));
        assert_eq!(read("Süt al"), ("Süt al".into(), None));
        assert_eq!(read("Fırını kapat 10 dk sonra"), ("Fırını kapat".into(), Some(10)));
        assert_eq!(read("call Kaymak in 2 hours"), ("call Kaymak".into(), Some(120)));
        assert_eq!(read("Toplantı saat 20"), ("Toplantı".into(), Some(80)));
        assert_eq!(read("gym 6:30pm"), ("gym".into(), Some(1440 - 10)), "it has passed: tomorrow");
        assert_eq!(read("Cuma günü fatura"), ("fatura".into(), Some(1440 - 18 * 60 - 40 + 9 * 60)));
        assert_eq!(read("pay rent on thursday").1, Some(7 * 1440 - 18 * 60 - 40 + 9 * 60), "the next Thursday");
    }

    #[test]
    fn capitals_are_read_the_english_way_too() {
        assert_eq!(read("Call IN 5 MIN").1, Some(5));
        assert_eq!(read("Ara 5 DAKİKA SONRA").1, Some(5));
    }

    #[cfg(unix)]
    #[test]
    fn what_cannot_be_read_is_never_written_over() {
        let dir = std::env::temp_dir().join(format!("hdx-unread-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("lists.json/inside")).unwrap();
        // A folder of that name can't be read as a file, whoever one is.
        let shelf = Shelf::new(&dir);
        let l = shelf.load();
        shelf.save(&l).unwrap();
        assert!(dir.join("lists.json.unread/inside").exists() || dir.join("lists.json").is_file());
        assert!(dir.join("lists.json").is_file());
        assert!(std::fs::read_dir(&dir).unwrap().flatten().any(|f| f.file_name().to_string_lossy().ends_with("unread")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn numbers_that_are_no_times_stay() {
        for s in ["3 ekmek al", "Oda 25:70", "sürüm 1.2.3", "2 saat çalış"] {
            assert_eq!(read(s), (s.into(), None));
        }
    }

    #[test]
    fn a_task_is_told_once_and_the_next_is_known() {
        let mut l = Lists { tasks: vec![task_from("a 5 dk sonra", &now()), task_from("b", &now())], ..Default::default() };
        let at = minute(&now());
        assert_eq!(l.next_due(at), Some(5));
        assert_eq!(l.take_due(at + 4), None);
        assert_eq!(l.take_due(at + 5), Some("a".into()));
        assert_eq!((l.take_due(at + 6), l.next_due(at + 6)), (None, None));
    }

    #[test]
    fn lists_survive_and_a_broken_file_is_kept() {
        let dir = std::env::temp_dir().join(format!("hdx-lists-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let s = Shelf::new(&dir);
        assert_eq!(s.load(), Lists::default());
        let l = Lists { notes: vec!["Not\niki satır".into()], ..Default::default() };
        s.save(&l).unwrap();
        s.save(&l).unwrap();
        assert_eq!(s.load(), l);
        std::fs::write(dir.join("lists.json"), "{").unwrap();
        assert_eq!(s.load(), l, "from the backup");
        assert!(dir.join("lists.json.bad").exists() || dir.join("lists.json.bad").with_extension("bad").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_copy_is_known_by_how_it_looks() {
        for (text, what) in [
            ("https://github.com/LegendKaymak", Copied::Link),
            ("  WWW.example.org ", Copied::Link),
            ("https://a.b and more", Copied::Text),
            ("kaymak@example.org", Copied::Mail),
            ("@kaymak", Copied::Text),
            ("a@b", Copied::Text),
            (r"C:\Users\Kaymak\foto.png", Copied::Path),
            (r"\\server\ortak", Copied::Path),
            ("#0af", Copied::Colour(Rgba::rgb(0x00AAFF))),
            ("#FF8800", Copied::Colour(Rgba::rgb(0xFF8800))),
            ("rgb(1, 2, 3)", Copied::Colour(Rgba::rgb(0x010203))),
            ("rgba(255 0 0 0.5)", Copied::Colour(Rgba::rgb(0xFF0000))),
            ("#konu", Copied::Text),
            ("1.234,50 ₺", Copied::Number),
            ("+90 372 261 00 00", Copied::Number),
            ("- . ,", Copied::Text),
            ("Yarın 18:00'de görüşelim", Copied::Text),
            ("bir\niki", Copied::Text),
            ("", Copied::Text),
        ] {
            assert_eq!(Copied::of(text), what, "{text}");
        }
    }
}
