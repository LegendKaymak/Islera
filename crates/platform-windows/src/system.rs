//! Time, power, language, start-up, folders and this process itself.
//! The "Run" entry is handled as in PixelPerch `src/autostart.rs` (MIT).

use std::path::{Path, PathBuf};

use hdx_core::calendar::{Date, Moment};
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, FILETIME, GetLastError, HANDLE, LPARAM, WAIT_ABANDONED, WAIT_OBJECT_0, WPARAM};
use windows::Win32::Globalization::GetUserDefaultLocaleName;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::ProcessStatus::{EmptyWorkingSet, GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegCloseKey, RegDeleteValueW, RegGetValueW,
    RegOpenKeyExW, RegSetValueExW,
};
use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTimeAsFileTime, GetTickCount64};
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, ReleaseMutex, WaitForSingleObject};
use windows::Win32::System::WinRT::{CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, FindWindowW, GetWindowThreadProcessId, PostMessageW, SPI_GETCLIENTAREAANIMATION, SW_SHOWNORMAL, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    SystemParametersInfoW, WM_ENDSESSION,
};
use windows::core::{BOOL, HSTRING, PCWSTR, Result, w};

/// Milliseconds on a clock that never goes back.
pub fn now() -> u64 {
    // SAFETY: no arguments, can't fail.
    unsafe { GetTickCount64() }
}

pub fn local_time() -> Moment {
    // SAFETY: no arguments, can't fail.
    let t = unsafe { GetLocalTime() };
    Moment { date: Date::new(i32::from(t.wYear), u32::from(t.wMonth), u32::from(t.wDay)), hour: t.wHour.into(), minute: t.wMinute.into(), second: t.wSecond.into() }
}

/// Seconds since 1970.
pub fn unix_time() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// (percent, plugged in); `None` on a PC without a battery.
pub fn battery() -> Option<(u8, bool)> {
    const NO_BATTERY: u8 = 128;
    const UNKNOWN: u8 = 255;
    let mut s = SYSTEM_POWER_STATUS::default();
    // SAFETY: `s` is a valid place to write to.
    unsafe { GetSystemPowerStatus(&mut s) }.ok()?;
    (s.BatteryFlag != UNKNOWN && s.BatteryFlag & NO_BATTERY == 0 && s.BatteryLifePercent <= 100).then_some((s.BatteryLifePercent, s.ACLineStatus == 1))
}

/// Windows' language for this user, such as "tr-TR".
pub fn locale() -> String {
    let mut buf = [0u16; 85];
    // SAFETY: the buffer carries its own length.
    let n = unsafe { GetUserDefaultLocaleName(&mut buf) };
    String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize])
}

/// Windows' own switch for animations.
pub fn animations_on() -> bool {
    let mut on = BOOL(1);
    // SAFETY: this query writes one BOOL.
    let r = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&mut on as *mut BOOL).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    r.is_err() || on.as_bool()
}

fn dword(root: HKEY, key: PCWSTR, value: PCWSTR) -> Option<u32> {
    let mut v = 0u32;
    let mut len = size_of::<u32>() as u32;
    // SAFETY: `v` has room for the `len` bytes announced.
    let r = unsafe { RegGetValueW(root, key, value, RRF_RT_REG_DWORD, None, Some((&mut v as *mut u32).cast()), Some(&mut len)) };
    r.is_ok().then_some(v)
}

fn text(root: HKEY, key: PCWSTR, value: PCWSTR) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut len = size_of_val(&buf) as u32;
    // SAFETY: `buf` has room for the `len` bytes announced.
    let r = unsafe { RegGetValueW(root, key, value, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) };
    r.is_ok().then(|| String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]))
}

/// Windows' "Transparency effects" switch. When it is off, Windows paints
/// every blur as a flat colour.
pub fn transparency_on() -> bool {
    dword(HKEY_CURRENT_USER, w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), w!("EnableTransparency")) != Some(0)
}

