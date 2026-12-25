//! Screens, the window in front, and the colours around the island.
//! Fullscreen detection follows PixelPerch `src/monitors.rs` and
//! `src/window/foreground.rs` (MIT).

use hdx_core::game::{self, Filling};
use hdx_core::{RectI, Rgba};
use windows::UI::ViewManagement::{UIColorType, UISettings};
use windows::Win32::Foundation::{CloseHandle, E_ACCESSDENIED, HWND, POINT, RECT, WAIT_TIMEOUT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint};
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::{QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, GetClassNameW, GetCursorPos, GetForegroundWindow, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible, IsZoomed,
    SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW, WS_CAPTION, WS_THICKFRAME,
};
use windows::core::{PCWSTR, PWSTR, w};

use crate::{News, Post, spawn};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Display {
    pub rect: RectI,
    /// 1 is 96 DPI.
    pub scale: f32,
}

fn rect(r: RECT) -> RectI {
    RectI { left: r.left, top: r.top, right: r.right, bottom: r.bottom }
}

fn describe(m: HMONITOR) -> Option<Display> {
    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let (mut x, mut y) = (96, 96);
    // SAFETY: `i` announces its size; the other pointers are to locals.
    unsafe {
        GetMonitorInfoW(m, &mut i).as_bool().then_some(())?;
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    }
    Some(Display { rect: rect(i.rcMonitor), scale: x as f32 / 96.0 })
}

/// The primary screen, or the one the pointer is on.
pub fn display(with_pointer: bool) -> Option<Display> {
    let mut p = POINT::default();
    // SAFETY: plain queries.
    let m = unsafe {
        if with_pointer && GetCursorPos(&mut p).is_ok() { MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST) } else { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) }
    };
    describe(m)
}

