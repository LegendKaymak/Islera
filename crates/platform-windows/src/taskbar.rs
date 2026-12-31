//! The dock's side of Windows: the windows a taskbar would show, the apps
//! pinned to Windows' taskbar, their pictures, what a click on a button
//! does, the strip the dock holds as an app bar, and Windows' own taskbar
//! put away and given back exactly as it was.
//!
//! Adapted from PixelPerch (MIT, see THIRD_PARTY_NOTICES.md):
//! `src/taskbar/winwatch.rs` (window facts, app ids, activating),
//! `pins.rs` (Windows' pins), `explorer.rs` (hiding and restoring the
//! taskbar, the marker file), `watchdog.rs` and `appbar.rs`.
//!
//! Windows' taskbar is only ever put away when the user turned that on. It
//! is switched to auto-hide and its windows are hidden; its auto-hide
//! setting as it was is written to a marker file first, so every way out
//! (quitting, the watchdog when Islera stops any other way, the next
//! start) puts it back. Nothing of Windows is patched, and Explorer runs on.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use hdx_core::RectI;
use hdx_core::config::DockEdge;
use hdx_core::dock::{Pin, WinFacts, Window, counts};
use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HWND, LPARAM, PROPERTYKEY, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CLSIDFromString, CoCreateInstance, CoTaskMemFree, IPersistFile, STGM_READ};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW};
use windows::Win32::System::Threading::{
    INFINITE, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW, WaitForSingleObject,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_A, VK_CONTROL, VK_D, VK_ESCAPE, VK_LWIN, VK_N, VK_P,
};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::{
    ABE_BOTTOM, ABM_GETSTATE, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, ABM_SETSTATE, ABS_AUTOHIDE, APPBARDATA, IShellItem, IShellLinkW, KF_FLAG_DEFAULT, SHAppBarMessage,
    SHCreateItemFromIDList, SHCreateItemFromParsingName, SHGetKnownFolderPath, SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_NORMALDISPLAY, ShellLink,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_OBJECT_SHOW, EnumWindows, FindWindowExW, GW_OWNER, GWL_EXSTYLE, GetForegroundWindow, GetPropW, GetSystemMetrics, GetWindow, GetWindowLongPtrW, GetWindowRect,
    GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, IsZoomed, OBJID_WINDOW, SM_SHUTTINGDOWN, SW_HIDE, SW_MAXIMIZE,
    SW_MINIMIZE, SW_RESTORE, SW_SHOWNA, SetForegroundWindow, ShowWindow, SwitchToThisWindow, WINEVENT_OUTOFCONTEXT, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, HSTRING, Interface, PCWSTR, PWSTR, w};

use crate::corner::Aside;
use crate::desktop::class_of;
use crate::window::WM_APP_APPBAR;
use crate::{Handle, News, Post, log, spawn};

// ---- Open windows -------------------------------------------------------

/// `PKEY_AppUserModel_ID` (propkey.h): the app a window says it belongs to.
pub(crate) const PKEY_APP_USER_MODEL_ID: PROPERTYKEY = PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), pid: 5 };
const APPS: &str = "shell:AppsFolder\\";

fn hwnd(id: u64) -> HWND {
    HWND(id as isize as *mut _)
}

fn title_of(h: HWND) -> String {
    // SAFETY: the buffer is as long as said.
    unsafe {
        let n = GetWindowTextLengthW(h);
        if n <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; n as usize + 1];
        let got = GetWindowTextW(h, &mut buf);
        String::from_utf16_lossy(&buf[..got.max(0) as usize])
    }
}

fn facts(h: HWND) -> WinFacts {
    // SAFETY: plain queries; `cloaked` is a local of the size given.
    unsafe {
        let mut cloaked = 0u32;
        let read = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&mut cloaked as *mut u32).cast(), size_of::<u32>() as u32);
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        WinFacts {
            visible: IsWindowVisible(h).as_bool(),
            cloaked: read.is_ok() && cloaked != 0,
            owned: GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid()),
            tool: ex & WS_EX_TOOLWINDOW.0 != 0,
            app_window: ex & WS_EX_APPWINDOW.0 != 0,
            // Where `ITaskbarList::DeleteTab` notes it.
            taken_off: !GetPropW(h, w!("ITaskList_Deleted")).is_invalid(),
            no_activate: ex & WS_EX_NOACTIVATE.0 != 0,
            class: class_of(h),
            title: title_of(h),
        }
    }
}

/// The file process `pid` runs from.
pub(crate) fn program_of(pid: u32) -> Option<String> {
    // SAFETY: the handle is closed; the buffer is as long as said.
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(p);
        ok.then(|| String::from_utf16_lossy(&buf[..n as usize]))
    }
}

/// A Store app's id from its process; desktop programs have none.
fn process_app(pid: u32) -> Option<String> {
    // SAFETY: as in `program_of`.
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 256];
        let mut n = buf.len() as u32;
        let r = GetApplicationUserModelId(p, &mut n, Some(PWSTR(buf.as_mut_ptr())));
        let _ = CloseHandle(p);
        // `n` counts the closing zero.
        (r == ERROR_SUCCESS && n > 1).then(|| String::from_utf16_lossy(&buf[..(n as usize - 1).min(buf.len())]))
    }
}

/// The app id a window sets on itself, as File Explorer and browsers do.
fn window_app(h: HWND) -> Option<String> {
    // SAFETY: COM calls on a window that may be gone, which only fails them.
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(h).ok()?;
        let v = store.GetValue(&PKEY_APP_USER_MODEL_ID).ok()?;
        Some(v.to_string()).filter(|s| !s.is_empty())
    }
}

/// Whose window it is: the process, its program and its app. A Store app's
/// frame belongs to ApplicationFrameHost; the app itself runs the frame's
/// CoreWindow.
#[derive(Clone)]
struct Owner {
    pid: u32,
    program: String,
    app: String,
    name: String,
    opens: String,
}

