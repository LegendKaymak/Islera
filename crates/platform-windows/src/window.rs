//! Windows, and what happens to them as a plain list of events.
//!
//! The window procedure only notes what came in; the program takes the notes
//! once Windows' call is over. Menus, dialogs and COM calls pump messages of
//! their own, and nothing of ours is ever entered twice that way.
//!
//! The island is two windows. The one that is seen has the size of the
//! largest state, never moves while the island grows, and lets every click
//! through. The one that is felt is all but invisible, has exactly the
//! body's size, and takes the pointer. So nothing flickers, and clicks next
//! to the island reach what lies there.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::sync::OnceLock;

use hdx_core::{RectI, Rgba};
use windows::Win32::Foundation::{COLORREF, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CAPTION_COLOR, DWMWA_EXCLUDED_FROM_PEEK, DWMWA_USE_HOSTBACKDROPBRUSH, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWINDOWATTRIBUTE, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{BLACK_BRUSH, ClientToScreen, GetStockObject, HBRUSH, ScreenToClient};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{POWERBROADCAST_SETTING, RegisterPowerSettingNotification};
use windows::Win32::System::RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification};
use windows::Win32::System::SystemServices::{GUID_CONSOLE_DISPLAY_STATE, GUID_VIDEO_CURRENT_MONITOR_BRIGHTNESS};
use windows::Win32::System::Threading::{CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateWaitableTimerExW, SetWaitableTimer, TIMER_ALL_ACCESS};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_WIN, RegisterHotKey, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    UnregisterHotKey, VIRTUAL_KEY, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F13, VK_F14, VK_F15, VK_F16, VK_F17, VK_F18, VK_F19, VK_F20, VK_F21,
    VK_F22, VK_F23, VK_F24, VK_HOME, VK_LEFT, VK_MENU, VK_NUMLOCK, VK_RETURN, VK_RIGHT, VK_SCROLL, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP, VK_VOLUME_DOWN, VK_VOLUME_MUTE, VK_VOLUME_UP,
};
use windows::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT, RIDEV_INPUTSINK, RIDEV_REMOVE, RIM_TYPEKEYBOARD, RegisterRawInputDevices,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PCWSTR, Result, w};

use crate::Handle;

pub const ISLAND_CLASS: PCWSTR = w!("Islera.Island");
const FELT_CLASS: PCWSTR = w!("Islera.Pointer");
const SETTINGS_CLASS: PCWSTR = w!("Islera.Settings");
const DOCK_CLASS: PCWSTR = w!("Islera.Dock");
const DOCK_FELT_CLASS: PCWSTR = w!("Islera.DockPointer");
const PANEL_CLASS: PCWSTR = w!("Islera.Panel");
const PANEL_FELT_CLASS: PCWSTR = w!("Islera.PanelPointer");
const START_CLASS: PCWSTR = w!("Islera.Start");
const START_FELT_CLASS: PCWSTR = w!("Islera.StartPointer");
const MENU_CLASS: PCWSTR = w!("Islera.Menu");
const MENU_FELT_CLASS: PCWSTR = w!("Islera.MenuPointer");

/// News have come from another thread.
pub const WM_APP_WAKE: u32 = WM_APP + 1;
/// Another copy was started; wparam 1 asks for the settings.
pub const WM_APP_SHOW: u32 = WM_APP + 2;
pub(crate) const WM_APP_TRAY: u32 = WM_APP + 3;
/// The shell asks the dock to check its reserved strip.
pub(crate) const WM_APP_APPBAR: u32 = WM_APP + 4;
/// A window that flashes, as the shell is told of it.
const FLASHES: u32 = HSHELL_REDRAW | HSHELL_HIGHBIT;
const HOTKEY: i32 = 1;
const STRIP_KEY: i32 = 2;
const MIC_KEY: i32 = 3;
/// What `winkey` hands on instead of the keys the dock takes from Windows, and
/// what is held with them; in the order of `winkey::Opens`.
const DOCK_KEYS: [(i32, HOT_KEY_MODIFIERS, DockKey); 5] =
    [(7, MOD_WIN, DockKey::Start), (8, MOD_CONTROL, DockKey::Start), (9, MOD_WIN, DockKey::Search), (10, MOD_WIN, DockKey::Notices), (11, MOD_WIN, DockKey::Quick)];
/// Keys no keyboard has any more, for these. Windows and drivers hold some of
/// them, not the same ones everywhere.
const SPARE: [VIRTUAL_KEY; 12] = [VK_F24, VK_F20, VK_F19, VK_F18, VK_F17, VK_F16, VK_F15, VK_F14, VK_F13, VK_F23, VK_F22, VK_F21];
/// Louder, quieter, mute.
const VOLUME_KEYS: [(i32, VIRTUAL_KEY, VolumeKey); 3] = [(4, VK_VOLUME_UP, VolumeKey::Up), (5, VK_VOLUME_DOWN, VolumeKey::Down), (6, VK_VOLUME_MUTE, VolumeKey::Mute)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Escape,
    Left,
    Right,
    Up,
    Down,
    Tab,
    BackTab,
    Enter,
    Space,
    Backspace,
    Delete,
    Home,
    End,
    /// Ctrl+A, Ctrl+V, Ctrl+C.
    SelectAll,
    Paste,
    Copy,
}

