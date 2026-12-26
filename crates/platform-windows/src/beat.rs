//! The screen's own beat. Everything that moves is drawn once for each picture
//! the screen shows, right after the one before went out: a timer of our own
//! drifts against the screen, and then some pictures are shown twice and
//! others never.
//!
//! Windows says when the screen last began a picture and how long one takes;
//! the rest is counted from there. `DwmFlush`, which waits for the compositor,
//! would be simpler, but it also waits for what we have just drawn: measured
//! on Windows 10 and 11, only half as many pictures reached the screen.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{DWM_TIMING_INFO, DwmGetCompositionTimingInfo};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL};

/// Where in the screen's picture ours is drawn: Windows is done with that one,
/// and there is time left before the next.
const WHEN: f32 = 0.35;
/// How often Windows is asked: another screen, another rate, a slow drift.
const ASK: Duration = Duration::from_millis(400);
const USUAL: Duration = Duration::from_micros(16_667);

/// Whether Windows draws without a graphics card. There no screen gives a
/// beat, and what comes a little more slowly than Windows' own clock arrives
/// more often: measured, 57 pictures a second instead of 40.
static BY_HAND: AtomicBool = AtomicBool::new(false);

/// Tells of the chip that draws.
pub(crate) fn without_card(on: bool) {
    BY_HAND.store(on, Ordering::Relaxed);
}

/// Between two of the screen's pictures, in microseconds, for the log.
static PERIOD: AtomicU32 = AtomicU32::new(0);

pub struct Beats {
    asked: Option<Instant>,
    /// When the screen began one of its pictures.
    base: Instant,
    period: Duration,
    /// The next picture of ours, not before.
    next: Instant,
}

/// Where the screen is, as those that draw are told of it.
#[derive(Clone, Copy, Debug)]
pub struct Beat {
    /// The screen has begun another picture since the last time.
    pub on: bool,
    /// Between two of the screen's.
    pub period: Duration,
    /// Between two of ours: a whole number of those.
    pub frame: Duration,
}

impl Beat {
    fn new(on: bool, period: Duration, most: u32) -> Self {
        Self { on, period, frame: period * every(period, most) }
    }

    /// Whether what has moved for `since` is to be drawn now.
    pub fn due(&self, since: Duration) -> bool {
        self.on && since + self.period / 2 >= self.frame
    }

    /// How long it moves on, in seconds: whole beats, as the screen shows it,
    /// and not when this thread happened to wake.
    pub fn step(&self, since: Duration) -> f32 {
        let p = self.period.as_secs_f32();
        ((since.as_secs_f32() / p).round().max(1.0) * p).min(0.1)
    }

    /// No more than so many a second.
    pub fn at_most(self, fps: u32) -> Self {
        Self { frame: self.frame.max(self.period * every(self.period, fps)), ..self }
    }
}

/// Every how many of the screen's pictures is one of ours, for no more than
/// about `most` a second. A little more than that is better than half.
fn every(period: Duration, most: u32) -> u32 {
    let hz = 1.0 / period.as_secs_f32().max(0.001);
    ((hz / most.max(1) as f32 - 0.25).ceil() as u32).max(1)
}

/// The first of the screen's beats after `now`, but not one that is about to
/// come at once: after a late one there would be two together.
fn following(base: Instant, period: Duration, now: Instant) -> Instant {
    let since = now.saturating_duration_since(base) + period * 3 / 10;
    let n = since.as_nanos() / period.as_nanos().max(1) + 1;
    base + Duration::from_nanos((period.as_nanos() * n) as u64)
}

impl Default for Beats {
    fn default() -> Self {
        // A busy program in front must not make it stutter.
        // SAFETY: this very thread, the one that draws.
        let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL) };
        let now = Instant::now();
        Self { asked: None, base: now, period: USUAL, next: now }
    }
}

impl Beats {
    /// Looks once; what draws until the next look goes by this.
    pub fn look(&mut self, most: u32) -> Beat {
        let now = Instant::now();
        let on = now + Duration::from_micros(250) >= self.next;
        if on {
            if self.asked.is_none_or(|t| now - t > ASK) {
                self.asked = Some(now);
                if let Some((base, period)) = screen(now) {
                    (self.base, self.period) = (base + period.mul_f32(WHEN), period);
                    PERIOD.store(period.as_micros() as u32, Ordering::Relaxed);
                }
            }
            self.next = following(self.base, self.period, now);
        }
        Beat::new(on, self.period, most)
    }

