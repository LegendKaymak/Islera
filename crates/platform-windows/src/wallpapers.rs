//! Desktop pictures: lists of each section, their cards, and putting one on
//! the desktop. The user's own wallpaper is copied first and stays one
//! click away. Everything is kept in the data folder's `wallpapers`, and only
//! one job at a time changes the desktop or deletes files. Adapted from
//! PixelPerch `src/wallpaper/mod.rs` and `src/wallpaper/desk.rs` (MIT).

use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use hdx_core::wallpapers::{self as w, Kept, Listed, Pick, Picture, Section, Slot, THUMB};
use hdx_renderer::Picture as Pixels;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyW, RegGetValueW, RegOpenKeyExW};
use windows::Win32::UI::Shell::{DesktopWallpaper, IDesktopWallpaper};
use windows::Win32::UI::WindowsAndMessaging::{SPI_SETDESKWALLPAPER, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SystemParametersInfoW};
use windows::core::{HSTRING, PCWSTR, PWSTR, Result, w};

use crate::net::Net;
use crate::{News as Told, Post, log, pictures, spawn};

static JOB: Mutex<()> = Mutex::new(());

/// Pictures on their way from the net: whoever wants one of them too waits
/// for it instead of fetching it a second time.
static COMING: (Mutex<Vec<PathBuf>>, Condvar) = (Mutex::new(Vec::new()), Condvar::new());

/// Windows takes a moment to put a picture up; files go only after that.
const SETTLE: Duration = Duration::from_secs(10);
const SETTLE_STEP: Duration = Duration::from_millis(50);
/// A whole picture may be large; a list or a card is small.
const BIG: usize = 40 << 20;
const CARD: usize = 2 << 20;

// What went wrong, as words to translate.
pub const OFFLINE: &str = "wall.err.offline";
pub const NOT_SET: &str = "wall.err.not-set";
pub const NOT_KEPT: &str = "wall.err.not-kept";
pub const NO_OWN: &str = "wall.err.no-own";
pub const NOT_SAVED: &str = "wall.err.not-saved";

/// What the jobs tell the program.
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    Pictures(Section, Vec<Picture>),
    /// What the desktop shows.
    Current(Pick),
    Card(Pick, Pixels),
    /// A section's list is up to date, or why not.
    Looked(Section, std::result::Result<(), &'static str>),
    /// A change is done, or why not.
    Changed(std::result::Result<(), &'static str>),
    /// The picture of the day is up (true), was up already, or why not.
    Daily(std::result::Result<bool, &'static str>),
}

fn send(post: &Post, n: News) {
    post.send(Told::Walls(n));
}

fn text(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn list_file(dir: &Path, s: Section) -> PathBuf {
    dir.join(format!("list-{}.json", s.name()))
}

fn read_json<T: serde::de::DeserializeOwned + Default>(path: &Path) -> T {
    std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// What is kept between runs. Not there yet is fine; there but unreadable
/// isn't: writing it anew would forget the user's own wallpaper.
fn read_kept(dir: &Path) -> std::result::Result<Kept, &'static str> {
    match std::fs::read(dir.join("kept.json")) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| {
            log::write(&format!("wallpapers: kept.json: {e}"));
            NOT_KEPT
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Kept::default()),
        Err(e) => {
            log::write(&format!("wallpapers: kept.json: {e}"));
            Err(NOT_KEPT)
        }
    }
}

/// Written beside and moved into place, so no half file is ever used.
fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let part = path.with_extension("part");
    std::fs::write(&part, bytes)?;
    std::fs::rename(&part, path)
}

fn write_json<T: serde::Serialize>(path: &Path, v: &T) -> std::io::Result<()> {
    write_whole(path, &serde_json::to_vec(v)?)
}

// ---- Windows' side -----------------------------------------------------

fn desktop() -> Result<IDesktopWallpaper> {
    // SAFETY: a plain COM call on a thread ready for COM.
    unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }
}

/// A string Windows handed over, freed once.
fn taken(s: PWSTR) -> String {
    if s.is_null() {
        return String::new();
    }
    // SAFETY: Windows allocated it for us; it is read, then freed once.
    unsafe {
        let out = s.to_string().unwrap_or_default();
        CoTaskMemFree(Some(s.0 as *const _));
        out
    }
}

