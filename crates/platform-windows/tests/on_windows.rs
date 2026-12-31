//! What can be tried without a graphics card. These tests ask Windows itself;
//! they also run on Wine: see TESTING.md.
#![cfg(windows)]

use std::cell::RefCell;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use hdx_core::RectI;
use hdx_core::band;
use hdx_core::corner::{self, Click, Id};
use hdx_platform_windows::corner::Host;
use hdx_platform_windows::window::{self, IslandWindows};
use hdx_platform_windows::{Handle, News, Post, clipboard, desktop, finder, icons, monitor, programs, system, taskbar};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

/// The message a made-up program wants its icon's clicks as.
const CALLED: u32 = WM_APP + 77;

thread_local! {
    static HEARD: RefCell<Option<Sender<(usize, isize)>>> = const { RefCell::new(None) };
}

unsafe extern "system" fn procedure(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m == CALLED {
        HEARD.with_borrow(|s| {
            if let Some(s) = s {
                let _ = s.send((wp.0, lp.0));
            }
        });
        return LRESULT(0);
    }
    if m == WM_DESTROY {
        unsafe { PostQuitMessage(0) };
    }
    unsafe { DefWindowProcW(h, m, wp, lp) }
}

/// A program with a window of its own, on a thread of its own.
fn program() -> (Handle, HWND, Receiver<(usize, isize)>) {
    let (say, hear) = channel();
    let (tell, heard) = channel();
    std::thread::spawn(move || unsafe {
        HEARD.set(Some(tell));
        let class = w!("Islera.Test.Program");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(procedure), lpszClassName: class, ..Default::default() });
        let h = CreateWindowExW(WINDOW_EX_STYLE(0), class, w!("Program"), WS_OVERLAPPEDWINDOW, 0, 0, 100, 100, None, None, None, None).unwrap();
        say.send(h.0 as isize).unwrap();
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            DispatchMessageW(&m);
        }
    });
    let h = HWND(hear.recv().unwrap() as *mut _);
    (h.into(), h, heard)
}

/// Windows of the island are looked for by their class: those of one test
/// must not be found by another.
static ISLAND: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn alone_with_the_island() -> std::sync::MutexGuard<'static, ()> {
    ISLAND.lock().unwrap_or_else(|e| e.into_inner())
}

/// What `Shell_NotifyIcon` sends to the taskbar.
fn call(op: u32, h: HWND, flags: u32, icon: u32, tip: &str, version: u32) -> Vec<u8> {
    let mut b = vec![0u8; 8 + 956];
    let mut put = |at: usize, v: u32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
    put(0, 0x3475_3423);
    put(4, op);
    for (at, v) in [(0, 956), (4, h.0 as usize as u32), (8, 7), (12, flags), (16, CALLED), (20, icon), (800, version)] {
        put(8 + at, v);
    }
    for (i, u) in tip.encode_utf16().enumerate() {
        b[8 + 24 + i * 2..][..2].copy_from_slice(&u.to_le_bytes());
    }
    b
}

fn send(to: HWND, from: HWND, bytes: &[u8]) -> isize {
    let c = COPYDATASTRUCT { dwData: 1, cbData: bytes.len() as u32, lpData: bytes.as_ptr() as *mut _ };
    unsafe { SendMessageW(to, WM_COPYDATA, Some(WPARAM(from.0 as usize)), Some(LPARAM(&raw const c as isize))).0 }
}

fn news() -> (Post, Receiver<News>) {
    Post::new(HWND::default().into())
}

/// The first news that `wanted` takes, within `secs` seconds.
fn wait<T>(news: &Receiver<News>, secs: u64, mut wanted: impl FnMut(News) -> Option<T>) -> Option<T> {
    let until = Instant::now() + Duration::from_secs(secs);
    while let Some(left) = until.checked_duration_since(Instant::now()) {
        if let Ok(n) = news.recv_timeout(left)
            && let Some(t) = wanted(n)
        {
            return Some(t);
        }
    }
    None
}