/// Windows' build number, for the log.
pub fn windows_build() -> String {
    static BUILD: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    BUILD.get_or_init(|| text(HKEY_LOCAL_MACHINE, w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"), w!("CurrentBuildNumber")).unwrap_or_else(|| "?".into())).clone()
}

/// Windows 10, and the servers with its desktop: 11 begins with 22000.
pub fn before_eleven() -> bool {
    static BEFORE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *BEFORE.get_or_init(|| windows_build().parse::<u32>().is_ok_and(|b| b < 22000))
}

/// Whether the desktop behind a window can be blurred without everything that
/// moves in front of it going slow. On Windows 10 it can't: there the whole
/// of it is blurred anew for every picture, and it takes a way in that isn't
/// documented.
pub fn blurs() -> bool {
    !before_eleven() && transparency_on()
}

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const RUN_NAME: PCWSTR = w!("Islera");
/// The entry from before the name changed; it goes.
const OLD_RUN_NAME: PCWSTR = w!("HyperDeskX");

/// Opened from inside a zip, the program lies in a temporary folder that is
/// emptied sooner or later. What starts with Windows then is a copy beside the
/// settings.
fn lasting(exe: PathBuf) -> PathBuf {
    let kept = place_of(&exe);
    if kept == exe {
        return exe;
    }
    // The copy may be the one that runs; then it stays as it is.
    match std::fs::create_dir_all(data_dir()).and_then(|()| std::fs::copy(&exe, &kept)) {
        Ok(_) => kept,
        Err(_) if kept.exists() => kept,
        Err(e) => {
            crate::log::write(&format!("no lasting copy: {e}"));
            exe
        }
    }
}

fn place_of(exe: &Path) -> PathBuf {
    if is_within(exe, &std::env::temp_dir()) { data_dir().join("islera.exe") } else { exe.to_path_buf() }
}

/// Where the program lies for good: a newer version goes there.
pub fn program_to_keep() -> PathBuf {
    std::env::current_exe().map(|e| place_of(&e)).unwrap_or_default()
}

fn is_within(file: &std::path::Path, folder: &std::path::Path) -> bool {
    let plain = |p: &std::path::Path| p.to_string_lossy().trim_start_matches(r"\\?\").trim_end_matches('\\').to_lowercase() + "\\";
    let folder = plain(folder);
    folder.len() > 3 && plain(file).starts_with(&folder)
}

/// Adds or removes the per-user "Run" entry; writes only when it differs, so
/// a moved exe is found again.
pub fn start_with_windows(on: bool) -> Result<()> {
    let want = if on { std::env::current_exe().ok().map(|p| format!("\"{}\"", lasting(p).display())) } else { None };
    if text(HKEY_CURRENT_USER, RUN, RUN_NAME) == want && text(HKEY_CURRENT_USER, RUN, OLD_RUN_NAME).is_none() {
        return Ok(());
    }
    // SAFETY: the key is opened, used and closed here; the value's bytes are
    // NUL-terminated UTF-16 as REG_SZ asks.
    unsafe {
        let mut key = HKEY::default();
        RegOpenKeyExW(HKEY_CURRENT_USER, RUN, None, KEY_SET_VALUE | KEY_QUERY_VALUE, &mut key).ok()?;
        let _ = RegDeleteValueW(key, OLD_RUN_NAME);
        let r = match &want {
            Some(cmd) => {
                let bytes: Vec<u8> = cmd.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
                RegSetValueExW(key, RUN_NAME, None, REG_SZ, Some(&bytes)).ok()
            }
            None => RegDeleteValueW(key, RUN_NAME).ok(),
        };
        let _ = RegCloseKey(key);
        r
    }
}

/// Where settings live: beside the exe when `portable.txt` is there, else in
/// the user's local app data.
pub fn data_dir() -> PathBuf {
    let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf));
    if let Some(dir) = beside.filter(|d| d.join("portable.txt").exists()) {
        return dir.join("data");
    }
    let local = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    let dir = local.join("Islera");
    // Settings from before the name changed come along once.
    let old = local.join("HyperDeskX");
    if !dir.exists() && old.is_dir() && std::fs::rename(&old, &dir).is_err() {
        return old;
    }
    dir
}

/// Shows a folder in Explorer.
pub fn open_folder(dir: &Path) {
    // SAFETY: NUL-terminated strings that outlive the call.
    unsafe {
        ShellExecuteW(None, w!("explore"), &HSTRING::from(dir.as_os_str()), None, None, SW_SHOWNORMAL);
    }
}

/// Keeps other copies from starting for as long as it lives.
pub struct OnlyOne(HANDLE);

impl Drop for OnlyOne {
    fn drop(&mut self) {
        // SAFETY: our own handle, let go of once, by the thread that took it.
        unsafe {
            let _ = ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}

/// How this copy of the program stands next to others.
pub enum Copies {
    /// No other runs, or one that did has made room (`true`).
    Alone(OnlyOne, bool),
    /// This very program runs already; it was asked to show itself.
    Running,
    /// Another version runs and doesn't go.
    InTheWay,
}

/// Looks for another copy. One from another file is another version, mostly an
/// older one: whoever starts this one wants to see this one, so the other
/// ends as it does with the session, and gives everything back first. So does
/// the one with the process `before`, wherever it lies: it was told to.
pub fn only_one(settings: bool, before: Option<u32>) -> Result<Copies> {
    /// Windows' taskbar takes a moment to come back.
    const PATIENCE_MS: u32 = 12_000;
    // SAFETY: plain calls; the mutex lives until the process ends.
    unsafe {
        let m = CreateMutexW(None, true, w!("Local\\Islera.SingleInstance"))?;
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return Ok(Copies::Alone(OnlyOne(m), false));
        }
        // It is ours once the other process has ended.
        let free = |ms: u32| matches!(WaitForSingleObject(m, ms), WAIT_OBJECT_0 | WAIT_ABANDONED);
        let Ok(h) = FindWindowW(crate::window::ISLAND_CLASS, None) else {
            // On its way out, or not quite there yet.
            return Ok(if free(3_000) { Copies::Alone(OnlyOne(m), before.is_some()) } else { Copies::Running });
        };
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let own = std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        if before == Some(pid) || crate::taskbar::program_of(pid).is_some_and(|p| is_another(&p, &own)) {
            let asked = PostMessageW(Some(h), WM_ENDSESSION, WPARAM(1), LPARAM(0)).is_ok();
            return Ok(if asked && free(PATIENCE_MS) { Copies::Alone(OnlyOne(m), true) } else { Copies::InTheWay });
        }
        // The user started this copy, so it may pass the front on.
        let _ = AllowSetForegroundWindow(pid);
        let _ = PostMessageW(Some(h), crate::window::WM_APP_SHOW, WPARAM(settings.into()), LPARAM(0));
        Ok(Copies::Running)
    }
}

/// Whether the program at `path` is another file than ours.
fn is_another(path: &str, own: &str) -> bool {
    let plain = |p: &str| p.trim_start_matches(r"\\?\").to_lowercase();
    !path.is_empty() && !own.is_empty() && plain(path) != plain(own)
}

/// What the compositor needs on the main thread, for as long as there are
/// windows.
pub struct MainThread(#[allow(dead_code)] windows::System::DispatcherQueueController);

pub fn main_thread() -> Result<MainThread> {
    // SAFETY: called once, before any window or COM object exists.
    unsafe {
        // The manifest says so too; this is for builds without it.
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        // For files dragged onto the island and out of it.
        let _ = windows::Win32::System::Ole::OleInitialize(None);
        let how = DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA };
        Ok(MainThread(CreateDispatcherQueueController(how)?))
    }
}

/// How long Explorer has run: since signing in, as a rule.
pub fn signed_in_ms() -> Option<u64> {
    let mut pid = 0;
    // SAFETY: plain queries; the handle is closed here.
    unsafe {
        GetWindowThreadProcessId(crate::taskbar::main_tray()?, Some(&mut pid));
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut began, mut a, mut b, mut c): (FILETIME, FILETIME, FILETIME, FILETIME) = Default::default();
        let known = GetProcessTimes(p, &mut began, &mut a, &mut b, &mut c);
        let _ = CloseHandle(p);
        known.ok()?;
        let of = |f: FILETIME| u64::from(f.dwHighDateTime) << 32 | u64::from(f.dwLowDateTime);
        Some(of(GetSystemTimeAsFileTime()).saturating_sub(of(began)) / 10_000)
    }
}

/// What this program uses: bytes of memory held now, those of them that are
/// nobody else's too, and processor milliseconds since it started.
#[derive(Clone, Copy, Debug, Default)]
pub struct Usage {
    pub memory: u64,
    /// What of it nobody else holds: the figure Windows' Task Manager shows.
    pub shown: u64,
    pub own: u64,
    pub cpu: u64,
}

pub fn own_usage() -> Usage {
    let ms = |f: FILETIME| ((u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime)) / 10_000;
    // SAFETY: every pointer is to a local of the size announced; the
    // pseudo-handle needs no closing.
    unsafe {
        let me = GetCurrentProcess();
        let mut m = PROCESS_MEMORY_COUNTERS { cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32, ..Default::default() };
        let _ = GetProcessMemoryInfo(me, &mut m, m.cb);
        let (mut a, mut b, mut kernel, mut user) = Default::default();
        let _ = GetProcessTimes(me, &mut a, &mut b, &mut kernel, &mut user);
        // Windows 10 doesn't know this one.
        let mut x = PROCESS_MEMORY_COUNTERS_EX2 { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32, ..Default::default() };
        let shown = if GetProcessMemoryInfo(me, (&raw mut x).cast(), x.cb).is_ok() { x.PrivateWorkingSetSize } else { m.WorkingSetSize };
        Usage { memory: m.WorkingSetSize as u64, shown: shown as u64, own: m.PagefileUsage as u64, cpu: ms(kernel) + ms(user) }
    }
}

/// Lets Windows have what lies in memory and isn't being used. What is needed
/// comes back by itself when it is touched: a few megabytes of the many a
/// graphics driver fills once and never looks at again.
pub fn let_go_of_memory() {
    // SAFETY: our own process.
    let _ = unsafe { EmptyWorkingSet(GetCurrentProcess()) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_opened_from_a_zip_is_known() {
        let temp = std::path::Path::new(r"C:\Users\a\AppData\Local\Temp\");
        assert!(is_within(std::path::Path::new(r"C:\Users\A\AppData\Local\Temp\Temp1_Islera.zip\Islera\islera.exe"), temp));
        assert!(!is_within(std::path::Path::new(r"C:\Users\a\AppData\Local\Temporary\islera.exe"), temp));
        assert!(!is_within(std::path::Path::new(r"C:\Users\a\Downloads\islera.exe"), temp));
    }

    #[test]
    fn a_copy_in_another_folder_is_another_version() {
        let own = r"C:\Users\a\Downloads\Islera-2.4.0\islera.exe";
        assert!(is_another(r"C:\Users\a\Downloads\Islera-2.0.1\islera.exe", own));
        assert!(!is_another(r"c:\users\A\downloads\islera-2.4.0\ISLERA.EXE", own));
        assert!(!is_another(&format!(r"\\?\{own}"), own));
        assert!(!is_another("", own) && !is_another(own, ""), "unknown is no reason to end anything");
    }
}
