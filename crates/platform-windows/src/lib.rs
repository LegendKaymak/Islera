//! Everything Islera asks of Windows 10 and 11. This is the only crate with
//! `unsafe` code; each block is a call into Windows whose contract is met
//! right where it is made. The rest of the program sees safe functions and
//! plain values, so a second platform is a second crate like this one.
#![cfg(windows)]

pub mod audio;
pub mod beat;
pub mod clipboard;
pub mod corner;
pub mod desktop;
pub mod dialogs;
pub mod finder;
pub mod frames;
pub mod graphics;
pub mod icons;
pub mod jumps;
pub mod leave;
pub mod liquid;
pub mod log;
pub mod logos;
pub mod media;
pub mod monitor;
pub mod net;
pub mod notices;
pub mod online;
pub mod osd;
mod package_icon;
mod paint;
pub mod pictures;
pub mod programs;
pub mod shelf;
mod shoulders;
pub mod switches;
pub mod system;
pub mod taskbar;
pub mod tools;
pub mod tray;
pub mod update;
pub mod wallpapers;
pub mod watch;
pub mod window;
pub mod winkey;

pub use windows::core::{Error, Result};

use std::sync::mpsc::{Receiver, Sender, channel};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// What services on other threads have to tell.
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    Media(Option<hdx_media::Track>),
    /// Level (0 to 1) and mute.
    Volume(f32, bool),
    AudioDevice,
    Monitor(hdx_system_monitor::Raw),
    /// The busiest programs.
    Programs(Vec<programs::Program>),
    /// What the search can find now.
    Found(Vec<finder::Thing>),
    /// The colour of the desktop's picture.
    Wallpaper(Option<hdx_core::Rgba>),
    /// A page's logo, by host.
    Logo(String, hdx_renderer::Picture),
    /// It couldn't be had.
    NoLogo(String),
    /// The keyboard's language: its sign and its own name.
    Language(String, String),
    /// Whether the microphone hears.
    Microphone(bool),
    Internet(bool),
    /// An app's own list for its menu, with the ticket it was asked for
    /// with; then the pictures of what is in it, by group and place.
    Jumps(u64, Vec<hdx_core::jumps::Group>),
    JumpPicture(u64, (usize, usize), hdx_renderer::Picture),
    /// The newest release, if there is one, or why that isn't known; and a
    /// newer version once it lies beside this one.
    Latest(std::result::Result<Option<hdx_core::update::Release>, &'static str>),
    Fetched(std::result::Result<update::Waiting, &'static str>),
    /// How the connection is when it is first looked at.
    Online(bool),
    /// Where the machine is, or why that isn't known.
    Located(std::result::Result<(f64, f64), &'static str>),
    /// A program's small icon for the Start menu, by what opens it.
    StartPicture(String, hdx_renderer::Picture),
    Weather(String, std::result::Result<hdx_core::weather::Report, &'static str>),
    /// Title, artist, and the song's words.
    Lyrics(String, String, Vec<hdx_core::lyrics::Line>),
    Shelf(shelf::Drag),
    ShelfPicture(String, hdx_renderer::Picture),
    ShelfGone(String),
    /// A screenshot was kept there, or why not.
    Shot(std::result::Result<String, &'static str>),
    /// How far a conversion has come.
    Progress(f32),
    /// From a file, a new one, or why not.
    Converted(String, std::result::Result<String, (&'static str, String)>),
    /// The text that was copied last.
    Copied(String),
    /// The programs' icons next to the clock are not the same any more.
    Corner,
    /// Nor is what they say of their buttons; or they put a window on the
    /// taskbar or took one off, if that is `true`.
    Buttons(bool),
    /// About desktop pictures.
    Walls(wallpapers::News),
    /// Pictures a second on the screen that is counted.
    Frames(Option<f32>),
    /// The machine's switches, while a panel shows them.
    Switches(hdx_core::panel::Switches),
    /// What programs have told; `None` where Windows doesn't let us read it.
    Notices(Option<Vec<hdx_core::panel::Notice>>),
    /// For the dock: Windows' pins when asked for, the open windows, and the
    /// names that were looked for, by what they open.
    Dock(Option<Vec<hdx_core::dock::Pin>>, Vec<hdx_core::dock::Window>, Vec<(String, String)>),
    /// A dock button's picture, by what it shows.
    DockPicture(String, hdx_renderer::Picture),
    NoDockPicture(String),
}

/// A window, as a value other threads may hold.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Handle(pub(crate) isize);

impl Handle {
    pub(crate) fn hwnd(self) -> HWND {
        HWND(self.0 as *mut _)
    }
}

impl From<HWND> for Handle {
    fn from(h: HWND) -> Self {
        Handle(h.0 as isize)
    }
}

/// Sends news to the main thread and wakes it.
#[derive(Clone)]
pub struct Post {
    tx: Sender<News>,
    to: Handle,
}

impl Post {
    pub fn new(to: Handle) -> (Post, Receiver<News>) {
        let (tx, rx) = channel();
        (Post { tx, to }, rx)
    }

    pub fn send(&self, n: News) {
        if self.tx.send(n).is_ok() {
            // SAFETY: a plain post; when the window is gone it just fails.
            let _ = unsafe { PostMessageW(Some(self.to.hwnd()), window::WM_APP_WAKE, WPARAM(0), LPARAM(0)) };
        }
    }
}

/// This thread gives way to every other.
fn quietly() {
    use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_LOWEST};
    // SAFETY: the thread's own handle.
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST) };
}

/// A thread with an apartment, as the shell's extensions want it.
fn in_apartment(name: &str, f: impl FnOnce() + Send + 'static) {
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize};
    let r = std::thread::Builder::new().name(name.into()).spawn(move || {
        // SAFETY: the first COM call of a new thread, ended on it too.
        let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        f();
        if com.is_ok() {
            // SAFETY: as above.
            unsafe { CoUninitialize() };
        }
    });
    if let Err(e) = r {
        log::write(&format!("thread {name}: {e}"));
    }
}

/// A thread ready for COM.
fn spawn(name: &str, f: impl FnOnce() + Send + 'static) {
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
    let r = std::thread::Builder::new().name(name.into()).spawn(move || {
        // SAFETY: the first COM call of a new thread.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        f();
    });
    if let Err(e) = r {
        log::write(&format!("thread {name}: {e}"));
    }
}