fn owner(h: HWND) -> Owner {
    /// What was found, for which process, first and last when.
    type Known = HashMap<isize, (u32, Owner, Instant, Instant)>;
    static KNOWN: Mutex<Option<Known>> = Mutex::new(None);
    /// Some name their app a while after their window has come.
    const YOUNG: Duration = Duration::from_secs(8);
    const OLD: Duration = Duration::from_secs(60);
    let mut pid = 0;
    // SAFETY: a plain query.
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    let id = h.0 as isize;
    let mut first = Instant::now();
    if let Some((p, o, since, last)) = KNOWN.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default().get(&id)
        && *p == pid
    {
        if last.duration_since(*since) > YOUNG && last.elapsed() < OLD {
            return o.clone();
        }
        first = *since;
    }
    let mut o = Owner { pid, program: program_of(pid).unwrap_or_default(), app: String::new(), name: String::new(), opens: String::new() };
    if o.program.to_lowercase().ends_with("\\applicationframehost.exe")
        // SAFETY: a plain query.
        && let Ok(core) = unsafe { FindWindowExW(Some(h), None, w!("Windows.UI.Core.CoreWindow"), None) }
    {
        let mut inner = 0;
        // SAFETY: a plain query.
        unsafe { GetWindowThreadProcessId(core, Some(&mut inner)) };
        if let Some(p) = program_of(inner) {
            (o.pid, o.program) = (inner, p);
        }
    }
    o.app = window_app(h).or_else(|| process_app(o.pid)).map(|id| format!("{APPS}{id}")).unwrap_or_default();
    (o.name, o.opens) = name_of(&o.app, &o.program);
    // Not held while the shell was asked: a click must not wait for that.
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let known = known.get_or_insert_default();
    // SAFETY: a plain query. Windows that are gone needn't be known.
    known.retain(|h, _| unsafe { IsWindow(Some(HWND(*h as *mut _))) }.as_bool());
    known.insert(id, (pid, o.clone(), first, Instant::now()));
    o
}

/// What Windows calls the app `target` opens: as the Applications folder has
/// it, or as the program says of itself. `None` when there is no such app; an
/// empty name when it doesn't say.
fn known_name(target: &str) -> Option<String> {
    /// The shell takes its time, and names hardly ever change.
    static KNOWN: Mutex<Option<HashMap<String, Option<String>>>> = Mutex::new(None);
    if let Some(n) = KNOWN.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default().get(target) {
        return n.clone();
    }
    let name = if target.starts_with(APPS) { app_name(target) } else { Some(description(target).unwrap_or_default()) };
    KNOWN.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default().insert(target.to_string(), name.clone());
    name
}

fn app_name(target: &str) -> Option<String> {
    // SAFETY: COM calls on a name that may be nobody's, which only fails them.
    let name = unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(target), None).ok()?;
        shell_string(item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?)?
    };
    let id = &target[APPS.len()..];
    // Some have no more of a name there than their id.
    Some(if name.eq_ignore_ascii_case(id) { String::new() } else { name.trim().to_string() })
}

/// What a program's file says it is, as Windows' taskbar has it.
fn description(program: &str) -> Option<String> {
    let program = &*crate::finder::as_it_is_now(program);
    use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
    let path = HSTRING::from(program);
    let mut at = std::ptr::null_mut();
    let mut n = 0;
    // SAFETY: the block is as large as said and outlives what points into it;
    // lengths are those Windows gives with the pointers.
    let name = unsafe {
        let size = GetFileVersionInfoSizeW(&path, None);
        if size == 0 {
            return None;
        }
        let mut block = vec![0u8; size as usize];
        GetFileVersionInfoW(&path, None, size, block.as_mut_ptr().cast()).ok()?;
        let block = block.as_ptr().cast();
        let mut of = Vec::new();
        if VerQueryValueW(block, w!("\\VarFileInfo\\Translation"), &mut at, &mut n).as_bool() && n >= 4 && !at.is_null() {
            let (lang, page) = (at.cast::<u16>().read_unaligned(), at.cast::<u16>().add(1).read_unaligned());
            of.push(format!("{lang:04x}{page:04x}"));
        }
        of.extend(["040904b0".to_string(), "040904e4".to_string()]);
        of.iter().find_map(|t| {
            let key = HSTRING::from(format!("\\StringFileInfo\\{t}\\FileDescription"));
            let ok = VerQueryValueW(block, &key, &mut at, &mut n).as_bool() && n > 0 && !at.is_null();
            let s = ok.then(|| String::from_utf16_lossy(std::slice::from_raw_parts(at.cast::<u16>(), n as usize)))?;
            let s = s.split('\0').next().unwrap_or_default().trim().to_string();
            (!s.is_empty()).then_some(s)
        })?
    };
    // A whole sentence is no name, nor is that of the frame it was built with.
    (name.chars().count() <= 48 && !["electron", "setup/uninstall"].contains(&name.to_lowercase().as_str())).then_some(name)
}

/// An app's name, and the program that opens it where Windows doesn't know
/// the app by its id.
fn name_of(app: &str, program: &str) -> (String, String) {
    let own = if app.is_empty() { None } else { known_name(app) };
    // A web page as an app runs in the browser, and isn't called like it.
    if program.is_empty() || program.to_lowercase().ends_with("\\applicationframehost.exe") || app.contains("_crx_") {
        return (own.unwrap_or_default(), String::new());
    }
    let opens = if own.is_none() && !app.is_empty() { program.to_string() } else { String::new() };
    let name = own.filter(|n| !n.is_empty()).or_else(|| known_name(program)).unwrap_or_default();
    (name, opens)
}

/// The name for a pin that has none.
fn pin_name(target: &str) -> String {
    known_name(target).filter(|n| !n.is_empty()).unwrap_or_else(|| hdx_core::dock::plain_name(target).to_string())
}

/// The window as the dock sees it.
fn describe(h: HWND) -> Window {
    let Owner { program, app, name, opens, .. } = owner(h);
    // SAFETY: a plain query.
    let minimized = unsafe { IsIconic(h).as_bool() };
    Window { id: h.0 as usize as u64, title: title_of(h), program, app, name, opens, minimized }
}

