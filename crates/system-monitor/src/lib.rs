//! Measurements of the machine and their short history. A value the machine
//! doesn't give is `None` and shown as such, never made up.
#![forbid(unsafe_code)]

use std::collections::VecDeque;

/// Counters as read; most only mean something against an earlier reading.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Raw {
    pub at_ms: u64,
    /// (idle, total) processor time.
    pub cpu: Option<(u64, u64)>,
    /// (used, total) bytes.
    pub memory: Option<(u64, u64)>,
    /// Bytes (received, sent) since start.
    pub net: Option<(u64, u64)>,
    /// Percent.
    pub gpu: Option<f32>,
    /// (free, total) bytes of the system drive.
    pub disk: Option<(u64, u64)>,
    pub uptime_ms: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sample {
    pub cpu: Option<f32>,
    pub memory: Option<(u64, u64)>,
    /// Bytes per second.
    pub down: Option<u64>,
    pub up: Option<u64>,
    pub gpu: Option<f32>,
    pub disk: Option<(u64, u64)>,
    pub uptime_ms: u64,
}

impl Sample {
    pub fn memory_percent(&self) -> Option<f32> {
        self.memory.filter(|m| m.1 > 0).map(|(used, total)| used as f32 / total as f32 * 100.0)
    }
}

/// What happened between two readings.
pub fn between(a: &Raw, b: &Raw) -> Sample {
    let cpu = a.cpu.zip(b.cpu).and_then(|(a, b)| {
        let total = b.1.saturating_sub(a.1);
        (total > 0).then(|| ((1.0 - b.0.saturating_sub(a.0) as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32)
    });
    let ms = b.at_ms.saturating_sub(a.at_ms);
    let per_second = |x: u64, y: u64| y.saturating_sub(x).saturating_mul(1000) / ms.max(1);
    let net = a.net.zip(b.net).filter(|_| ms > 0).map(|(a, b)| (per_second(a.0, b.0), per_second(a.1, b.1)));
    Sample { cpu, memory: b.memory, down: net.map(|n| n.0), up: net.map(|n| n.1), gpu: b.gpu, disk: b.disk, uptime_ms: b.uptime_ms }
}

pub const HISTORY: usize = 60;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Monitor {
    last: Option<Raw>,
    pub now: Sample,
    pub cpu: VecDeque<f32>,
    pub memory: VecDeque<f32>,
    pub net: VecDeque<f32>,
    pub gpu: VecDeque<f32>,
}

impl Monitor {
    pub fn push(&mut self, raw: Raw) {
        if let Some(last) = self.last {
            let s = between(&last, &raw);
            self.now = s;
            keep(&mut self.cpu, s.cpu);
            keep(&mut self.memory, s.memory_percent());
            keep(&mut self.net, s.down.zip(s.up).map(|(d, u)| (d + u) as f32));
            keep(&mut self.gpu, s.gpu);
        }
        self.last = Some(raw);
    }

    /// Measuring has stopped: the next reading starts afresh, so a gap isn't
    /// taken for one long second.
    pub fn pause(&mut self) {
        self.last = None;
    }
}

fn keep(q: &mut VecDeque<f32>, v: Option<f32>) {
    if let Some(v) = v {
        q.push_back(v);
        if q.len() > HISTORY {
            q.pop_front();
        }
    }
}

/// (number, unit), three digits at most: 1.4 GB, 820 KB.
pub fn bytes(n: u64) -> (f64, usize, &'static str) {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = n as f64;
    let mut i = 0;
    while v >= 999.5 && i + 1 < UNITS.len() {
        v /= 1024.0;
        i += 1;
    }
    (v, usize::from(i > 1 && v < 99.95), UNITS[i])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates_come_from_two_readings() {
        let a = Raw { at_ms: 1_000, cpu: Some((100, 200)), net: Some((1_000, 0)), ..Default::default() };
        let b = Raw { at_ms: 3_000, cpu: Some((150, 400)), net: Some((5_000, 600)), ..Default::default() };
        let s = between(&a, &b);
        assert_eq!((s.cpu, s.down, s.up), (Some(75.0), Some(2_000), Some(300)));
        assert_eq!(s.gpu, None, "not measured stays not measured");
    }

    #[test]
    fn counters_that_start_over_give_nothing_silly() {
        let a = Raw { at_ms: 1_000, cpu: Some((100, 200)), net: Some((9_000, 9_000)), ..Default::default() };
        let b = Raw { at_ms: 2_000, cpu: Some((5, 10)), net: Some((10, 10)), ..Default::default() };
        let s = between(&a, &b);
        assert_eq!((s.cpu, s.down, s.up), (None, Some(0), Some(0)));
    }

    #[test]
    fn history_is_bounded_and_a_pause_starts_afresh() {
        let mut m = Monitor::default();
        for i in 0..200u64 {
            m.push(Raw { at_ms: i * 1000, cpu: Some((i, i * 2)), ..Default::default() });
        }
        assert_eq!(m.cpu.len(), HISTORY);
        m.pause();
        let before = m.cpu.clone();
        m.push(Raw { at_ms: 900_000, cpu: Some((1, 900_000)), ..Default::default() });
        assert_eq!(m.cpu, before);
    }

    #[test]
    fn sizes_are_short() {
        let w = |n| {
            let (v, p, u) = bytes(n);
            format!("{v:.p$} {u}")
        };
        assert_eq!((w(0), w(820 << 10), w(1_503_238_553), w(16 << 30)), ("0 B".into(), "820 KB".into(), "1.4 GB".into(), "16.0 GB".into()));
    }
}