/// What every connected screen shows now.
fn slots() -> Result<Vec<Slot>> {
    let d = desktop()?;
    // SAFETY: plain COM calls; the strings are freed by `taken`.
    unsafe {
        let mut out = Vec::new();
        for i in 0..d.GetMonitorDevicePathCount()? {
            let screen = taken(d.GetMonitorDevicePathAt(i)?);
            // Screens no longer connected are listed too, without a place.
            if d.GetMonitorRECT(&HSTRING::from(&screen)).is_ok_and(|r| r.right > r.left) {
                let path = taken(d.GetWallpaper(&HSTRING::from(&screen))?);
                out.push(Slot { screen, path });
            }
        }
        Ok(out)
    }
}

fn slots_now() -> Vec<Slot> {
    slots().unwrap_or_default()
}

/// The pictures of Windows' other virtual desktops (Win+Tab).
fn on_virtual_desktops() -> Vec<String> {
    const DESKTOPS: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\VirtualDesktops\\Desktops");
    let mut out = Vec::new();
    // SAFETY: the buffers carry their lengths; the key is closed once.
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, DESKTOPS, None, KEY_READ, &mut key).is_err() {
            return out;
        }
        let mut name = [0u16; 256];
        for i in 0.. {
            if RegEnumKeyW(key, i, Some(&mut name)).is_err() {
                break;
            }
            let mut path = [0u16; 1024];
            let mut len = size_of_val(&path) as u32;
            let read = RegGetValueW(key, PCWSTR(name.as_ptr()), w!("Wallpaper"), RRF_RT_REG_SZ, None, Some(path.as_mut_ptr().cast()), Some(&mut len));
            if read.is_ok() {
                out.push(String::from_utf16_lossy(&path[..(len as usize / 2).saturating_sub(1)]));
            }
        }
        let _ = RegCloseKey(key);
    }
    out.retain(|p| !p.is_empty());
    out
}

fn set_all(path: &str) -> Result<()> {
    // SAFETY: a plain COM call.
    unsafe { desktop()?.SetWallpaper(PCWSTR::null(), &HSTRING::from(path)) }
}

/// Puts each screen's own picture back.
fn set_each(slots: &[Slot]) -> Result<()> {
    let Some(first) = slots.first() else { return Ok(()) };
    if slots.iter().all(|s| s.path.is_empty()) {
        // No picture, just the desktop's colour.
        let none = HSTRING::new();
        // SAFETY: the string outlives the call.
        return unsafe { SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(none.as_ptr() as *mut _), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE) };
    }
    if slots.iter().all(|s| s.path == first.path) {
        return set_all(&first.path);
    }
    let d = desktop()?;
    let mut done = Ok(());
    for s in slots.iter().filter(|s| !s.path.is_empty()) {
        // One screen gone since must not keep the others from theirs.
        // SAFETY: a plain COM call.
        done = done.and(unsafe { d.SetWallpaper(&HSTRING::from(&s.screen), &HSTRING::from(&s.path)) });
    }
    done
}

/// Waits until `done` says so of the desktop. Windows answers "set" at once
/// and goes on showing the old picture for a while; a file deleted before
/// then leaves the desktop black.
fn settled(done: impl Fn(&[Slot]) -> bool) -> bool {
    let start = Instant::now();
    loop {
        if done(&slots_now()) {
            return true;
        }
        if start.elapsed() >= SETTLE {
            return false;
        }
        std::thread::sleep(SETTLE_STEP);
    }
}

// ---- Files -------------------------------------------------------------

/// Where Windows keeps the picture it last put up itself.
fn windows_copy() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join(r"Microsoft\Windows\Themes\TranscodedWallpaper")
}

/// Copies the user's own wallpaper into our folder when it isn't there yet.
fn keep_yours(dir: &Path, slots: &[Slot], kept: &Kept) -> std::io::Result<Kept> {
    let folder = text(dir);
    let new: Vec<&Slot> = slots.iter().filter(|s| w::is_new_own(s, kept, &folder)).collect();
    if new.is_empty() {
        return Ok(kept.clone());
    }
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let mut next = kept.clone();
    for (i, s) in new.into_iter().enumerate() {
        if s.path.is_empty() {
            next = w::with_own(&next, &s.screen, String::new());
            continue;
        }
        let mut name = format!("{}{stamp}-{i}.{}", w::YOURS, w::copy_ext(&s.path));
        if std::fs::copy(&s.path, dir.join(&name)).is_err() {
            name = format!("{}{stamp}-{i}.jpg", w::YOURS);
            std::fs::copy(windows_copy(), dir.join(&name))?;
        }
        next = w::with_own(&next, &s.screen, name);
    }
    write_json(&dir.join("kept.json"), &next)?;
    Ok(next)
}

