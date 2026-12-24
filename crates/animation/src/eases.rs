//! Springs that nobody has to declare: whoever draws asks for a value by a
//! key, and gets it on its way to where it should be.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hash, Hasher};

use crate::{Feel, Spring};

/// A key made of anything that tells one value from the others.
pub fn key(of: impl Hash) -> u64 {
    let mut h = Mix(0);
    of.hash(&mut h);
    h.finish()
}

/// A few hundred keys are made for every picture: quick to make, and well
/// spread. Nobody picks them to do harm.
struct Mix(u64);

impl Mix {
    fn add(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}

impl Hasher for Mix {
    fn write(&mut self, bytes: &[u8]) {
        for c in bytes.chunks(8) {
            let mut b = [0; 8];
            b[..c.len()].copy_from_slice(c);
            self.add(u64::from_le_bytes(b) ^ (c.len() as u64) << 56);
        }
    }
    fn write_u8(&mut self, v: u8) {
        self.add(v.into());
    }
    fn write_u32(&mut self, v: u32) {
        self.add(v.into());
    }
    fn write_i32(&mut self, v: i32) {
        self.add(v as u64);
    }
    fn write_u64(&mut self, v: u64) {
        self.add(v);
    }
    fn write_usize(&mut self, v: usize) {
        self.add(v as u64);
    }
    fn write_isize(&mut self, v: isize) {
        self.add(v as u64);
    }
    fn finish(&self) -> u64 {
        let mut v = self.0;
        v = (v ^ (v >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        v = (v ^ (v >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        v ^ (v >> 31)
    }
}

/// The keys are mixed already.
#[derive(Default)]
struct Plain(u64);

impl Hasher for Plain {
    fn write(&mut self, _: &[u8]) {
        unreachable!("only keys are looked up");
    }
    fn write_u64(&mut self, v: u64) {
        self.0 = v;
    }
    fn finish(&self) -> u64 {
        self.0
    }
}

type Map<T> = RefCell<HashMap<u64, T, BuildHasherDefault<Plain>>>;

struct Eased {
    spring: Spring,
    seen: bool,
}

/// What stood in a place before, and how far what stands there now has come.
struct Change<T> {
    now: T,
    before: T,
    come: Spring,
    seen: bool,
}

impl<T: Clone> Change<T> {
    fn new(now: T) -> Self {
        Self { before: now.clone(), now, come: Spring::at(1.0), seen: true }
    }

    /// Returns whether that is something new.
    fn see(&mut self, now: Option<T>) -> bool {
        self.seen = true;
        let Some(now) = now else { return false };
        self.before = std::mem::replace(&mut self.now, now);
        self.come.jump(0.0);
        self.come.target = 1.0;
        true
    }

    fn come(&self) -> Option<(T, f32)> {
        (self.come.value < 1.0).then(|| (self.before.clone(), self.come.value.clamp(0.0, 1.0)))
    }

    /// `None` once nobody asks for it any more; else whether it still moves.
    fn run(&mut self, dt: f32, feel: Feel) -> Option<bool> {
        std::mem::take(&mut self.seen).then(|| self.come.value != 1.0 && self.come.run(dt, feel, 0.004))
    }
}

#[derive(Default)]
pub struct Eases {
    values: Map<Eased>,
    words: Map<Change<String>>,
    turns: Map<Change<u64>>,
    /// Off until the first `step` with motion: a single picture shows
    /// everything where it belongs.
    moving: bool,
    restless: Cell<bool>,
}

impl Eases {
    /// On the way to `target`; there at once when it is asked for the first
    /// time.
    pub fn to(&self, key: u64, target: f32) -> f32 {
        self.from(key, target, target)
    }

    /// The same, but coming from `start` the first time.
    pub fn from(&self, key: u64, start: f32, target: f32) -> f32 {
        if !self.moving {
            return target;
        }
        let mut values = self.values.borrow_mut();
        let e = match values.get_mut(&key) {
            Some(e) => e,
            // At rest where it begins and not worth remembering: `to` has to
            // know it next time, a hover that never was doesn't.
            None => values.entry(key).or_insert(Eased { spring: Spring::at(start), seen: true }),
        };
        e.seen = true;
        if e.spring.target != target {
            e.spring.target = target;
            self.restless.set(true);
        }
        e.spring.value
    }

    /// 0 to 1 while `on`, and back. Costs nothing while it stays off.
    pub fn glow(&self, key: u64, on: bool) -> f32 {
        if !self.moving {
            return f32::from(on);
        }
        if !on && !self.values.borrow().contains_key(&key) {
            return 0.0;
        }
        self.from(key, 0.0, f32::from(on))
    }

    /// `now` takes the place of what stood there: what that was, and how far
    /// the change has come. `None` when nothing changes.
    pub fn word(&self, key: u64, now: &str) -> Option<(String, f32)> {
        if !self.moving {
            return None;
        }
        let mut words = self.words.borrow_mut();
        let w = words.entry(key).or_insert_with(|| Change::new(now.into()));
        let new = (w.now != now).then(|| now.into());
        if w.see(new) {
            self.restless.set(true);
        }
        w.come()
    }

    /// The same for what a number stands for: a sign, a place in a row.
    pub fn turn(&self, key: u64, now: u64) -> Option<(u64, f32)> {
        if !self.moving {
            return None;
        }
        let mut turns = self.turns.borrow_mut();
        let w = turns.entry(key).or_insert_with(|| Change::new(now));
        let new = (w.now != now).then_some(now);
        if w.see(new) {
            self.restless.set(true);
        }
        w.come()
    }

    /// Something was moved `by`, and comes back to its place: what `to` gives
    /// for this key until then, when it is asked for 0.
    pub fn push(&self, key: u64, by: f32) {
        if self.moving {
            let mut values = self.values.borrow_mut();
            let e = values.entry(key).or_insert(Eased { spring: Spring::at(0.0), seen: true });
            e.seen = true;
            e.spring.value += by;
            self.restless.set(true);
        }
    }

    /// `dt` seconds on; what the last picture didn't ask for is forgotten.
    /// Without `motion` everything is where it belongs. Returns whether
    /// anything still moves.
    pub fn step(&mut self, dt: f32, feel: Feel, motion: bool) -> bool {
        self.restless.set(false);
        self.moving = motion;
        let (values, words, turns) = (self.values.get_mut(), self.words.get_mut(), self.turns.get_mut());
        if !motion {
            values.clear();
            words.clear();
            turns.clear();
            return false;
        }
        let mut on = false;
        values.retain(|_, e| {
            if std::mem::take(&mut e.seen) {
                on |= e.spring.value != e.spring.target && e.spring.run(dt, feel, 0.004);
                return true;
            }
            false
        });
        words.retain(|_, w| w.run(dt, feel).inspect(|m| on |= m).is_some());
        turns.retain(|_, w| w.run(dt, feel).inspect(|m| on |= m).is_some());
        on
    }

    /// The last picture has sent something on its way: another one is due.
    pub fn restless(&self) -> bool {
        self.restless.get()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEEL: Feel = Feel { response: 0.3, damping: 1.0 };

    #[test]
    fn a_single_picture_shows_the_end() {
        let e = Eases::default();
        assert_eq!((e.from(1, 0.0, 5.0), e.glow(2, true)), (5.0, 1.0));
        assert!(e.word(3, "a").is_none() && e.word(3, "b").is_none() && !e.restless());
    }

    #[test]
    fn values_go_where_they_are_told_and_stop_there() {
        let mut e = Eases::default();
        e.step(0.0, FEEL, true);
        assert_eq!(e.to(1, 10.0), 10.0);
        assert!(!e.restless());
        assert_eq!(e.to(1, 20.0), 10.0);
        assert!(e.restless());
        let mut frames = 0;
        while e.step(1.0 / 60.0, FEEL, true) {
            let v = e.to(1, 20.0);
            assert!((10.0..=20.0).contains(&v));
            frames += 1;
            assert!(frames < 200);
        }
        assert!(frames > 5);
        assert_eq!(e.to(1, 20.0), 20.0);
    }

    #[test]
    fn what_is_not_asked_for_is_forgotten() {
        let mut e = Eases::default();
        e.step(0.0, FEEL, true);
        e.to(1, 10.0);
        e.word(2, "a");
        e.step(0.1, FEEL, true);
        e.step(0.1, FEEL, true);
        assert_eq!(e.to(1, 30.0), 30.0);
        assert!(e.word(2, "b").is_none());
        assert_eq!(e.glow(9, false), 0.0);
        assert_eq!(e.values.borrow().len(), 1);
    }

    #[test]
    fn keys_are_told_apart() {
        let mut all = std::collections::HashSet::new();
        let names = ["dock-come", "dock-grow", "dock-room", "heat", "sink", "", "a", "aa", "ab"];
        for name in names {
            for i in -40i32..40 {
                assert!(all.insert(key((name, i))) && all.insert(key((name, [i, i + 1, 7, 1]))) && all.insert(key((name, i as usize, i % 2 == 0))), "{name} {i}");
            }
        }
        // The same thing twice is the same key, a long name another one.
        assert_eq!(key(("heat", 4)), key((String::from("heat"), 4)));
        assert_ne!(key("a name of more than eight letters"), key("a name of more than eight letterz"));
        // Spread over the whole width, as the map takes parts of it.
        let low = all.iter().map(|k| k & 0x7F).collect::<std::collections::HashSet<_>>();
        let high = all.iter().map(|k| k >> 57).collect::<std::collections::HashSet<_>>();
        assert!(low.len() == 128 && high.len() == 128);
    }

    #[test]
    fn what_was_moved_comes_back() {
        let mut e = Eases::default();
        e.push(1, 40.0);
        assert_eq!(e.to(1, 0.0), 0.0);
        e.step(0.0, FEEL, true);
        e.push(1, 40.0);
        assert!(e.restless());
        assert_eq!(e.to(1, 0.0), 40.0);
        while e.step(1.0 / 60.0, FEEL, true) {
            assert!(e.to(1, 0.0) < 40.0);
        }
        assert_eq!(e.to(1, 0.0), 0.0);
    }

    #[test]
    fn a_number_remembers_the_one_before() {
        let mut e = Eases::default();
        e.step(0.0, FEEL, true);
        assert!(e.turn(1, 4).is_none());
        assert_eq!(e.turn(1, 7), Some((4, 0.0)));
        e.step(0.05, FEEL, true);
        assert!(e.turn(1, 7).is_some_and(|(old, k)| old == 4 && k > 0.0 && k < 1.0));
    }

    #[test]
    fn a_word_remembers_the_one_before() {
        let mut e = Eases::default();
        e.step(0.0, FEEL, true);
        assert!(e.word(1, "a").is_none());
        assert_eq!(e.word(1, "b"), Some(("a".into(), 0.0)));
        while e.step(1.0 / 60.0, FEEL, true) {
            e.word(1, "b");
        }
        assert!(e.word(1, "b").is_none());
    }
}
