//! Liquid glass: takes what lies behind the island from the screen, again
//! and again, and lets Direct2D diffuse it, bend it at the rim and split its
//! colours there, all with effects that are part of Windows.
//!
//! The island's window is left out of every capture (its own too), or it
//! would see itself. That also keeps it out of screenshots, which is why the
//! settings say so. v-notch (Apache-2.0) showed that this works with a plain
//! BitBlt; the code here is our own.

use std::mem::ManuallyDrop;
use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::{Duration, Instant};

use hdx_core::RectI;
use hdx_core::sampling::{Look, Sampling};
use hdx_renderer::lens::{self, Bead};
use hdx_renderer::path::Shape;
use windows::Win32::Foundation::{E_FAIL, LPARAM, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_SIZE_U, D2D1_ALPHA_MODE, D2D1_ALPHA_MODE_IGNORE, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BORDER_MODE_HARD, D2D1_COLORMATRIX_ALPHA_MODE_STRAIGHT, D2D1_COMPOSITE_MODE_PLUS,
    D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    CLSID_D2D1AlphaMask, CLSID_D2D1ColorMatrix, CLSID_D2D1Composite, CLSID_D2D1DisplacementMap, CLSID_D2D1GaussianBlur, CLSID_D2D1Saturation, D2D1_BITMAP_OPTIONS_NONE,
    D2D1_BITMAP_PROPERTIES1, D2D1_CHANNEL_SELECTOR_G, D2D1_CHANNEL_SELECTOR_R, D2D1_COLORMATRIX_PROP_ALPHA_MODE, D2D1_COLORMATRIX_PROP_COLOR_MATRIX, D2D1_COMPOSITE_PROP_MODE,
    D2D1_DISPLACEMENTMAP_PROP_SCALE, D2D1_DISPLACEMENTMAP_PROP_X_CHANNEL_SELECT, D2D1_DISPLACEMENTMAP_PROP_Y_CHANNEL_SELECT, D2D1_GAUSSIANBLUR_PROP_BORDER_MODE,
    D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION, D2D1_PROPERTY_TYPE_ENUM, D2D1_PROPERTY_TYPE_FLOAT, D2D1_PROPERTY_TYPE_MATRIX_5X4, D2D1_SATURATION_PROP_SATURATION, ID2D1Bitmap1,
    ID2D1DeviceContext, ID2D1Effect, ID2D1Image,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, GetDC, HBITMAP, HDC, HGDIOBJ, ReleaseDC,
    SRCCOPY, SelectObject,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{GetWindowDisplayAffinity, PostThreadMessageW, SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WM_NULL};
use windows::core::{Error, GUID, Result};

use crate::Handle;

/// All visible surfaces are our own top-level layered windows. On pre-2004
/// systems 0x11 may be accepted as monitor-only (a black capture).
pub fn hide_from_capture(h: Handle, on: bool, surface: &str) -> bool {
    let report = |why: &str| {
        crate::log::write(&format!("Liquid Glass [{surface}] on={on}: {why}"));
        false
    };
    if on && !supports_exclusion(&crate::system::windows_build()) {
        return report("WDA_EXCLUDEFROMCAPTURE requires build 19041 or newer");
    }
    let wanted = if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
    // SAFETY: the HWND is live and owned by this process. The query writes one DWORD.
    unsafe {
        let mut actual = 0;
        if GetWindowDisplayAffinity(h.hwnd(), &mut actual).is_ok() && actual == wanted.0 {
            return true;
        }
        if let Err(e) = SetWindowDisplayAffinity(h.hwnd(), wanted) {
            return report(&format!("SetWindowDisplayAffinity failed: {e}"));
        }
        if let Err(e) = GetWindowDisplayAffinity(h.hwnd(), &mut actual) {
            return report(&format!("GetWindowDisplayAffinity failed: {e}"));
        }
        if actual != wanted.0 {
            return report(&format!("affinity readback {actual:#x}, expected {:#x}", wanted.0));
        }
    }
    true
}

fn supports_exclusion(build: &str) -> bool {
    build.parse::<u32>().is_ok_and(|b| b >= 19041)
}

/// A picture in memory that GDI can draw into.
struct Dib {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    size: (i32, i32),
}

impl Dib {
    fn new(size: (i32, i32)) -> Result<Self> {
        // SAFETY: everything made here is freed on drop; `bits` belongs to
        // the bitmap.
        unsafe {
            let dc = CreateCompatibleDC(None);
            let head = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.0,
                // From the top down.
                biHeight: -size.1,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            };
            let info = BITMAPINFO { bmiHeader: head, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(bmp) if !bits.is_null() => Ok(Self { dc, bmp, old: SelectObject(dc, bmp.into()), bits: bits.cast(), size }),
                r => {
                    let _ = DeleteDC(dc);
                    Err(r.err().unwrap_or_else(|| E_FAIL.into()))
                }
            }
        }
    }

    fn bytes(&self) -> &[u8] {
        // SAFETY: the section has this many bytes; GDI is done with it after
        // BitBlt returned and the batch was flushed by reading the DC's bits.
        unsafe { std::slice::from_raw_parts(self.bits, (self.size.0 * self.size.1 * 4) as usize) }
    }
}

