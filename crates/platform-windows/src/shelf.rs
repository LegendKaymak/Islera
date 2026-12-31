//! Files dragged onto the island, and out of it again, with the shell's
//! own pictures of them. After PixelPerch `src/shelf/drop.rs`,
//! `src/clipboard/dragout.rs` and `src/taskbar/drop.rs` (MIT).

use std::sync::atomic::{AtomicBool, Ordering};

use hdx_renderer::Picture;
use windows::Win32::Foundation::{DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, HGLOBAL, POINTL, S_OK, SIZE};
use windows::Win32::Graphics::Gdi::{BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, GetObjectW, HBITMAP, ReleaseDC};
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::{
    CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_NONE, DoDragDrop, IDropSource, IDropSource_Impl, IDropTarget, IDropTarget_Impl, RegisterDragDrop,
    ReleaseStgMedium,
};
use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP, IShellItemImageFactory, SHCreateDataObject, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY};
use windows::core::{BOOL, HRESULT, HSTRING, Ref, Result, implement};

use crate::{Handle, News, Post, log, spawn};

/// What a drag over the island tells.
#[derive(Clone, Debug, PartialEq)]
pub enum Drag {
    Over,
    Left,
    Dropped(Vec<String>),
}

/// A drag of ours is going on: it isn't taken for one that comes in.
static OURS: AtomicBool = AtomicBool::new(false);

fn hdrop_format() -> FORMATETC {
    FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 }
}

/// The files something dragged carries.
fn files_of(data: &IDataObject) -> Vec<String> {
    // SAFETY: the medium is released once; the list is read within it.
    unsafe {
        let Ok(mut m) = data.GetData(&hdrop_format()) else { return Vec::new() };
        let drop = HDROP(m.u.hGlobal.0);
        let n = DragQueryFileW(drop, u32::MAX, None);
        let files = (0..n.min(1000))
            .filter_map(|i| {
                let mut buf = vec![0u16; DragQueryFileW(drop, i, None) as usize + 1];
                let got = DragQueryFileW(drop, i, Some(&mut buf)) as usize;
                (got > 0).then(|| String::from_utf16_lossy(&buf[..got]))
            })
            .collect();
        ReleaseStgMedium(&mut m);
        files
    }
}

#[implement(IDropTarget)]
struct Target {
    post: Post,
    good: AtomicBool,
}

/// The files stay where they are: never a move.
fn taken(allowed: DROPEFFECT) -> DROPEFFECT {
    if allowed.0 & DROPEFFECT_COPY.0 != 0 { DROPEFFECT_COPY } else { DROPEFFECT(allowed.0 & DROPEFFECT_LINK.0) }
}

impl Target_Impl {
    fn set(&self, effect: *mut DROPEFFECT) {
        // SAFETY: OLE passes a valid effect for the time of the call.
        if let Some(e) = unsafe { effect.as_mut() } {
            *e = if self.good.load(Ordering::Relaxed) { taken(*e) } else { DROPEFFECT_NONE };
        }
    }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _keys: MODIFIERKEYS_FLAGS, _pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let files = if OURS.load(Ordering::Relaxed) { Vec::new() } else { data.as_ref().map(files_of).unwrap_or_default() };
        self.good.store(!files.is_empty(), Ordering::Relaxed);
        if !files.is_empty() {
            self.post.send(News::Shelf(Drag::Over));
        }
        self.set(effect);
        Ok(())
    }

    fn DragOver(&self, _keys: MODIFIERKEYS_FLAGS, _pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.set(effect);
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        self.post.send(News::Shelf(Drag::Left));
        Ok(())
    }

    fn Drop(&self, data: Ref<IDataObject>, _keys: MODIFIERKEYS_FLAGS, _pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.set(effect);
        let files = if self.good.load(Ordering::Relaxed) { data.as_ref().map(files_of).unwrap_or_default() } else { Vec::new() };
        self.post.send(News::Shelf(if files.is_empty() { Drag::Left } else { Drag::Dropped(files) }));
        Ok(())
    }
}

/// Lets `h` take files. Needs OLE on this thread.
pub fn accept(h: Handle, post: Post) {
    let target: IDropTarget = Target { post, good: AtomicBool::new(false) }.into();
    // SAFETY: our own window; OLE keeps the target until the window goes.
    if let Err(e) = unsafe { RegisterDragDrop(h.hwnd(), &target) } {
        log::write(&format!("shelf: no drops: {e}"));
    }
}

#[implement(IDropSource)]
struct Source;

