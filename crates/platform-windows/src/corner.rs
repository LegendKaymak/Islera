//! Programs' icons next to the clock, while Windows' taskbar is away.
//!
//! Programs hand them to the first window of the class `Shell_TrayWnd`. For as
//! long as a `Host` lives that is one of ours: never shown, kept above
//! Windows' own, and on a thread of its own, so that neither a slow program
//! nor a busy Explorer holds the dock up. Every message goes on to Windows'
//! taskbar, which so knows the same icons all the time: nothing is lost when
//! ours goes.
//!
//! What programs say of their buttons (how far a download has come, a sign on
//! the icon) goes the same way, to a second window: see `hdx_core::band`.
//!
//! After PixelPerch `src/taskbar/tray/{host,held,settings,click}.rs` (MIT).

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

use hdx_core::RectI;
use hdx_core::band::{self, Band, Button};
use hdx_core::corner::{self, Call, Choice, Click, Corner, Id};
use hdx_renderer::Picture;
use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_CLASS_ALREADY_EXISTS, ERROR_SUCCESS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW,
};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, CopyIcon, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow, DispatchMessageW, FindWindowExW, FindWindowW, GetMessageW, GetPropW,
    GetShellWindow, GetWindowThreadProcessId, HICON, HWND_BROADCAST, HWND_MESSAGE, HWND_TOPMOST, InSendMessage, IsWindow, MSG, PostMessageW, PostQuitMessage, RegisterClassExW,
    RegisterWindowMessageW, RemovePropW, SMTO_ABORTIFHUNG, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SendMessageTimeoutW, SetPropW, SetWindowPos, TranslateMessage,
    WINDOW_EX_STYLE, WM_CLOSE, WM_COMMAND, WM_COPYDATA, WM_DESTROY, WM_MOUSEMOVE, WM_USER, WNDCLASSEXW, WNDPROC, WS_CHILD, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

use crate::taskbar::{self, OURS, known_folder, main_tray, program_of};
use crate::{Handle, News, Post, log, pictures, programs};

/// An icon with its picture.
pub type Icon = corner::Icon<Arc<Picture>>;
/// What a program says of a window's button, by window.
pub type Buttons = Vec<(u64, Button<Arc<Picture>>)>;

const CLASS: PCWSTR = w!("Shell_TrayWnd");
/// The window programs speak to about their buttons.
const BUTTONS: PCWSTR = w!("Islera.Buttons");
/// Where Windows looks for the part of the taskbar with the buttons.
const BAND: PCWSTR = w!("TaskbandHWND");
/// What a `WM_COPYDATA` there is about: an icon, or where one is.
const AN_ICON: usize = 1;
const A_PLACE: usize = 3;
const SIZE: u32 = 2;
/// Messages registered by name start here; those are told to everybody.
const REGISTERED: u32 = 0xC000;
/// Windows' taskbar gets so long to answer what is passed on to it, and a
/// question of ours.
const PASS_MS: u32 = 2_000;
const ASK_MS: u32 = 500;
/// Running programs get this long to hand their icons in again before the
/// rest is taken from Windows' taskbar; several times, as at sign-in
/// everything starts at once, and slowly.
const TAKE_AFTER: [Duration; 4] = [Duration::from_secs(3), Duration::from_secs(5), Duration::from_secs(15), Duration::from_secs(40)];
/// After that, how often a look is taken at those only Windows' taskbar is
/// told of: Explorer adds and removes its own (Bluetooth's) without us.
const FOLLOW: Duration = Duration::from_secs(20);

struct Shared {
    corner: Mutex<Corner<Arc<Picture>>>,
    band: Mutex<Band<Arc<Picture>>>,
    /// Where the dock has them, for programs that ask.
    place: Mutex<RectI>,
    ending: AtomicBool,
    post: Post,
}