/// What the dock opens with a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockKey {
    Start,
    Search,
    Quick,
    Notices,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VolumeKey {
    Up,
    Down,
    Mute,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// In screen pixels, where it was at that moment: the window may have
    /// moved by the time it is looked at.
    Move(i32, i32),
    Leave,
    Press(i32, i32),
    Release(i32, i32),
    Context(i32, i32),
    /// The middle button, let go there.
    Middle(i32, i32),
    BarChanged,
    /// The pointer was taken away while its button was down.
    Cancel,
    Wheel(bool),
    Key(Key),
    /// A letter that was typed.
    Char(char),
    /// Something was copied somewhere.
    Copied,
    /// The window lost the keyboard.
    Deactivated,
    Close,
    Hotkey,
    /// Ctrl+Alt+F: the strip over games.
    StripKey,
    /// Ctrl+Alt+M: the microphone is to be switched.
    MicKey,
    /// The Windows key, or one with it that the dock has something for.
    Dock(DockKey),
    /// The keyboard's own keys for the volume, while they are ours.
    Volume(VolumeKey),
    TrayClick,
    TrayMenu,
    /// The taskbar came back after Explorer restarted.
    TaskbarCreated,
    /// Another window came to the front, or one was put away.
    Front,
    /// A program's window came or went.
    Windows,
    /// A window calls for attention: on Windows' taskbar it would flash.
    Calls(u64),
    /// The window in front changed its place or its size; while it is dragged,
    /// again and again.
    Moved,
    /// Screens, their resolution or scale changed.
    Displays,
    /// Colours, wallpaper or other settings of Windows changed.
    Settings,
    Power,
    /// The screen's, in percent.
    Brightness(u8),
    /// Caps, Num or Scroll Lock (0 to 2) went on or off.
    Lock(u8, bool),
    /// The screen went on or off.
    Screen(bool),
    /// The session was locked, or unlocked.
    Locked(bool),
    /// A drive came or went.
    Drive(char, bool),
    Resumed,
    /// Another copy was started.
    Show(bool),
    /// Windows ends the session.
    End,
}

