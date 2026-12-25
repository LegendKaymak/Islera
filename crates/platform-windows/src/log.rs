//! A small log beside the settings, for finding out what went wrong on a PC
//! one can't see. It holds no titles, names or paths of the user's.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use windows::Win32::System::Diagnostics::Debug::OutputDebugStringW;
use windows::core::HSTRING;

static FILE: Mutex<Option<File>> = Mutex::new(None);

const MAX_BYTES: u64 = 256 * 1024;

/// Opens the log in `dir`; a large one is started over.
pub fn open(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    let path = dir.join("islera.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_BYTES) {
        let _ = std::fs::rename(&path, dir.join("islera.old.log"));
    }
    if let Ok(mut f) = FILE.lock() {
        *f = OpenOptions::new().create(true).append(true).open(path).ok();
    }
    std::panic::set_hook(Box::new(|p| write(&format!("PANIC {p}"))));
}

/// What takes the most time, to be told of with the memory.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Work {
    /// Reading the screen behind glass; on a thread of its own, mostly.
    Look,
    /// Asking for the open windows; on a thread of its own.
    Windows,
    /// A program's icon, from the shell; on a thread of its own too.
    Icon,
    /// Pictures drawn, by window.
    Island,
    Dock,
    Start,
    Menu,
    Settings,
    Panel,
}

const WORK: [&str; 9] = ["glass", "windows", "icons", "island", "dock", "start", "menu", "settings", "panel"];

/// How often, and how many microseconds in all.
static DONE: [(AtomicU64, AtomicU64); WORK.len()] = [const { (AtomicU64::new(0), AtomicU64::new(0)) }; WORK.len()];

pub(crate) fn count(w: Work, took: Duration) {
    count_many(w, 1, took);
}

/// `many` of them, which took so long together.
pub(crate) fn count_many(w: Work, many: u64, took: Duration) {
    let (n, us) = &DONE[w as usize];
    n.fetch_add(many, Ordering::Relaxed);
    us.fetch_add(took.as_micros() as u64, Ordering::Relaxed);
}

/// "glass 312 x 1.9 ms, …" since the last call; what wasn't done is left out.
pub fn tally() -> String {
    let done = WORK.iter().zip(&DONE).filter_map(|(name, (n, us))| {
        let (n, us) = (n.swap(0, Ordering::Relaxed), us.swap(0, Ordering::Relaxed));
        (n > 0).then(|| format!("{name} {n} x {:.1} ms", us as f32 / 1000.0 / n as f32))
    });
    done.collect::<Vec<_>>().join(", ")
}

pub fn write(s: &str) {
    let m = crate::system::local_time();
    let d = m.date;
    let line = format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02} {s}\r\n", d.year, d.month, d.day, m.hour, m.minute, m.second);
    // SAFETY: a NUL-terminated string that outlives the call.
    unsafe { OutputDebugStringW(&HSTRING::from(line.as_str())) };
    if let Ok(mut f) = FILE.lock()
        && let Some(f) = f.as_mut()
    {
        let _ = f.write_all(line.as_bytes());
    }
}