/// Every window that would have a taskbar button now, front first.
pub fn windows_now() -> Vec<Window> {
    // SAFETY: called by `EnumWindows` with the pointer given below.
    unsafe extern "system" fn each(h: HWND, lp: LPARAM) -> BOOL {
        // SAFETY: the vector outlives the call that hands it here.
        let all = unsafe { &mut *(lp.0 as *mut Vec<HWND>) };
        all.push(h);
        BOOL(1)
    }
    let mut all: Vec<HWND> = Vec::new();
    // SAFETY: the pointer is to a local that outlives the call.
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize)) };
    let me = std::process::id();
    all.into_iter()
        .filter(|h| {
            let mut pid = 0;
            // SAFETY: a plain query.
            unsafe { GetWindowThreadProcessId(*h, Some(&mut pid)) };
            // Most windows are never seen, and need no more questions.
            // SAFETY: a plain query.
            pid != me && unsafe { IsWindowVisible(*h) }.as_bool() && counts(&facts(*h))
        })
        .map(describe)
        .collect()
}

/// The window in front.
pub fn front() -> Option<u64> {
    // SAFETY: a plain query.
    let h = unsafe { GetForegroundWindow() };
    (!h.is_invalid()).then_some(h.0 as usize as u64)
}

// ---- Windows' pins ------------------------------------------------------

/// Where Windows keeps its taskbar's pins.
const TASKBAND: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Taskband");
/// The Applications folder's parsing name.
const APPS_PARSING: &str = "::{4234D49B-0245-4DF3-B780-3893943456E1}\\";

/// Splits `Taskband\Favorites` into its item lists: repeated
/// `[0x00][u32 length][item list]`, ending at `0xFF`. Stops at anything
/// else, or a length that runs past the end. From PixelPerch.
fn favorites(blob: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut i = 0;
    while blob.get(i) == Some(&0x00) {
        let Some(len) = blob.get(i + 1..i + 5) else { break };
        let len = u32::from_le_bytes([len[0], len[1], len[2], len[3]]) as usize;
        let start = i + 5;
        let Some(item) = start.checked_add(len).and_then(|end| blob.get(start..end)) else { break };
        out.push(item);
        i = start + len;
    }
    out
}

/// What a pin opens, from the item's parsing name and its folder's: an
/// app in the Applications folder, or a path. Store apps name only their
/// id; their folder tells them apart. From PixelPerch.
fn entry_of(parsing: &str, parent: Option<&str>) -> String {
    let head = parsing.get(..APPS_PARSING.len());
    if head.is_some_and(|h| h.eq_ignore_ascii_case(APPS_PARSING)) && parsing.len() > APPS_PARSING.len() {
        return format!("{APPS}{}", &parsing[APPS_PARSING.len()..]);
    }
    let in_apps = parent.is_some_and(|p| p.trim_end_matches('\\').eq_ignore_ascii_case(APPS_PARSING.trim_end_matches('\\')));
    if in_apps && !parsing.is_empty() { format!("{APPS}{parsing}") } else { parsing.to_string() }
}

/// `shell:AppsFolder\{folder id}\x.exe` → the program's path, when the
/// folder is known: desktop programs in the Applications folder are named so.
fn known_path(entry: &str, resolve: impl Fn(&str) -> Option<String>) -> Option<String> {
    let rest = entry.get(APPS.len()..).filter(|_| entry.get(..APPS.len()).is_some_and(|h| h.eq_ignore_ascii_case(APPS)))?;
    let end = rest.find('}').filter(|_| rest.starts_with('{'))?;
    Some(format!("{}{}", resolve(&rest[..=end])?, &rest[end + 1..]))
}

/// Reads and frees a string the shell made.
pub(crate) unsafe fn shell_string(p: PWSTR) -> Option<String> {
    if p.is_null() {
        return None;
    }
    // SAFETY: the shell's own allocation, freed once.
    let s = unsafe { p.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(p.0 as *const _)) };
    s.filter(|s| !s.is_empty())
}

pub(crate) fn known_folder(guid: &str) -> Option<String> {
    // SAFETY: a plain call.
    folder(&unsafe { CLSIDFromString(&HSTRING::from(guid)) }.ok()?)
}

/// Where Windows has one of its folders now.
pub(crate) fn folder(id: &windows::core::GUID) -> Option<String> {
    // SAFETY: the string is freed by `shell_string`.
    unsafe { shell_string(SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?) }
}

fn read_favorites() -> Option<Vec<u8>> {
    let mut len = 0u32;
    // SAFETY: the first call asks the size; the second fills a buffer that large.
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, TASKBAND, w!("Favorites"), RRF_RT_REG_BINARY, None, None, Some(&mut len)).ok().ok()?;
        let mut buf = vec![0u8; len as usize];
        RegGetValueW(HKEY_CURRENT_USER, TASKBAND, w!("Favorites"), RRF_RT_REG_BINARY, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)).ok().ok()?;
        buf.truncate(len as usize);
        Some(buf)
    }
}

/// A shortcut's program.
fn target_of(link: &str) -> Option<String> {
    // SAFETY: COM calls on a file that may be anything, which only fails them.
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        l.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(link), STGM_READ).ok()?;
        let mut buf = [0u16; 1024];
        l.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
        let words = |b: &[u16]| String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]);
        let target = Some(words(&buf)).filter(|s| !s.is_empty())?;
        let mut args = [0u16; 1024];
        let args = l.GetArguments(&mut args).map(|()| words(&args)).unwrap_or_default();
        Some(hdx_core::dock::started_by(&target, &args).unwrap_or(target))
    }
}

fn pin_of(list: &[u8]) -> Option<Pin> {
    // A copy aligned to u16 with spare zeros, so that the list always ends.
    let mut buf = vec![0u16; list.len() / 2 + 2];
    // SAFETY: `buf` has room for every byte of `list`.
    unsafe { std::ptr::copy_nonoverlapping(list.as_ptr(), buf.as_mut_ptr().cast::<u8>(), list.len()) };
    // SAFETY: an item list the shell wrote, ended by the zeros above.
    unsafe {
        let item: IShellItem = SHCreateItemFromIDList(buf.as_ptr().cast::<ITEMIDLIST>()).ok()?;
        let parsing = shell_string(item.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING).ok()?)?;
        let parent = item.GetParent().ok().and_then(|p| shell_string(p.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING).ok()?));
        let name = shell_string(item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?).unwrap_or_default();
        let shortcut = entry_of(&parsing, parent.as_deref());
        let program = if shortcut.to_lowercase().ends_with(".lnk") {
            crate::package_icon::item_id(&item).map(|id| format!("{APPS}{id}")).or_else(|| target_of(&shortcut)).unwrap_or_default()
        } else if shortcut.starts_with(APPS) {
            known_path(&shortcut, known_folder).unwrap_or_else(|| shortcut.clone())
        } else {
            shortcut.clone()
        };
        let name = if name.is_empty() { program.rsplit('\\').next().unwrap_or_default().to_string() } else { name };
        Some(Pin { name, shortcut, program })
    }
}