#[test]
fn the_dock_s_strip_changes_while_our_window_stands_before_the_taskbar() {
    use hdx_core::config::DockEdge;
    let _one = alone_with_the_island();
    let windows = IslandWindows::dock().unwrap();
    let screen = desktop::display(false).unwrap().rect;
    let foot = |h: i32| Some(RectI { top: screen.bottom - h, ..screen });
    let before = taskbar::kept_below(screen);
    let held = taskbar::hold(windows.seen, None, foot(58), DockEdge::Bottom);
    let kept = taskbar::kept_below(screen);
    // As in the app: ours stands before Windows' taskbar while that is hidden.
    struct Back(Option<HWND>);
    impl Drop for Back {
        fn drop(&mut self) {
            if let Some(h) = self.0 {
                let _ = unsafe { ShowWindow(h, SW_SHOWNA) };
            }
        }
    }
    let theirs = unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) }.ok().filter(|h| unsafe { IsWindowVisible(*h) }.as_bool());
    let _back = Back(theirs);
    if let Some(h) = theirs {
        let _ = unsafe { ShowWindow(h, SW_HIDE) };
    }
    let first = || {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()).unwrap(), Some(&mut pid)) };
        pid
    };
    let (post, _news) = news();
    let host = Host::start(post).unwrap();
    host.stay_first();
    let ours = first() == std::process::id();
    let held = taskbar::hold(windows.seen, held, foot(40), DockEdge::Bottom);
    // Ours is the first again.
    let still = first() == std::process::id();
    std::thread::sleep(Duration::from_millis(500));
    let less = taskbar::kept_below(screen);
    taskbar::hold(windows.seen, held, None, DockEdge::Bottom);
    drop(host);
    // Wine without a desktop keeps nothing free for anybody.
    if kept != before {
        assert_eq!(less, kept.map(|k| k - 18));
        assert!(ours && still, "{ours} {still}");
    }
}

#[test]
fn a_program_s_icon_comes_to_the_dock_and_hears_its_clicks() {
    let (post, news) = news();
    let host = Host::start(post).unwrap();
    let tray = unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) }.expect("the window programs look for");
    let (_, h, heard) = program();
    let icon = unsafe { LoadIconW(None, IDI_APPLICATION) }.unwrap();
    // It comes, with its picture and what it says of itself.
    assert_eq!(send(tray, h, &call(corner::ADD, h, 7, icon.0 as usize as u32, "Merhaba\nikinci satır", 0)), 1);
    assert!(wait(&news, 3, |n| (n == News::Corner).then_some(())).is_some());
    // On a real desktop those of other programs come too.
    let icons: Vec<_> = host.icons().into_iter().filter(|i| i.id == Id::Window(h.0 as usize as u32, 7)).collect();
    assert_eq!(icons.len(), 1);
    assert_eq!(icons[0].name(), "Merhaba");
    assert!(icons[0].picture.as_ref().is_some_and(|p| p.width > 0));
    assert!(icons[0].program.to_lowercase().ends_with(".exe"), "{}", icons[0].program);
    // Clicks arrive as the program asked for them.
    for click in [Click::Left, Click::Right, Click::Double] {
        assert!(host.click(&icons[0], click, (30, 40)));
        for want in corner::messages(icons[0].version, click, 7, 30, 40) {
            assert_eq!(heard.recv_timeout(Duration::from_secs(3)).unwrap(), want, "{click:?}");
        }
    }
    // Where it is can be asked.
    host.stand(RectI { left: 100, top: 1000, right: 180, bottom: 1040 });
    let ask = corner::question(1, h.0 as usize as u32, 7);
    let c = COPYDATASTRUCT { dwData: 3, cbData: ask.len() as u32, lpData: ask.as_ptr() as *mut _ };
    let at = unsafe { SendMessageW(tray, WM_COPYDATA, Some(WPARAM(0)), Some(LPARAM(&raw const c as isize))).0 };
    assert_eq!((at as u16, (at >> 16) as u16), (100, 1000));
    // How far a download has come, and a sign on the button, as
    // `ITaskbarList3` sends them.
    let band = HWND(unsafe { GetPropW(tray, w!("TaskbandHWND")) }.0);
    let say = |m: u32, v: isize| unsafe { SendMessageW(band, m, Some(WPARAM(h.0 as usize)), Some(LPARAM(v))) };
    say(band::VALUE, 0x8000);
    say(band::SIGN, icon.0 as isize);
    assert!(wait(&news, 3, |n| matches!(n, News::Buttons(false)).then_some(())).is_some());
    let buttons = host.buttons();
    assert_eq!(buttons.len(), 1);
    assert_eq!(buttons[0].0, h.0 as u64);
    assert!(buttons[0].1.progress.is_some_and(|p| (p.part - 0.5).abs() < 0.01) && buttons[0].1.sign.is_some());
    say(band::STATE, 0);
    say(band::SIGN, 0);
    assert!(host.buttons().is_empty());
    // A window put on the taskbar or taken off it is told in a message of its own.
    say(unsafe { RegisterWindowMessageW(w!("SHELLHOOK")) }, 0);
    assert!(wait(&news, 3, |n| matches!(n, News::Buttons(true)).then_some(())).is_some());
    say(band::STATE, 1);
    assert_eq!(host.buttons()[0].1.progress.unwrap().goes, band::Goes::Busy);
    // Its program ends without a word.
    unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert!(host.buttons().is_empty());
    assert!(host.sweep());
    assert!(host.icons().iter().all(|i| i.id != icons[0].id) && !host.click(&icons[0], Click::Left, (0, 0)));
    // Gone, it leaves no window behind.
    drop(host);
    let left = unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) };
    assert!(left.is_err() || left != Ok(tray));
}