// SAFETY: GDI's own objects belong to the process; one thread at a time has
// a `Dib`, as it is handed over whole. Both threads live until the end.
unsafe impl Send for Dib {}

impl Drop for Dib {
    fn drop(&mut self) {
        // SAFETY: made in `new`, freed once.
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bmp.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

#[derive(Default)]
pub struct Liquid {
    dib: Option<Dib>,
    /// Memory for the next look, and where that will come from.
    spare: Option<Dib>,
    answer: Option<Receiver<Seen>>,
    came: Option<Seen>,
    /// What of the screen was read last, and the part of it behind the body.
    area: RectI,
    at: RectI,
    sum: u64,
    failed: bool,
    /// Kept for its memory.
    maps: lens::Maps,
    /// Smaller pieces of glass on the body: its buttons.
    pub beads: Vec<Bead>,
    /// 0 dark to 1 bright, of what is behind.
    pub light: f32,
    gpu: Option<Gpu>,
}

/// What lives on the graphics card.
struct Gpu {
    vivid: ID2D1Effect,
    /// Takes the edge off what is bent.
    fine: ID2D1Effect,
    blur: ID2D1Effect,
    mask: ID2D1Effect,
    /// Red, green and blue are bent one by one, each a little more than the
    /// next, and put together again.
    bend: [ID2D1Effect; 3],
    only: [ID2D1Effect; 3],
    sum: ID2D1Effect,
    maps: Option<Maps>,
    /// The screen as it was last, and its size.
    seen: Option<((u32, u32), ID2D1Bitmap1)>,
}

struct Maps {
    key: MapKey,
    beads: Vec<Bead>,
    bend: ID2D1Bitmap1,
    soft: ID2D1Bitmap1,
    light: ID2D1Bitmap1,
}

/// What to draw, one over the other; their corner is the body's.
pub(crate) struct Layers {
    /// The desktop, sharp, bent at the rim.
    pub clear: ID2D1Image,
    /// The desktop diffused, fading out towards the rim.
    pub soft: ID2D1Image,
}

/// Width, height, scale radius and shoulder in hundredths.
type MapKey = (u32, u32, u32, u32, u32, Option<(hdx_renderer::Drop, f32)>);

fn set<T>(e: &ID2D1Effect, which: i32, kind: windows::Win32::Graphics::Direct2D::D2D1_PROPERTY_TYPE, v: T) -> Result<()> {
    // SAFETY: the bytes are those of `v`, whose type is the property's.
    unsafe { e.SetValue(which as u32, kind, std::slice::from_raw_parts((&raw const v).cast(), size_of::<T>())) }
}

/// Of `h` rows, each `row` bytes after the one before.
fn bitmap(ctx: &ID2D1DeviceContext, bytes: &[u8], row: usize, w: u32, h: u32, alpha: D2D1_ALPHA_MODE) -> Result<ID2D1Bitmap1> {
    let how = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: alpha },
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
        colorContext: ManuallyDrop::new(None),
    };
    assert!(row >= w as usize * 4 && bytes.len() >= row * (h as usize - 1) + w as usize * 4);
    // SAFETY: `bytes` holds `h` rows of `w * 4`, as was just checked.
    unsafe { ctx.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(bytes.as_ptr().cast()), row as u32, &how) }
}

