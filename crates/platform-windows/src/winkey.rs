//! The keys that would open what the dock has of its own: the Windows key by
//! itself and Ctrl+Esc for Start, Win+S for the search, Win+A and Win+N for the
//! panels.
//!
//! Windows and Explorer hold these; none can be registered. So a hook looks at
//! the keys, on a thread of its own, since every key waits for it. It keeps
//! nothing of them and lets all others through. Instead of one of ours it
//! presses a key no keyboard has any more (F13 to F24), which is registered
//! with `window::set_dock_keys`: that way Windows lets our window have the
//! keyboard, and has seen the Windows key together with another, which keeps its
//! own Start away. Where no such key is to be had, it presses one that means
//! nothing and tells the window itself.
//!
//! It is only there while the dock is, and never while a game or anything else
//! has the whole screen.

use std::cell::RefCell;
use std::sync::mpsc::channel;
use std::thread::JoinHandle;

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_A, VK_CONTROL, VK_ESCAPE,
    VK_LWIN, VK_MENU, VK_N, VK_RWIN, VK_S, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, LLKHF_UP, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, SetWindowsHookExW,
    UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_QUIT,
};

use crate::window::DockKeys;

/// On what we press ourselves: the hook lets it through.
pub(crate) const OURS: usize = 0x15_1E7A;
/// Without a repeat for so long, a Windows key that is still held was let go
/// where the hook doesn't see it, as on the lock screen.
const FORGOTTEN_MS: u32 = 1_500;

/// Which of them the dock has something for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wanted {
    pub start: bool,
    pub search: bool,
    pub panels: bool,
}

impl Wanted {
    pub fn any(self) -> bool {
        self.start || self.search || self.panels
    }
}

/// What is opened, in the order of the window's keys for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Opens {
    /// By the Windows key.
    Start,
    /// By Ctrl+Esc.
    StartToo,
    Search,
    Notices,
    Quick,
}

/// No keyboard has it and nothing listens to it.
const NOTHING: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

/// Presses it: Windows counts it as input of ours.
pub(crate) fn nothing() {
    press(&[(NOTHING, false), (NOTHING, true)]);
}

/// What happens to a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fate {
    Through,
    /// Nobody gets it.
    Gone,
    /// Nobody gets it, and this is opened instead.
    Instead(Opens),
    /// The Windows key was by itself: this is opened before it is let go.
    Alone(Opens),
}

#[derive(Default)]
struct Keys {
    wanted: Wanted,
    /// How the window is reached.
    to: DockKeys,
    /// The Windows key that is down, since its last sign of life, and whether
    /// it still is by itself.
    win: Option<(VIRTUAL_KEY, u32, bool)>,
    /// One that was taken: its repeats and its end are too.
    taken: Option<VIRTUAL_KEY>,
}

impl Keys {
    /// `held`: whether Ctrl is down, and whether Shift or Alt is.
    fn key(&mut self, k: VIRTUAL_KEY, up: bool, time: u32, held: (bool, bool)) -> Fate {
        if self.taken == Some(k) {
            if up {
                self.taken = None;
            }
            return Fate::Gone;
        }
        if k == VK_LWIN || k == VK_RWIN {
            if up {
                let alone = self.win.take().is_some_and(|w| w.0 == k && w.2);
                return if alone && self.wanted.start { Fate::Alone(Opens::Start) } else { Fate::Through };
            }
            self.win = match self.win {
                Some((w, last, alone)) if w == k && time.wrapping_sub(last) < FORGOTTEN_MS => Some((k, time, alone)),
                // Both of them are no longer one by itself.
                Some((_, last, _)) if time.wrapping_sub(last) < FORGOTTEN_MS => Some((k, time, false)),
                _ => Some((k, time, held == (false, false))),
            };
            return Fate::Through;
        }
        if up {
            return Fate::Through;
        }
        let instead = match (&mut self.win, held) {
            (Some(w), held) => {
                w.2 = false;
                match k {
                    _ if held != (false, false) => None,
                    VK_S if self.wanted.search => Some(Opens::Search),
                    VK_N if self.wanted.panels => Some(Opens::Notices),
                    VK_A if self.wanted.panels => Some(Opens::Quick),
                    _ => None,
                }
            }
            (None, (true, false)) if k == VK_ESCAPE && self.wanted.start => Some(Opens::StartToo),
            _ => None,
        };
        match instead {
            Some(i) => {
                self.taken = Some(k);
                Fate::Instead(i)
            }
            None => Fate::Through,
        }
    }
}

