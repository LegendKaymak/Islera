//! Files into other formats, beside the originals, which stay as they are;
//! and pictures of the screen. After PixelPerch `src/tools/convert.rs`,
//! `src/tools/media.rs`, `src/tools/capture.rs` and
//! `src/render/picture.rs` (MIT).

use std::path::Path;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

use hdx_core::RectI;
use hdx_core::shelf::{self, Kind, Page, To};
use hdx_renderer::Picture;
use windows::Foundation::{AsyncActionProgressHandler, AsyncActionWithProgressCompletedHandler, AsyncStatus};
use windows::Media::MediaProperties::{AudioEncodingQuality, MediaEncodingProfile, VideoEncodingQuality};
use windows::Media::Transcoding::MediaTranscoder;
use windows::Storage::StorageFile;
use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, GetDC, ReleaseDC, SRCCOPY,
    SelectObject,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatBmp, GUID_ContainerFormatJpeg, GUID_ContainerFormatPng, GUID_ContainerFormatTiff, GUID_WICPixelFormat24bppBGR,
    GUID_WICPixelFormat32bppBGRA, GUID_WICPixelFormat32bppPBGRA, IWICBitmapSource, IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapEncoderNoCache,
    WICBitmapPaletteTypeMedianCut, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, PROPBAG2};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, STATFLAG_NONAME, STATSTG, STREAM_SEEK_SET};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{FOLDERID_Screenshots, KF_FLAG_CREATE, SHGetKnownFolderPath};
use windows::core::{GUID, HSTRING, Interface, PWSTR, Result, w};

use crate::{News, Post, log, pictures, spawn};

/// A picture of the whole of `at`, and where it was kept.
pub fn shot(post: Post, at: RectI) {
    // Taken at once, kept in the background.
    let grabbed = grab(at);
    spawn("screenshot", move || {
        let kept = grabbed.map_err(|e| e.to_string()).and_then(|(w, h, px)| {
            let png = encode(w, h, &px, GUID_ContainerFormatPng, true).map_err(|e| e.to_string())?;
            let dir = screenshots();
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let t = unsafe { GetLocalTime() };
            let stem = format!("Islera {:04}-{:02}-{:02} {:02}.{:02}.{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond);
            let file = shelf::free_name(&dir.to_string_lossy(), &stem, "png", |p| Path::new(p).exists());
            std::fs::write(&file, png).map_err(|e| e.to_string())?;
            Ok(file)
        });
        if let Err(e) = &kept {
            log::write(&format!("screenshot: {e}"));
        }
        post.send(News::Shot(kept.map_err(|_| "shelf.err.shot")));
    });
}

/// Windows' own Screenshots folder, where Win+PrtScn keeps its pictures too.
fn screenshots() -> std::path::PathBuf {
    // SAFETY: the path Windows hands over is freed once.
    let known = unsafe {
        SHGetKnownFolderPath(&FOLDERID_Screenshots, KF_FLAG_CREATE, None).ok().map(|p| {
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as *const _));
            s
        })
    };
    known.filter(|s| !s.is_empty()).map_or_else(|| crate::system::data_dir().join("screenshots"), std::path::PathBuf::from)
}

/// What the screen shows in `at`: BGRA rows from the top, solid.
fn grab(at: RectI) -> Result<(u32, u32, Vec<u8>)> {
    let (w, h) = (at.width(), at.height());
    if w <= 0 || h <= 0 {
        return Err(windows::core::Error::empty());
    }
    let info = BITMAPINFO {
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
    // SAFETY: the section holds w × h pixels of four bytes; everything made
    // here is freed here.
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let mut bits = std::ptr::null_mut();
        let copied = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).and_then(|bmp| {
            let old = SelectObject(dc, bmp.into());
            let done = BitBlt(dc, 0, 0, w, h, Some(screen), at.left, at.top, SRCCOPY | CAPTUREBLT);
            let _ = GdiFlush();
            let px = done.map(|_| std::slice::from_raw_parts(bits.cast::<u8>(), w as usize * h as usize * 4).to_vec());
            SelectObject(dc, old);
            let _ = DeleteObject(bmp.into());
            px
        });
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        let mut px = copied?;
        px.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 0xFF);
        Ok((w as u32, h as u32, px))
    }
}