impl Gpu {
    fn new(ctx: &ID2D1DeviceContext) -> Result<Self> {
        // SAFETY: plain COM calls; the effects are Windows' own.
        let make = |id: &GUID| unsafe { ctx.CreateEffect(id) };
        let three = |id: &GUID| Ok::<_, Error>([make(id)?, make(id)?, make(id)?]);
        let gpu = Self {
            vivid: make(&CLSID_D2D1Saturation)?,
            fine: make(&CLSID_D2D1GaussianBlur)?,
            blur: make(&CLSID_D2D1GaussianBlur)?,
            mask: make(&CLSID_D2D1AlphaMask)?,
            bend: three(&CLSID_D2D1DisplacementMap)?,
            only: three(&CLSID_D2D1ColorMatrix)?,
            sum: make(&CLSID_D2D1Composite)?,
            maps: None,
            seen: None,
        };
        for e in [&gpu.fine, &gpu.blur] {
            set(e, D2D1_GAUSSIANBLUR_PROP_BORDER_MODE.0, D2D1_PROPERTY_TYPE_ENUM, D2D1_BORDER_MODE_HARD.0)?;
        }
        set(&gpu.vivid, D2D1_SATURATION_PROP_SATURATION.0, D2D1_PROPERTY_TYPE_FLOAT, 1.35f32)?;
        for (i, e) in gpu.bend.iter().enumerate() {
            set(e, D2D1_DISPLACEMENTMAP_PROP_X_CHANNEL_SELECT.0, D2D1_PROPERTY_TYPE_ENUM, D2D1_CHANNEL_SELECTOR_R.0)?;
            set(e, D2D1_DISPLACEMENTMAP_PROP_Y_CHANNEL_SELECT.0, D2D1_PROPERTY_TYPE_ENUM, D2D1_CHANNEL_SELECTOR_G.0)?;
            // One colour each; the first brings the opacity along.
            set(&gpu.only[i], D2D1_COLORMATRIX_PROP_COLOR_MATRIX.0, D2D1_PROPERTY_TYPE_MATRIX_5X4, only(i))?;
            set(&gpu.only[i], D2D1_COLORMATRIX_PROP_ALPHA_MODE.0, D2D1_PROPERTY_TYPE_ENUM, D2D1_COLORMATRIX_ALPHA_MODE_STRAIGHT.0)?;
        }
        set(&gpu.sum, D2D1_COMPOSITE_PROP_MODE.0, D2D1_PROPERTY_TYPE_ENUM, D2D1_COMPOSITE_MODE_PLUS.0)?;
        // SAFETY: plain COM calls. The chain stays as it is; only what goes
        // in at its start changes.
        unsafe {
            let vivid = gpu.vivid.GetOutput()?;
            gpu.blur.SetInput(0, &vivid, true);
            gpu.fine.SetInput(0, &vivid, true);
            let fine = gpu.fine.GetOutput()?;
            gpu.mask.SetInput(0, &gpu.blur.GetOutput()?, true);
            gpu.sum.SetInputCount(3)?;
            for i in 0..3 {
                gpu.bend[i].SetInput(0, &fine, true);
                gpu.only[i].SetInput(0, &gpu.bend[i].GetOutput()?, true);
                gpu.sum.SetInput(i as u32, &gpu.only[i].GetOutput()?, true);
            }
        }
        Ok(gpu)
    }
}

/// The colour matrix that lets one channel through: rows are what comes in
/// (red, green, blue, opacity, one), columns what goes out. All pictures here
/// are opaque; the first carries that opacity, or the sum had three.
fn only(channel: usize) -> [[f32; 4]; 5] {
    let mut m = [[0.0; 4]; 5];
    m[channel][channel] = 1.0;
    if channel == 0 {
        m[3][3] = 1.0;
    }
    m
}

/// `at` with `room` around it, as far as the screen goes.
fn wider(at: RectI, room: i32, within: RectI) -> RectI {
    RectI {
        left: (at.left - room).max(within.left).min(at.left),
        top: (at.top - room).max(within.top).min(at.top),
        right: (at.right + room).min(within.right).max(at.right),
        bottom: (at.bottom + room).min(within.bottom).max(at.bottom),
    }
}

/// Around a body at rest, so that its first steps are covered; and around
/// one on its way.
const ROOM: (i32, i32) = (48, 360);

fn holds(a: RectI, b: RectI) -> bool {
    b.left >= a.left && b.top >= a.top && b.right <= a.right && b.bottom <= a.bottom
}

