//! The icon beside the clock and its menu. After PixelPerch
//! `src/window/tray.rs` (MIT).

use windows::Win32::Foundation::POINT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, LoadIconW, MF_SEPARATOR, MF_STRING, SetForegroundWindow, TPM_BOTTOMALIGN, TPM_NONOTIFY, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TrackPopupMenu,
};
use windows::core::{HSTRING, PCWSTR};

use crate::Handle;
use crate::window::WM_APP_TRAY;

pub struct Tray(Handle);

impl Tray {
    /// Not there before `add`.
    pub fn new(h: Handle) -> Self {
        Self(h)
    }

    fn data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.0.hwnd(), uID: 1, ..Default::default() }
    }

    /// Also after Explorer restarted, which forgets every icon. False when it
    /// has no time for it, as right after signing in.
    pub fn add(&self) -> bool {
        let mut d = self.data();
        d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        d.uCallbackMessage = WM_APP_TRAY;
        // Its version too: which one runs is seen by pointing at it.
        for (to, c) in d.szTip.iter_mut().zip(concat!("Islera ", env!("CARGO_PKG_VERSION")).encode_utf16()) {
            *to = c;
        }
        // SAFETY: `d` announces its size; the icon belongs to the exe.
        unsafe {
            if let Ok(i) = GetModuleHandleW(None) {
                d.hIcon = LoadIconW(Some(i.into()), PCWSTR(1 as _)).unwrap_or_default();
            }
            // One that is there already can only be changed.
            Shell_NotifyIconW(NIM_ADD, &d).as_bool() || Shell_NotifyIconW(NIM_MODIFY, &d).as_bool()
        }
    }

    /// Shows `items` at the pointer ("" is a line) and gives the chosen one.
    pub fn menu(&self, items: &[&str]) -> Option<usize> {
        // SAFETY: the menu is ours and destroyed here; the window is ours.
        unsafe {
            let menu = CreatePopupMenu().ok()?;
            for (i, s) in items.iter().enumerate() {
                let _ = if s.is_empty() { AppendMenuW(menu, MF_SEPARATOR, 0, None) } else { AppendMenuW(menu, MF_STRING, i + 1, &HSTRING::from(*s)) };
            }
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            // Without this the menu stays when one clicks elsewhere.
            let _ = SetForegroundWindow(self.0.hwnd());
            let got = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, p.x, p.y, None, self.0.hwnd(), None);
            let _ = DestroyMenu(menu);
            usize::try_from(got.0).ok()?.checked_sub(1)
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        // SAFETY: as in `add`.
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &self.data()) };
    }
}
