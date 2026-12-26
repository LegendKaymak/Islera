//! Keeps Windows' own signs for the volume, the brightness and the keyboard's
//! language away while the island shows the same thing. After PixelPerch `src/popups/osd.rs` (MIT).
//!
//! The volume keys don't bring it up at all while they are ours (see
//! `window::set_volume_keys`); a headset, a touchpad or the brightness keys
//! still do. It is a small window of the shell near the screen's edge. It is
//! hidden as it comes, and only for a moment after a change the island has
//! shown: everything else that window is used for (aeroplane mode, for one)
//! stays. Nothing of Windows is changed; when Islera ends, so does this.

use std::cell::{Cell, RefCell};

use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LWIN, VK_RWIN};
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_OBJECT_SHOW, EnumWindows, FindWindowExW, FindWindowW, GWL_EXSTYLE, GetClassNameW, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, IsWindowVisible,
    OBJID_WINDOW, SW_HIDE, ShowWindowAsync, WINEVENT_OUTOFCONTEXT, WS_EX_TOPMOST,
};
use windows::core::{BOOL, PCWSTR, w};

use crate::{log, system};

const CLASS: PCWSTR = w!("XamlExplorerHostIslandWindow");
/// It is smaller than this, in units. The same class also carries Alt+Tab
/// and Task View, which are far larger.
const MOST: (i32, i32) = (420, 130);
/// On Windows 10 it is another window, with this one in it, and taller.
const TEN: (PCWSTR, PCWSTR) = (w!("NativeHWNDHost"), w!("DirectUIHWND"));
const MOST_TEN: (i32, i32) = (460, 170);
/// So long after a change it may come.
const AWAY_MS: u64 = 2_500;
/// For the first moment it is looked for again and again, whoever shows it.
const LOOK_MS: (u64, u64) = (700, 40);

/// What Windows' keyboard flyout is, after Win+Space or Alt+Shift.
const LANGUAGE: PCWSTR = w!("Shell_InputSwitchTopLevelWindow");
/// What the shell's own windows are called; others' are never written down.
const SHELLS: [&str; 5] = ["Xaml", "Windows.UI.", "NativeHWNDHost", "Shell_", "ControlCenter"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    /// The volume or the brightness.
    Level,
    Language,
}

thread_local! {
    static HOOK: Cell<Option<HWINEVENTHOOK>> = const { Cell::new(None) };
    /// When the last change of each sign was; 0 for none.
    static CHANGED: Cell<[u64; 2]> = const { Cell::new([0; 2]) };
    static LOOKED: Cell<u64> = const { Cell::new(0) };
    /// Small windows of the shell that came with a change and are not known.
    static STRANGE: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn now() -> u64 {
    // SAFETY: a plain query.
    unsafe { GetTickCount64() }
}

fn since(sign: Sign) -> u64 {
    match CHANGED.get()[sign as usize] {
        0 => u64::MAX,
        t => now().saturating_sub(t),
    }
}

fn is_sign(w: i32, h: i32, dpi: u32) -> bool {
    fits(w, h, dpi, MOST)
}

fn fits(w: i32, h: i32, dpi: u32, most: (i32, i32)) -> bool {
    let units = |v: i32| v * 96 / dpi.max(96) as i32;
    w > 0 && h > 0 && units(w) <= most.0 && units(h) <= most.1
}

/// The class of the window with the sign, and how large that may be.
fn sign() -> (PCWSTR, (i32, i32)) {
    if system::before_eleven() { (TEN.0, MOST_TEN) } else { (CLASS, MOST) }
}

/// Listens to Explorer for it, or no longer; again after Explorer started
/// anew.
pub fn watch(on: bool) {
    if let Some(h) = HOOK.take() {
        // SAFETY: our hook, taken out once.
        let _ = unsafe { UnhookWinEvent(h) };
    }
    if !on {
        return CHANGED.set([0; 2]);
    }
    let mut pid = 0;
    // SAFETY: plain calls; `came` is `'static` and runs on this thread.
    unsafe {
        if let Some(tray) = crate::taskbar::main_tray() {
            GetWindowThreadProcessId(tray, Some(&mut pid));
        }
        if pid != 0 {
            let hook = SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, None, Some(came), pid, 0, WINEVENT_OUTOFCONTEXT);
            HOOK.set((!hook.is_invalid()).then_some(hook));
        }
    }
}

/// The island shows a change now: Windows' sign for it goes.
pub fn keep_away(sign: Sign) {
    let mut at = CHANGED.get();
    at[sign as usize] = now();
    CHANGED.set(at);
    sweep();
}

/// How long until `look` is worth calling again; `None` when it isn't.
pub fn wake_in() -> Option<u64> {
    (since(Sign::Level).min(since(Sign::Language)) < LOOK_MS.0).then_some(LOOK_MS.1)
}