thread_local! {
    static KEYS: RefCell<Keys> = RefCell::default();
}

fn press(keys: &[(VIRTUAL_KEY, bool)]) {
    let all: Vec<INPUT> = keys
        .iter()
        .map(|(k, up)| {
            let mut flags = if *up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
            if [VK_LWIN, VK_RWIN].contains(k) {
                flags |= KEYEVENTF_EXTENDEDKEY;
            }
            INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: *k, dwFlags: flags, dwExtraInfo: OURS, ..Default::default() } } }
        })
        .collect();
    // SAFETY: the inputs are as many and as large as said.
    unsafe { SendInput(&all, size_of::<INPUT>() as i32) };
}

// SAFETY: called by Windows on the thread that set the hook, while it waits for
// messages, with a pointer that holds for the call.
unsafe extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: as above.
        let e = unsafe { &*(lp.0 as *const KBDLLHOOKSTRUCT) };
        if e.dwExtraInfo != OURS {
            // SAFETY: a plain query.
            let down = |k: VIRTUAL_KEY| unsafe { GetAsyncKeyState(i32::from(k.0)) } < 0;
            let (k, up) = (VIRTUAL_KEY(e.vkCode as u16), e.flags.0 & LLKHF_UP.0 != 0);
            let (fate, to) = KEYS.with_borrow_mut(|s| (s.key(k, up, e.time, (down(VK_CONTROL), down(VK_SHIFT) || down(VK_MENU))), s.to));
            match fate {
                Fate::Through => {}
                Fate::Gone => return LRESULT(1),
                Fate::Instead(i) => {
                    let key = to.of(i as usize).unwrap_or(NOTHING);
                    press(&[(key, false), (key, true)]);
                    if key == NOTHING {
                        to.tell(i as usize);
                    }
                    return LRESULT(1);
                }
                Fate::Alone(i) => {
                    let key = to.of(i as usize).unwrap_or(NOTHING);
                    press(&[(key, false), (key, true), (k, true)]);
                    if key == NOTHING {
                        to.tell(i as usize);
                    }
                    return LRESULT(1);
                }
            }
        }
    }
    // SAFETY: hands on what came.
    unsafe { CallNextHookEx(None, code, wp, lp) }
}

/// The hook, for as long as it is held.
pub struct Watch {
    thread: Option<JoinHandle<()>>,
    id: u32,
    pub wanted: Wanted,
}