thread_local! {
    /// The window procedure has no other way in.
    static SHARED: RefCell<Option<Arc<Shared>>> = const { RefCell::new(None) };
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A 32-bit handle from a message as a window or an icon: they are extended
/// with their sign.
fn wide(v: u32) -> isize {
    v as i32 as isize
}

fn window(v: u32) -> HWND {
    HWND(wide(v) as *mut _)
}

fn process(h: HWND) -> u32 {
    let mut pid = 0;
    // SAFETY: a plain query; a window that is gone gives none.
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid
}

/// The icons, for as long as it lives.
pub struct Host {
    window: Handle,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Host {
    /// Starts to take them, and asks the programs that run to hand theirs in
    /// again, as Explorer does when it has restarted.
    pub fn start(post: Post) -> Result<Self, String> {
        let shared = Arc::new(Shared { corner: Mutex::default(), band: Mutex::default(), place: Mutex::default(), ending: AtomicBool::new(false), post });
        let (say, hear) = mpsc::channel();
        let theirs = shared.clone();
        let thread = std::thread::Builder::new().name("corner".into()).spawn(move || run(theirs, &say)).map_err(|e| e.to_string())?;
        let window = match hear.recv() {
            Ok(Ok(h)) => h,
            answer => {
                let _ = thread.join();
                return Err(answer.map_or_else(|e| e.to_string(), |r| r.err().unwrap_or_default()));
            }
        };
        let host = Self { window, shared, thread: Some(thread) };
        // SAFETY: a message everybody may send.
        unsafe {
            let _ = PostMessageW(Some(HWND_BROADCAST), created(), WPARAM(0), LPARAM(0));
        }
        host.take_the_rest_later();
        Ok(host)
    }

    /// Every icon, in the order they came.
    pub fn icons(&self) -> Vec<Icon> {
        lock(&self.shared.corner).icons().to_vec()
    }

    /// What programs say of their buttons.
    pub fn buttons(&self) -> Buttons {
        let mut band = lock(&self.shared.band);
        // SAFETY: a plain query.
        band.sweep(|w| unsafe { IsWindow(Some(HWND(w as usize as *mut _))) }.as_bool());
        band.all().map(|(w, b)| (w, b.clone())).collect()
    }

    /// Where the dock shows them, on the screen.
    pub fn stand(&self, at: RectI) {
        let mut place = lock(&self.shared.place);
        if *place != at {
            *place = at;
            // Programs read the taskbar's place from its window.
            // SAFETY: our own window, which is never shown.
            unsafe {
                let _ = SetWindowPos(self.window.hwnd(), None, at.left, at.top, at.width(), at.height(), SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
    }

    /// Before Windows' taskbar again, should that have come above it.
    pub fn stay_first(&self) {
        link(self.window.hwnd());
        come_first(self.window.hwnd());
    }

    /// Icons of programs that ended without a word; whether there were any.
    pub fn sweep(&self) -> bool {
        // SAFETY: a plain query.
        lock(&self.shared.corner).sweep(|h| unsafe { IsWindow(Some(window(h))) }.as_bool())
    }

    /// Hands a click on to the program of `icon`, as Windows' taskbar does.
    /// False when the program is gone.
    pub fn click(&self, icon: &Icon, click: Click, at: (i32, i32)) -> bool {
        if let Some(page) = corner::page(icon.id) {
            if click != Click::Double {
                crate::finder::open(page);
            }
            return true;
        }
        let h = window(icon.hwnd);
        // SAFETY: plain calls; a program that is gone makes them fail.
        unsafe {
            if !IsWindow(Some(h)).as_bool() {
                return false;
            }
            // It may bring a menu or a window of its own to the front.
            let _ = AllowSetForegroundWindow(process(h));
            if icon.callback != 0 {
                for (wp, lp) in corner::messages(icon.version, click, icon.uid, at.0, at.1) {
                    if let Err(e) = PostMessageW(Some(h), icon.callback, WPARAM(wp), LPARAM(lp)) {
                        log::write(&format!("a click next to the clock didn't arrive: {e}"));
                        break;
                    }
                }
                return true;
            }
        }
        // It never said where clicks go: it is asked once more, and opened
        // meanwhile.
        ask_silent(&self.shared, self.window.hwnd());
        if click != Click::Right && !icon.program.is_empty() {
            crate::finder::open(&icon.program);
        }
        true
    }

    fn take_the_rest_later(&self) {
        let (shared, h) = (self.shared.clone(), self.window);
        crate::spawn("corner, the rest", move || {
            crate::quietly();
            // In short naps: the end isn't kept waiting for long.
            let sleeps = |long: Duration| {
                let until = std::time::Instant::now() + long;
                while std::time::Instant::now() < until && !shared.ending.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(250));
                }
                !shared.ending.load(Ordering::SeqCst)
            };
            for wait in TAKE_AFTER {
                if !sleeps(wait) {
                    return;
                }
                take_missing(&shared);
                ask_silent(&shared, h.hwnd());
            }
            while sleeps(FOLLOW) {
                follow(&shared, h.hwnd());
            }
        });
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.shared.ending.store(true, Ordering::SeqCst);
        // SAFETY: our own window; its thread takes it down.
        unsafe {
            let _ = PostMessageW(Some(self.window.hwnd()), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// "TaskbarCreated".
fn created() -> u32 {
    // SAFETY: a static name.
    unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) }
}

fn come_first(h: HWND) {
    // SAFETY: plain calls; `h` is our own window.
    unsafe {
        // The first time may only put it among the topmost, behind Windows' own.
        for _ in 0..2 {
            if FindWindowW(CLASS, None).ok() == Some(h) {
                break;
            }
            let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}

/// Our window out of the way of Windows' taskbar for as long as this lives. An
/// icon that is handed over meanwhile is found there at the next look.
pub(crate) struct Aside(Option<HWND>);

impl Aside {
    pub(crate) fn step() -> Self {
        // SAFETY: plain calls; only a window of this very process is moved.
        unsafe {
            let ours = FindWindowW(CLASS, None).ok().filter(|h| {
                let mut pid = 0;
                GetWindowThreadProcessId(*h, Some(&mut pid));
                pid == std::process::id() && !GetPropW(*h, OURS).is_invalid()
            });
            // Just behind Windows' own, still topmost: from there one step brings
            // it back.
            if let (Some(h), Some(theirs)) = (ours, main_tray()) {
                let _ = SetWindowPos(h, Some(theirs), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
            Self(ours)
        }
    }
}

impl Drop for Aside {
    fn drop(&mut self) {
        if let Some(h) = self.0 {
            come_first(h);
        }
    }
}

/// Programs speak of their buttons to the window named on the first
/// `Shell_TrayWnd`. On ours that is a child of it, which writes down what it
/// can show and passes everything on.
fn link(h: HWND) {
    // SAFETY: a property on our own window, removed with it.
    unsafe {
        let Ok(ours) = FindWindowExW(Some(h), None, BUTTONS, None) else { return };
        if GetPropW(h, BAND).0 != ours.0 {
            let _ = SetPropW(h, BAND, Some(HANDLE(ours.0)));
        }
    }
}

/// Where Windows' own taskbar has its buttons.
fn their_band() -> Option<HWND> {
    // SAFETY: a plain query on Explorer's window.
    let band = unsafe { GetPropW(main_tray()?, BAND) };
    (!band.is_invalid()).then_some(HWND(band.0))
}

// ---- Its thread ---------------------------------------------------------

fn run(shared: Arc<Shared>, ready: &mpsc::Sender<Result<Handle, String>>) {
    // SAFETY: the first COM call of a new thread; the pictures need it.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    SHARED.with_borrow_mut(|s| *s = Some(shared));
    let h = match windows_of_ours() {
        Ok(h) => h,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    link(h);
    come_first(h);
    let _ = ready.send(Ok(h.into()));
    let mut m = MSG::default();
    // SAFETY: the usual loop on this thread's own queue.
    unsafe {
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
    SHARED.with_borrow_mut(|s| *s = None);
}

fn register(class: PCWSTR, procedure: WNDPROC) -> Result<(), String> {
    // SAFETY: the names are static, the procedures `'static`.
    unsafe {
        let instance = GetModuleHandleW(None).map_err(|e| e.to_string())?;
        let c = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: procedure, hInstance: instance.into(), lpszClassName: class, ..Default::default() };
        // The second time in one run it is there already.
        if RegisterClassExW(&c) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return Err(format!("window class: {:?}", GetLastError()));
        }
    }
    Ok(())
}

/// The one programs look for, and the child some look for inside it.
fn windows_of_ours() -> Result<HWND, String> {
    register(CLASS, Some(procedure))?;
    register(w!("TrayNotifyWnd"), Some(plain))?;
    register(BUTTONS, Some(told))?;
    // SAFETY: the classes are registered; the strings are static.
    unsafe {
        let instance = GetModuleHandleW(None).map_err(|e| e.to_string())?;
        let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST, CLASS, w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance.into()), None).map_err(|e| e.to_string())?;
        // Whoever puts Windows' taskbar away or gives it back passes this by.
        let _ = SetPropW(h, OURS, Some(HANDLE(std::ptr::dangling_mut())));
        for class in [w!("TrayNotifyWnd"), BUTTONS] {
            let _ = CreateWindowExW(WINDOW_EX_STYLE(0), class, w!(""), WS_CHILD, 0, 0, 0, 0, Some(h), None, Some(instance.into()), None);
        }
        Ok(h)
    }
}

// SAFETY: called by Windows on the window's thread with a message's own
// arguments, which go on unchanged.
unsafe extern "system" fn plain(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, wp, lp) }
}

// SAFETY: as above.
unsafe extern "system" fn told(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        // A window was put on the taskbar, or taken off it.
        let windows = m == crate::window::shell_hook();
        if !windows && !(WM_USER..REGISTERED).contains(&m) {
            return DefWindowProcW(h, m, wp, lp);
        }
        if windows {
            SHARED.with_borrow(|s| s.iter().for_each(|s| s.post.send(News::Buttons(true))));
        }
        if matches!(m, band::VALUE | band::STATE | band::SIGN) {
            // Its icon may be gone once this returns.
            let sign = if m == band::SIGN { picture(lp.0 as u32) } else { None };
            SHARED.with_borrow(|s| {
                if let Some(s) = s
                    && lock(&s.band).told(m, wp.0 as u64, lp.0, sign)
                {
                    s.post.send(News::Buttons(false));
                }
            });
        }
        // Windows' taskbar is to know the same when it comes back.
        let Some(t) = their_band().filter(|_| windows || band::goes_on(m)) else { return LRESULT(0) };
        if InSendMessage().as_bool() {
            let mut answer = 0;
            let sent = SendMessageTimeoutW(t, m, wp, lp, SMTO_ABORTIFHUNG, PASS_MS, Some(&mut answer));
            return LRESULT(if sent.0 == 0 { 0 } else { answer as isize });
        }
        let _ = PostMessageW(Some(t), m, wp, lp);
        LRESULT(0)
    }
}

// SAFETY: as above.
unsafe extern "system" fn procedure(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_COPYDATA => copied(wp, lp),
            WM_CLOSE => {
                // Nobody else closes it.
                if SHARED.with_borrow(|s| s.as_ref().is_some_and(|s| s.ending.load(Ordering::SeqCst))) {
                    let _ = DestroyWindow(h);
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                let _ = RemovePropW(h, BAND);
                let _ = RemovePropW(h, OURS);
                PostQuitMessage(0);
                LRESULT(0)
            }
            // Explorer's own messages; those registered by name reach it by
            // themselves.
            m if m == WM_COMMAND || (WM_USER..REGISTERED).contains(&m) => {
                if InSendMessage().as_bool() {
                    return pass(m, wp, lp);
                }
                if let Some(t) = main_tray() {
                    let _ = PostMessageW(Some(t), m, wp, lp);
                }
                LRESULT(0)
            }
            _ => DefWindowProcW(h, m, wp, lp),
        }
    }
}

/// On to Windows' taskbar: its answer, 0 when it has none in time.
fn pass(m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let Some(t) = main_tray() else { return LRESULT(0) };
    let mut answer = 0;
    // SAFETY: the arguments are those of the message that came in, still
    // valid while it is handled.
    let sent = unsafe { SendMessageTimeoutW(t, m, wp, lp, SMTO_ABORTIFHUNG, PASS_MS, Some(&mut answer)) };
    LRESULT(if sent.0 == 0 { 0 } else { answer as isize })
}

fn copied(wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: WM_COPYDATA brings a COPYDATASTRUCT, and as many bytes as it
    // says, for the time of the call.
    let (about, bytes) = unsafe {
        let Some(c) = (lp.0 as *const COPYDATASTRUCT).as_ref() else { return LRESULT(0) };
        (c.dwData, if c.lpData.is_null() || c.cbData == 0 { &[][..] } else { std::slice::from_raw_parts(c.lpData.cast::<u8>(), c.cbData as usize) })
    };
    match about {
        AN_ICON => match corner::read_call(bytes) {
            Some(c) => icon_call(&c, wp, lp),
            None => pass(WM_COPYDATA, wp, lp),
        },
        A_PLACE => {
            let Some((what, id)) = corner::read_question(bytes) else { return LRESULT(0) };
            let at = SHARED.with_borrow(|s| s.as_ref().and_then(|s| lock(&s.corner).icons().iter().any(|i| i.id == id).then(|| *lock(&s.place))));
            LRESULT(corner::answer(what, at))
        }
        // The strips of docks and all else are Windows' taskbar's business.
        _ => pass(WM_COPYDATA, wp, lp),
    }
}

/// Kept for the dock, then passed on, so that Windows' taskbar has the same.
fn icon_call(c: &Call, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let picture = if c.flags & corner::HAS_ICON != 0 && c.icon != 0 { picture(c.icon) } else { None };
    let program = if c.op == corner::ADD { program_of(process(window(c.hwnd))).unwrap_or_default() } else { String::new() };
    let done = SHARED.with_borrow(|s| s.as_ref().map(|s| lock(&s.corner).apply(c, picture, &program)));
    let answer = pass(WM_COPYDATA, wp, lp);
    let Some((yes, changed)) = done else { return answer };
    if changed {
        SHARED.with_borrow(|s| s.iter().for_each(|s| s.post.send(News::Corner)));
    }
    LRESULT(yes.into())
}

/// The picture of another program's icon.
fn picture(icon: u32) -> Option<Arc<Picture>> {
    if icon == 0 {
        return None;
    }
    // SAFETY: the copy is ours, and destroyed here.
    unsafe {
        let own = CopyIcon(HICON(wide(icon) as *mut _)).ok()?;
        let p = pictures::of_icon(own).ok();
        let _ = DestroyIcon(own);
        p.map(Arc::new)
    }
}

// ---- Those that only Windows' taskbar was told of -----------------------

/// An icon as Windows remembers it, in `Control Panel\NotifyIconSettings`.
struct Known {
    key: String,
    choice: Choice,
}

const SETTINGS: &str = r"Control Panel\NotifyIconSettings";

fn text(root: HKEY, sub: PCWSTR, name: PCWSTR) -> Option<String> {
    let mut b = [0u16; 1024];
    let mut len = size_of_val(&b) as u32;
    // SAFETY: the buffer has the bytes announced.
    let r = unsafe { RegGetValueW(root, sub, name, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut len)) };
    (r == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&b[..b.iter().position(|u| *u == 0).unwrap_or(b.len())]))
}

fn number(root: HKEY, sub: PCWSTR, name: PCWSTR) -> Option<u32> {
    let (mut v, mut len) = (0u32, 4u32);
    // SAFETY: as above.
    let r = unsafe { RegGetValueW(root, sub, name, RRF_RT_REG_DWORD, None, Some((&raw mut v).cast()), Some(&mut len)) };
    (r == ERROR_SUCCESS).then_some(v)
}

fn bytes(root: HKEY, sub: PCWSTR, name: PCWSTR) -> Option<Vec<u8>> {
    let mut len = 0u32;
    // SAFETY: the first call asks for the size; the second fills as much.
    unsafe {
        RegGetValueW(root, sub, name, RRF_RT_REG_BINARY, None, None, Some(&mut len)).ok().ok()?;
        let mut b = vec![0u8; len as usize];
        RegGetValueW(root, sub, name, RRF_RT_REG_BINARY, None, Some(b.as_mut_ptr().cast()), Some(&mut len)).ok().ok()?;
        b.truncate(len as usize);
        Some(b)
    }
}

/// Which icons the user keeps in sight: Windows' own setting.
pub fn choices() -> Vec<Choice> {
    known().into_iter().map(|k| k.choice).collect()
}

fn known() -> Vec<Known> {
    let mut out = Vec::new();
    // SAFETY: the buffers carry their lengths; the key is closed once.
    unsafe {
        let mut root = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(SETTINGS), None, KEY_READ, &mut root) != ERROR_SUCCESS {
            return out;
        }
        for i in 0.. {
            let mut name = [0u16; 256];
            let mut len = name.len() as u32;
            if RegEnumKeyExW(root, i, Some(PWSTR(name.as_mut_ptr())), &mut len, None, None, None, None) != ERROR_SUCCESS {
                break;
            }
            let sub = PCWSTR(name.as_ptr());
            // Kept as sixteen bytes, or as text.
            let guid = bytes(root, sub, w!("IconGuid")).and_then(|b| Some(u128::from_le_bytes(b.try_into().ok()?)));
            let guid = guid.or_else(|| corner::guid(&text(root, sub, w!("IconGuid"))?)).filter(|g| *g != 0);
            let choice = Choice {
                guid,
                uid: number(root, sub, w!("UID")),
                program: whole_path(&text(root, sub, w!("ExecutablePath")).unwrap_or_default()),
                out: number(root, sub, w!("IsPromoted")).is_some_and(|v| v != 0),
            };
            out.push(Known { key: String::from_utf16_lossy(&name[..len as usize]), choice });
        }
        let _ = RegCloseKey(root);
    }
    out
}

