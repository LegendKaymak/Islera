//! Looks after what Windows tells nobody about: the keyboard's language,
//! the microphone's mute and the internet. It only asks for their state.

use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Duration;

use windows::Win32::Foundation::HWND;
use windows::Win32::Globalization::{GetLocaleInfoEx, LCIDToLocaleName, LOCALE_SNATIVELANGUAGENAME};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eCapture, eConsole};
use windows::Win32::NetworkManagement::IpHelper::GetNetworkConnectivityHint;
use windows::Win32::Networking::WinSock::{
    NL_NETWORK_CONNECTIVITY_HINT, NetworkConnectivityLevelHintHidden, NetworkConnectivityLevelHintLocalAccess, NetworkConnectivityLevelHintNone,
    NetworkConnectivityLevelHintUnknown,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
use windows::core::PCWSTR;

use crate::{News, Post, spawn};

/// Which of them are wanted, and how often the keys are looked at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wanted {
    pub language: bool,
    pub microphone: bool,
    pub internet: bool,
    pub every_ms: u32,
}

/// Looks until it is dropped.
pub struct Watch(#[allow(dead_code)] Sender<()>);

/// The internet is asked for this rarely.
const SLOW_MS: u32 = 1_500;
/// No key and no pointer for so long: nobody is there.
const AWAY_MS: u32 = 5_000;

impl Watch {
    /// Nothing to look at needs no thread.
    pub fn start(post: Post, w: Wanted) -> Option<Self> {
        if !(w.language || w.microphone || w.internet) {
            return None;
        }
        let (stop, stopped) = channel();
        spawn("watch", move || {
            let every = w.every_ms.max(50);
            let mut language = language();
            // SAFETY: a plain COM call on a thread ready for COM.
            let devices: Option<IMMDeviceEnumerator> = w.microphone.then(|| unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok()).flatten();
            // Kept between looks; asked for anew now and then, as the
            // microphone in use may be another one by then.
            let mut mic = devices.as_ref().and_then(microphone);
            let mut hears = mic.as_ref().and_then(hears);
            let mut online = internet();
            if let Some(now) = online.filter(|_| w.internet) {
                post.send(News::Online(now));
            }
            // It has to say the same twice: a change of networks is no loss.
            let mut maybe = online;
            let mut since = 0;
            loop {
                // With nobody at the machine there is less to look at.
                let every = if idle_ms() > AWAY_MS { every.max(500) } else { every };
                if stopped.recv_timeout(Duration::from_millis(u64::from(every))) != Err(RecvTimeoutError::Timeout) {
                    return;
                }
                if w.language {
                    let new = self::language();
                    // Each window may have its own; going to another one is
                    // no change of the language.
                    if let (Some((a, old)), Some((b, id))) = (language, new)
                        && a == b
                        && old != id
                        && let Some((sign, name)) = name_of(id)
                    {
                        post.send(News::Language(sign, name));
                    }
                    language = new;
                }
                // A mute key is felt at once; the internet can wait.
                if devices.is_some() {
                    let new = mic.as_ref().and_then(self::hears);
                    if let (Some(a), Some(b)) = (hears, new)
                        && a != b
                    {
                        post.send(News::Microphone(b));
                    }
                    hears = new;
                }
                since += every;
                if since < SLOW_MS {
                    continue;
                }
                since = 0;
                mic = devices.as_ref().and_then(microphone);
                if w.internet
                    && let Some(new) = internet()
                {
                    if maybe == Some(new) && online != Some(new) {
                        if online.is_some() {
                            post.send(News::Internet(new));
                        }
                        online = Some(new);
                    }
                    maybe = Some(new);
                }
            }
        });
        Some(Self(stop))
    }
}

/// How long ago the last key was pressed or the pointer moved.
pub(crate) fn idle_ms() -> u32 {
    let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: `i` announces its size; both count the same milliseconds.
    unsafe { if GetLastInputInfo(&mut i).as_bool() { GetTickCount().wrapping_sub(i.dwTime) } else { 0 } }
}

/// The window in front and the language its keyboard writes.
fn language() -> Option<(HWND, u16)> {
    // SAFETY: plain calls; a window that has gone gives no thread.
    unsafe {
        let front = GetForegroundWindow();
        let thread = GetWindowThreadProcessId(front, None);
        let id = GetKeyboardLayout(thread).0 as usize as u16;
        (thread != 0 && id != 0).then_some((front, id))
    }
}

/// "TR" and "Türkçe".
fn name_of(id: u16) -> Option<(String, String)> {
    let text = |b: &[u16], n: i32| String::from_utf16_lossy(&b[..(n.max(1) - 1) as usize]);
    let (mut locale, mut name) = ([0u16; 85], [0u16; 85]);
    // SAFETY: the buffers carry their own lengths, and the locale's name
    // ends with a zero where Windows wrote it.
    let (a, b) = unsafe {
        let a = LCIDToLocaleName(u32::from(id), Some(&mut locale), 0);
        if a <= 1 {
            return None;
        }
        (a, GetLocaleInfoEx(PCWSTR(locale.as_ptr()), LOCALE_SNATIVELANGUAGENAME, Some(&mut name)))
    };
    let sign = text(&locale, a).split('-').next()?.to_uppercase();
    let name = text(&name, b);
    Some((sign, name))
}

/// The microphone in use. Asking doesn't open it.
fn microphone(devices: &IMMDeviceEnumerator) -> Option<IAudioEndpointVolume> {
    // SAFETY: plain COM calls.
    unsafe { devices.GetDefaultAudioEndpoint(eCapture, eConsole).ok()?.Activate(CLSCTX_ALL, None).ok() }
}

/// Whether it isn't muted.
fn hears(v: &IAudioEndpointVolume) -> Option<bool> {
    // SAFETY: a plain COM call.
    Some(!unsafe { v.GetMute() }.ok()?.as_bool())
}

/// What Windows thinks of the connection; nothing is sent to find out.
fn internet() -> Option<bool> {
    let mut h = NL_NETWORK_CONNECTIVITY_HINT::default();
    // SAFETY: `h` is a valid place to write to.
    unsafe { GetNetworkConnectivityHint(&mut h) }.ok().ok()?;
    let l = h.ConnectivityLevel;
    if l == NetworkConnectivityLevelHintUnknown || l == NetworkConnectivityLevelHintHidden {
        return None;
    }
    Some(l != NetworkConnectivityLevelHintNone && l != NetworkConnectivityLevelHintLocalAccess)
}
