//! The pictures of programs, for the dock and the Start menu.
//!
//! The shell takes long over one, brings some thirty libraries and other
//! programs' extensions along, and keeps memory for good. So it is asked by a
//! process of its own that ends when it is done; and what it found is kept
//! beside the settings and read again only after some days.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime};

use hdx_renderer::Picture;

use crate::{News, Post, log, spawn, system};

/// With this alone the program is a reader, not a run; see `main`.
pub const READER: &str = "--pictures";
/// The dock's pictures, in pixels: a button of 45 units that has grown, on a
/// screen at 175 %.
const DOCK_PX: u32 = 128;
const DAY: u64 = 86_400;

/// What starts a reader. Without it the pictures are read in this process.
static BY: OnceLock<Vec<String>> = OnceLock::new();

pub fn read_elsewhere(args: &[&str]) {
    let _ = BY.set(args.iter().map(|a| (*a).to_string()).collect());
}

/// The pictures of `of` (programs, shortcuts, `shell:AppsFolder` apps);
/// each comes as `News::DockPicture`, or `News::NoDockPicture`.
pub fn for_dock(post: Post, of: Vec<String>) {
    spawn("dock pictures", move || {
        through(of, DOCK_PX, |_| 1, |of, p| post.send(p.map_or_else(|| News::NoDockPicture(of.clone()), |p| News::DockPicture(of.clone(), p))));
    });
}

/// Small icons of programs, one after the other and quietly; each comes as
/// `News::StartPicture`.
pub fn for_start(post: Post, of: Vec<String>, px: u32) {
    spawn("small pictures", move || {
        crate::quietly();
        through(
            of,
            px,
            // Not all of them on the same day.
            |n| 3 + n % 4,
            |of, p| {
                if let Some(p) = p {
                    post.send(News::StartPicture(of, p));
                }
            },
        );
        tidy();
    });
}

fn folder() -> PathBuf {
    system::data_dir().join("icons")
}

fn file_of(target: &str, px: u32) -> PathBuf {
    // "d": do not reuse the plated shell thumbnails from older versions.
    folder().join(format!("{:016x}-{px}d.png", number(target)))
}

/// Tells what is kept at once, and has the rest read. `days` is how long one
/// with that number is good. `told` hears of each once, and again if it has
/// changed.
fn through(of: Vec<String>, px: u32, days: impl Fn(u64) -> u64, mut told: impl FnMut(String, Option<Picture>)) {
    let _ = std::fs::create_dir_all(folder());
    let mut again = Vec::new();
    for o in of {
        let file = file_of(&o, px);
        let kept = std::fs::read(&file).ok();
        let fresh = kept.is_some() && age(&file).is_some_and(|d| d < Duration::from_secs(DAY * days(number(&o))));
        let shown = kept.as_ref().and_then(|b| crate::pictures::decode(b, px).ok());
        let has = shown.is_some();
        if has {
            told(o.clone(), shown);
        }
        if !fresh || !has {
            again.push((o, kept.filter(|_| has)));
        }
    }
    let mut hear = |(o, before): &Wanted, found: bool| {
        let now = std::fs::read(file_of(o, px)).ok().filter(|_| found);
        match now {
            // The same as before: it is told already.
            Some(b) if before.as_ref() == Some(&b) => {}
            Some(b) => told(o.clone(), crate::pictures::decode(&b, px).ok()),
            None if before.is_none() => told(o.clone(), None),
            None => {}
        }
    };
    let mut left = again.as_slice();
    let mut starts = 0;
    while !left.is_empty() {
        let done = BY.get().filter(|_| starts < 5).and_then(|args| elsewhere(args, left, px, &mut hear));
        starts += 1;
        let Some(done) = done else { break };
        left = &left[done.min(left.len())..];
        // It ended over this one, as another program's extension may make it.
        if let Some((first, rest)) = left.split_first() {
            hear(first, false);
            left = rest;
        }
    }
    for one in left {
        hear(one, read(&one.0, px, &file_of(&one.0, px)));
    }
}

/// A program, and its picture as it was kept.
type Wanted = (String, Option<Vec<u8>>);

/// Has a process of its own read `list`; how many it has got to. `None` when
/// there could be none.
fn elsewhere(args: &[String], list: &[Wanted], px: u32, hear: &mut impl FnMut(&Wanted, bool)) -> Option<usize> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const BELOW_NORMAL: u32 = 0x4000;
    let began = Instant::now();
    let mut child = Command::new(std::env::current_exe().ok()?)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL)
        .spawn()
        .inspect_err(|e| log::write(&format!("reader of pictures: {e}")))
        .ok()?;
    if let Some(mut ask) = child.stdin.take() {
        for (o, _) in list {
            // One that has ended already says so by its silence.
            let _ = writeln!(ask, "{px}\t{}\t{o}", file_of(o, px).display());
        }
    }
    let mut done = 0;
    for line in child.stdout.take().into_iter().flat_map(|o| BufReader::new(o).lines()).map_while(Result::ok) {
        // Whatever else is said there isn't for us.
        if let (Some(found), Some(one)) = (line.strip_prefix("picture "), list.get(done)) {
            hear(one, found == "yes");
            done += 1;
        }
    }
    let _ = child.wait();
    log::count_many(log::Work::Icon, done as u64, began.elapsed());
    Some(done)
}

/// The reader: a line for each picture wanted, a line back when it is there.
pub fn reader() {
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx};
    // SAFETY: the first COM call of this process.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
    let lines: Vec<String> = std::io::stdin().lines().map_while(Result::ok).collect();
    let mut out = std::io::stdout();
    for l in lines {
        let mut parts = l.splitn(3, '\t');
        let (Some(px), Some(file), Some(of)) = (parts.next().and_then(|p| p.parse().ok()), parts.next(), parts.next()) else { continue };
        let word = if read(of, px, Path::new(file)) { "yes" } else { "no" };
        // Nobody listens any more: then nobody waits for the rest either.
        if writeln!(out, "picture {word}").and_then(|()| out.flush()).is_err() {
            return;
        }
    }
}

/// Reads one from the shell into `file`.
fn read(of: &str, px: u32, file: &Path) -> bool {
    let Ok(new) = crate::shelf::icon_of(of).and_then(|p| crate::tools::png(&p.shrunk(px))) else { return false };
    if std::fs::read(file).is_ok_and(|b| b == new) {
        // Good for some days more.
        return std::fs::File::options().write(true).open(file).and_then(|f| f.set_modified(SystemTime::now())).is_ok();
    }
    std::fs::write(file, new).is_ok()
}

/// Takes away those of programs that are gone, and of versions before.
fn tidy() {
    for f in std::fs::read_dir(folder()).into_iter().flatten().flatten() {
        let ours = f.file_name().to_string_lossy().ends_with("d.png");
        if !ours || age(&f.path()).is_some_and(|d| d > Duration::from_secs(DAY * 60)) {
            let _ = std::fs::remove_file(f.path());
        }
    }
}

fn age(file: &Path) -> Option<Duration> {
    std::fs::metadata(file).ok()?.modified().ok()?.elapsed().ok()
}

/// A name's number, the same in every run (FNV-1a).
fn number(name: &str) -> u64 {
    name.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}