/// A path that begins with a known folder's GUID, written out.
fn whole_path(p: &str) -> String {
    match p.find('}').filter(|_| p.starts_with('{')).and_then(|end| Some((known_folder(&p[..=end])?, &p[end + 1..]))) {
        Some((dir, rest)) => format!("{dir}{rest}"),
        None => p.into(),
    }
}

/// Whether Windows' taskbar has an icon `uid` of `hwnd`; `None` when it
/// doesn't answer.
fn has(tray: HWND, hwnd: u32, uid: u32) -> Option<bool> {
    let q = corner::question(SIZE, hwnd, uid);
    let c = COPYDATASTRUCT { dwData: A_PLACE, cbData: q.len() as u32, lpData: q.as_ptr() as *mut _ };
    let mut answer = 0;
    // SAFETY: `c` and `q` outlive the call.
    let sent = unsafe { SendMessageTimeoutW(tray, WM_COPYDATA, WPARAM(wide(hwnd) as usize), LPARAM(&raw const c as isize), SMTO_ABORTIFHUNG, ASK_MS, Some(&mut answer)) };
    (sent.0 != 0).then_some(answer != 0)
}

/// Every window, those for messages alone too, by its program's file name.
fn windows_by_program() -> HashMap<String, Vec<(HWND, u32)>> {
    let names: HashMap<u32, String> = programs::names();
    let mut out: HashMap<String, Vec<(HWND, u32)>> = HashMap::new();
    for parent in [None, Some(HWND_MESSAGE)] {
        let mut after = None;
        // SAFETY: plain queries.
        while let Ok(h) = unsafe { FindWindowExW(parent, after, None, None) } {
            let pid = process(h);
            if let Some(n) = names.get(&pid) {
                out.entry(n.to_lowercase()).or_default().push((h, pid));
            }
            after = Some(h);
        }
    }
    out
}