impl Watch {
    pub fn start(wanted: Wanted, to: DockKeys) -> Option<Watch> {
        let (tx, rx) = channel();
        let run = move || {
            KEYS.set(Keys { wanted, to, ..Default::default() });
            let mut m = MSG::default();
            // SAFETY: plain calls on this thread; the hook is taken out here too.
            unsafe {
                // Every key waits for it.
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
                // So that there is a queue before anybody writes to it.
                let _ = PeekMessageW(&mut m, None, 0, 0, PM_NOREMOVE);
                let here = GetModuleHandleW(None).ok().map(Into::into);
                let h = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), here, 0) {
                    Ok(h) => h,
                    Err(e) => {
                        crate::log::write(&format!("the Windows key stays with Windows: {e}"));
                        return drop(tx);
                    }
                };
                let _ = tx.send(GetCurrentThreadId());
                while GetMessageW(&mut m, None, 0, 0).0 > 0 {
                    DispatchMessageW(&m);
                }
                let _ = UnhookWindowsHookEx(h);
            }
        };
        let thread = std::thread::Builder::new().name("keys".into()).spawn(run).ok()?;
        let id = rx.recv().ok()?;
        Some(Watch { thread: Some(thread), id, wanted })
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: a plain post to our own thread.
        let _ = unsafe { PostThreadMessageW(self.id, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_D, VK_E};

    const ALL: Wanted = Wanted { start: true, search: true, panels: true };
    const NONE: (bool, bool) = (false, false);

    fn keys() -> Keys {
        Keys { wanted: ALL, ..Default::default() }
    }

    #[test]
    fn the_windows_key_by_itself_is_ours() {
        let mut k = keys();
        // Held down it repeats.
        for t in [0, 500, 530] {
            assert_eq!(k.key(VK_LWIN, false, t, NONE), Fate::Through);
        }
        assert_eq!(k.key(VK_LWIN, true, 560, NONE), Fate::Alone(Opens::Start));
        k.wanted.start = false;
        k.key(VK_LWIN, false, 900, NONE);
        assert_eq!(k.key(VK_LWIN, true, 950, NONE), Fate::Through);
    }

    #[test]
    fn what_windows_does_with_it_stays() {
        let mut k = keys();
        for other in [VK_D, VK_E] {
            k.key(VK_LWIN, false, 0, NONE);
            assert_eq!(k.key(other, false, 10, NONE), Fate::Through);
            assert_eq!(k.key(other, true, 20, NONE), Fate::Through);
            assert_eq!(k.key(VK_LWIN, true, 30, NONE), Fate::Through);
        }
        // Win+Shift+S cuts out a picture of the screen.
        k.key(VK_LWIN, false, 100, NONE);
        assert_eq!(k.key(VK_S, false, 120, (false, true)), Fate::Through);
        assert_eq!(k.key(VK_LWIN, true, 140, NONE), Fate::Through);
        // Letters by themselves, and Ctrl+Shift+Esc.
        assert_eq!(k.key(VK_A, false, 200, NONE), Fate::Through);
        assert_eq!(k.key(VK_ESCAPE, false, 210, (true, true)), Fate::Through);
        assert_eq!(k.key(VK_ESCAPE, false, 220, NONE), Fate::Through);
    }

    #[test]
    fn with_a_letter_it_opens_what_the_dock_has() {
        for (letter, i) in [(VK_S, Opens::Search), (VK_N, Opens::Notices), (VK_A, Opens::Quick)] {
            let mut k = keys();
            k.key(VK_LWIN, false, 0, NONE);
            assert_eq!(k.key(letter, false, 10, NONE), Fate::Instead(i));
            assert_eq!(k.key(letter, false, 500, NONE), Fate::Gone, "held down it opens it once");
            assert_eq!(k.key(letter, true, 520, NONE), Fate::Gone);
            assert_eq!(k.key(VK_LWIN, true, 540, NONE), Fate::Through);
            assert_eq!(k.key(letter, false, 600, NONE), Fate::Through);
            k.wanted = Wanted::default();
            k.key(VK_LWIN, false, 700, NONE);
            assert_eq!(k.key(letter, false, 710, NONE), Fate::Through);
        }
        let mut k = keys();
        assert_eq!(k.key(VK_ESCAPE, false, 0, (true, false)), Fate::Instead(Opens::StartToo));
        assert_eq!(k.key(VK_ESCAPE, true, 10, (true, false)), Fate::Gone);
    }

    #[test]
    fn one_let_go_on_the_lock_screen_is_forgotten() {
        let mut k = keys();
        k.key(VK_LWIN, false, 0, NONE);
        k.key(VIRTUAL_KEY(b'L'.into()), false, 10, NONE);
        k.key(VK_LWIN, false, 60_000, NONE);
        assert_eq!(k.key(VK_LWIN, true, 60_050, NONE), Fate::Alone(Opens::Start));
    }
}
