//! Text to and from Windows' clipboard. What is left out of the history
//! follows PixelPerch `src/clipboard/watch.rs` (MIT): whatever a password
//! manager or a private window marks.

use windows::Win32::Foundation::{HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
    RemoveClipboardFormatListener, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::core::{Error, Result, w};

use crate::{Handle, News, Post};

/// Longer texts are no use in a list and would only hold memory.
const MOST: usize = 200_000;

/// Tells `to` when something was copied, or stops doing so.
pub fn watch(to: Handle, on: bool) {
    // SAFETY: our own window.
    let _ = unsafe { if on { AddClipboardFormatListener(to.hwnd()) } else { RemoveClipboardFormatListener(to.hwnd()) } };
}

/// What was just copied, for the history, as `News::Copied`. The program it
/// comes from may only make the text now, and take its time over it (a large
/// table, say): that must not hold the island up.
pub fn read_later(post: Post) {
    crate::spawn("clipboard", move || {
        if let Some(t) = read(None, true) {
            post.send(News::Copied(t));
        }
    });
}

struct Open;

impl Open {
    /// Another program may have it open for a moment.
    fn new(h: Option<Handle>) -> Option<Self> {
        for i in 0..4 {
            // SAFETY: closed on drop.
            if unsafe { OpenClipboard(h.map(Handle::hwnd)) }.is_ok() {
                return Some(Self);
            }
            if i < 3 {
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
        }
        None
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: it is open.
        let _ = unsafe { CloseClipboard() };
    }
}

/// The text on the clipboard. With `history`, `None` as well when its owner
/// doesn't want it kept.
pub fn read(h: Option<Handle>, history: bool) -> Option<String> {
    let _open = Open::new(h)?;
    // SAFETY: the clipboard is open; its memory is only read while locked and
    // up to the size Windows gives.
    unsafe {
        if history {
            let has = |name| IsClipboardFormatAvailable(RegisterClipboardFormatW(name)).is_ok();
            if has(w!("ExcludeClipboardContentFromMonitorProcessing")) || has(w!("Clipboard Viewer Ignore")) {
                return None;
            }
            let may = GetClipboardData(RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"))).ok();
            if let Some(m) = may.map(|m| HGLOBAL(m.0))
                && GlobalSize(m) >= 4
            {
                let p = GlobalLock(m).cast::<u32>();
                let no = !p.is_null() && p.read_unaligned() == 0;
                let _ = GlobalUnlock(m);
                if no {
                    return None;
                }
            }
        }
        let m = HGLOBAL(GetClipboardData(CF_UNICODETEXT.0.into()).ok()?.0);
        let p = GlobalLock(m).cast::<u16>();
        if p.is_null() {
            return None;
        }
        let all = std::slice::from_raw_parts(p, (GlobalSize(m) / 2).min(MOST));
        let end = all.iter().position(|c| *c == 0).unwrap_or(all.len());
        let text = String::from_utf16_lossy(&all[..end]);
        let _ = GlobalUnlock(m);
        Some(text)
    }
}

pub fn write(h: Handle, text: &str) -> Result<()> {
    let _open = Open::new(Some(h)).ok_or_else(Error::from_thread)?;
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    // SAFETY: the block has room for `wide`; Windows owns it once it is set.
    unsafe {
        EmptyClipboard()?;
        let m = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2)?;
        let p = GlobalLock(m).cast::<u16>();
        if p.is_null() {
            return Err(Error::from_thread());
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
        let _ = GlobalUnlock(m);
        SetClipboardData(CF_UNICODETEXT.0.into(), Some(HANDLE(m.0)))?;
    }
    Ok(())
}