/// The apps pinned to Windows' taskbar, in its order.
pub fn pins_now() -> Vec<Pin> {
    /// The shell takes long over them, and they hardly ever change.
    static LAST: Mutex<Option<(Vec<u8>, Vec<Pin>)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    // Explorer may be writing them just now: they are as they were.
    let Some(b) = read_favorites() else { return last.as_ref().map(|l| l.1.clone()).unwrap_or_default() };
    if let Some((known, pins)) = last.as_ref()
        && *known == b
    {
        return pins.clone();
    }
    let pins: Vec<Pin> = favorites(&b).into_iter().filter_map(pin_of).collect();
    *last = Some((b, pins.clone()));
    pins
}

/// Looks at the windows (and the pins, with `pins`) on another thread, and
/// for the names of `unnamed`; they come as `News::Dock`.
pub fn look(post: Post, pins: bool, unnamed: Vec<String>) {
    spawn("dock", move || {
        let began = Instant::now();
        let p = pins.then(pins_now);
        let open = windows_now();
        log::count(log::Work::Windows, began.elapsed());
        let names = unnamed.into_iter().map(|t| (pin_name(&t), t)).map(|(n, t)| (t, n)).collect();
        post.send(News::Dock(p, open, names));
    });
}

// ---- What a click does --------------------------------------------------

fn parked(h: HWND) -> bool {
    let mut r = RECT::default();
    // SAFETY: a plain query into a local.
    unsafe { !IsIconic(h).as_bool() && GetWindowRect(h, &mut r).is_ok() && r.left <= -32000 && r.top <= -32000 }
}

/// `ShowWindow` waits until the window has done it: for one that has stopped
/// answering that would be for good, and the dock with it.
fn show(h: HWND, how: windows::Win32::UI::WindowsAndMessaging::SHOW_WINDOW_CMD) {
    use windows::Win32::UI::WindowsAndMessaging::{IsHungAppWindow, ShowWindowAsync};
    // SAFETY: plain calls; a window gone meanwhile fails them.
    unsafe {
        let _ = if IsHungAppWindow(h).as_bool() { ShowWindowAsync(h, how) } else { ShowWindow(h, how) };
    }
}

/// Brings a window forward, back from minimised or from where those go.
/// The dock just had the click, so Windows lets it.
pub fn focus(id: u64) {
    let h = hwnd(id);
    // SAFETY: plain calls; a window gone meanwhile fails them.
    unsafe {
        if !IsWindow(Some(h)).as_bool() {
            return;
        }
        let away = parked(h);
        if IsIconic(h).as_bool() || away {
            let big = away && IsZoomed(h).as_bool();
            show(h, SW_RESTORE);
            if big {
                show(h, SW_MAXIMIZE);
            }
        }
        if !SetForegroundWindow(h).as_bool() {
            // Start or Search holds the front; this gets past it.
            SwitchToThisWindow(h, true);
        }
    }
}

pub fn minimize(id: u64) {
    show(hwnd(id), SW_MINIMIZE);
}

/// Ask one window to close normally, leaving any save prompt to its owner.
pub fn request_close(win: &Window) {
    use windows::Win32::Foundation::WPARAM;
    use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
    let h = hwnd(win.id);
    // Its title may have changed since it was looked at; its program can't.
    if !counts(&facts(h)) || describe(h).program != win.program {
        return;
    }
    // SAFETY: a standard message with no pointers to the rechecked window.
    let _ = unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) };
}

/// Ends the programs of `windows` without asking them. Windows' shell and the
/// host of Store apps are never ended: far more hangs on those.
pub fn end(windows: &[Window]) {
    use windows::Win32::System::Threading::{PROCESS_TERMINATE, TerminateProcess};
    let mut done = Vec::new();
    for win in windows {
        let h = hwnd(win.id);
        let name = win.program.rsplit('\\').next().unwrap_or_default();
        if name.is_empty() || ["explorer.exe", "ApplicationFrameHost.exe"].iter().any(|n| name.eq_ignore_ascii_case(n)) {
            continue;
        }
        // The app's own process, never that of the frame around it: the host
        // draws those of all Store apps.
        let Owner { pid, .. } = owner(h);
        if pid == 0 || pid == std::process::id() || done.contains(&pid) || program_of(pid).is_none_or(|p| p != win.program) {
            continue;
        }
        done.push(pid);
        // SAFETY: the process was just found to run that program; the handle
        // is closed here.
        unsafe {
            match OpenProcess(PROCESS_TERMINATE, false, pid) {
                Ok(p) => {
                    let r = TerminateProcess(p, 1);
                    let _ = CloseHandle(p);
                    log::write(&format!("end task: {}", if r.is_ok() { "done" } else { "Windows would not" }));
                }
                Err(e) => log::write(&format!("end task: {e}")),
            }
        }
    }
}

/// What Windows' own shell does for all windows at once, and its Run box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shell {
    Cascade,
    SideBySide,
    Stacked,
    AllDown,
    AllBack,
    Run,
}

pub fn shell(what: Shell) {
    use windows::Win32::UI::Shell::{IShellDispatch, Shell as ShellObject};
    use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
    // SAFETY: a plain call: our window had the click.
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    crate::in_apartment("shell", move || {
        // SAFETY: COM calls without arguments.
        let r = unsafe {
            CoCreateInstance::<_, IShellDispatch>(&ShellObject, None, CLSCTX_INPROC_SERVER).and_then(|s| match what {
                Shell::Cascade => s.CascadeWindows(),
                Shell::SideBySide => s.TileVertically(),
                Shell::Stacked => s.TileHorizontally(),
                Shell::AllDown => s.MinimizeAll(),
                Shell::AllBack => s.UndoMinimizeALL(),
                Shell::Run => s.FileRun(),
            })
        };
        if let Err(e) = r {
            log::write(&format!("shell, {what:?}: {e}"));
        }
    });
}

