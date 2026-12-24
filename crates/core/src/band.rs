//! What programs tell the taskbar about their buttons with `ITaskbarList3`:
//! how far a download has come, and a small sign on the icon, as for unread
//! messages. Pure, so all of it is tested here; the window that is told is
//! the platform's.
//!
//! The messages and the rules a bar follows are adapted from Muelle
//! `crates/muelle-shell/src/taskband.rs` (MIT).

use std::collections::HashMap;

const WM_USER: u32 = 0x400;
/// `SetProgressValue`: the window, and how much is done, up to 0xFFFF.
pub const VALUE: u32 = WM_USER + 64;
/// `SetProgressState`: the window, and one of the `TBPF_` flags.
pub const STATE: u32 = WM_USER + 65;
/// `SetOverlayIcon`: the window, and the icon, or none.
pub const SIGN: u32 = WM_USER + 79;

/// Whether Windows' own taskbar can be told the same: it can where windows and
/// numbers are said (the one in front, one that fills the screen, tabs that
/// join, leave, move or are chosen, and those above). The others hand memory
/// to the process of the window that is told, which would mean nothing to
/// Explorer, or something else.
pub fn goes_on(message: u32) -> bool {
    matches!(message.wrapping_sub(WM_USER), 50 | 60 | 64 | 65 | 67 | 68 | 71 | 72 | 79)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Goes {
    #[default]
    On,
    Paused,
    Failed,
    /// Nobody knows how long it will take.
    Busy,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Progress {
    pub goes: Goes,
    /// 0 to 1.
    pub part: f32,
}

impl Progress {
    /// After `SetProgressState`; nothing once the program takes it away.
    fn state(now: Option<Self>, flags: isize) -> Option<Self> {
        let goes = match flags {
            0 => return None,
            f if f & 1 != 0 => Goes::Busy,
            f if f & 4 != 0 => Goes::Failed,
            f if f & 8 != 0 => Goes::Paused,
            _ => Goes::On,
        };
        Some(Self { goes, part: now.map_or(0.0, |p| p.part) })
    }

    /// After `SetProgressValue`: it shows a bar where there was none and ends
    /// one of unknown length; one that is paused or has failed stays so.
    fn value(now: Option<Self>, raw: isize) -> Self {
        let goes = now.map_or(Goes::On, |p| if p.goes == Goes::Busy { Goes::On } else { p.goes });
        Self { goes, part: raw.clamp(0, 0xFFFF) as f32 / 65535.0 }
    }
}

/// What one window's button shows besides its icon; `P` is a picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Button<P> {
    pub progress: Option<Progress>,
    pub sign: Option<P>,
}

/// All of them, by window.
#[derive(Clone, Debug, PartialEq)]
pub struct Band<P>(HashMap<u64, Button<P>>);

impl<P> Default for Band<P> {
    fn default() -> Self {
        Self(HashMap::new())
    }
}

impl<P: Clone + PartialEq> Band<P> {
    /// A program's message about `window`; `sign` is the picture of `SIGN`.
    /// Whether anything changed that can be seen.
    pub fn told(&mut self, message: u32, window: u64, value: isize, sign: Option<P>) -> bool {
        let b = self.0.entry(window).or_insert(Button { progress: None, sign: None });
        let seen = match message {
            VALUE => {
                let next = Progress::value(b.progress, value);
                // A bar is some thirty pixels long: a hundredth is enough.
                let same = b.progress.is_some_and(|p| p.goes == next.goes && (p.part - next.part).abs() < 0.01 && next.part < 1.0);
                if !same {
                    b.progress = Some(next);
                }
                !same
            }
            STATE => {
                let next = Progress::state(b.progress, value);
                std::mem::replace(&mut b.progress, next) != next
            }
            SIGN => {
                let new = b.sign != sign;
                if new {
                    b.sign = sign;
                }
                new
            }
            _ => false,
        };
        self.0.retain(|_, b| b.progress.is_some() || b.sign.is_some());
        seen
    }

    pub fn get(&self, window: u64) -> Option<&Button<P>> {
        self.0.get(&window)
    }

    pub fn all(&self) -> impl Iterator<Item = (u64, &Button<P>)> {
        self.0.iter().map(|(w, b)| (*w, b))
    }

    /// Those of windows that are gone are forgotten; whether there were any.
    pub fn sweep(&mut self, there: impl Fn(u64) -> bool) -> bool {
        let n = self.0.len();
        self.0.retain(|w, _| there(*w));
        self.0.len() != n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_follows_the_taskbar_s_rules() {
        let mut b: Band<u8> = Band::default();
        // A value alone shows a bar; a hundredth more is nothing to see.
        assert!(b.told(VALUE, 7, 0x4CCC, None));
        let bar = |b: &Band<u8>| b.get(7).and_then(|b| b.progress);
        assert!((bar(&b).unwrap().part - 0.3).abs() < 0.001 && bar(&b).unwrap().goes == Goes::On);
        assert!(!b.told(VALUE, 7, 0x4CDD, None));
        // What is out of range is held; the end is always told.
        assert!(b.told(VALUE, 7, 0xFE80, None) && b.told(VALUE, 7, 0x1_0000, None));
        assert_eq!(bar(&b).unwrap().part, 1.0);
        // Paused and failed ones keep how far they had come, and stay so.
        b.told(VALUE, 7, 0x8000, None);
        assert!(b.told(STATE, 7, 8, None) && !b.told(STATE, 7, 8, None));
        assert!(b.told(VALUE, 7, 0x9000, None));
        assert_eq!(bar(&b).map(|p| (p.goes, p.part > 0.55)), Some((Goes::Paused, true)));
        assert!(b.told(STATE, 7, 4, None) && bar(&b).unwrap().goes == Goes::Failed);
        // One of unknown length ends with the first value.
        assert!(b.told(STATE, 7, 1, None) && bar(&b).unwrap().goes == Goes::Busy);
        assert!(b.told(VALUE, 7, 0, None) && bar(&b).unwrap().goes == Goes::On);
        // Taken away, nothing is kept.
        assert!(b.told(STATE, 7, 0, None) && !b.told(STATE, 7, 0, None));
        assert!(b.get(7).is_none() && b.all().count() == 0);
    }

    #[test]
    fn what_holds_memory_stays_here() {
        assert!(goes_on(VALUE) && goes_on(STATE) && goes_on(SIGN) && goes_on(WM_USER + 60));
        // Buttons under a window's picture, words, a part of the window.
        assert!([76, 77, 80, 81, 85, 87].iter().all(|n| !goes_on(WM_USER + n)));
        assert!(!goes_on(0) && !goes_on(0xC001));
    }

    #[test]
    fn a_sign_comes_changes_and_goes_with_its_window() {
        let mut b: Band<u8> = Band::default();
        assert!(b.told(SIGN, 1, 0, Some(5)) && !b.told(SIGN, 1, 0, Some(5)) && b.told(SIGN, 1, 0, Some(6)));
        assert!(b.told(SIGN, 2, 0, Some(9)) && !b.told(0x400 + 51, 2, 0, None), "tabs and the like are no business of ours");
        assert_eq!(b.get(1).unwrap().sign, Some(6));
        assert!(b.sweep(|w| w == 1) && !b.sweep(|w| w == 1));
        assert!(b.told(SIGN, 1, 0, None) && b.all().next().is_none());
    }
}