    /// How long until the screen's next picture, in microseconds.
    pub fn wait(&self) -> u64 {
        self.next.saturating_duration_since(Instant::now()).as_micros() as u64
    }
}

/// When the main screen last began a picture, and how long one takes; `None`
/// without a real screen.
fn screen(now: Instant) -> Option<(Instant, Duration)> {
    if BY_HAND.load(Ordering::Relaxed) {
        return None;
    }
    let mut t = DWM_TIMING_INFO { cbSize: size_of::<DWM_TIMING_INFO>() as u32, ..Default::default() };
    let (mut at, mut hz) = (0, 0);
    // SAFETY: plain queries into locals; no window means the whole desktop.
    unsafe {
        DwmGetCompositionTimingInfo(HWND::default(), &mut t).ok()?;
        QueryPerformanceCounter(&mut at).ok()?;
        QueryPerformanceFrequency(&mut hz).ok()?;
    }
    let (began, period, hz) = (t.qpcVBlank, t.qpcRefreshPeriod, hz as u64);
    let period = Duration::from_nanos(period.checked_mul(1_000_000_000)? / hz.max(1));
    if !(Duration::from_micros(1_900)..=Duration::from_millis(50)).contains(&period) {
        return None;
    }
    // Windows may name the one that is about to begin.
    let ahead = Duration::from_nanos((began.saturating_sub(at as u64)).checked_mul(1_000_000_000)? / hz.max(1));
    let ago = Duration::from_nanos(((at as u64).saturating_sub(began)).checked_mul(1_000_000_000)? / hz.max(1));
    if ago > Duration::from_secs(5) || ahead > Duration::from_millis(200) {
        return None;
    }
    let back = if ahead.is_zero() { ago } else { period * (ahead.as_nanos() / period.as_nanos() + 1) as u32 - ahead };
    Some((now.checked_sub(back)?, period))
}

/// The screen's pictures a second, as Windows says; 0 where it doesn't.
pub fn rate() -> f32 {
    match PERIOD.load(Ordering::Relaxed) {
        0 => 0.0,
        p => 1_000_000.0 / p as f32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hz(n: f32) -> Duration {
        Duration::from_secs_f32(1.0 / n)
    }

    #[test]
    fn a_picture_for_each_of_the_screens() {
        for (screen, most, n) in [(60.0, 144, 1), (59.9, 60, 1), (75.0, 60, 1), (144.0, 144, 1), (165.0, 144, 1), (240.0, 144, 2), (144.0, 60, 3), (60.0, 30, 2), (144.0, 30, 5)] {
            assert_eq!(every(hz(screen), most), n, "{screen} {most}");
        }
    }

    #[test]
    fn it_waits_for_the_beat_and_moves_by_whole_ones() {
        let b = Beat::new(true, hz(100.0), 30);
        assert_eq!(b.frame, hz(100.0) * 4);
        assert!(!b.due(hz(100.0) * 3) && b.due(Duration::from_millis(39)) && b.due(Duration::from_millis(80)));
        assert!(!Beat { on: false, ..b }.due(Duration::from_secs(1)));
        assert!((b.step(Duration::from_millis(12)) - 0.01).abs() < 1e-5 && (b.step(Duration::from_millis(28)) - 0.03).abs() < 1e-5);
        assert_eq!(b.step(Duration::from_secs(5)), 0.1);
    }

    #[test]
    fn the_next_one_is_on_the_beat_and_never_at_once() {
        let (base, ms) = (Instant::now(), Duration::from_millis);
        let after = |now: Duration| following(base, ms(10), base + now) - base;
        assert_eq!(after(ms(0)), ms(10));
        assert_eq!(after(ms(41)), ms(50));
        // Woken late, but not too late.
        assert_eq!(after(ms(46)), ms(50));
        assert_eq!(after(ms(48)), ms(60));
    }
}