/// A live compositor preview. No pixels or titles are saved.
pub struct Thumbnail(isize);

impl Thumbnail {
    pub fn new(owner: Handle, id: u64) -> Option<Self> {
        use windows::Win32::Graphics::Dwm::DwmRegisterThumbnail;
        let source = hwnd(id);
        if !counts(&facts(source)) {
            return None;
        }
        // SAFETY: the compositor validates both top-level windows.
        unsafe { DwmRegisterThumbnail(owner.hwnd(), source) }.ok().map(Self)
    }

    /// How large the window is.
    pub fn shape(&self) -> Option<(f32, f32)> {
        // SAFETY: the registration stays alive until Drop.
        let s = unsafe { windows::Win32::Graphics::Dwm::DwmQueryThumbnailSourceSize(self.0) }.ok()?;
        (s.cx > 0 && s.cy > 0).then_some((s.cx as f32, s.cy as f32))
    }

    /// Shows it in `at`, pixels of the owner; `seen` from 0 to 1.
    pub fn place(&self, at: RectI, seen: f32) {
        use windows::Win32::Graphics::Dwm::{DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION, DWM_TNP_VISIBLE, DwmUpdateThumbnailProperties};
        let props = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION | DWM_TNP_OPACITY,
            fVisible: BOOL(1),
            opacity: (seen.clamp(0.0, 1.0) * 255.0) as u8,
            rcDestination: RECT { left: at.left, top: at.top, right: at.right, bottom: at.bottom },
            ..Default::default()
        };
        // SAFETY: the properties are copied by DWM during the call; one whose
        // window has gone meanwhile fails, no more.
        let _ = unsafe { DwmUpdateThumbnailProperties(self.0, &props) };
    }
}
impl Drop for Thumbnail {
    fn drop(&mut self) {
        // SAFETY: this object owns the registration.
        let _ = unsafe { windows::Win32::Graphics::Dwm::DwmUnregisterThumbnail(self.0) };
    }
}

fn keys(down: &[VIRTUAL_KEY]) {
    let key = |k: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: k, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, dwExtraInfo: crate::winkey::OURS, ..Default::default() } },
    };
    let all: Vec<INPUT> = down.iter().map(|k| key(*k, false)).chain(down.iter().rev().map(|k| key(*k, true))).collect();
    // SAFETY: the inputs are as many and as large as said.
    unsafe { SendInput(&all, size_of::<INPUT>() as i32) };
}

/// Opens Windows' Start, as the Windows key would.
pub fn start() {
    keys(&[VK_CONTROL, VK_ESCAPE]);
}

/// Windows' quick settings: sound, net, brightness.
pub fn quick_settings() {
    keys(&[VK_LWIN, VK_A]);
}

/// Windows' notifications and calendar. Windows 10 has them in one with the
/// quick settings.
pub fn notifications() {
    keys(&[VK_LWIN, if crate::system::before_eleven() { VK_A } else { VK_N }]);
}

/// The choice of screens, as Windows+P opens it.
pub fn project() {
    keys(&[VK_LWIN, VK_P]);
}

/// Every window aside, or back, as Windows+D does.
pub fn desktop() {
    keys(&[VK_LWIN, VK_D]);
}

// ---- The strip the dock holds -------------------------------------------

fn bar_data(h: Handle, strip: RectI) -> APPBARDATA {
    APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: h.hwnd(),
        uCallbackMessage: WM_APP_APPBAR,
        uEdge: ABE_BOTTOM,
        rc: RECT { left: strip.left, top: strip.top, right: strip.right, bottom: strip.bottom },
        lParam: LPARAM(0),
    }
}

/// What to tell Windows, from the strip it holds for the dock to the one it
/// should. An unchanged strip sends nothing, so an answer can't loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Nothing,
    Hold { strip: RectI, new: bool },
    Remove,
}

fn step(held: Option<RectI>, want: Option<RectI>) -> Step {
    match (held, want) {
        (h, Some(w)) if h == Some(w) => Step::Nothing,
        (h, Some(w)) => Step::Hold { strip: w, new: h.is_none() },
        (Some(_), None) => Step::Remove,
        (None, None) => Step::Nothing,
    }
}

/// A strip Windows keeps free for the dock: as asked, and as given, above
/// other bars on that edge (Windows' own taskbar, while it shows).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Held {
    pub asked: RectI,
    pub got: RectI,
}

/// Makes the strip Windows keeps free for the dock `h` go from `held` to
/// `want`, so that maximised windows stop above it. Returns what it holds
/// now: `None` when Windows refused.
pub fn hold(h: Handle, held: Option<Held>, want: Option<RectI>, edge: DockEdge) -> Option<Held> {
    match step(held.map(|x| x.asked), want) {
        Step::Nothing => held,
        Step::Remove => {
            let mut d = bar_data(h, RectI::default());
            // SAFETY: `d` announces its size.
            unsafe { SHAppBarMessage(ABM_REMOVE, &mut d) };
            None
        }
        Step::Hold { strip, new } => {
            let mut d = bar_data(h, strip);
            d.uEdge = match edge {
                DockEdge::Bottom => ABE_BOTTOM,
                DockEdge::Left => windows::Win32::UI::Shell::ABE_LEFT,
                DockEdge::Right => windows::Win32::UI::Shell::ABE_RIGHT,
            };
            // Place and size come back in memory that only the window asked can
            // reach. Through ours Windows said yes and kept the old strip.
            let _aside = Aside::step();
            // SAFETY: as above.
            unsafe {
                if new && SHAppBarMessage(ABM_NEW, &mut d) == 0 {
                    return None;
                }
                // Windows moves it off other bars; it keeps its height.
                SHAppBarMessage(ABM_QUERYPOS, &mut d);
                match edge {
                    DockEdge::Bottom => d.rc.top = d.rc.bottom - strip.height(),
                    DockEdge::Left => d.rc.right = d.rc.left + strip.width(),
                    DockEdge::Right => d.rc.left = d.rc.right - strip.width(),
                }
                let proposed = RectI { left: d.rc.left, top: d.rc.top, right: d.rc.right, bottom: d.rc.bottom };
                if !new && held.is_some_and(|old| old.got == proposed) {
                    return Some(Held { asked: strip, got: proposed });
                }
                SHAppBarMessage(ABM_SETPOS, &mut d);
            }
            let got = RectI { left: d.rc.left, top: d.rc.top, right: d.rc.right, bottom: d.rc.bottom };
            Some(Held { asked: strip, got })
        }
    }
}