/// Reads `area` from the screen, into `d` if that has the room.
fn read(area: RectI, d: Option<Dib>) -> Option<Dib> {
    let need = (area.width(), area.height());
    // The same memory as long as it does.
    let fits = |d: &Dib| d.size.0 >= need.0 && d.size.1 >= need.1 && i64::from(d.size.0) * i64::from(d.size.1) <= 6 * i64::from(need.0) * i64::from(need.1);
    let d = match d.filter(fits) {
        Some(d) => d,
        None => Dib::new(need).ok()?,
    };
    // SAFETY: the screen's context is given back; the target has room
    // for `need`.
    let taken = unsafe {
        let screen = GetDC(None);
        let r = BitBlt(d.dc, 0, 0, need.0, need.1, Some(screen), area.left, area.top, SRCCOPY);
        // GDI may still be at it, and the bits are read right after.
        let done = GdiFlush().as_bool();
        ReleaseDC(None, screen);
        r.is_ok() && done
    };
    // Locked or switched off: better nothing than an old picture.
    taken.then_some(d)
}

/// What the reading thread is asked: the area, memory to use again, and where
/// the answer goes.
struct Ask(RectI, Option<Dib>, Sender<Seen>);
struct Seen {
    area: RectI,
    dib: Option<Dib>,
    took: Duration,
}

/// The screen is read on a thread of its own: it takes longer than one of
/// the pictures of anything that moves.
fn ask(a: Ask) -> bool {
    static READER: OnceLock<Sender<Ask>> = OnceLock::new();
    // SAFETY: a plain query. The first ask comes from the thread that draws.
    let drawing = unsafe { GetCurrentThreadId() };
    let reader = READER.get_or_init(|| {
        let (to, asked) = channel::<Ask>();
        crate::spawn("glass", move || {
            while let Ok(Ask(area, dib, back)) = asked.recv() {
                let began = Instant::now();
                let dib = read(area, dib);
                let _ = back.send(Seen { area, dib, took: began.elapsed() });
                // Wakes the loop, which then finds the answer.
                // SAFETY: a message without anything in it.
                let _ = unsafe { PostThreadMessageW(drawing, WM_NULL, WPARAM(0), LPARAM(0)) };
            }
        });
        to
    });
    reader.send(a).is_ok()
}

impl Liquid {
    /// Keeps up with a body that is at `at` on the screen `within`. The screen
    /// is read when `s` says so, and no sooner: reading it takes far longer
    /// than drawing. A body on its way gets more than it covers, so that the
    /// next pictures can be cut out of the same look. Whether what is behind
    /// it is another picture now.
    pub fn follow(&mut self, s: &mut Sampling, at: RectI, within: RectI, now: u64, fastest: u64) -> bool {
        let at = RectI { right: at.right.max(at.left + 1), bottom: at.bottom.max(at.top + 1), ..at };
        let moved = at != self.at;
        self.at = at;
        let mut changed = moved;
        let mut look = Look { changed: false, took: 0, fastest, calm: crate::watch::idle_ms() > 2_000 };
        self.heard();
        let mut fresh = false;
        if let Some(seen) = self.came.take() {
            crate::log::count(crate::log::Work::Look, seen.took);
            // The body may have left it behind meanwhile.
            if seen.dib.is_none() || holds(seen.area, at) {
                look.took = seen.took.as_millis() as u64;
                look.changed = self.take(seen);
                s.sampled(now, look);
                (fresh, changed) = (true, changed || look.changed);
            }
        }
        if !holds(self.area, at) && (self.dib.is_some() || s.due(now)) {
            // Nothing is known of what is behind it: this once it waits.
            let began = Instant::now();
            let area = wider(at, if moved { ROOM.1 } else { ROOM.0 }, within);
            let old = self.dib.take().or_else(|| self.spare.take());
            let seen = Seen { area, dib: read(area, old), took: Duration::ZERO };
            let took = began.elapsed();
            crate::log::count(crate::log::Work::Look, took);
            look.took = took.as_millis() as u64;
            // One that was asked for earlier shows less.
            (self.answer, self.came) = (None, None);
            look.changed = self.take(seen);
            s.sampled(now, look);
            return true;
        }
        if moved && !fresh {
            self.measure();
        }
        // On its way it is about to leave what is known.
        let close = moved && !holds(self.area, wider(at, ROOM.0 / 2, within));
        if self.answer.is_none() && (s.due(now) || close) {
            let (back, answer) = channel();
            let area = wider(at, if moved { ROOM.1 } else { ROOM.0 }, within);
            if ask(Ask(area, self.spare.take(), back)) {
                self.answer = Some(answer);
                s.asked(now);
            }
        }
        changed
    }

    /// Whether a look that was asked for has come and waits to be used.
    pub fn heard(&mut self) -> bool {
        match self.answer.as_ref().map(Receiver::try_recv) {
            Some(Ok(seen)) => (self.answer, self.came) = (None, Some(seen)),
            Some(Err(TryRecvError::Disconnected)) => self.answer = None,
            _ => {}
        }
        self.came.is_some()
    }

