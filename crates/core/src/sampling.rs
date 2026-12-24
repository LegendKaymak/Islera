//! When to look again at what is behind glass. Painting a frame is not a
//! look: while something moves, many pictures are made of one.

#[derive(Default)]
pub struct Sampling {
    last: Option<u64>,
    interval: u64,
    fastest: u64,
}

/// While somebody uses the PC a change is found within this time.
const EAGER: u64 = 350;
/// Without a hand on it, what stood still will go on standing still.
const CALM: u64 = 1_500;
/// So many times as long as a look takes, there is none: about a twelfth of
/// one processor at the most, for a film behind the glass.
const PAUSE: u64 = 12;

/// How a look went, and what is asked of the next.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub changed: bool,
    /// Milliseconds it took.
    pub took: u64,
    /// The shortest time between two.
    pub fastest: u64,
    /// Nobody has touched the PC for a while.
    pub calm: bool,
}

impl Sampling {
    pub fn due(&self, now: u64) -> bool {
        self.last.is_none() || self.remaining(now) == 0
    }

    /// A look is on its way: the next is counted from here until it is known
    /// how this one went.
    pub fn asked(&mut self, now: u64) {
        self.last = Some(now);
        self.interval = self.interval.max(self.fastest).max(10);
    }

    /// It was looked at; again as soon as may be, or later and later while
    /// nothing changes there.
    pub fn sampled(&mut self, now: u64, l: Look) {
        let fastest = l.fastest.max(l.took * PAUSE);
        (self.last, self.fastest) = (Some(now), fastest);
        let slowest = if l.calm { CALM } else { EAGER }.max(fastest);
        self.interval = if l.changed { fastest } else { (self.interval.max(fastest) * 3 / 2).min(slowest) };
    }

    /// Something is likely to have changed: another window came to the front,
    /// or it moves. Never sooner than the fastest pace: a window that is
    /// dragged says so hundreds of times a second.
    pub fn soon(&mut self) {
        self.interval = self.interval.min(self.fastest);
    }

    pub fn remaining(&self, now: u64) -> u64 {
        self.last.map_or(0, |t| t.saturating_add(self.interval).saturating_sub(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STILL: Look = Look { changed: false, took: 1, fastest: 50, calm: false };

    #[test]
    fn a_still_desktop_is_looked_at_less_and_less() {
        let mut s = Sampling::default();
        assert!(s.due(0));
        for n in 0..12 {
            s.sampled(n * 500, STILL);
        }
        assert_eq!(s.remaining(5500), 350);
        assert!(!s.due(5849) && s.due(5850));
        // And less still while nobody is there.
        for n in 0..12 {
            s.sampled(6_000 + n * 2_000, Look { calm: true, ..STILL });
        }
        assert_eq!(s.remaining(28_000), 1_500);
        s.sampled(28_010, Look { changed: true, ..STILL });
        assert_eq!(s.remaining(28_025), 35);
        assert!(s.due(28_060));
        s.sampled(28_060, STILL);
        s.soon();
        assert!(!s.due(28_061) && s.due(28_110), "another window in front is looked at next");
    }

    #[test]
    fn a_look_that_takes_long_is_taken_less_often() {
        let mut s = Sampling::default();
        // A film: every look finds another picture.
        s.sampled(0, Look { changed: true, took: 6, ..STILL });
        assert_eq!(s.remaining(0), 72);
        s.soon();
        assert_eq!(s.remaining(0), 72, "however much moves");
        // While one is on its way none is due.
        s.asked(100);
        assert!(!s.due(171) && s.due(172));
        let mut new = Sampling::default();
        new.asked(5);
        assert!(!new.due(6));
    }
}