/// Has Windows count anew what bars take of `screen`: one comes at its foot, a
/// pixel high, and goes again.
pub fn count_anew(h: Handle, screen: RectI) {
    let held = hold(h, None, Some(RectI { top: screen.bottom - 1, ..screen }), DockEdge::Bottom);
    hold(h, held, None, DockEdge::Bottom);
}

/// How much of a screen's foot Windows keeps free for bars.
pub fn kept_below(screen: RectI) -> Option<i32> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromPoint};
    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: plain queries into a local that announces its size.
    unsafe {
        let m = MonitorFromPoint(POINT { x: (screen.left + screen.right) / 2, y: (screen.top + screen.bottom) / 2 }, MONITOR_DEFAULTTONULL);
        (!m.is_invalid() && GetMonitorInfoW(m, &mut i).as_bool()).then_some(i.rcMonitor.bottom - i.rcWork.bottom)
    }
}

// ---- Windows' taskbar, put away and given back --------------------------

/// What to put back.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Marker {
    autohide_was: bool,
}

impl Marker {
    fn text(&self) -> String {
        format!("autohide_was={}\n", u8::from(self.autohide_was))
    }

    /// No file: nothing to give back. A file that can't be read still means
    /// the taskbar may be away: back it comes, auto-hide off as by default.
    fn from_file(text: Option<&str>) -> Option<Marker> {
        text.map(|t| match t.trim().strip_prefix("autohide_was=") {
            Some("1") => Marker { autohide_was: true },
            _ => Marker { autohide_was: false },
        })
    }
}

fn marker_path() -> PathBuf {
    crate::system::data_dir().join("taskbar-hidden.txt")
}

/// `--restore-taskbar` was used: the taskbar stays until it is put away again.
pub fn asked_back() -> bool {
    marker_path().with_extension("restore").exists()
}

fn read_marker() -> Option<Marker> {
    let text = std::fs::read(marker_path()).ok().map(|b| String::from_utf8_lossy(&b).into_owned());
    Marker::from_file(text.as_deref())
}

fn write_marker(m: &Marker) -> std::io::Result<()> {
    let path = marker_path();
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, m.text())?;
    std::fs::rename(&tmp, &path)
}

/// A mark on the window that stands in for Windows' taskbar (see `corner`).
pub(crate) const OURS: PCWSTR = w!("Islera");

/// Never ours, also as another copy of this program sees it.
fn of_class(class: PCWSTR) -> Vec<HWND> {
    let me = std::process::id();
    let mut out = Vec::new();
    let mut after: Option<HWND> = None;
    // SAFETY: plain queries.
    unsafe {
        while let Ok(h) = FindWindowExW(None, after, class, None) {
            if h.is_invalid() {
                break;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid != me && GetPropW(h, OURS).is_invalid() {
                out.push(h);
            }
            after = Some(h);
        }
    }
    out
}

/// Windows' taskbar windows: the main one and one on each other screen.
fn trays() -> Vec<HWND> {
    let mut all = of_class(w!("Shell_TrayWnd"));
    all.extend(of_class(w!("Shell_SecondaryTrayWnd")));
    all
}

fn is_tray(class: &str) -> bool {
    matches!(class, "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
}

pub(crate) fn main_tray() -> Option<HWND> {
    of_class(w!("Shell_TrayWnd")).into_iter().next()
}

fn tray_data(h: HWND, lp: isize) -> APPBARDATA {
    APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: h, lParam: LPARAM(lp), ..Default::default() }
}

fn autohides(main: HWND) -> bool {
    let mut d = tray_data(main, 0);
    // SAFETY: `d` announces its size.
    (unsafe { SHAppBarMessage(ABM_GETSTATE, &mut d) } as u32) & ABS_AUTOHIDE != 0
}

fn set_autohide(main: HWND, on: bool) {
    let mut state = tray_data(main, 0);
    // SAFETY: preserve shell flags other than auto-hide.
    let flags = unsafe { SHAppBarMessage(ABM_GETSTATE, &mut state) } as u32;
    let mut d = tray_data(main, ((flags & !ABS_AUTOHIDE) | if on { ABS_AUTOHIDE } else { 0 }) as isize);
    // SAFETY: as above.
    unsafe { SHAppBarMessage(ABM_SETSTATE, &mut d) };
}

fn rehide() {
    for h in trays() {
        // SAFETY: Explorer's window; a hide is all.
        let _ = unsafe { ShowWindow(h, SW_HIDE) };
    }
}

/// Puts Windows' taskbar back with its auto-hide as it was, and forgets
/// the marker.
fn restore(m: &Marker) {
    let Some(main) = main_tray() else {
        log::write("taskbar: Explorer unavailable, keeping recovery marker");
        return;
    };
    set_autohide(main, m.autohide_was);
    for h in trays() {
        // SAFETY: as above.
        let _ = unsafe { ShowWindow(h, SW_SHOWNA) };
    }
    // SAFETY: visibility is queried only on the current taskbar windows.
    if autohides(main) != m.autohide_was || (!m.autohide_was && trays().iter().chain([&main]).any(|h| !unsafe { IsWindowVisible(*h) }.as_bool())) {
        log::write("taskbar: restoration pending, keeping recovery marker");
        return;
    }
    let path = marker_path();
    if path.exists()
        && let Err(e) = std::fs::remove_file(&path)
    {
        log::write(&format!("taskbar: marker not removed: {e}"));
    }
}

/// At start: a marker left behind means a run that didn't end well left the
/// taskbar away. It comes back before anything else.
pub fn recover_at_startup() {
    if let Some(m) = read_marker() {
        log::write("taskbar: giving back Windows' taskbar, left away by an earlier run");
        restore(&m);
    }
}

/// `islera.exe --restore-taskbar`: Windows' taskbar back now, by hand, with
/// the marker's setting when there is one, else shown as it is set.
pub fn give_back_now() {
    let _ = std::fs::write(marker_path().with_extension("restore"), []);
    match read_marker() {
        Some(m) => restore(&m),
        None => {
            for h in trays() {
                // SAFETY: Explorer's window; a show is all.
                let _ = unsafe { ShowWindow(h, SW_SHOWNA) };
            }
        }
    }
}

// SAFETY: called by Windows on the thread that set the hook, while it pumps.
unsafe extern "system" fn shown(_: HWINEVENTHOOK, _: u32, h: HWND, object: i32, child: i32, _: u32, _: u32) {
    if object == OBJID_WINDOW.0 && child == 0 && is_tray(&class_of(h)) && marker_path().exists() && !marker_path().with_extension("restore").exists() {
        // Not the asynchronous kind: a hide still on its way could overtake
        // a restore.
        // SAFETY: Explorer's window; a hide is all.
        let _ = unsafe { ShowWindow(h, SW_HIDE) };
    }
}

/// Windows' taskbar, away while this lives: dropping it gives it back.
/// Explorer shows its bar again now and then (an app asking for attention,
/// a screen coming or going); a hook hides it the moment it does.
pub struct Away {
    marker: Marker,
    hook: Option<HWINEVENTHOOK>,
    watchdog: std::process::Child,
    started: std::time::Instant,
    checked: Option<std::time::Instant>,
    /// When it was last seen gone, for the log.
    gone: bool,
}

/// How the taskbar stands after a look at it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Standing {
    /// Being put away, or away.
    Fine,
    /// It just went away.
    Gone,
    /// `--restore-taskbar` asked for it.
    AskedBack,
}