#[test]
fn every_pair_of_windows_can_be_made_moved_and_taken_down() {
    let _alone = alone_with_the_island();
    for make in [IslandWindows::new, IslandWindows::dock, IslandWindows::start, IslandWindows::panel, IslandWindows::menu] {
        let mut w = make().unwrap();
        w.place(RectI { left: 10, top: 10, right: 410, bottom: 110 }, RectI { left: 100, top: 20, right: 300, bottom: 60 });
        w.show(true);
        w.raise();
        w.opacity(120);
        let mut r = windows::Win32::Foundation::RECT::default();
        let felt = HWND(unsafe { std::mem::transmute::<Handle, isize>(w.felt) } as *mut _);
        unsafe { GetWindowRect(felt, &mut r) }.unwrap();
        assert_eq!((r.left, r.top, r.right, r.bottom), (100, 20, 300, 60));
        assert!(unsafe { IsWindowVisible(felt) }.as_bool());
        w.show(false);
        drop(w);
        assert!(!unsafe { IsWindow(Some(felt)) }.as_bool());
    }
}

#[test]
fn what_is_asked_of_windows_is_answered() {
    let d = desktop::display(false).expect("a screen");
    assert!(d.rect.width() > 0 && d.scale >= 1.0);
    let _ = (desktop::pointer(), desktop::fullscreen(d.rect), desktop::game_in_front(&[]), desktop::accent());
    let _ = (taskbar::front(), taskbar::windows_now(), taskbar::pins_now());
    let _ = (system::battery(), system::animations_on(), system::transparency_on());
    assert!(!system::locale().is_empty() && !system::windows_build().is_empty());
    assert!((2020..2200).contains(&system::local_time().date.year));
    let used = system::own_usage();
    assert!(used.memory > 0 && used.own > 0 && used.cpu < 60_000);
    let mut watch = programs::Watch::default();
    watch.look(4);
    std::thread::sleep(Duration::from_millis(200));
    assert!(watch.look(4).len() <= 4);
}

#[test]
fn a_window_of_a_program_is_among_those_on_the_dock() {
    let (_, h, _heard) = program();
    unsafe {
        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
    }
    let (post, news) = news();
    taskbar::look(post, true, Vec::new());
    let (pins, open) = wait(&news, 20, |n| if let News::Dock(p, w, _) = n { Some((p, w)) } else { None }).expect("an answer");
    assert!(pins.is_some());
    // Those of this very program are left out, as Islera's own would be.
    assert!(open.iter().all(|w| w.id != h.0 as u64));
    unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
}