    /// Takes a new look in; what it replaces lends its memory to the next.
    fn take(&mut self, seen: Seen) -> bool {
        let had = self.dib.take();
        self.area = if seen.dib.is_some() { seen.area } else { RectI::default() };
        let known = had.is_some();
        self.spare = had.or(self.spare.take());
        self.dib = seen.dib;
        if self.dib.is_none() {
            if known || !self.failed {
                crate::log::write("Liquid Glass: desktop read failed (DIB/BitBlt/GdiFlush), using solid fill until the next sample");
            }
            self.failed = true;
            self.gpu = None;
            self.sum = 0;
            return known;
        }
        self.failed = false;
        self.measure() || !known
    }

    /// Where the body's part begins in the memory, and how long a row is.
    fn part(&self, d: &Dib) -> (usize, usize) {
        let row = d.size.0 as usize * 4;
        ((self.at.top - self.area.top) as usize * row + (self.at.left - self.area.left) as usize * 4, row)
    }

    /// How bright it is behind the body, and whether that is another picture
    /// than before. Every seventh pixel tells well enough.
    fn measure(&mut self) -> bool {
        let Some(d) = &self.dib else { return false };
        let (from, row) = self.part(d);
        let (w, h) = (self.at.width() as usize * 4, self.at.height() as usize);
        let (mut sum, mut light, mut n) = (0xcbf2_9ce4_8422_2325u64, 0u64, 0u64);
        for j in 0..h {
            // Another column in each row.
            let line = &d.bytes()[from + j * row..][..w];
            for p in line.as_chunks::<4>().0.iter().skip(j * 3 % 7).step_by(7) {
                let v = u32::from_le_bytes([p[0], p[1], p[2], 0]);
                sum = (sum ^ u64::from(v)).wrapping_mul(0x0100_0000_01b3);
                light += u64::from(p[0]) + 6 * u64::from(p[1]) + 3 * u64::from(p[2]);
                n += 1;
            }
        }
        if n > 0 {
            self.light = light as f32 / (n * 2550) as f32;
        }
        std::mem::replace(&mut self.sum, sum) != sum
    }

    /// What was made on a device that is gone.
    pub fn forget(&mut self) {
        self.gpu = None;
    }

    /// What is behind a body of this size, as glass shows it, diffused by
    /// `soft` units.
    pub(crate) fn layers(&mut self, ctx: &ID2D1DeviceContext, scale: f32, shape: Shape, soft: f32) -> Result<Option<Layers>> {
        let Some(d) = &self.dib else { return Ok(None) };
        let (from, row) = self.part(d);
        let gpu = match &mut self.gpu {
            Some(g) => g,
            none => none.insert(Gpu::new(ctx)?),
        };
        let (w, h) = (self.at.width() as u32, self.at.height() as u32);
        let key = (
            w,
            h,
            (scale * 100.0) as u32,
            (shape.radius * 100.0) as u32,
            (shape.shoulder.unwrap_or(0.0) * 100.0) as u32,
            shape.drop.map(|d| (hdx_renderer::Drop { x: d.x - shape.rect.x, ..d }, shape.rect.w)),
        );
        if gpu.maps.as_ref().is_none_or(|m| m.key != key || m.beads != self.beads) {
            let m = &mut self.maps;
            m.shape(w, h, scale, &shape);
            m.lay(w, h, scale, &self.beads);
            gpu.maps = Some(Maps {
                key,
                beads: self.beads.clone(),
                bend: bitmap(ctx, &m.bend, w as usize * 4, w, h, D2D1_ALPHA_MODE_IGNORE)?,
                soft: bitmap(ctx, &m.soft, w as usize * 4, w, h, D2D1_ALPHA_MODE_PREMULTIPLIED)?,
                light: bitmap(ctx, &m.light, w as usize * 4, w, h, D2D1_ALPHA_MODE_PREMULTIPLIED)?,
            });
        }
        let Some(maps) = &gpu.maps else { return Ok(None) };
        let rows = &d.bytes()[from..][..row * (h as usize - 1) + w as usize * 4];
        let seen = match &gpu.seen {
            Some((size, b)) if *size == (w, h) => {
                // SAFETY: `rows` holds `h` rows of `w * 4`, each `row` after
                // the one before; the bitmap is as large.
                unsafe { b.CopyFromMemory(None, rows.as_ptr().cast(), row as u32)? };
                b.clone()
            }
            _ => {
                let b = bitmap(ctx, rows, row, w, h, D2D1_ALPHA_MODE_IGNORE)?;
                gpu.seen = Some(((w, h), b.clone()));
                b
            }
        };
        set(&gpu.fine, D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0, D2D1_PROPERTY_TYPE_FLOAT, lens::FINE * scale)?;
        set(&gpu.blur, D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0, D2D1_PROPERTY_TYPE_FLOAT, soft * scale)?;
        // SAFETY: plain COM calls; every input outlives the drawing, as the
        // effects hold references.
        unsafe {
            gpu.vivid.SetInput(0, &seen, true);
            gpu.mask.SetInput(1, &maps.soft, true);
            for (e, split) in gpu.bend.iter().zip([1.0 + lens::SPLIT, 1.0, 1.0 - lens::SPLIT]) {
                set(e, D2D1_DISPLACEMENTMAP_PROP_SCALE.0, D2D1_PROPERTY_TYPE_FLOAT, lens::SPAN * scale * split)?;
                e.SetInput(1, &maps.bend, true);
            }
            Ok(Some(Layers { clear: gpu.sum.GetOutput()?, soft: gpu.mask.GetOutput()? }))
        }
    }

