//! What the machine tells of itself, shown for a moment: a lock key, the
//! keyboard's language, the microphone, a headset, the screen's brightness,
//! the battery, a drive, the internet.

use hdx_core::config::Config;

use crate::model::{Battery, Peek};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lock {
    Caps,
    Num,
    Scroll,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Told {
    #[default]
    Nothing,
    Lock(Lock, bool),
    /// Its short sign and its own name: TR, Türkçe.
    Language(String, String),
    /// Whether it hears.
    Microphone(bool),
    /// The sound goes there now.
    Output(String),
    /// 0 to 1.
    Brightness(f32),
    BatteryLow,
    BatteryFull,
    /// Its letter, and whether it came or went.
    Drive(char, bool),
    Internet(bool),
    /// The strip over games was switched by its keys.
    Strip(bool),
    /// A screenshot was kept, under this name.
    Shot(String),
    /// A file was made, under this name.
    Made(String),
    /// The program was updated, to this version. A click says what is new.
    Version(String),
    /// The island goes until it is called back.
    Quiet,
    /// A game has ended: minutes, and pictures a second on average.
    Played(u32, Option<u32>),
    /// A game kept the screen for itself, so the strip couldn't be seen.
    Unseen,
    /// A newer version is there.
    Newer(String),
}

impl Told {
    pub fn wanted(&self, cfg: &Config) -> bool {
        let a = &cfg.alerts;
        match self {
            Told::Nothing => false,
            Told::Lock(..) => a.locks,
            Told::Language(..) => a.language,
            Told::Microphone(_) => a.microphone,
            Told::Output(_) => a.output,
            Told::Brightness(_) => a.brightness,
            Told::BatteryLow | Told::BatteryFull => a.battery,
            Told::Drive(..) => a.drives,
            Told::Internet(_) => a.internet,
            Told::Strip(_) | Told::Shot(_) | Told::Made(_) | Told::Version(_) | Told::Quiet | Told::Played(..) | Told::Unseen | Told::Newer(_) => true,
        }
    }

    /// One line is enough for it.
    pub fn small(&self) -> bool {
        !matches!(self, Told::Nothing | Told::Version(_) | Told::Output(_) | Told::BatteryLow | Told::BatteryFull | Told::Drive(..))
    }

    pub fn stays_ms(&self) -> u64 {
        match self {
            Told::Quiet => 3_400,
            Told::Newer(_) => 4_000,
            Told::Played(..) => 5_000,
            Told::Unseen => 7_000,
            Told::Version(_) => 12_000,
            _ => Peek::Told.stays_ms(),
        }
    }

    /// How much room that line needs.
    pub fn width(&self) -> f32 {
        match self {
            Told::Quiet => 318.0,
            Told::Unseen => 372.0,
            Told::Newer(_) => 288.0,
            Told::Played(..) => 272.0,
            _ => 240.0,
        }
    }

    /// What is worth telling as the battery goes from `a` to `b`.
    pub fn of_battery(a: Battery, b: Battery) -> Option<Told> {
        let falls = |to: u8| a.percent > to && b.percent <= to;
        if !b.plugged && (falls(20) || falls(10)) {
            Some(Told::BatteryLow)
        } else if a.plugged && b.plugged && a.percent < 100 && b.percent == 100 {
            Some(Told::BatteryFull)
        } else {
            None
        }
    }
}

/// Windows' "Headphones (AirPods Pro)" as a name and a kind.
pub fn output_name(full: &str) -> (&str, &str) {
    match full.split_once(" (") {
        Some((kind, name)) if name.ends_with(')') && !kind.is_empty() => (&name[..name.len() - 1], kind),
        _ => (full, ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_battery_is_told_of_once_at_each_mark() {
        let b = |percent, plugged| Battery { percent, plugged };
        assert_eq!(Told::of_battery(b(21, false), b(20, false)), Some(Told::BatteryLow));
        assert_eq!(Told::of_battery(b(20, false), b(19, false)), None);
        assert_eq!(Told::of_battery(b(12, false), b(9, false)), Some(Told::BatteryLow));
        assert_eq!(Told::of_battery(b(21, true), b(20, true)), None);
        assert_eq!(Told::of_battery(b(99, true), b(100, true)), Some(Told::BatteryFull));
        assert_eq!(Told::of_battery(b(100, true), b(100, true)), None);
    }

    #[test]
    fn a_headset_goes_by_its_own_name() {
        assert_eq!(output_name("Kulaklık (AirPods Pro)"), ("AirPods Pro", "Kulaklık"));
        assert_eq!(output_name("Speakers (Realtek(R) Audio)"), ("Realtek(R) Audio", "Speakers"));
        assert_eq!(output_name("HDMI"), ("HDMI", ""));
    }
}