impl Away {
    /// Saves what to give back, then puts the taskbar away. A marker still
    /// there (a give-back that didn't finish) is kept, so the setting as it
    /// was is never overwritten by our own auto-hide.
    pub fn start() -> Result<Away, String> {
        let main = main_tray().ok_or("Windows' taskbar was not found")?;
        let marker = match read_marker() {
            Some(m) => m,
            None => {
                let m = Marker { autohide_was: autohides(main) };
                write_marker(&m).map_err(|e| format!("the taskbar marker could not be saved: {e}"))?;
                m
            }
        };
        // Before anything changes: whatever ends this process, it gives back.
        let cancel = marker_path().with_extension("restore");
        if cancel.exists() {
            std::fs::remove_file(cancel).map_err(|e| e.to_string())?;
        }
        let watchdog = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).arg("--watchdog").arg(std::process::id().to_string()).spawn()).map_err(|e| {
            // Nothing was changed yet, so nothing is left to give back.
            let _ = std::fs::remove_file(marker_path());
            format!("watchdog: {e}")
        })?;
        Ok(Away { marker, hook: None, watchdog, started: std::time::Instant::now(), checked: None, gone: false })
    }

    /// Looks at the taskbar now and then, and hides it again wherever Explorer
    /// brought it back. No waiting on the UI thread: nothing is hidden before
    /// the watchdog says it is watching. An error means the guard is gone.
    pub fn maintain(&mut self) -> Result<Standing, String> {
        if self.checked.is_some_and(|t| t.elapsed().as_millis() < 400) {
            return Ok(Standing::Fine);
        }
        self.checked = Some(std::time::Instant::now());
        if asked_back() {
            return Ok(Standing::AskedBack);
        }
        match self.watchdog.try_wait() {
            Ok(None) => {}
            Ok(Some(code)) => return Err(format!("the watchdog ended ({code})")),
            Err(e) => return Err(format!("watchdog: {e}")),
        }
        // The watchdog of a run before may have given back only just now.
        if !marker_path().exists() {
            write_marker(&self.marker).map_err(|e| format!("the taskbar marker could not be saved: {e}"))?;
        }
        if self.hook.is_none() {
            let ready = marker_path().with_extension(format!("{}.ready", self.watchdog.id()));
            if !ready.is_file() {
                return if self.started.elapsed().as_secs() < 10 { Ok(Standing::Fine) } else { Err("the watchdog did not answer".into()) };
            }
            // Explorer is starting anew: its bar comes in a moment.
            let Some(main) = main_tray() else { return Ok(Standing::Fine) };
            let mut pid = 0;
            // SAFETY: scope the event hook to the current shell process.
            let hook = unsafe {
                GetWindowThreadProcessId(main, Some(&mut pid));
                if pid == 0 {
                    return Ok(Standing::Fine);
                }
                SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, None, Some(shown), pid, 0, WINEVENT_OUTOFCONTEXT)
            };
            if hook.is_invalid() {
                return Err("Explorer could not be listened to".into());
            }
            self.hook = Some(hook);
            // Frees the strip the taskbar keeps; the bar itself goes below.
            set_autohide(main, true);
        }
        let bars = trays();
        // SAFETY: plain queries on Explorer's windows.
        let in_sight = |h: &HWND| unsafe { IsWindowVisible(*h) }.as_bool();
        if bars.iter().any(in_sight) {
            rehide();
        }
        let gone = !bars.is_empty() && !bars.iter().any(in_sight);
        if gone == self.gone {
            return Ok(Standing::Fine);
        }
        self.gone = gone;
        if !gone {
            log::write("taskbar: Windows brought its taskbar back, hiding it again");
            return Ok(Standing::Fine);
        }
        log::write(&format!("taskbar: away on {} screen(s) after {} ms", bars.len(), self.started.elapsed().as_millis()));
        Ok(Standing::Gone)
    }

    /// It is out of sight now.
    pub fn is_gone(&self) -> bool {
        self.gone
    }

    pub fn again(&mut self) {
        if let Some(h) = self.hook.take() {
            // SAFETY: the previous Explorer process no longer owns the taskbar.
            let _ = unsafe { UnhookWinEvent(h) };
        }
        self.checked = None;
        self.gone = false;
    }
}