/// Deletes what nothing needs any more: pictures off the desktop and cards
/// no section lists. Only while holding `JOB`, after a change has settled.
fn tidy(dir: &Path, slots: &[Slot]) {
    let folder = text(dir);
    let remove = |d: &Path, can_go: &dyn Fn(&str) -> bool| {
        for f in std::fs::read_dir(d).into_iter().flatten().flatten() {
            if f.path().is_file() && can_go(&f.file_name().to_string_lossy()) {
                let _ = std::fs::remove_file(f.path());
            }
        }
    };
    let listed: Vec<String> = Section::ALL.iter().flat_map(|s| read_json::<Listed>(&list_file(dir, *s)).pictures).map(|p| format!("{}.jpg", p.id)).collect();
    // A half-written card is another section's, being fetched now.
    remove(&dir.join("small"), &|name| !name.ends_with(".part") && !listed.iter().any(|l| l == name));
    let elsewhere = on_virtual_desktops();
    // Keep the recent screen-sized files: those of a page, fetched ahead.
    let mut recent: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            w::id_of_file(&name)?;
            Some((entry.metadata().ok()?.modified().ok()?, name))
        })
        .collect();
    recent.sort_unstable_by_key(|r| std::cmp::Reverse(r.0));
    recent.truncate(12);
    remove(dir, &|name| !recent.iter().any(|(_, n)| n == name) && w::can_go(name, slots, &elsewhere, &folder));
}

fn fetched(net: &Net, id: &str, size: (u32, u32), small: bool) -> std::result::Result<Vec<u8>, &'static str> {
    let url = w::address(id, size, small).ok_or(OFFLINE)?;
    let got = net.bytes(&url, if small { CARD } else { BIG }, if small { 15 } else { 60 }).map_err(|e| {
        log::write(&format!("wallpapers: download: {e}"));
        OFFLINE
    })?;
    Some(got).filter(|b| w::is_picture(b)).ok_or(OFFLINE)
}

/// The picture cut to the screen, as a file.
fn full_file(dir: &Path, id: &str, size: (u32, u32)) -> std::result::Result<PathBuf, &'static str> {
    if !w::safe_id(id) {
        return Err(NOT_SET);
    }
    let file = dir.join(w::file_name(id, size));
    let mut coming = COMING.0.lock().unwrap_or_else(|e| e.into_inner());
    while coming.contains(&file) {
        coming = COMING.1.wait(coming).unwrap_or_else(|e| e.into_inner());
    }
    coming.push(file.clone());
    drop(coming);
    let r = fetch_full(&file, id, size);
    COMING.0.lock().unwrap_or_else(|e| e.into_inner()).retain(|f| *f != file);
    COMING.1.notify_all();
    r.map(|()| file)
}

fn fetch_full(file: &Path, id: &str, size: (u32, u32)) -> std::result::Result<(), &'static str> {
    if file.metadata().is_ok_and(|m| m.is_file() && m.len() > 0) {
        return Ok(());
    }
    let net = Net::new().map_err(|_| OFFLINE)?;
    let bytes = fetched(&net, id, size, false)?;
    let part = file.with_extension("part");
    let saved = pictures::save_cut(&bytes, size, &part).map_err(|e| e.to_string()).and_then(|()| std::fs::rename(&part, file).map_err(|e| e.to_string()));
    saved.map_err(|e| {
        log::write(&format!("wallpapers: not saved: {e}"));
        NOT_SAVED
    })
}

fn small_file(dir: &Path, id: &str) -> PathBuf {
    dir.join("small").join(format!("{id}.jpg"))
}

fn send_card(post: &Post, pick: Pick, path: &Path) {
    if let Some(p) = std::fs::read(path).ok().and_then(|b| pictures::decode(&b, THUMB.0).ok()) {
        send(post, News::Card(pick, p));
    }
}