/// Not a test of its own: the process that reads pictures, for the one below.
#[test]
fn picture_reader() {
    if std::env::var_os("ISLERA_READER").is_some() {
        icons::reader();
    }
}

#[test]
fn pictures_programs_and_measurements_come_by_themselves() {
    // As the program does it: by a process of its own.
    // SAFETY: set before any other thread of this test reads it.
    unsafe { std::env::set_var("ISLERA_READER", "1") };
    icons::read_elsewhere(&["--exact", "picture_reader", "--nocapture", "--test-threads=1"]);
    let (post, news) = news();
    let explorer = r"C:\windows\explorer.exe".to_string();
    icons::for_dock(post.clone(), vec![explorer.clone()]);
    let p = wait(&news, 20, |n| match n {
        News::DockPicture(of, p) if of == explorer => Some(Some(p)),
        News::NoDockPicture(of) if of == explorer => Some(None),
        _ => None,
    });
    let p = p.expect("a picture, or that there is none");
    assert!(p.is_none_or(|p| p.width.max(p.height) <= 128));
    // One that isn't there is told of too, and one is kept for the next time.
    icons::for_dock(post.clone(), vec![r"C:\nothing\here.exe".into(), explorer.clone()]);
    let mut heard = Vec::new();
    wait(&news, 20, |n| {
        if let News::DockPicture(of, _) | News::NoDockPicture(of) = n {
            heard.push(of);
        }
        (heard.len() == 2).then_some(())
    });
    heard.sort();
    assert_eq!(heard, [r"C:\nothing\here.exe".to_string(), explorer]);
    // Windows' own settings are always among what can be found.
    finder::read(post.clone(), true);
    assert!(wait(&news, 30, |n| if let News::Found(all) = n { all.iter().any(|t| t.target == "ms-settings:bluetooth").then_some(()) } else { None }).is_some());
    let s = monitor::Sampler::start(post, 200);
    let mut seen = 0;
    assert!(wait(&news, 20, |n| matches!(n, News::Monitor(_)).then(|| seen += 1).filter(|()| seen == 2)).is_some());
    drop(s);
}

#[test]
fn what_is_copied_can_be_read_again() {
    let (_, h, _heard) = program();
    let words = "Islera: çğıöşü İ 🙂";
    clipboard::write(h.into(), words).unwrap();
    assert_eq!(clipboard::read(Some(h.into()), false).as_deref(), Some(words));
    unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
}

/// Not a test of its own: another version of the program, for the one below.
#[test]
fn another_copy() {
    if std::env::var_os("ISLERA_ANOTHER").is_none() {
        return;
    }
    let Ok(system::Copies::Alone(only, false)) = system::only_one(false, None) else { std::process::exit(3) };
    let w = IslandWindows::new().unwrap();
    let mut m = MSG::default();
    while unsafe { GetMessageW(&mut m, None, 0, 0) }.0 > 0 {
        unsafe { DispatchMessageW(&m) };
        while let Some((_, e)) = window::next_event() {
            if e == window::Event::End {
                // It gives everything back first, which takes a moment.
                std::thread::sleep(Duration::from_millis(700));
                drop((w, only));
                std::process::exit(7);
            }
        }
    }
}

