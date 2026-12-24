//! Countdown, stopwatch and pomodoro. They keep moments, not ticks: nothing
//! runs between two looks, and a late look is still right.

/// All times are milliseconds on a clock that never goes back.
pub type Ms = u64;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stopwatch {
    before: Ms,
    since: Option<Ms>,
}

impl Stopwatch {
    pub fn running(&self) -> bool {
        self.since.is_some()
    }
    pub fn elapsed(&self, now: Ms) -> Ms {
        self.before + self.since.map_or(0, |s| now.saturating_sub(s))
    }
    pub fn toggle(&mut self, now: Ms) {
        if self.running() {
            self.before = self.elapsed(now);
            self.since = None;
        } else {
            self.since = Some(now);
        }
    }
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Countdown {
    pub total: Ms,
    watch: Stopwatch,
}

impl Countdown {
    pub const MAX: Ms = 24 * 60 * 60 * 1000;

    pub fn new(total: Ms) -> Self {
        Self { total, watch: Stopwatch::default() }
    }
    pub fn running(&self) -> bool {
        self.watch.running()
    }
    /// Started and not yet reset.
    pub fn begun(&self, now: Ms) -> bool {
        self.watch.elapsed(now) > 0 || self.running()
    }
    pub fn left(&self, now: Ms) -> Ms {
        self.total.saturating_sub(self.watch.elapsed(now))
    }
    /// How much is done, 0 to 1.
    pub fn done(&self, now: Ms) -> f32 {
        if self.total == 0 { 0.0 } else { 1.0 - self.left(now) as f32 / self.total as f32 }
    }
    pub fn toggle(&mut self, now: Ms) {
        if self.total > 0 {
            self.watch.toggle(now);
        }
    }
    pub fn reset(&mut self) {
        self.watch.reset();
    }
    pub fn set(&mut self, total: Ms) {
        *self = Self::new(total.min(Self::MAX));
    }
    /// Longer or shorter by `by`, even while it runs; at least a minute.
    pub fn adjust(&mut self, by: i64) {
        self.total = self.total.saturating_add_signed(by).clamp(60_000, Self::MAX);
    }
    /// True once, when it has run out; it is then reset.
    pub fn take_finished(&mut self, now: Ms) -> bool {
        let over = self.running() && self.left(now) == 0;
        if over {
            self.reset();
        }
        over
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Focus,
    Break,
    LongBreak,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pomodoro {
    pub phase: Phase,
    /// Focus rounds finished.
    pub rounds: u32,
    pub count: Countdown,
}

impl Default for Pomodoro {
    fn default() -> Self {
        Self { phase: Phase::Focus, rounds: 0, count: Countdown::new(Self::length(Phase::Focus)) }
    }
}

impl Pomodoro {
    /// A long break after this many rounds.
    pub const SET: u32 = 4;

    pub fn length(p: Phase) -> Ms {
        60_000
            * match p {
                Phase::Focus => 25,
                Phase::Break => 5,
                Phase::LongBreak => 15,
            }
    }

    /// On to the next phase; it waits to be started.
    pub fn skip(&mut self) {
        self.phase = match self.phase {
            Phase::Focus => {
                self.rounds += 1;
                if self.rounds.is_multiple_of(Self::SET) { Phase::LongBreak } else { Phase::Break }
            }
            _ => Phase::Focus,
        };
        self.count = Countdown::new(Self::length(self.phase));
    }

    /// The phase that has just ended; the next one starts by itself.
    pub fn take_finished(&mut self, now: Ms) -> Option<Phase> {
        self.count.take_finished(now).then(|| {
            let ended = self.phase;
            self.skip();
            self.count.toggle(now);
            ended
        })
    }
}

/// `1:02:03` or `12:34`.
pub fn clock(ms: Ms) -> String {
    let s = ms / 1000;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m:02}:{s:02}") }
}

/// What is left, rounded up: a fresh five minutes reads 05:00, and 00:00
/// only when it is over.
pub fn clock_left(ms: Ms) -> String {
    clock(ms.div_ceil(1000) * 1000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pausing_keeps_the_time() {
        let mut w = Stopwatch::default();
        w.toggle(1_000);
        w.toggle(4_000);
        assert_eq!(w.elapsed(99_000), 3_000);
        w.toggle(100_000);
        assert_eq!(w.elapsed(101_000), 4_000);
    }

    #[test]
    fn a_countdown_ends_once_even_when_looked_at_late() {
        let mut c = Countdown::new(60_000);
        c.toggle(0);
        assert!(!c.take_finished(59_999));
        assert!(c.take_finished(500_000));
        assert!(!c.take_finished(500_001));
        assert_eq!(c.left(500_001), 60_000, "ready to go again");
    }

    #[test]
    fn it_can_be_stretched_while_running() {
        let mut c = Countdown::new(120_000);
        c.toggle(0);
        c.adjust(60_000);
        assert_eq!(c.left(30_000), 150_000);
        c.adjust(-600_000);
        assert_eq!(c.total, 60_000, "never below a minute");
    }

    #[test]
    fn four_rounds_earn_a_long_break() {
        let mut p = Pomodoro::default();
        let mut now = 0;
        p.count.toggle(now);
        let mut seen = Vec::new();
        for _ in 0..8 {
            now += Pomodoro::length(p.phase);
            p.take_finished(now).unwrap();
            seen.push(p.phase);
        }
        use Phase::*;
        assert_eq!(seen, [Break, Focus, Break, Focus, Break, Focus, LongBreak, Focus]);
        assert!(p.count.running());
    }

    #[test]
    fn times_are_written_plainly() {
        assert_eq!((clock(0), clock(754_000), clock(3_723_000)), ("00:00".into(), "12:34".into(), "1:02:03".into()));
        assert_eq!((clock_left(300_000), clock_left(299_001), clock_left(1)), ("05:00".into(), "05:00".into(), "00:01".into()));
    }
}