/// Today's pictures of a section, asked for once a day (Bing's can change
/// at any time).
fn todays(dir: &Path, net: &Net, section: Section, day: i64, size: (u32, u32)) -> std::result::Result<Listed, &'static str> {
    let known: Listed = read_json(&list_file(dir, section));
    if known.day == day && !known.pictures.is_empty() && !section.changes_any_time() {
        return Ok(known);
    }
    let got = fetch_list(net, section, day, size).map_err(|e| {
        log::write(&format!("wallpapers: list: {e}"));
        OFFLINE
    })?;
    if got.is_empty() {
        return Err(OFFLINE);
    }
    let new = Listed { day, pictures: got };
    if let Err(e) = write_json(&list_file(dir, section), &new) {
        log::write(&format!("wallpapers: list not kept: {e}"));
    }
    Ok(new)
}

/// Day `day`'s pictures of a section, today's own first.
fn fetch_list(net: &Net, section: Section, day: i64, size: (u32, u32)) -> Result<Vec<Picture>> {
    if w::wallhaven_search(section, 1, size).is_some() {
        let ask = |page| -> Result<Option<(Vec<Picture>, i64)>> {
            let url = w::wallhaven_search(section, page, size).unwrap_or_default();
            Ok(net.json(&url)?.as_ref().map(w::parse_wallhaven))
        };
        let (page, mut round) = w::page_of(day, w::DAYS);
        let Some((mut pictures, pages)) = ask(page)? else { return Ok(Vec::new()) };
        if pages < w::DAYS {
            let (right, r) = w::page_of(day, pages);
            round = r;
            if right != page {
                pictures = ask(right)?.map(|(p, _)| p).unwrap_or_default();
            }
        }
        return Ok(w::turned(pictures, round));
    }
    let mut answers = Vec::new();
    for url in w::plain_lists(section, day) {
        answers.extend(net.json(&url)?);
    }
    Ok(w::parse_plain(section, &answers))
}

// ---- Jobs --------------------------------------------------------------

/// Fills a section: what is kept at once, then what is new.
pub fn look(post: Post, dir: PathBuf, section: Section, day: i64, size: (u32, u32)) {
    spawn("wallpapers", move || {
        let _ = std::fs::create_dir_all(dir.join("small"));
        let known: Listed = read_json(&list_file(&dir, section));
        send(&post, News::Pictures(section, known.pictures.clone()));
        let kept: Kept = read_json(&dir.join("kept.json"));
        // Publish cached cards before querying displays or decoding a large original.
        for p in &known.pictures {
            send_card(&post, Pick::Picture(p.id.clone()), &small_file(&dir, &p.id));
        }
        let slots = slots_now();
        let now = w::current(&slots, &text(&dir));
        // The user's own: on the desktop, or the copy kept of it.
        let copy = kept.yours.iter().find(|(_, f)| !f.is_empty()).map(|(_, f)| dir.join(f));
        let own = match now {
            Pick::Yours => slots.iter().find(|s| !s.path.is_empty()).map(|s| PathBuf::from(&s.path)).or(copy),
            Pick::Picture(_) => copy,
        };
        send(&post, News::Current(now));
        if let Some(path) = own {
            send_card(&post, Pick::Yours, &path);
        }
        let r = look_for_new(&post, &dir, section, day, size, &known);
        send(&post, News::Looked(section, r));
    });
}

fn look_for_new(post: &Post, dir: &Path, section: Section, day: i64, size: (u32, u32), known: &Listed) -> std::result::Result<(), &'static str> {
    let net = Net::new().map_err(|_| OFFLINE)?;
    let new = todays(dir, &net, section, day, size)?;
    if new.pictures != known.pictures {
        send(post, News::Pictures(section, new.pictures.clone()));
    }
    for p in &new.pictures {
        let small = small_file(dir, &p.id);
        if small.exists() {
            if !known.pictures.contains(p) {
                send_card(post, Pick::Picture(p.id.clone()), &small);
            }
            continue;
        }
        let got = fetched(&net, &p.id, THUMB, true).and_then(|b| write_whole(&small, &b).map_err(|_| NOT_SAVED));
        match got {
            Ok(()) => send_card(post, Pick::Picture(p.id.clone()), &small),
            Err(e) => log::write(&format!("wallpapers: card {}: {e}", p.id)),
        }
    }
    // Not while a picture is being put up.
    let _one = JOB.lock().unwrap_or_else(|e| e.into_inner());
    tidy(dir, &slots_now());
    Ok(())
}