/// Takes the icons only Windows' taskbar holds; how many there were.
fn take_missing(shared: &Shared) -> usize {
    let Some(tray) = main_tray() else { return 0 };
    // Not under the lock: Explorer may be slow, and programs may be adding.
    let here: Vec<Id> = lock(&shared.corner).icons().iter().map(|i| i.id).collect();
    let windows = windows_by_program();
    let mut n = 0;
    for k in known() {
        // Those known by a GUID alone can't be asked for.
        let Some(uid) = k.choice.uid else { continue };
        let file = k.choice.program.rsplit(['\\', '/']).next().unwrap_or_default().to_lowercase();
        for (h, pid) in windows.get(&file).into_iter().flatten() {
            let hwnd = h.0 as isize as u32;
            if here.contains(&Id::Window(hwnd, uid)) || has(tray, hwnd, uid) != Some(true) {
                continue;
            }
            n += usize::from(lock(&shared.corner).take(held(&k, uid, *h, *pid)));
        }
    }
    if n > 0 {
        log::write(&format!("{n} icon(s) next to the clock taken over from Windows' taskbar"));
        shared.post.send(News::Corner);
    }
    n
}

fn held(k: &Known, uid: u32, h: HWND, pid: u32) -> Icon {
    let sub = HSTRING::from(format!(r"{SETTINGS}\{}", k.key));
    let sub = PCWSTR(sub.as_ptr());
    let picture = bytes(HKEY_CURRENT_USER, sub, w!("IconSnapshot")).and_then(|b| pictures::decode(&b, 64).ok()).map(|p| Arc::new(p.without_backing()));
    // An ordinary program lets every message in, so nothing can be told. One
    // that runs as administrator has opened only the one it waits for.
    // SAFETY: the pointer passing over an icon: what Windows sends itself.
    let callback =
        if of_an_administrator(pid) { only_open(&mut |m| unsafe { PostMessageW(Some(h), m, WPARAM(uid as usize), LPARAM(WM_MOUSEMOVE as isize)) }.is_ok()) } else { None };
    Icon {
        id: Id::Window(h.0 as isize as u32, uid),
        hwnd: h.0 as isize as u32,
        uid,
        callback: callback.unwrap_or(0),
        picture,
        tip: text(HKEY_CURRENT_USER, sub, w!("InitialTooltip")).unwrap_or_default(),
        hidden: false,
        // Not known either; with this one it gets all it may be waiting for.
        version: corner::VERSION_3,
        program: k.choice.program.clone(),
    }
}

