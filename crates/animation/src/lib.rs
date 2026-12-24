//! The one animation engine: damped springs, stepped by whoever draws.
//!
//! The steps are exact solutions, not approximations, so a dropped frame
//! changes nothing about where a spring ends up or how it feels.
#![forbid(unsafe_code)]

mod eases;

pub use eases::{Eases, key};

/// How springs feel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Feel {
    /// Seconds it takes to arrive, about.
    pub response: f32,
    /// 1 arrives without overshooting; less swings past.
    pub damping: f32,
}

impl Feel {
    /// `speed` 1 is the usual, higher is faster; `bounce` 0 steady to 1 springy.
    pub fn new(speed: f32, bounce: f32) -> Self {
        Self { response: 0.36 / speed.clamp(0.1, 10.0), damping: 1.0 - 0.45 * bounce.clamp(0.0, 1.0) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    pub value: f32,
    pub target: f32,
    velocity: f32,
}

impl Spring {
    pub const fn at(value: f32) -> Self {
        Self { value, target: value, velocity: 0.0 }
    }

    pub fn jump(&mut self, to: f32) {
        *self = Self::at(to);
    }

    /// A push, in units a second.
    pub fn kick(&mut self, by: f32) {
        self.velocity += by;
    }

    /// Close enough to stop, for a value where `unit` is barely visible.
    pub fn resting(&self, unit: f32) -> bool {
        (self.value - self.target).abs() < unit && self.velocity.abs() < unit * 8.0
    }

    /// `dt` seconds on.
    pub fn step(&mut self, dt: f32, feel: Feel) {
        let w = std::f32::consts::TAU / feel.response;
        let z = feel.damping.clamp(0.05, 1.0);
        let x0 = self.value - self.target;
        let v0 = self.velocity;
        let decay = (-z * w * dt).exp();
        let (x, v) = if z < 0.9999 {
            let wd = w * (1.0 - z * z).sqrt();
            let (sin, cos) = (wd * dt).sin_cos();
            let b = (v0 + z * w * x0) / wd;
            let x = decay * (x0 * cos + b * sin);
            let v = decay * ((b * wd - z * w * x0) * cos - (x0 * wd + z * w * b) * sin);
            (x, v)
        } else {
            let b = v0 + w * x0;
            (decay * (x0 + b * dt), decay * (b - w * (x0 + b * dt)))
        };
        self.value = self.target + x;
        self.velocity = v;
    }

    /// As `step`, but lands on the target once nothing is to be seen any
    /// more. Returns whether it still moves.
    pub fn run(&mut self, dt: f32, feel: Feel, unit: f32) -> bool {
        self.step(dt, feel);
        if self.resting(unit) {
            self.jump(self.target);
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEEL: Feel = Feel { response: 0.36, damping: 0.84 };

    fn after(steps: u32, dt: f32, feel: Feel) -> f32 {
        let mut s = Spring::at(0.0);
        s.target = 100.0;
        (0..steps).for_each(|_| s.step(dt, feel));
        s.value
    }

    #[test]
    fn the_frame_rate_does_not_change_the_motion() {
        for feel in [FEEL, Feel::new(1.0, 0.0), Feel::new(2.0, 1.0)] {
            let (a, b) = (after(6, 1.0 / 30.0, feel), after(24, 1.0 / 120.0, feel));
            assert!((a - b).abs() < 0.05, "{a} {b}");
        }
    }

    #[test]
    fn it_arrives_and_stays() {
        for bounce in [0.0, 0.35, 1.0] {
            let mut s = Spring::at(0.0);
            s.target = 560.0;
            let frames = (1..).find(|_| !s.run(1.0 / 60.0, Feel::new(1.0, bounce), 0.1)).unwrap();
            assert_eq!(s.value, 560.0);
            assert!(frames < 90, "bounce {bounce}: {frames} frames");
        }
    }

    #[test]
    fn without_bounce_it_never_overshoots() {
        let mut s = Spring::at(0.0);
        s.target = 1.0;
        for _ in 0..200 {
            s.step(0.004, Feel::new(1.0, 0.0));
            assert!(s.value <= 1.0 + 1e-4);
        }
    }

    #[test]
    fn a_long_pause_is_harmless() {
        let v = after(1, 30.0, FEEL);
        assert!((v - 100.0).abs() < 1e-3);
    }
}