/// Hides them where they are; called at every turn of the main loop.
pub fn look() {
    if now().saturating_sub(LOOKED.get()) >= LOOK_MS.1 - 10 {
        sweep();
    }
}

fn sweep() {
    LOOKED.set(now());
    if since(Sign::Language) < AWAY_MS {
        look_for_language();
    }
    if since(Sign::Level) >= AWAY_MS {
        return;
    }
    let mut at = None;
    // The shell has a handful of these; the bound only guards against a loop.
    for _ in 0..64 {
        // SAFETY: a plain query.
        let Ok(h) = (unsafe { FindWindowExW(None, at, sign().0, None) }) else { break };
        if h.is_invalid() {
            break;
        }
        hide(h);
        at = Some(h);
    }
    if (200..LOOK_MS.0).contains(&since(Sign::Level)) {
        note_strangers();
    }
}

/// Not while a Windows key is down: the list is being chosen from.
fn look_for_language() {
    // SAFETY: plain calls; a window gone meanwhile fails them.
    unsafe {
        if [VK_LWIN, VK_RWIN].iter().any(|k| GetAsyncKeyState(i32::from(k.0)) < 0) {
            return;
        }
        if let Ok(h) = FindWindowW(LANGUAGE, None)
            && IsWindowVisible(h).as_bool()
        {
            let _ = ShowWindowAsync(h, SW_HIDE);
        }
    }
}

/// Another build of Windows may draw its sign in another window. Which one it
/// is goes into the log, once each: its class and its size, nothing else, and
/// only of the shell's own windows.
fn note_strangers() {
    // SAFETY: called by EnumWindows below, on this thread.
    unsafe extern "system" fn each(h: HWND, _: LPARAM) -> BOOL {
        let mut r = RECT::default();
        // SAFETY: plain queries; the buffer carries its length.
        unsafe {
            if !IsWindowVisible(h).as_bool() || GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 == 0 || GetWindowRect(h, &mut r).is_err() {
                return BOOL(1);
            }
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut cloaked).cast(), size_of::<u32>() as u32);
            if cloaked != 0 || !is_sign(r.right - r.left, r.bottom - r.top, GetDpiForWindow(h)) {
                return BOOL(1);
            }
        }
        let name = class_of(h);
        if SHELLS.iter().any(|s| name.starts_with(s)) && name != "Shell_TrayWnd" {
            STRANGE.with_borrow_mut(|seen| {
                if seen.len() < 12 && !seen.contains(&name) {
                    log::write(&format!("a small window of Windows is on top: {name}, {} x {}", r.right - r.left, r.bottom - r.top));
                    seen.push(name);
                }
            });
        }
        BOOL(1)
    }
    // SAFETY: `each` is `'static` and takes nothing.
    let _ = unsafe { EnumWindows(Some(each), LPARAM(0)) };
}

fn class_of(h: HWND) -> String {
    let mut name = [0u16; 64];
    // SAFETY: the buffer carries its length.
    let n = unsafe { GetClassNameW(h, &mut name) } as usize;
    String::from_utf16_lossy(&name[..n.min(name.len())])
}

fn hide(h: HWND) {
    let mut r = RECT::default();
    // SAFETY: plain calls; a window gone meanwhile fails them.
    unsafe {
        // Others may use that class on Windows 10 for something else.
        let known = !system::before_eleven() || FindWindowExW(Some(h), None, TEN.1, None).is_ok_and(|c| !c.is_invalid());
        if known && IsWindowVisible(h).as_bool() && GetWindowRect(h, &mut r).is_ok() && fits(r.right - r.left, r.bottom - r.top, GetDpiForWindow(h), sign().1) {
            let _ = ShowWindowAsync(h, SW_HIDE);
        }
    }
}

// SAFETY: called by Windows on the thread that set the hook, while it pumps.
unsafe extern "system" fn came(_: HWINEVENTHOOK, _: u32, h: HWND, object: i32, child: i32, _: u32, _: u32) {
    // SAFETY: both names are static strings.
    if object == OBJID_WINDOW.0 && child == 0 && since(Sign::Level) < AWAY_MS && unsafe { sign().0.to_string() }.is_ok_and(|c| c == class_of(h)) {
        hide(h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_small_sign_goes_never_alt_tab() {
        // As PixelPerch measured it at 125 %.
        assert!(is_sign(211, 76, 120));
        assert!(!is_sign(1920, 1080, 120) && !is_sign(0, 0, 120));
        // Windows 10's: alone, and with the song beside it.
        assert!(fits(65, 140, 96, MOST_TEN) && fits(530, 210, 144, MOST_TEN) && !fits(1920, 1080, 96, MOST_TEN));
        assert!(is_sign(800, 240, 192) && !is_sign(800, 300, 192));
    }
}