/// The one message a window lets in; none when it takes any.
fn only_open(lets_in: &mut dyn FnMut(u32) -> bool) -> Option<u32> {
    let mut open = (WM_USER..REGISTERED).filter(|m| lets_in(*m));
    let first = open.next()?;
    open.next().is_none().then_some(first)
}

/// We may not end it: it runs with more rights than we do.
fn of_an_administrator(pid: u32) -> bool {
    // SAFETY: the handle is closed here; nothing is done with it.
    unsafe {
        match OpenProcess(PROCESS_TERMINATE, false, pid) {
            Ok(h) => {
                let _ = windows::Win32::Foundation::CloseHandle(h);
                false
            }
            Err(e) => e.code() == ERROR_ACCESS_DENIED.to_hresult(),
        }
    }
}

/// The programs of icons that were only taken are asked to hand them in: only
/// they know where clicks go. The answer goes to the first window of the
/// class, so ours is put there first.
fn ask_silent(shared: &Shared, own: HWND) {
    let owners: Vec<u32> = {
        let c = lock(&shared.corner);
        let silent = c.silent();
        c.icons().iter().filter(|i| silent.contains(&i.id)).map(|i| process(window(i.hwnd))).collect()
    };
    // Explorer is what would have restarted: it isn't asked.
    // SAFETY: a plain query.
    let shell = process(unsafe { GetShellWindow() });
    let owners: Vec<u32> = owners.into_iter().filter(|p| *p != 0 && *p != shell).collect();
    if owners.is_empty() {
        return;
    }
    come_first(own);
    let message = created();
    let mut after = None;
    // The window that listens is often another one of the same program.
    // SAFETY: plain calls.
    unsafe {
        while let Ok(h) = FindWindowExW(None, after, None, None) {
            if owners.contains(&process(h)) {
                let _ = PostMessageW(Some(h), message, WPARAM(0), LPARAM(0));
            }
            after = Some(h);
        }
    }
}