#[test]
fn a_new_version_takes_the_place_of_the_old_one() {
    let _alone = alone_with_the_island();
    let dir = std::env::temp_dir().join("islera-another");
    std::fs::create_dir_all(&dir).unwrap();
    let other = dir.join("older.exe");
    let own = std::env::current_exe().unwrap();
    std::fs::copy(&own, &other).unwrap();
    // What it needs lies beside the program where the system has none.
    if let Some(p) = own.parent().map(|p| p.join("coremessaging.dll")).filter(|p| p.is_file()) {
        std::fs::copy(p, dir.join("coremessaging.dll")).unwrap();
    }
    let run = |program: &std::path::Path| {
        let mut child = std::process::Command::new(program).args(["--exact", "another_copy", "--test-threads=1"]).env("ISLERA_ANOTHER", "1").spawn().unwrap();
        let until = Instant::now() + Duration::from_secs(20);
        while unsafe { FindWindowW(window::ISLAND_CLASS, None) }.is_err() {
            assert!(Instant::now() < until && child.try_wait().unwrap().is_none(), "the other copy didn't start");
            std::thread::sleep(Duration::from_millis(50));
        }
        child
    };
    let mut child = run(&other);
    let copies = system::only_one(false, None).unwrap();
    assert!(matches!(copies, system::Copies::Alone(_, true)), "the older one makes room");
    assert_eq!(child.wait().unwrap().code(), Some(7), "and ends as it does with the session");

    // The same file: just a second start, unless that one has put us in its place.
    drop(copies);
    let mut child = run(&own);
    assert!(matches!(system::only_one(false, None).unwrap(), system::Copies::Running));
    let copies = system::only_one(false, Some(child.id())).unwrap();
    assert!(matches!(copies, system::Copies::Alone(_, true)), "it makes room when it was told to");
    assert_eq!(child.wait().unwrap().code(), Some(7));
}

#[test]
fn the_panels_are_served_whatever_this_machine_has() {
    let (post, news) = news();
    let switches = hdx_platform_windows::switches::Panel::start(post.clone());
    assert!(wait(&news, 30, |n| if let News::Switches(_) = n { Some(()) } else { None }).is_some());
    drop(switches);
    let reader = hdx_platform_windows::notices::Reader::start(post);
    assert!(wait(&news, 30, |n| if let News::Notices(_) = n { Some(()) } else { None }).is_some());
    drop(reader);
}

#[test]
fn the_windows_key_goes_to_the_dock_and_comes_back() {
    use hdx_platform_windows::window::{DockKey, Event, Pump};
    use hdx_platform_windows::winkey::{Wanted, Watch};
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    let _one = alone_with_the_island();
    let windows = IslandWindows::new().unwrap();
    let press = |keys: &[(VIRTUAL_KEY, bool)]| {
        for (k, up) in keys {
            let flags = if *up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
            let i = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: *k, dwFlags: flags, ..Default::default() } } };
            unsafe { SendInput(&[i], size_of::<INPUT>() as i32) };
            std::thread::sleep(Duration::from_millis(30));
        }
    };
    let pump = Pump::default();
    let heard = || {
        let until = Instant::now() + Duration::from_millis(400);
        let mut all = Vec::new();
        while Instant::now() < until {
            pump.run();
            while let Some((_, e)) = window::next_event() {
                if let Event::Dock(k) = e {
                    all.push(k);
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        all
    };
    let held = |k: VIRTUAL_KEY| unsafe { GetAsyncKeyState(i32::from(k.0)) } < 0;
    // With keys of their own, and where every spare key is somebody else's.
    for keys in [window::set_dock_keys(windows.felt), window::DockKeys::without(windows.felt)] {
        eprintln!("{keys:?}");
        let watch = Watch::start(Wanted { start: true, search: true, panels: true }, keys).expect("the hook");
        press(&[(VK_LWIN, false), (VK_LWIN, true)]);
        assert_eq!(heard(), [DockKey::Start]);
        assert!(!held(VK_LWIN), "it is let go");
        for (letter, k) in [(VK_A, DockKey::Quick), (VK_N, DockKey::Notices), (VK_S, DockKey::Search)] {
            press(&[(VK_LWIN, false), (letter, false), (letter, true), (VK_LWIN, true)]);
            assert_eq!(heard(), [k]);
            assert!(!held(VK_LWIN) && !held(letter));
        }
        press(&[(VK_CONTROL, false), (VK_ESCAPE, false), (VK_ESCAPE, true), (VK_CONTROL, true)]);
        assert_eq!(heard(), [DockKey::Start]);
        press(&[(VK_LWIN, false), (VK_E, false), (VK_E, true), (VK_LWIN, true)]);
        assert_eq!(heard(), [], "others stay with Windows");
        drop(watch);
        press(&[(VK_LWIN, false), (VK_LWIN, true)]);
        assert_eq!(heard(), [], "given back");
    }
    window::drop_dock_keys(windows.felt);
}