/// Puts picture `id` on every screen, keeping the user's own first.
fn put_up(dir: &Path, id: &str, size: (u32, u32)) -> std::result::Result<Kept, &'static str> {
    let started = Instant::now();
    let file = full_file(dir, id, size)?;
    let prepared = started.elapsed().as_millis();
    let slots = slots().map_err(|_| NOT_SET)?;
    let kept = keep_yours(dir, &slots, &read_kept(dir)?).map_err(|e| {
        log::write(&format!("wallpapers: own not kept: {e}"));
        NOT_KEPT
    })?;
    let file = text(&file);
    let requested = started.elapsed().as_millis();
    set_all(&file).map_err(|e| {
        log::write(&format!("wallpapers: not set: {e}"));
        NOT_SET
    })?;
    let returned = started.elapsed().as_millis();
    let applied = settled(|s| w::all_show(s, &file));
    log::write(&format!("wallpaper: prepared {prepared} ms, requested {requested} ms, returned {returned} ms, confirmed {applied} at {} ms", started.elapsed().as_millis()));
    applied.then_some(kept).ok_or(NOT_SET)
}

/// The user's own wallpaper again, from the copies.
fn put_back(dir: &Path) -> std::result::Result<(), &'static str> {
    let kept = read_kept(dir)?;
    if kept.yours.is_empty() {
        return Err(NO_OWN);
    }
    let folder = text(dir);
    let mine = w::own_slots(&kept, &slots_now(), &folder);
    set_each(&mine).map_err(|_| NOT_SET)?;
    let shows = |now: &[Slot], s: &Slot| now.iter().any(|n| n.screen == s.screen && n.path.eq_ignore_ascii_case(&s.path));
    let done = |now: &[Slot]| {
        let mut own = mine.iter().filter(|s| !s.path.is_empty()).peekable();
        !now.is_empty() && if own.peek().is_some() { own.all(|s| shows(now, s)) } else { w::current(now, &folder) == Pick::Yours }
    };
    settled(done).then_some(()).ok_or(NOT_SET)
}

fn after_change(post: &Post, dir: &Path) {
    let slots = slots_now();
    if !slots.is_empty() {
        send(post, News::Current(w::current(&slots, &text(dir))));
        tidy(dir, &slots);
    }
}

/// Fetches pictures before one of them is clicked, one after the other, so
/// that the click only has to put it up.
pub fn ahead(dir: PathBuf, ids: Vec<String>, size: (u32, u32)) {
    spawn("wallpapers ahead", move || {
        crate::quietly();
        let _ = std::fs::create_dir_all(&dir);
        // The first that fails ends it: there is no connection, or no room.
        let _ = ids.iter().try_for_each(|id| full_file(&dir, id, size).map(drop));
    });
}

/// Changes the wallpaper, as clicked.
pub fn choose(post: Post, dir: PathBuf, pick: Pick, size: (u32, u32)) {
    let click = Instant::now();
    spawn("wallpaper", move || {
        let _one = JOB.lock().unwrap_or_else(|e| e.into_inner());
        let _ = std::fs::create_dir_all(&dir);
        let done = match &pick {
            Pick::Yours => put_back(&dir),
            Pick::Picture(id) => put_up(&dir, id, size).map(|_| ()),
        };
        if done.is_ok() {
            send(&post, News::Current(pick));
        }
        send(&post, News::Changed(done));
        log::write(&format!("wallpaper: click to result {} ms", click.elapsed().as_millis()));
        if done.is_ok() {
            after_change(&post, &dir);
        }
    });
}

/// Puts the section's picture of the day up if it isn't yet.
pub fn daily(post: Post, dir: PathBuf, section: Section, day: i64, size: (u32, u32)) {
    spawn("wallpaper", move || {
        let _one = JOB.lock().unwrap_or_else(|e| e.into_inner());
        let _ = std::fs::create_dir_all(dir.join("small"));
        let done = (|| {
            let net = Net::new().map_err(|_| OFFLINE)?;
            let listed = todays(&dir, &net, section, day, size)?;
            let first = listed.pictures.first().ok_or(OFFLINE)?;
            if read_kept(&dir)?.daily == first.id {
                return Ok(false);
            }
            let kept = put_up(&dir, &first.id, size)?;
            write_json(&dir.join("kept.json"), &Kept { daily: first.id.clone(), ..kept }).map_err(|_| NOT_SAVED)?;
            Ok(true)
        })();
        if done == Ok(true) {
            after_change(&post, &dir);
        }
        if let Err(e) = done {
            log::write(&format!("wallpapers: daily: {e}"));
        }
        send(&post, News::Daily(done));
    });
}