/// Lets go of taken icons Windows let go of, and takes new ones.
fn follow(shared: &Shared, own: HWND) {
    let Some(tray) = main_tray() else { return };
    let taken = lock(&shared.corner).taken();
    let gone: Vec<Id> = taken.into_iter().filter(|(_, h, uid)| has(tray, *h, *uid) == Some(false)).map(|t| t.0).collect();
    if !gone.is_empty() && lock(&shared.corner).let_go(&gone) {
        shared.post.send(News::Corner);
    }
    if take_missing(shared) > 0 {
        ask_silent(shared, own);
    }
}

/// Whether the shell is another one than before: Explorer started anew. The
/// same call comes when only the scale of a screen has changed, and from the
/// host here.
pub fn shell() -> isize {
    taskbar::main_tray().map_or(0, |h| h.0 as isize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_one_message_let_in_is_the_icons() {
        assert_eq!(only_open(&mut |m| m == 0xB00), Some(0xB00));
        assert_eq!(only_open(&mut |_| false), None);
        // One that takes anything isn't flooded with guesses.
        let mut sent = 0;
        assert_eq!(
            only_open(&mut |_| {
                sent += 1;
                true
            }),
            None
        );
        assert_eq!(sent, 2);
    }

    #[test]
    fn handles_keep_their_sign_and_plain_paths_stay() {
        assert_eq!((wide(5), wide(0xFFFF_0001)), (5, -65535));
        assert_eq!(whole_path(r"D:\a.exe"), r"D:\a.exe");
    }
}