    /// The light on the rim, for the body last asked for.
    pub(crate) fn rim(&self) -> Option<&ID2D1Bitmap1> {
        Some(&self.gpu.as_ref()?.maps.as_ref()?.light)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excludes_instead_of_blacking_out() {
        for build in ["?", "18363"] {
            assert!(!supports_exclusion(build));
        }
        for build in ["19041", "19045", "22000", "26100"] {
            assert!(supports_exclusion(build));
        }
    }

    #[test]
    fn a_body_on_its_way_gets_room_but_never_past_the_screen() {
        let screen = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };
        let at = RectI { left: 100, top: 8, right: 400, bottom: 60 };
        assert_eq!(wider(at, 160, screen), RectI { left: 0, top: 0, right: 560, bottom: 220 });
        // One that hangs over the edge keeps its own size at least.
        let over = RectI { left: -10, top: 1000, right: 300, bottom: 1090 };
        assert_eq!(wider(over, 160, screen), RectI { left: -10, top: 840, right: 460, bottom: 1090 });
        assert!(holds(wider(at, 1, screen), at) && !holds(at, wider(at, 1, screen)));
    }

    /// On Wine too the screen can be read: what it shows there is one colour.
    #[test]
    fn the_screen_is_read_beside_the_drawing() {
        let screen = RectI { left: 0, top: 0, right: 640, bottom: 480 };
        let (mut l, mut s) = (Liquid::default(), Sampling::default());
        let at = RectI { left: 100, top: 100, right: 220, bottom: 130 };
        assert!(l.follow(&mut s, at, screen, 0, 40), "the first look is waited for");
        assert!(l.dib.is_some() && holds(l.area, at));
        // The next is asked for, and nothing waits for it.
        assert!(!l.follow(&mut s, at, screen, 5_000, 40));
        assert!(l.answer.is_some() && !s.due(5_000));
        for _ in 0..200 {
            std::thread::sleep(Duration::from_millis(5));
            if l.heard() {
                l.follow(&mut s, at, screen, 5_001, 40);
                break;
            }
        }
        assert!(!l.heard() && l.answer.is_none() && l.dib.is_some() && l.spare.is_some());
        // A few steps are covered; more room is asked for on the way.
        let next = RectI { right: 250, bottom: 150, ..at };
        assert!(l.follow(&mut s, next, screen, 5_002, 40));
        assert!(l.answer.is_some());
        // Far away nothing is known, and it waits again.
        let far = RectI { left: 500, top: 300, right: 600, bottom: 340 };
        assert!(l.follow(&mut s, far, screen, 5_003, 40) && holds(l.area, far));
    }

    #[test]
    fn the_three_colours_make_one_opaque_picture() {
        let mut sum = [[0.0; 4]; 5];
        for m in [only(0), only(1), only(2)] {
            for (r, row) in m.iter().enumerate() {
                for (c, v) in row.iter().enumerate() {
                    sum[r][c] += v;
                }
            }
        }
        for (r, row) in sum.iter().enumerate() {
            for (c, v) in row.iter().enumerate() {
                assert_eq!(*v, if r == c { 1.0 } else { 0.0 });
            }
        }
    }
}
