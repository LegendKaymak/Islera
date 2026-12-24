//! The programs that run: what they use, and ending them.
//!
//! The snapshot of all processes and the polite way to end one are adapted
//! from PixelPerch `src/taskmgr/sys.rs` and `endtask.rs` (MIT).

use std::collections::{HashMap, HashSet};

use windows::Wdk::System::SystemInformation::{NtQuerySystemInformation, SystemProcessInformation};
use windows::Win32::Foundation::{CloseHandle, FILETIME, HWND, LPARAM, STATUS_INFO_LENGTH_MISMATCH, UNICODE_STRING, WPARAM};
use windows::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, TerminateProcess};
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE};
use windows::core::BOOL;

use crate::system;

/// One program, all its processes together.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Program {
    pub name: String,
    /// Percent of the whole processor.
    pub cpu: f32,
    pub memory: u64,
    /// Windows needs it, or it is this program itself.
    pub fixed: bool,
}

/// The head of what Windows gives for each process. The private working set
/// and the times stand where the documentation says "reserved".
#[repr(C)]
struct Entry {
    next: u32,
    threads: u32,
    private: i64,
    hard_faults: u32,
    most_threads: u32,
    cycles: u64,
    created: i64,
    user: i64,
    kernel: i64,
    image: UNICODE_STRING,
    priority: i32,
    pid: usize,
}
const _: () = assert!(std::mem::offset_of!(Entry, image) == 56);
const _: () = assert!(std::mem::offset_of!(Entry, pid) == 80);

/// A process: its number, and when it started, as numbers are used again.
type Id = (u32, i64);

struct One {
    id: Id,
    image: String,
    busy: u64,
    memory: u64,
}

fn snapshot(buf: &mut Vec<u64>) -> Vec<One> {
    if buf.is_empty() {
        buf.resize(64 * 1024, 0);
    }
    let len = loop {
        let mut needed = 0;
        let bytes = (buf.len() * 8) as u32;
        // SAFETY: the buffer has `bytes` bytes.
        let r = unsafe { NtQuerySystemInformation(SystemProcessInformation, buf.as_mut_ptr().cast(), bytes, &mut needed) };
        if r == STATUS_INFO_LENGTH_MISMATCH {
            // More may start in between.
            buf.resize((needed as usize + 64 * 1024) / 8, 0);
            continue;
        }
        if r.is_err() {
            return Vec::new();
        }
        break bytes as usize;
    };
    let mut out = Vec::with_capacity(300);
    let mut at = 0;
    while at + size_of::<Entry>() <= len {
        // SAFETY: Windows filled the buffer with such entries, plain numbers
        // and pointers; names point into the same buffer.
        let (e, image) = unsafe {
            let e = buf.as_ptr().cast::<u8>().add(at).cast::<Entry>().read_unaligned();
            let n = &e.image;
            let image = if n.Buffer.is_null() { String::new() } else { String::from_utf16_lossy(std::slice::from_raw_parts(n.Buffer.0, n.Length as usize / 2)) };
            (e, image)
        };
        // 0 is the idle process.
        if e.pid != 0 {
            out.push(One { id: (e.pid as u32, e.created), image, busy: (e.kernel + e.user) as u64, memory: e.private.max(0) as u64 });
        }
        if e.next == 0 {
            break;
        }
        at += e.next as usize;
    }
    out
}

/// Every process with its program's file name; also of those whose path
/// can't be asked for.
pub(crate) fn names() -> HashMap<u32, String> {
    snapshot(&mut Vec::new()).into_iter().map(|p| (p.id.0, p.image)).collect()
}

/// Ending one of these takes Windows down, or Windows starts it again.
const FIXED: [&str; 20] = [
    "",
    "system",
    "registry",
    "memory compression",
    "secure system",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "winlogon.exe",
    "services.exe",
    "lsass.exe",
    "svchost.exe",
    "dwm.exe",
    "explorer.exe",
    "fontdrvhost.exe",
    "sihost.exe",
    "ctfmon.exe",
    "runtimebroker.exe",
    "msmpeng.exe",
    "wudfhost.exe",
];