fn wic() -> Result<IWICImagingFactory> {
    // SAFETY: a plain COM call.
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

/// A picture file at full size, as premultiplied BGRA, the way it was taken:
/// the new file won't say how the camera was held.
fn read(file: &str) -> Result<(u32, u32, Vec<u8>)> {
    let wic = wic()?;
    // SAFETY: plain COM calls; the buffer is as large as stride and height.
    unsafe {
        let frame = wic.CreateDecoderFromFilename(&HSTRING::from(file), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 200_000_000 {
            return Err(windows::core::Error::empty());
        }
        let conv = wic.CreateFormatConverter()?;
        conv.Initialize(&frame, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)?;
        let mut px = vec![0u8; w as usize * h as usize * 4];
        conv.CopyPixels(std::ptr::null(), w * 4, &mut px)?;
        let p = Picture { width: w, height: h, bgra: px }.upright(pictures::how_held(&frame));
        Ok((p.width, p.height, p.bgra))
    }
}

/// A small picture of ours as a file.
pub(crate) fn png(p: &Picture) -> Result<Vec<u8>> {
    encode(p.width, p.height, &p.bgra, GUID_ContainerFormatPng, true)
}

/// Premultiplied BGRA as a picture file. A format without see-through parts
/// gets white paper under them.
fn encode(w: u32, h: u32, px: &[u8], container: GUID, see_through: bool) -> Result<Vec<u8>> {
    let wic = wic()?;
    // SAFETY: as in `read`; the quality's name lives until it is written.
    unsafe {
        let solid = !see_through || px.as_chunks::<4>().0.iter().all(|p| p[3] == 0xFF);
        let source: IWICBitmapSource = if solid {
            let white: Vec<u8> = px.as_chunks::<4>().0.iter().flat_map(|p| [0, 1, 2].map(|i| p[i].saturating_add(255 - p[3]))).collect();
            wic.CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat24bppBGR, w * 3, &white)?.cast()?
        } else {
            let all = wic.CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat32bppPBGRA, w * 4, px)?;
            let conv = wic.CreateFormatConverter()?;
            conv.Initialize(&all, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)?;
            conv.cast()?
        };
        let stream = CreateStreamOnHGlobal(Default::default(), true)?;
        let encoder = wic.CreateEncoder(&container, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let (mut page, mut options) = (None, None);
        encoder.CreateNewFrame(&mut page, &mut options)?;
        let page = page.ok_or_else(windows::core::Error::empty)?;
        if let (true, Some(o)) = (container == GUID_ContainerFormatJpeg, &options) {
            let mut name: Vec<u16> = w!("ImageQuality").as_wide().iter().copied().chain([0]).collect();
            let quality = PROPBAG2 { pstrName: PWSTR(name.as_mut_ptr()), ..Default::default() };
            o.Write(1, &quality, &VARIANT::from(0.92_f32))?;
        }
        page.Initialize(options.as_ref())?;
        page.SetSize(w, h)?;
        // Negotiate the encoder format before writing the first scanline.
        let mut format = if solid { GUID_WICPixelFormat24bppBGR } else { GUID_WICPixelFormat32bppBGRA };
        page.SetPixelFormat(&mut format)?;
        page.WriteSource(&source, std::ptr::null())?;
        page.Commit()?;
        encoder.Commit()?;
        let mut about = STATSTG::default();
        stream.Stat(&mut about, STATFLAG_NONAME)?;
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let mut out = vec![0u8; about.cbSize as usize];
        let mut got = 0;
        stream.Read(out.as_mut_ptr().cast(), out.len() as u32, Some(&mut got)).ok()?;
        if got == 0 || u64::from(got) != about.cbSize {
            return Err(windows::core::Error::from(windows::Win32::Foundation::E_FAIL));
        }
        Ok(out)
    }
}

type Conversion<T> = std::result::Result<T, (&'static str, String)>;

fn picture_bytes(file: &str, to: To) -> Conversion<Vec<u8>> {
    let (w, h, px) = read(file).map_err(|e| ("shelf.err.unreadable", e.to_string()))?;
    let (container, see_through) = match to {
        To::Jpg | To::Pdf => (GUID_ContainerFormatJpeg, false),
        To::Bmp => (GUID_ContainerFormatBmp, false),
        To::Tiff => (GUID_ContainerFormatTiff, true),
        _ => (GUID_ContainerFormatPng, true),
    };
    let bytes = encode(w, h, &px, container, see_through).map_err(|e| ("shelf.err.unwritable", e.to_string()))?;
    Ok(if to == To::Pdf { shelf::pdf(&[Page { jpeg: bytes, size: (w, h) }]) } else { bytes })
}

fn profile(to: To) -> Result<MediaEncodingProfile> {
    match to {
        To::Mp3 => MediaEncodingProfile::CreateMp3(AudioEncodingQuality::High),
        To::M4a => MediaEncodingProfile::CreateM4a(AudioEncodingQuality::High),
        To::Flac => MediaEncodingProfile::CreateFlac(AudioEncodingQuality::High),
        To::Mp4 => MediaEncodingProfile::CreateMp4(VideoEncodingQuality::Auto),
        To::Mp4Small => MediaEncodingProfile::CreateMp4(VideoEncodingQuality::HD720p),
        _ => MediaEncodingProfile::CreateWav(AudioEncodingQuality::High),
    }
}

/// Sound or film with Windows' own transcoder, into `to_file`, which is
/// there already and empty.
fn transcode(post: &Post, from: &str, to_file: &str, to: To) -> Conversion<()> {
    let run = || -> Result<Conversion<()>> {
        let source = StorageFile::GetFileFromPathAsync(&HSTRING::from(from))?.join()?;
        let made = StorageFile::GetFileFromPathAsync(&HSTRING::from(to_file))?.join()?;
        let ready = MediaTranscoder::new()?.PrepareFileTranscodeAsync(&source, &made, &profile(to)?)?.join()?;
        if !ready.CanTranscode()? {
            let reason = ready.FailureReason()?;
            let key = if reason == windows::Media::Transcoding::TranscodeFailureReason::CodecNotFound { "shelf.err.codec" } else { "shelf.err.format" };
            return Ok(Err((key, format!("MediaTranscoder ({})", reason.0))));
        }
        let job = ready.TranscodeAsync()?;
        let (say, hear) = channel();
        let over = say.clone();
        job.SetProgress(&AsyncActionProgressHandler::<f64>::new(move |_, p| {
            let _ = say.send(Some(p));
            Ok(())
        }))?;
        job.SetCompleted(&AsyncActionWithProgressCompletedHandler::new(move |_, s| {
            let _ = over.send(if s == AsyncStatus::Completed { None } else { Some(-1.0) });
            Ok(())
        }))?;
        loop {
            match hear.recv_timeout(Duration::from_secs(600)) {
                Ok(Some(p)) if p < 0.0 => {
                    job.GetResults()?;
                    return Ok(Err(("shelf.err.failed", String::new())));
                }
                Ok(Some(p)) => post.send(News::Progress((p / 100.0).clamp(0.0, 1.0) as f32)),
                Ok(None) => return job.GetResults().map(Ok),
                Err(e) => {
                    let _ = job.Cancel();
                    let key = if e == RecvTimeoutError::Timeout { "shelf.err.timeout" } else { "shelf.err.failed" };
                    return Ok(Err((key, e.to_string())));
                }
            }
        }
    };
    run().unwrap_or_else(|e| Err(("shelf.err.failed", e.to_string())))
}

fn write_error(e: std::io::Error) -> (&'static str, String) {
    ("shelf.err.unwritable", e.to_string())
}

fn convert_one(post: &Post, file: &str, to: To) -> Conversion<String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    use windows::Win32::Storage::FileSystem::MoveFileW;
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::path::absolute(file).map_err(|e| ("shelf.err.unreadable", e.to_string()))?;
    let file = path.to_string_lossy().replace('/', "\\");
    if !shelf::offers(&file).contains(&to) {
        return Err(("shelf.err.format", to.label().to_string()));
    }
    let item = shelf::Item { path: file.clone() };
    let dir = item.folder();
    let target = shelf::free_name(dir, &shelf::stem(&file), to.ending(), |p| Path::new(p).exists());
    let part = loop {
        let path = shelf::staging_name(dir, std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed), to);
        match std::fs::File::create_new(&path) {
            Ok(_) => break path,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(write_error(e)),
        }
    };
    let result = (|| {
        if shelf::kind_of(&file) == Some(Kind::Picture) {
            std::fs::write(&part, picture_bytes(&file, to)?).map_err(write_error)?;
        } else {
            transcode(post, &file, &part, to)?;
        }
        if std::fs::metadata(&part).map_err(write_error)?.len() == 0 {
            return Err(("shelf.err.empty", String::new()));
        }
        // SAFETY: both paths live through the call. MoveFileW refuses to replace an existing file.
        unsafe { MoveFileW(&HSTRING::from(part.as_str()), &HSTRING::from(target.as_str())) }.map_err(|e| ("shelf.err.unwritable", e.to_string()))?;
        Ok(target)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

pub fn convert(post: Post, file: String, to: To) {
    let worker = post.clone();
    let input = file.clone();
    let result = std::thread::Builder::new().name("convert".into()).spawn(move || {
        use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
        // SAFETY: the worker is new and owns this WinRT apartment.
        let done = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|e| ("shelf.err.failed", e.to_string())).and_then(|()| {
            let result = convert_one(&worker, &input, to);
            // SAFETY: balanced with successful RoInitialize above.
            unsafe { RoUninitialize() };
            result
        });
        worker.send(News::Converted(input, done));
    });
    if let Err(e) = result {
        post.send(News::Converted(file, Err(("shelf.err.failed", e.to_string()))));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn png_to_jpeg_and_pdf_preserves_original_and_existing_files() {
        use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
        // SAFETY: balanced on this test thread.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap() };
        let dir = std::env::temp_dir().join(format!("Islera çığ test {}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("örnek 1.png");
        let data = encode(2, 2, &[255; 16], GUID_ContainerFormatPng, true).unwrap();
        std::fs::write(&path, &data).unwrap();
        let (post, _rx) = Post::new(crate::Handle(0));
        let input = path.to_str().unwrap();
        for (to, signature) in [(To::Jpg, &[0xff, 0xd8][..]), (To::Pdf, &b"%PDF-"[..]), (To::Jpg, &[0xff, 0xd8][..])] {
            let out = convert_one(&post, input, to).unwrap();
            assert!(std::fs::read(&out).unwrap().starts_with(signature));
        }
        assert!(dir.join("örnek 1 (2).jpg").exists());
        assert_eq!(std::fs::read(&path).unwrap(), data);
        assert!(convert_one(&post, input, To::Mp3).is_err());
        std::fs::remove_dir_all(dir).unwrap();
        // SAFETY: the COM objects were dropped before this call.
        unsafe { CoUninitialize() };
    }
}