thread_local! {
    static EVENTS: RefCell<VecDeque<(Handle, Event)>> = const { RefCell::new(VecDeque::new()) };
    static HALF: Cell<u16> = const { Cell::new(0) };
    static TRACKED: Cell<isize> = const { Cell::new(0) };
    static HELD: Cell<bool> = const { Cell::new(false) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
    static HAND: Cell<bool> = const { Cell::new(false) };
    /// Which window the wheel was turned over last, and how far since the last
    /// notch.
    static WHEEL: Cell<(isize, i32)> = const { Cell::new((0, 0)) };
    /// The second click of a double one on the icon next to the clock.
    static TWICE: Cell<bool> = const { Cell::new(false) };
    static TO: Cell<isize> = const { Cell::new(0) };
    static HOOKS: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
    static LOCATION: Cell<(isize, u32)> = const { Cell::new((0, 0)) };
}

fn note(h: Handle, e: Event) {
    EVENTS.with_borrow_mut(|q| {
        // Of these only the last counts.
        if matches!(
            e,
            Event::Move(..)
                | Event::Front
                | Event::Moved
                | Event::Displays
                | Event::Settings
                | Event::Power
                | Event::Brightness(_)
                | Event::Screen(_)
                | Event::Locked(_)
                | Event::Copied
        ) {
            q.retain(|(w, old)| *w != h || std::mem::discriminant(old) != std::mem::discriminant(&e));
        }
        q.push_back((h, e));
    });
}

/// A letter comes as one or two halves.
fn letter(h: Handle, unit: u16) {
    if (0xD800..0xDC00).contains(&unit) {
        return HALF.set(unit);
    }
    let first = HALF.replace(0);
    let units = [first, unit];
    let whole = if first != 0 { &units[..] } else { &units[1..] };
    for c in char::decode_utf16(whole.iter().copied()).flatten().filter(|c| !c.is_control()) {
        note(h, Event::Char(c));
    }
}

/// A turn of the wheel by `by` more: the notches it makes, and what is left of
/// one. A mouse sends whole ones; a touchpad sends many small parts.
fn notches(rest: i32, by: i32) -> (i32, i32) {
    let all = if rest.signum() * by.signum() < 0 { by } else { rest + by };
    (all / WHEEL_DELTA as i32, all % WHEEL_DELTA as i32)
}

/// The next thing that happened.
pub fn next_event() -> Option<(Handle, Event)> {
    EVENTS.with_borrow_mut(VecDeque::pop_front)
}

/// The pointer over our windows is a hand from now on, or an arrow.
pub fn set_hand(on: bool) {
    if HAND.replace(on) != on {
        show_cursor();
    }
}

fn show_cursor() {
    // SAFETY: system cursors need no freeing.
    unsafe {
        if let Ok(c) = LoadCursorW(None, if HAND.get() { IDC_HAND } else { IDC_ARROW }) {
            SetCursor(Some(c));
        }
    }
}

/// The place in a pointer message, on the screen.
fn point(h: HWND, l: LPARAM) -> (i32, i32) {
    let mut p = POINT { x: i32::from(l.0 as i16), y: i32::from((l.0 >> 16) as i16) };
    // SAFETY: our own window; `p` is a local.
    let _ = unsafe { ClientToScreen(h, &mut p) };
    (p.x, p.y)
}

/// A place on the screen as seen from a window's inside.
pub fn inside(h: Handle, x: i32, y: i32) -> (i32, i32) {
    let mut p = POINT { x, y };
    // SAFETY: our own window; `p` is a local.
    let _ = unsafe { ScreenToClient(h.hwnd(), &mut p) };
    (p.x, p.y)
}

// SAFETY: called by Windows on the thread of the window, with the arguments
// each message documents. It touches no memory but its thread's notes.
unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let h = Handle::from(hwnd);
    let done = LRESULT(0);
    // SAFETY: plain calls on our own window.
    unsafe {
        match msg {
            WM_MOUSEMOVE => {
                if TRACKED.get() != h.0 {
                    TRACKED.set(h.0);
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    let _ = TrackMouseEvent(&mut t);
                }
                let (x, y) = point(hwnd, lp);
                note(h, Event::Move(x, y));
            }
            WM_MOUSELEAVE => {
                TRACKED.set(0);
                note(h, Event::Leave);
            }
            WM_APP_APPBAR if wp.0 as u32 == windows::Win32::UI::Shell::ABN_POSCHANGED => note(h, Event::BarChanged),
            WM_RBUTTONUP => {
                let (x, y) = point(hwnd, lp);
                note(h, Event::Context(x, y));
            }
            WM_MBUTTONUP => {
                let (x, y) = point(hwnd, lp);
                note(h, Event::Middle(x, y));
            }
            WM_LBUTTONDOWN => {
                SetCapture(hwnd);
                HELD.set(true);
                let (x, y) = point(hwnd, lp);
                note(h, Event::Press(x, y));
            }
            WM_LBUTTONUP => {
                HELD.set(false);
                let _ = ReleaseCapture();
                let (x, y) = point(hwnd, lp);
                note(h, Event::Release(x, y));
            }
            WM_CAPTURECHANGED => {
                if HELD.replace(false) {
                    note(h, Event::Cancel);
                }
            }
            WM_MOUSEWHEEL => {
                let (over, rest) = WHEEL.get();
                let (n, rest) = notches(if over == h.0 { rest } else { 0 }, i32::from((wp.0 >> 16) as i16));
                WHEEL.set((h.0, rest));
                for _ in 0..n.unsigned_abs().min(8) {
                    note(h, Event::Wheel(n > 0));
                }
            }
            WM_KEYDOWN => {
                let key = match wp.0 as u16 {
                    k if k == VK_ESCAPE.0 => Key::Escape,
                    k if k == VK_LEFT.0 => Key::Left,
                    k if k == VK_RIGHT.0 => Key::Right,
                    k if k == VK_UP.0 => Key::Up,
                    k if k == VK_DOWN.0 => Key::Down,
                    k if k == VK_RETURN.0 => Key::Enter,
                    k if k == VK_SPACE.0 => Key::Space,
                    k if k == VK_TAB.0 && GetKeyState(i32::from(VK_SHIFT.0)) < 0 => Key::BackTab,
                    k if k == VK_TAB.0 => Key::Tab,
                    k if k == VK_BACK.0 => Key::Backspace,
                    k if k == VK_DELETE.0 => Key::Delete,
                    k if k == VK_HOME.0 => Key::Home,
                    k if k == VK_END.0 => Key::End,
                    // AltGr is Ctrl+Alt: AltGr+Q is @ on a Turkish keyboard.
                    k if GetKeyState(i32::from(VK_CONTROL.0)) < 0 && GetKeyState(i32::from(VK_MENU.0)) >= 0 => match k {
                        0x41 => Key::SelectAll,
                        0x56 => Key::Paste,
                        0x43 => Key::Copy,
                        _ => return DefWindowProcW(hwnd, msg, wp, lp),
                    },
                    _ => return DefWindowProcW(hwnd, msg, wp, lp),
                };
                note(h, Event::Key(key));
            }
            WM_CHAR => letter(h, wp.0 as u16),
            WM_CLIPBOARDUPDATE => note(h, Event::Copied),
            WM_ACTIVATE if wp.0 as u32 & 0xFFFF == WA_INACTIVE => note(h, Event::Deactivated),
            WM_MOUSEACTIVATE if GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_NOACTIVATE.0 != 0 => return LRESULT(MA_NOACTIVATE as isize),
            WM_SETCURSOR if lp.0 as u32 & 0xFFFF == HTCLIENT => {
                show_cursor();
                return LRESULT(1);
            }
            WM_CLOSE => note(h, Event::Close),
            WM_HOTKEY => note(
                h,
                match wp.0 as i32 {
                    STRIP_KEY => Event::StripKey,
                    MIC_KEY => Event::MicKey,
                    k if let Some(d) = DOCK_KEYS.iter().find(|d| d.0 == k) => Event::Dock(d.2),
                    k if VOLUME_KEYS.iter().any(|v| v.0 == k) => Event::Volume(VOLUME_KEYS[(k - VOLUME_KEYS[0].0) as usize].2),
                    _ => Event::Hotkey,
                },
            ),
            WM_DISPLAYCHANGE => note(h, Event::Displays),
            WM_DPICHANGED => {
                // Only the settings window takes the place Windows suggests;
                // the island works out its own.
                if GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0
                    && let Some(r) = (lp.0 as *const RECT).as_ref()
                {
                    let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                }
                note(h, Event::Displays);
            }
            WM_SETTINGCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED => {
                note(h, Event::Settings);
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
            WM_POWERBROADCAST if wp.0 as u32 == PBT_POWERSETTINGCHANGE => {
                // Windows passes a valid pointer for the time of the call.
                if let Some(p) = (lp.0 as *const POWERBROADCAST_SETTING).as_ref()
                    && p.DataLength >= 4
                {
                    // The data is a number of four bytes, the lowest first.
                    let value = *p.Data.as_ptr();
                    if p.PowerSetting == GUID_VIDEO_CURRENT_MONITOR_BRIGHTNESS {
                        note(h, Event::Brightness(value.min(100)));
                    } else if p.PowerSetting == GUID_CONSOLE_DISPLAY_STATE {
                        // 0 off, 1 on, 2 dimmed: dimmed is still seen.
                        note(h, Event::Screen(value != 0));
                    }
                }
                return LRESULT(1);
            }
            WM_DEVICECHANGE if matches!(wp.0 as u32, DBT_DEVICEARRIVAL | DBT_DEVICEREMOVECOMPLETE) => {
                // As above; the first fields say what the rest is.
                if let Some(head) = (lp.0 as *const DEV_BROADCAST_HDR).as_ref()
                    && head.dbch_devicetype == DBT_DEVTYP_VOLUME
                {
                    let v = &*(lp.0 as *const DEV_BROADCAST_VOLUME);
                    if v.dbcv_flags.0 & DBTF_NET.0 == 0 && v.dbcv_unitmask != 0 {
                        let letter = (b'A' + v.dbcv_unitmask.trailing_zeros().min(25) as u8) as char;
                        note(h, Event::Drive(letter, wp.0 as u32 == DBT_DEVICEARRIVAL));
                    }
                }
                return LRESULT(1);
            }
            WM_WTSSESSION_CHANGE if matches!(wp.0 as u32, WTS_SESSION_LOCK | WTS_SESSION_UNLOCK) => {
                note(h, Event::Locked(wp.0 as u32 == WTS_SESSION_LOCK));
            }
            WM_INPUT => {
                if let Some(e) = lock_key(lp) {
                    note(h, e);
                }
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
            WM_POWERBROADCAST => {
                note(h, if wp.0 as u32 == PBT_APMRESUMEAUTOMATIC { Event::Resumed } else { Event::Power });
                return LRESULT(1);
            }
            WM_ENDSESSION if wp.0 != 0 => note(h, Event::End),
            WM_APP_SHOW => note(h, Event::Show(wp.0 != 0)),
            WM_APP_TRAY => match lp.0 as u32 & 0xFFFF {
                WM_LBUTTONDBLCLK => TWICE.set(true),
                // Opened with the first click, it isn't closed by the second.
                WM_LBUTTONUP if TWICE.replace(false) => {}
                WM_LBUTTONUP => note(h, Event::TrayClick),
                WM_RBUTTONUP => note(h, Event::TrayMenu),
                _ => {}
            },
            WM_APP_WAKE => {}
            m if m != 0 && m == TASKBAR_CREATED.get() => note(h, Event::TaskbarCreated),
            m if m == shell_hook() => match wp.0 as u32 {
                HSHELL_WINDOWCREATED | HSHELL_WINDOWDESTROYED => note(h, Event::Windows),
                FLASHES => note(h, Event::Calls(lp.0 as u64)),
                _ => {}
            },
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
    done
}

/// What is told of windows on the taskbar comes in this message, from Windows
/// and from programs.
pub(crate) fn shell_hook() -> u32 {
    static ID: OnceLock<u32> = OnceLock::new();
    // SAFETY: a static name.
    *ID.get_or_init(|| unsafe { RegisterWindowMessageW(w!("SHELLHOOK")) })
}

fn register(class: PCWSTR, background: HBRUSH) -> Result<()> {
    // SAFETY: the class name is a static string; the procedure is `'static`.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        TASKBAR_CREATED.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        let c = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(procedure),
            hInstance: instance.into(),
            // Icon 1 of the exe's resources.
            hIcon: LoadIconW(Some(instance.into()), PCWSTR(1 as _)).unwrap_or_default(),
            hbrBackground: background,
            lpszClassName: class,
            ..Default::default()
        };
        // Registering twice fails and does no harm.
        RegisterClassExW(&c);
    }
    Ok(())
}

fn create(class: PCWSTR, title: &str, ex: WINDOW_EX_STYLE, style: WINDOW_STYLE, r: RectI) -> Result<HWND> {
    // SAFETY: the class is registered and the strings outlive the call.
    unsafe { CreateWindowExW(ex, class, &HSTRING::from(title), style, r.left, r.top, r.width(), r.height(), None, None, Some(GetModuleHandleW(None)?.into()), None) }
}

fn attribute<T>(h: HWND, which: DWMWINDOWATTRIBUTE, v: &T) {
    // SAFETY: pointer and size are those of `v`.
    let _ = unsafe { DwmSetWindowAttribute(h, which, (v as *const T).cast(), size_of::<T>() as u32) };
}

/// The two windows of one island.
pub struct IslandWindows {
    pub seen: Handle,
    pub felt: Handle,
    shown: bool,
    places: (RectI, RectI),
}

impl IslandWindows {
    pub fn new() -> Result<Self> {
        Self::of(ISLAND_CLASS, FELT_CLASS)
    }

    /// The dock's pair: the same kind of windows under their own names. They
    /// are told of the windows that come, go and call.
    pub fn dock() -> Result<Self> {
        let w = Self::of(DOCK_CLASS, DOCK_FELT_CLASS)?;
        // SAFETY: our own window, which gives it back before it goes.
        unsafe {
            if !RegisterShellHookWindow(w.felt.hwnd()).as_bool() {
                crate::log::write("Windows doesn't tell of windows that come and go");
            }
        }
        Ok(w)
    }

    /// The Start menu's pair.
    pub fn start() -> Result<Self> {
        Self::of(START_CLASS, START_FELT_CLASS)
    }

    /// The pair of the panels over the end of the dock.
    pub fn panel() -> Result<Self> {
        Self::of(PANEL_CLASS, PANEL_FELT_CLASS)
    }

    /// The pair of the right button's menu.
    pub fn menu() -> Result<Self> {
        Self::of(MENU_CLASS, MENU_FELT_CLASS)
    }

    fn of(seen_class: PCWSTR, felt_class: PCWSTR) -> Result<Self> {
        register(seen_class, HBRUSH::default())?;
        // SAFETY: a stock brush needs no freeing.
        register(felt_class, HBRUSH(unsafe { GetStockObject(BLACK_BRUSH) }.0))?;
        let one = RectI { left: 0, top: 0, right: 1, bottom: 1 };
        let base = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_LAYERED;
        let seen = create(seen_class, "Islera", base | WS_EX_TRANSPARENT | WS_EX_NOREDIRECTIONBITMAP, WS_POPUP, one)?;
        let felt = create(felt_class, "Islera", base, WS_POPUP, one)?;
        // SAFETY: both are layered windows of ours.
        unsafe {
            SetLayeredWindowAttributes(seen, COLORREF(0), 255, LWA_ALPHA)?;
            // 1 of 255: not to be seen, yet it takes the pointer; 0 wouldn't.
            SetLayeredWindowAttributes(felt, COLORREF(0), 1, LWA_ALPHA)?;
        }
        for h in [seen, felt] {
            attribute(h, DWMWA_EXCLUDED_FROM_PEEK, &BOOL(1));
        }
        // Without this the compositor's blur shows a flat colour. Windows 10
        // doesn't know it; there nothing is blurred, see `system::blurs`.
        attribute(seen, DWMWA_USE_HOSTBACKDROPBRUSH, &BOOL(1));
        Ok(Self { seen: seen.into(), felt: felt.into(), shown: false, places: Default::default() })
    }

    /// Puts the canvas and the body where they go, in screen pixels.
    pub fn place(&mut self, canvas: RectI, body: RectI) {
        if self.places == (canvas, body) {
            return;
        }
        let moved = |a: RectI, b: RectI| a != b;
        let was = std::mem::replace(&mut self.places, (canvas, body));
        for (h, r, _) in [(self.seen, canvas, was.0), (self.felt, body, was.1)].into_iter().filter(|(_, r, was)| moved(*r, *was)) {
            // SAFETY: our own window.
            let _ = unsafe { SetWindowPos(h.hwnd(), None, r.left, r.top, r.width(), r.height(), SWP_NOZORDER | SWP_NOACTIVATE) };
        }
    }

    /// The same for a body on its way. To give a window another size costs far
    /// more than to draw, so the one that is felt gets room ahead and its
    /// exact size when the body has arrived.
    pub fn place_ahead(&mut self, canvas: RectI, body: RectI) {
        const ROOM: i32 = 120;
        let was = self.places.1;
        let inside = body.left >= was.left && body.top >= was.top && body.right <= was.right && body.bottom <= was.bottom;
        let body = if inside {
            was
        } else {
            // Never past the canvas, except where the body itself is.
            RectI {
                left: was.left.min(body.left - ROOM).max(canvas.left).min(body.left),
                top: was.top.min(body.top - ROOM).max(canvas.top).min(body.top),
                right: was.right.max(body.right + ROOM).min(canvas.right).max(body.right),
                bottom: was.bottom.max(body.bottom + ROOM).min(canvas.bottom).max(body.bottom),
            }
        };
        self.place(canvas, body);
    }

    pub fn opacity(&self, alpha: u8) {
        // SAFETY: only the visual window changes. The edge sensor stays interactive.
        let _ = unsafe { SetLayeredWindowAttributes(self.seen.hwnd(), COLORREF(0), alpha, LWA_ALPHA) };
    }

    pub fn show(&mut self, on: bool) {
        if on != self.shown {
            self.shown = on;
            for h in [self.seen, self.felt] {
                // SAFETY: our own window.
                let _ = unsafe { ShowWindow(h.hwnd(), if on { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
            }
            if on {
                self.raise();
            }
        }
    }

    /// Above other windows that stay on top, such as the taskbar.
    pub fn raise(&self) {
        if self.shown {
            for h in [self.seen, self.felt] {
                // SAFETY: our own window.
                let _ = unsafe { SetWindowPos(h.hwnd(), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
            }
        }
    }

    /// Takes the keyboard (asked for with a key press, so Windows allows it)
    /// and gives the window that had it.
    pub fn take_keyboard(&self) -> Handle {
        // SAFETY: plain calls.
        unsafe {
            let before = GetForegroundWindow();
            if !SetForegroundWindow(self.felt.hwnd()).as_bool() {
                // Only who had the last input may: a key that does nothing.
                crate::winkey::nothing();
                let _ = SetForegroundWindow(self.felt.hwnd());
            }
            before.into()
        }
    }

    pub fn has_keyboard(&self) -> bool {
        // SAFETY: a plain query.
        unsafe { GetForegroundWindow() == self.felt.hwnd() }
    }
}

impl Drop for IslandWindows {
    fn drop(&mut self) {
        // SAFETY: a window that wasn't told of anything makes it fail, no more.
        let _ = unsafe { DeregisterShellHookWindow(self.felt.hwnd()) };
        for h in [self.felt, self.seen] {
            // SAFETY: created on this thread and not yet destroyed.
            let _ = unsafe { DestroyWindow(h.hwnd()) };
        }
    }
}

pub fn give_keyboard(to: Handle) {
    // SAFETY: a window that has gone meanwhile makes it fail, no more.
    unsafe {
        if IsWindow(Some(to.hwnd())).as_bool() {
            let _ = SetForegroundWindow(to.hwnd());
        }
    }
}

/// The settings window: a plain one, its inside `size` units large.
pub struct SettingsWindow {
    pub handle: Handle,
    size: (f32, f32),
    /// Less than 1 where it would be larger than the screen otherwise.
    fit: Cell<f32>,
    /// What its title bar was told last.
    dark: Cell<Option<bool>>,
}

/// How large something of `size` units may be on a screen of `room` pixels.
fn fits(size: (f32, f32), scale: f32, room: (i32, i32)) -> f32 {
    /// Its title bar, in units.
    const BAR: f32 = 34.0;
    (room.0 as f32 / (size.0 * scale)).min(room.1 as f32 / ((size.1 + BAR) * scale)).clamp(0.5, 1.0)
}

impl SettingsWindow {
    pub fn new(title: &str, size: (f32, f32)) -> Result<Self> {
        register(SETTINGS_CLASS, HBRUSH::default())?;
        let one = RectI { left: CW_USEDEFAULT, top: CW_USEDEFAULT, right: CW_USEDEFAULT + 100, bottom: CW_USEDEFAULT + 100 };
        let h = create(SETTINGS_CLASS, title, WS_EX_NOREDIRECTIONBITMAP, Self::STYLE, one)?;
        // As for the island: the blur behind the glass themes.
        attribute(h, DWMWA_USE_HOSTBACKDROPBRUSH, &BOOL(1));
        Ok(Self { handle: h.into(), size, fit: Cell::new(1.0), dark: Cell::new(None) })
    }

    const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_OVERLAPPED.0 | WS_CAPTION.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0);

    pub fn scale(&self) -> f32 {
        self.dpi() * self.fit.get()
    }

    fn dpi(&self) -> f32 {
        // SAFETY: our own window.
        unsafe { GetDpiForWindow(self.handle.hwnd()) as f32 / 96.0 }
    }

    /// The inside in pixels.
    pub fn pixels(&self) -> (i32, i32) {
        let k = self.scale();
        ((self.size.0 * k).round() as i32, (self.size.1 * k).round() as i32)
    }

    /// Sizes it for its screen, in the middle of `screen` when given, and
    /// brings it to the front.
    pub fn show(&self, screen: Option<RectI>) {
        if let Some(s) = screen {
            self.fit.set(fits(self.size, self.dpi(), (s.width(), s.height())));
        }
        let (w, h) = self.pixels();
        let mut r = RECT { left: 0, top: 0, right: w, bottom: h };
        // SAFETY: our own window; `r` is a local.
        unsafe {
            let hwnd = self.handle.hwnd();
            let _ = AdjustWindowRectExForDpi(&mut r, Self::STYLE, false, WS_EX_NOREDIRECTIONBITMAP, GetDpiForWindow(hwnd));
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            let (x, y, keep) = match screen {
                Some(s) => (s.left + (s.width() - w) / 2, s.top + ((s.height() - h) / 2).max(0), SET_WINDOW_POS_FLAGS(0)),
                None => (0, 0, SWP_NOMOVE),
            };
            let _ = SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER | keep);
            let _ = ShowWindow(hwnd, if IsIconic(hwnd).as_bool() { SW_RESTORE } else { SW_SHOW });
            let _ = SetForegroundWindow(hwnd);
        }
    }

    /// The title bar in the window's own colour.
    pub fn title_color(&self, c: Rgba, dark: bool) {
        attribute(self.handle.hwnd(), DWMWA_USE_IMMERSIVE_DARK_MODE, &BOOL(dark.into()));
        if crate::system::before_eleven() {
            // There it is only dark or light, and painted anew only when the
            // window becomes active or no longer is.
            if self.dark.replace(Some(dark)) != Some(dark) {
                let h = self.handle.hwnd();
                // SAFETY: our own window, on its thread.
                unsafe {
                    let active = GetForegroundWindow() == h;
                    SendMessageW(h, WM_NCACTIVATE, Some(WPARAM(usize::from(!active))), None);
                    SendMessageW(h, WM_NCACTIVATE, Some(WPARAM(usize::from(active))), None);
                }
            }
            return;
        }
        attribute(self.handle.hwnd(), DWMWA_CAPTION_COLOR, &(u32::from(c.0) | u32::from(c.1) << 8 | u32::from(c.2) << 16));
    }

    pub fn set_title(&self, t: &str) {
        // SAFETY: our own window; the string outlives the call.
        let _ = unsafe { SetWindowTextW(self.handle.hwnd(), &HSTRING::from(t)) };
    }
}

impl Drop for SettingsWindow {
    fn drop(&mut self) {
        // SAFETY: created on this thread and not yet destroyed.
        let _ = unsafe { DestroyWindow(self.handle.hwnd()) };
    }
}

/// Notes `Event::Brightness`, `Event::Screen` and `Event::Locked` for `h`:
/// the first two at once as they are now, then whenever they change. It
/// ends with the window. After PixelPerch `src/popups/sources.rs` (MIT).
pub fn watch_power(h: Handle) {
    // SAFETY: our own window.
    unsafe {
        for what in [GUID_VIDEO_CURRENT_MONITOR_BRIGHTNESS, GUID_CONSOLE_DISPLAY_STATE] {
            let _ = RegisterPowerSettingNotification(HANDLE(h.hwnd().0), &what, DEVICE_NOTIFY_WINDOW_HANDLE);
        }
        let _ = WTSRegisterSessionNotification(h.hwnd(), NOTIFY_FOR_THIS_SESSION);
    }
}

/// While `on`, `h` hears of the keyboard in every program, for the lock
/// keys: only their releases are looked at, and nothing is kept. A thread
/// that gets no keys of its own never learns that a lock went on, so asking
/// Windows from elsewhere would not do. After PixelPerch (MIT).
pub fn watch_locks(h: Handle, on: bool) {
    let d = RAWINPUTDEVICE { usUsagePage: 0x01, usUsage: 0x06, dwFlags: if on { RIDEV_INPUTSINK } else { RIDEV_REMOVE }, hwndTarget: if on { h.hwnd() } else { HWND::default() } };
    // SAFETY: one device, of the size announced.
    let _ = unsafe { RegisterRawInputDevices(&[d], size_of::<RAWINPUTDEVICE>() as u32) };
}

/// From `WM_INPUT`: a lock key let go, and how that lock stands now.
fn lock_key(lp: LPARAM) -> Option<Event> {
    let mut raw = RAWINPUT::default();
    let mut size = size_of::<RAWINPUT>() as u32;
    // SAFETY: Windows writes at most `size` bytes into `raw`; the handle is
    // the one the message brought.
    unsafe {
        let got = GetRawInputData(HRAWINPUT(lp.0 as *mut _), RID_INPUT, Some((&mut raw as *mut RAWINPUT).cast()), &mut size, size_of::<RAWINPUTHEADER>() as u32);
        if got == u32::MAX || raw.header.dwType != RIM_TYPEKEYBOARD.0 {
            return None;
        }
        let k = raw.data.keyboard;
        let which = [VK_CAPITAL, VK_NUMLOCK, VK_SCROLL].iter().position(|v| v.0 == k.VKey)?;
        if u32::from(k.Flags) & RI_KEY_BREAK == 0 {
            return None;
        }
        let vk = [VK_CAPITAL, VK_NUMLOCK, VK_SCROLL][which];
        Some(Event::Lock(which as u8, GetKeyState(i32::from(vk.0)) & 1 != 0))
    }
}

/// Ctrl+Alt+F, for the strip over games, on whatever else is set. Taken by
/// another program, there is still the switch.
pub fn set_strip_key(h: Handle) -> bool {
    // SAFETY: our own window.
    unsafe { RegisterHotKey(Some(h.hwnd()), STRIP_KEY, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, u32::from(b'F')).is_ok() }
}

/// Ctrl+Alt+M in every app, or none. False when another program has it.
pub fn set_mic_key(h: Handle, on: bool) -> bool {
    // SAFETY: our own window.
    unsafe {
        let _ = UnregisterHotKey(Some(h.hwnd()), MIC_KEY);
        !on || RegisterHotKey(Some(h.hwnd()), MIC_KEY, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, u32::from(b'M')).is_ok()
    }
}

/// Takes the keyboard's volume keys, or gives them back to Windows. While
/// they are ours, Windows doesn't change the volume and doesn't show its own
/// sign for it. False when another program has one of them.
pub fn set_volume_keys(h: Handle, on: bool) -> bool {
    // SAFETY: our own window.
    unsafe {
        for (id, ..) in VOLUME_KEYS {
            let _ = UnregisterHotKey(Some(h.hwnd()), id);
        }
        // Held down, they repeat: no MOD_NOREPEAT.
        let all = !on || VOLUME_KEYS.iter().all(|(id, key, _)| RegisterHotKey(Some(h.hwnd()), *id, HOT_KEY_MODIFIERS(0), u32::from(key.0)).is_ok());
        if !all {
            for (id, ..) in VOLUME_KEYS {
                let _ = UnregisterHotKey(Some(h.hwnd()), id);
            }
        }
        all
    }
}

/// How `winkey` reaches the dock: for each thing it opens the key to press,
/// or none where every spare key belongs to somebody else. The window is told
/// directly then.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DockKeys {
    to: Handle,
    keys: [Option<VIRTUAL_KEY>; DOCK_KEYS.len()],
}

impl DockKeys {
    /// None with a key of its own.
    pub fn without(to: Handle) -> Self {
        Self { to, ..Default::default() }
    }

    pub(crate) fn of(&self, i: usize) -> Option<VIRTUAL_KEY> {
        self.keys[i]
    }

    /// Says it to the window as the pressed key would.
    pub(crate) fn tell(&self, i: usize) {
        // SAFETY: a post without pointers; a window that is gone fails it.
        let _ = unsafe { PostMessageW(Some(self.to.hwnd()), WM_HOTKEY, WPARAM(DOCK_KEYS[i].0 as usize), LPARAM(0)) };
    }

    /// How many have a key of their own.
    pub fn held(&self) -> usize {
        self.keys.iter().flatten().count()
    }
}

/// Ready for what `winkey` presses.
pub fn set_dock_keys(h: Handle) -> DockKeys {
    drop_dock_keys(h);
    let mut out = DockKeys { to: h, ..Default::default() };
    for (i, (id, with, _)) in DOCK_KEYS.iter().enumerate() {
        // SAFETY: our own window.
        let free = |k: &VIRTUAL_KEY| unsafe { RegisterHotKey(Some(h.hwnd()), *id, *with | MOD_NOREPEAT, u32::from(k.0)) }.is_ok();
        out.keys[i] = SPARE.into_iter().find(free);
    }
    out
}

pub fn drop_dock_keys(h: Handle) {
    for (id, ..) in DOCK_KEYS {
        // SAFETY: our own window; one that isn't held fails, no more.
        let _ = unsafe { UnregisterHotKey(Some(h.hwnd()), id) };
    }
}

/// Ctrl+Alt+H in every app. False when another program has it.
pub fn set_hotkey(h: Handle, on: bool) -> bool {
    // SAFETY: our own window.
    unsafe {
        let _ = UnregisterHotKey(Some(h.hwnd()), HOTKEY);
        !on || RegisterHotKey(Some(h.hwnd()), HOTKEY, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, u32::from(b'H')).is_ok()
    }
}

// ---- Windows of others --------------------------------------------------

/// Notes `Event::Front` for `to` when the window in front changes, and
/// `Event::Moved` when it moves.
/// Only the front window's own process is listened to for moves: the whole
/// system moves something with every step of the pointer. After PixelPerch
/// `src/window/foreground.rs` (MIT).
pub fn watch_front(to: Handle) {
    TO.set(to.0);
    if HOOKS.with_borrow(Vec::is_empty) {
        let hooks = [(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND), (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND)];
        for (a, b) in hooks {
            // SAFETY: `front` is `'static`; called on a thread with messages.
            let h = unsafe { SetWinEventHook(a, b, None, Some(front), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS) };
            HOOKS.with_borrow_mut(|v| v.push(h.0 as isize));
        }
        follow();
    }
}

pub fn unwatch_front() {
    let mut all = HOOKS.take();
    all.push(LOCATION.replace((0, 0)).0);
    for h in all.into_iter().filter(|h| *h != 0) {
        // SAFETY: a hook of ours, taken out once.
        let _ = unsafe { UnhookWinEvent(HWINEVENTHOOK(h as *mut _)) };
    }
}

fn follow() {
    let (old, was) = LOCATION.get();
    let mut pid = 0;
    // SAFETY: plain calls; the old hook is ours and taken out once.
    unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
        if pid == was && old != 0 {
            return;
        }
        if old != 0 {
            let _ = UnhookWinEvent(HWINEVENTHOOK(old as *mut _));
        }
        let new = if pid == 0 {
            0
        } else {
            SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, None, Some(front), pid, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS).0 as isize
        };
        LOCATION.set((new, pid));
    }
}

// SAFETY: called by Windows on the thread that set the hook, while it pumps
// messages.
unsafe extern "system" fn front(_: HWINEVENTHOOK, event: u32, hwnd: HWND, object: i32, child: i32, _: u32, _: u32) {
    if event == EVENT_OBJECT_LOCATIONCHANGE {
        // The window itself, not its carets and buttons.
        // SAFETY: a plain query.
        if object != OBJID_WINDOW.0 || child != 0 || hwnd != unsafe { GetForegroundWindow() } {
            return;
        }
        return note(Handle(TO.get()), Event::Moved);
    }
    if event == EVENT_SYSTEM_FOREGROUND {
        follow();
    }
    note(Handle(TO.get()), Event::Front);
}

// ---- The loop -----------------------------------------------------------

/// Waits for messages, and for the next frame precisely.
pub struct Pump {
    timer: Option<HANDLE>,
}

impl Default for Pump {
    fn default() -> Self {
        // SAFETY: a plain call; the timer lives as long as the process.
        Self { timer: unsafe { CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0) }.ok() }
    }
}

impl Pump {
    /// Hands every waiting message to its window. False once the program is
    /// to end.
    pub fn run(&self) -> bool {
        let mut m = MSG::default();
        // SAFETY: the usual loop on this thread's own queue.
        unsafe {
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == WM_QUIT {
                    return false;
                }
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        true
    }

    /// Sleeps until a message comes or `ms` have passed.
    pub fn wait(&self, ms: u64) {
        // SAFETY: no handles are passed.
        unsafe { MsgWaitForMultipleObjectsEx(None, ms.min(u64::from(u32::MAX - 1)) as u32, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
    }

    /// Sleeps until a message comes or `us` microseconds have passed, far
    /// more exactly than `wait`.
    pub fn wait_frame(&self, us: u64) {
        let due = -(us.max(1) as i64 * 10);
        // SAFETY: the timer is ours; `due` is a local.
        unsafe {
            match self.timer {
                Some(t) if SetWaitableTimer(t, &due, 0, None, None, false).is_ok() => {
                    MsgWaitForMultipleObjectsEx(Some(&[t]), 100, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                }
                _ => self.wait(us.div_ceil(1000)),
            }
        }
    }
}

/// Windows' own notification sound.
pub fn chime() {
    // SAFETY: a plain call.
    let _ = unsafe { windows::Win32::System::Diagnostics::Debug::MessageBeep(MB_ICONASTERISK) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_are_never_larger_than_the_screen() {
        assert_eq!(fits((940.0, 660.0), 1.0, (1920, 1080)), 1.0);
        assert_eq!(fits((940.0, 660.0), 1.5, (1920, 1080)), 1.0);
        let k = fits((940.0, 660.0), 1.75, (1920, 1080));
        assert!(k < 1.0 && (660.0 + 34.0) * 1.75 * k <= 1080.5, "{k}");
        assert!(fits((940.0, 660.0), 1.25, (1366, 768)) < 0.9);
    }

    #[test]
    fn a_touchpad_turns_the_wheel_no_further_than_a_mouse() {
        assert_eq!(notches(0, 120), (1, 0));
        assert_eq!(notches(0, -240), (-2, 0));
        // Many small parts make one notch.
        let (mut all, mut rest) = (0, 0);
        for _ in 0..24 {
            let (n, r) = notches(rest, 10);
            (all, rest) = (all + n, r);
        }
        assert_eq!((all, rest), (2, 0));
        // Turned back, it starts anew.
        assert_eq!(notches(100, -30), (0, -30));
        assert_eq!(notches(-100, 130), (1, 10));
    }
}