fn fixed(image: &str) -> bool {
    let own = std::env::current_exe().ok().and_then(|e| e.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    let image = image.to_lowercase();
    FIXED.contains(&image.as_str()) || own == Some(image)
}

/// Compares two looks at the processes.
#[derive(Default)]
pub struct Watch {
    buf: Vec<u64>,
    before: HashMap<Id, u64>,
    at: u64,
}

impl Watch {
    /// The busiest programs; empty the first time, as a share needs two looks.
    pub fn look(&mut self, most: usize) -> Vec<Program> {
        let now = system::now();
        let all = snapshot(&mut self.buf);
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        // Hundreds of nanoseconds all cores had in between.
        let had = now.saturating_sub(self.at) as f64 * 10_000.0 * cores;
        let first = self.before.is_empty();
        let mut sums: HashMap<String, Program> = HashMap::new();
        for p in &all {
            let used = self.before.get(&p.id).map_or(0, |b| p.busy.saturating_sub(*b));
            let s = sums.entry(p.image.clone()).or_default();
            s.cpu += (used as f64 / had.max(1.0) * 100.0) as f32;
            s.memory += p.memory;
        }
        self.before = all.into_iter().map(|p| (p.id, p.busy)).collect();
        self.at = now;
        if first {
            return Vec::new();
        }
        let mut out: Vec<Program> = sums.into_iter().filter(|(n, _)| !n.is_empty()).map(|(name, p)| Program { fixed: fixed(&name), name, ..p }).collect();
        // Steps of a tenth, then by memory: the list doesn't dance.
        out.sort_by(|a, b| ((b.cpu * 10.0) as i32).cmp(&((a.cpu * 10.0) as i32)).then(b.memory.cmp(&a.memory)));
        out.truncate(most);
        out
    }
}

/// Ends programs: first by asking their windows, the second time by force.
#[derive(Default)]
pub struct Ender {
    /// When each process was asked. One that is started anew is another one.
    asked: HashMap<Id, u64>,
}

impl Ender {
    pub fn end(&mut self, image: &str) {
        if fixed(image) {
            return;
        }
        let ids: Vec<Id> = snapshot(&mut Vec::new()).into_iter().filter(|p| p.image == image).map(|p| p.id).collect();
        let now = system::now();
        self.asked.retain(|_, at| now.saturating_sub(*at) < 60_000);
        let (again, new): (Vec<Id>, Vec<Id>) = ids.into_iter().partition(|i| self.asked.contains_key(i));
        if !new.is_empty() && ask(&new.iter().map(|i| i.0).collect()) > 0 {
            self.asked.extend(new.into_iter().map(|i| (i, now)));
        } else {
            // Nobody there to ask.
            new.into_iter().for_each(force);
        }
        for i in again {
            self.asked.remove(&i);
            force(i);
        }
    }
}

/// Asks their visible windows to close, so that they can offer to save.
fn ask(pids: &HashSet<u32>) -> usize {
    struct Look<'a> {
        pids: &'a HashSet<u32>,
        found: Vec<HWND>,
    }
    // SAFETY: called by EnumWindows below with the pointer it was given.
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            let look = &mut *(l.0 as *mut Look);
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if look.pids.contains(&pid) && IsWindowVisible(h).as_bool() {
                look.found.push(h);
            }
        }
        BOOL(1)
    }
    let mut look = Look { pids, found: Vec::new() };
    // SAFETY: `look` outlives the call, which runs on this thread.
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&raw mut look as isize));
        look.found.iter().filter(|h| PostMessageW(Some(**h), WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok()).count()
    }
}

fn force((pid, created): Id) {
    // SAFETY: the handle is closed here. It is ended only while it is still
    // the process that was seen.
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return };
        let (mut began, mut a, mut b, mut c): (FILETIME, FILETIME, FILETIME, FILETIME) = Default::default();
        let same = GetProcessTimes(h, &mut began, &mut a, &mut b, &mut c).is_ok() && (u64::from(began.dwHighDateTime) << 32 | u64::from(began.dwLowDateTime)) == created as u64;
        if same {
            let _ = TerminateProcess(h, 1);
        }
        let _ = CloseHandle(h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_test_is_among_the_programs() {
        let all = snapshot(&mut Vec::new());
        assert!(all.iter().any(|p| p.id.0 == std::process::id()));
        let mut w = Watch::default();
        assert!(w.look(5).is_empty());
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert_eq!(w.look(5).len(), 5);
    }
}