pub fn pointer() -> (i32, i32) {
    let mut p = POINT::default();
    // SAFETY: writes to a local.
    let _ = unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

pub(crate) fn class_of(h: HWND) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: the buffer carries its own length.
    let n = unsafe { GetClassNameW(h, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// Windows that cover the screen and are no fullscreen apps: the desktop,
/// the taskbar, Start, Task View, Alt+Tab.
const SHELL: [&str; 6] = ["Progman", "WorkerW", "Shell_TrayWnd", "Windows.UI.Core.CoreWindow", "XamlExplorerHostIslandWindow", "MultitaskingViewFrame"];

/// Whether a window at `r` with these traits covers `screen` as a game or a
/// video does. A maximised window can cover it all too when nothing holds an
/// edge, but it keeps its frame.
pub fn covers(r: RectI, screen: RectI, class: &str, zoomed: bool, framed: bool) -> bool {
    let all = r.left <= screen.left && r.top <= screen.top && r.right >= screen.right && r.bottom >= screen.bottom;
    all && !SHELL.contains(&class) && (!zoomed || !framed)
}

/// Whether a game has the screen for itself ("exclusive fullscreen"). Windows
/// shows no other window then, and trying to be seen can only disturb it.
pub fn alone() -> bool {
    // SAFETY: a plain query.
    unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN)
}

/// Whether a fullscreen app holds `screen` now.
pub fn fullscreen(screen: RectI) -> bool {
    // SAFETY: plain queries on a window that may go away; they then fail.
    unsafe {
        if alone() {
            return true;
        }
        let h = GetForegroundWindow();
        let mut r = RECT::default();
        if h.is_invalid() || !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || GetWindowRect(h, &mut r).is_err() {
            return false;
        }
        let framed = GetWindowLongW(h, GWL_STYLE) as u32 & (WS_THICKFRAME.0 | WS_CAPTION.0) != 0;
        covers(rect(r), screen, &class_of(h), IsZoomed(h).as_bool(), framed)
    }
}

/// What fills the screen in front: its process, its program where that can be
/// asked, and whether it is a game.
pub fn game_in_front(own: &[String]) -> (u32, Option<String>, bool) {
    let mut pid = 0;
    // SAFETY: plain queries on a window that may go away.
    let h = unsafe {
        let h = GetForegroundWindow();
        GetWindowThreadProcessId(h, Some(&mut pid));
        h
    };
    let program = crate::taskbar::program_of(pid);
    let listed = alone() || program.as_deref().is_some_and(windows_lists);
    let class = class_of(h);
    let game = game::is_game(Filling { program: program.as_deref(), class: &class, listed }, own);
    (pid, program, game)
}

/// Whether Windows has noted this program as a game, as its Game Bar does.
fn windows_lists(program: &str) -> bool {
    let list = || -> windows::core::Result<bool> {
        let mut all = HKEY::default();
        // SAFETY: the key is closed below; every buffer is as long as said.
        unsafe {
            RegOpenKeyExW(HKEY_CURRENT_USER, w!("System\\GameConfigStore\\Children"), None, KEY_READ, &mut all).ok()?;
            let mut found = false;
            for i in 0..2_000 {
                let mut name = [0u16; 128];
                let mut n = name.len() as u32;
                if RegEnumKeyExW(all, i, Some(PWSTR(name.as_mut_ptr())), &mut n, None, None, None, None).is_err() {
                    break;
                }
                let mut path = [0u16; 1024];
                let mut len = size_of_val(&path) as u32;
                let read = RegGetValueW(all, PCWSTR(name.as_ptr()), w!("MatchedExeFullPath"), RRF_RT_REG_SZ, None, Some(path.as_mut_ptr().cast()), Some(&mut len));
                if read.is_ok() && String::from_utf16_lossy(&path[..(len as usize / 2).saturating_sub(1).min(path.len())]).eq_ignore_ascii_case(program) {
                    found = true;
                    break;
                }
            }
            let _ = RegCloseKey(all);
            Ok(found)
        }
    };
    list().unwrap_or(false)
}

/// Whether process `pid` still runs.
pub fn runs(pid: u32) -> bool {
    // SAFETY: the handle is closed once. One that may not be opened is there.
    unsafe {
        match OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            Ok(p) => {
                let on = WaitForSingleObject(p, 0) == WAIT_TIMEOUT;
                let _ = CloseHandle(p);
                on
            }
            Err(e) => e.code() == E_ACCESSDENIED,
        }
    }
}

/// Windows' accent colour.
pub fn accent() -> Option<Rgba> {
    let c = UISettings::new().ok()?.GetColorValue(UIColorType::Accent).ok()?;
    Some(Rgba(c.R, c.G, c.B, 255))
}

/// Reads the desktop picture's colour on another thread.
pub fn find_wallpaper_color(post: Post) {
    spawn("wallpaper", move || {
        let mut buf = [0u16; 520];
        // SAFETY: the buffer is as long as announced.
        let r = unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, buf.len() as u32, Some(buf.as_mut_ptr().cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
        let n = buf.iter().position(|c| *c == 0).unwrap_or(0);
        let color = (r.is_ok() && n > 0)
            .then(|| std::fs::read(String::from_utf16_lossy(&buf[..n])).ok())
            .flatten()
            .and_then(|b| crate::pictures::decode(&b, 64).ok())
            .and_then(|p| hdx_core::color::accent_from_pixels(&p.bgra));
        post.send(News::Wallpaper(color));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_process_runs_until_it_has_ended() {
        assert!(runs(std::process::id()));
        assert!(!runs(u32::MAX - 3));
    }

    #[test]
    fn games_and_videos_are_fullscreen_and_the_shell_is_not() {
        let s = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };
        let over = RectI { left: -8, top: -8, right: 1928, bottom: 1088 };
        assert!(covers(s, s, "UnrealWindow", false, false));
        assert!(covers(s, s, "Chrome_WidgetWin_1", true, false), "a browser's F11 from maximised");
        assert!(!covers(over, s, "Notepad", true, true), "maximised without a taskbar");
        assert!(!covers(s, s, "Progman", false, false));
        assert!(!covers(RectI { bottom: 1040, ..s }, s, "UnrealWindow", false, false));
    }
}