impl Drop for Away {
    fn drop(&mut self) {
        if let Some(h) = self.hook.take() {
            // SAFETY: our hook, taken out once.
            let _ = unsafe { UnhookWinEvent(h) };
        }
        restore(&self.marker);
        let _ = self.watchdog.kill();
        let _ = self.watchdog.wait();
        let _ = std::fs::remove_file(marker_path().with_extension(format!("{}.ready", self.watchdog.id())));
    }
}

/// The process to watch, when this run is a watchdog (`--watchdog <pid>`).
pub fn watchdog_of(args: &[String]) -> Option<u32> {
    let i = args.iter().position(|a| a == "--watchdog")?;
    args.get(i + 1)?.parse().ok()
}

/// Watchdog: waits for `pid` to end, then gives Windows' taskbar back if it
/// is still away. Not while Windows shuts down or signs out: the next start
/// takes it over instead of showing and hiding it again.
pub fn watchdog(pid: u32) {
    // SAFETY: plain calls; the handle is closed.
    unsafe {
        match OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            Ok(h) => {
                let ready = marker_path().with_extension(format!("{}.ready", std::process::id()));
                if std::fs::write(&ready, []).is_ok() {
                    WaitForSingleObject(h, INFINITE);
                    let _ = std::fs::remove_file(ready);
                }
                let _ = CloseHandle(h);
            }
            Err(e) => log::write(&format!("watchdog: can't watch {pid}: {e}")),
        }
    }
    // SAFETY: a plain query.
    let ending = unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) } != 0;
    if let Some(m) = read_marker().filter(|_| !ending) {
        log::write("watchdog: Islera stopped with Windows' taskbar away; giving it back");
        restore(&m);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_marker_reads_back_and_an_unreadable_one_still_gives_back() {
        for v in [true, false] {
            assert_eq!(Marker::from_file(Some(&Marker { autohide_was: v }.text())), Some(Marker { autohide_was: v }));
        }
        assert_eq!(Marker::from_file(None), None);
        assert_eq!(Marker::from_file(Some("garbage")), Some(Marker { autohide_was: false }));
    }

    #[test]
    fn only_windows_taskbars_are_kept_away() {
        assert!(is_tray("Shell_TrayWnd") && is_tray("Shell_SecondaryTrayWnd"));
        for other in ["Progman", "WorkerW", "CabinetWClass", "XamlExplorerHostIslandWindow", "Islera.Dock", ""] {
            assert!(!is_tray(other), "{other}");
        }
    }

    #[test]
    fn a_window_its_program_takes_off_the_taskbar_gets_no_button() {
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, RemovePropW, SetPropW, WS_OVERLAPPEDWINDOW, WS_VISIBLE};
        let off = w!("ITaskList_Deleted");
        // SAFETY: a window of this test's own, taken down at its end.
        unsafe {
            let h = CreateWindowExW(Default::default(), w!("STATIC"), w!("A program"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0, 0, 80, 60, None, None, None, None).unwrap();
            assert!(hdx_core::dock::counts(&facts(h)));
            SetPropW(h, off, Some(HANDLE(std::ptr::dangling_mut()))).unwrap();
            assert!(!hdx_core::dock::counts(&facts(h)));
            let _ = RemovePropW(h, off);
            assert!(hdx_core::dock::counts(&facts(h)));
            let _ = DestroyWindow(h);
        }
    }

    #[test]
    fn the_watchdog_needs_a_process() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(watchdog_of(&a(&["--watchdog", "42"])), Some(42));
        assert_eq!(watchdog_of(&a(&["--watchdog"])), None);
        assert_eq!(watchdog_of(&a(&["--settings"])), None);
    }

    #[test]
    fn the_strip_is_told_once_and_taken_back_when_gone() {
        let s = RectI { left: 0, top: 1000, right: 1920, bottom: 1080 };
        assert_eq!(step(None, Some(s)), Step::Hold { strip: s, new: true });
        assert_eq!(step(Some(s), Some(s)), Step::Nothing);
        let moved = RectI { top: 990, ..s };
        assert_eq!(step(Some(s), Some(moved)), Step::Hold { strip: moved, new: false });
        assert_eq!(step(Some(s), None), Step::Remove);
        assert_eq!(step(None, None), Step::Nothing);
    }

    #[test]
    fn pins_split_and_name_what_they_open() {
        let blob = [0u8, 2, 0, 0, 0, 7, 7, 0, 1, 0, 0, 0, 9, 0xFF];
        assert_eq!(favorites(&blob), vec![&[7u8, 7][..], &[9u8][..]]);
        assert_eq!(favorites(&[0, 9, 0, 0, 0, 1]), Vec::<&[u8]>::new(), "runs past the end");
        let store = "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App";
        assert_eq!(entry_of(&format!("{APPS_PARSING}{store}"), None), format!("{APPS}{store}"));
        assert_eq!(entry_of(store, Some("::{4234D49B-0245-4DF3-B780-3893943456E1}")), format!("{APPS}{store}"));
        assert_eq!(entry_of(r"C:\p\Notes.lnk", Some(r"C:\p")), r"C:\p\Notes.lnk");
        let folder = |g: &str| (g == "{F}").then(|| r"C:\Program Files".to_string());
        assert_eq!(known_path(r"shell:AppsFolder\{F}\Notes\Notes.exe", folder).as_deref(), Some(r"C:\Program Files\Notes\Notes.exe"));
        assert_eq!(known_path(&format!("{APPS}{store}"), folder), None);
    }

    #[test]
    fn apps_have_the_names_windows_gives_them() {
        // SAFETY: the first COM call of this thread.
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let explorer = format!("{}\\explorer.exe", std::env::var("windir").unwrap());
        let said = known_name(&explorer).unwrap();
        eprintln!("{explorer}: {said}; by its id: {:?}", known_name("shell:AppsFolder\\Microsoft.Windows.Explorer"));
        assert!(!said.is_empty() && !said.contains('\\'), "{said}");
        let nobody = "shell:AppsFolder\\Nobody.OKVN2SQU2AAZMVBXOM4D6TJ7KE";
        assert_eq!(known_name(nobody), None);
        assert_eq!(pin_name(nobody), "Nobody");
        assert_eq!(name_of(nobody, &explorer), (said, explorer.clone()));
    }
}