impl IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        if escape.as_bool() {
            DRAGDROP_S_CANCEL
        } else if keys.0 & MK_LBUTTON.0 == 0 {
            DRAGDROP_S_DROP
        } else {
            S_OK
        }
    }

    fn GiveFeedback(&self, _effect: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

/// A DROPFILES block: the header, then the paths, each ending in a zero, and
/// one more zero.
fn dropfiles(files: &[String]) -> Vec<u8> {
    let mut out = Vec::new();
    // pFiles, pt.x, pt.y, fNC, fWide
    for v in [20u32, 0, 0, 0, 1] {
        out.extend(v.to_le_bytes());
    }
    for f in files {
        out.extend(f.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
    }
    out.extend([0, 0]);
    out
}

/// Drags `files` out of the island, as copies; returns once dropped or
/// given up. A modal loop runs meanwhile.
pub fn drag_out(files: &[String]) -> Result<bool> {
    // SAFETY: the memory is handed to the data object, which frees it.
    unsafe {
        let obj: IDataObject = SHCreateDataObject(None, None, None)?;
        let bytes = dropfiles(files);
        let g: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
        let p = GlobalLock(g) as *mut u8;
        if !p.is_null() {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
            let _ = GlobalUnlock(g);
        }
        let medium = STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: g }, pUnkForRelease: std::mem::ManuallyDrop::new(None) };
        obj.SetData(&hdrop_format(), &medium, true)?;
        let source: IDropSource = Source.into();
        let mut effect = DROPEFFECT(0);
        OURS.store(true, Ordering::Relaxed);
        let done = DoDragDrop(&obj, &source, DROPEFFECT_COPY, &mut effect);
        OURS.store(false, Ordering::Relaxed);
        Ok(done == DRAGDROP_S_DROP)
    }
}

/// The shell's picture of a file: a thumbnail where there is one, its icon
/// otherwise; premultiplied BGRA.
pub(crate) fn picture_of(path: &str, px: i32) -> Result<Picture> {
    // SAFETY: the bitmap is ours to free; the buffer is as large as asked.
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
        let size = SIZE { cx: px, cy: px };
        let bmp = item.GetImage(size, SIIGBF_BIGGERSIZEOK).or_else(|_| item.GetImage(size, SIIGBF_ICONONLY))?;
        let read = pixels(bmp);
        let _ = DeleteObject(bmp.into());
        read
    }
}

/// A program's icon for the dock, as large as Windows has it and without
/// empty room around it.
pub(crate) fn icon_of(path: &str) -> Result<Picture> {
    const APPS: &str = "shell:AppsFolder\\";
    let path = &*crate::finder::as_it_is_now(path);
    if path.get(..APPS.len()).is_some_and(|s| s.eq_ignore_ascii_case(APPS))
        && let Some(p) = crate::package_icon::picture(&path[APPS.len()..])
    {
        return Ok(p);
    }
    // SAFETY: as in `picture_of`.
    let item = unsafe { SHCreateItemFromParsingName(&HSTRING::from(path), None) }?;
    if path.to_ascii_lowercase().ends_with(".lnk") {
        return icon_of_item(&item);
    }
    icon_from(&windows::core::Interface::cast(&item)?)
}

/// The same for a thing of the shell that may have no path.
pub(crate) fn icon_of_item(item: &windows::Win32::UI::Shell::IShellItem) -> Result<Picture> {
    if let Some(p) = crate::package_icon::item_id(item).and_then(|id| crate::package_icon::picture(&id)) {
        return Ok(p);
    }
    icon_from(&windows::core::Interface::cast(item)?)
}

fn icon_from(item: &IShellItemImageFactory) -> Result<Picture> {
    const MOST: SIZE = SIZE { cx: 256, cy: 256 };
    // SAFETY: as in `picture_of`.
    unsafe {
        // The icon itself, never a thumbnail; the largest there is.
        let bmp =
            item.GetImage(MOST, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK).or_else(|_| item.GetImage(MOST, SIIGBF_ICONONLY)).or_else(|_| item.GetImage(MOST, SIIGBF_BIGGERSIZEOK))?;
        let read = pixels(bmp);
        let _ = DeleteObject(bmp.into());
        read.map(|p| p.mixed().trimmed())
    }
}

/// A bitmap's pixels, from the top.
unsafe fn pixels(bmp: HBITMAP) -> Result<Picture> {
    // SAFETY: as in `picture_of`.
    unsafe {
        let mut b = BITMAP::default();
        if GetObjectW(bmp.into(), size_of::<BITMAP>() as i32, Some((&mut b as *mut BITMAP).cast())) == 0 || b.bmWidth <= 0 || b.bmHeight <= 0 {
            return Err(windows::core::Error::empty());
        }
        let (w, h) = (b.bmWidth, b.bmHeight);
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bgra = vec![0u8; (w * h * 4) as usize];
        let dc = GetDC(None);
        let got = GetDIBits(dc, bmp, 0, h as u32, Some(bgra.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        if got == 0 {
            return Err(windows::core::Error::empty());
        }
        // Thumbnails come without a fourth byte: they are solid.
        if bgra.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
            bgra.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 0xFF);
        }
        Ok(Picture { width: w as u32, height: h as u32, bgra })
    }
}

/// The pictures of `paths`, and which of them are gone; each comes as
/// `News::ShelfPicture` or `News::ShelfGone`.
pub fn look(post: Post, paths: Vec<String>) {
    spawn("shelf", move || {
        for p in paths {
            if std::fs::symlink_metadata(&p).is_err() {
                post.send(News::ShelfGone(p));
                continue;
            }
            match picture_of(&p, 96) {
                Ok(pic) => post.send(News::ShelfPicture(p, pic)),
                Err(e) => log::write(&format!("shelf: no picture: {e}")),
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Ole::DROPEFFECT_MOVE;

    #[test]
    fn a_dropped_file_is_never_moved_and_the_block_is_whole() {
        assert_eq!(taken(DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK), DROPEFFECT_COPY);
        assert_eq!(taken(DROPEFFECT_MOVE), DROPEFFECT_NONE);
        let b = dropfiles(&["a".into()]);
        assert_eq!(b.len(), 20 + 4 + 2);
    }
}
