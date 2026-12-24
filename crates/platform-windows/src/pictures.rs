//! Encoded pictures to pixels, with Windows' own decoders.
//! Adapted from PixelPerch `src/render/image.rs` (MIT).

use hdx_renderer::Picture;
use windows::Win32::Foundation::{E_INVALIDARG, GENERIC_WRITE};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatJpeg, GUID_WICPixelFormat24bppBGR, GUID_WICPixelFormat32bppPBGRA, IWICBitmapFrameDecode, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapEncoderNoCache, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeMedianCut, WICDecodeMetadataCacheOnDemand, WICRect,
};
use windows::Win32::System::Com::StructuredStorage::{PROPBAG2, PROPVARIANT};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::WindowsAndMessaging::HICON;
use windows::core::{HSTRING, PWSTR, Result, w};

/// How a camera was held, as `Picture::upright` takes it; 1 where the file
/// says nothing.
pub(crate) fn how_held(frame: &IWICBitmapFrameDecode) -> u16 {
    let mut v = PROPVARIANT::default();
    // SAFETY: a plain COM call that writes to a local.
    let read = unsafe { frame.GetMetadataQueryReader().and_then(|m| m.GetMetadataByName(w!("System.Photo.Orientation"), &mut v)) };
    read.ok().and_then(|()| u16::try_from(&v).ok()).unwrap_or(1)
}

/// Scaled down to fit `max` by `max`, and the way it was taken.
pub fn decode(bytes: &[u8], max: u32) -> Result<Picture> {
    // SAFETY: `bytes` outlives the stream made of it, which ends here; the
    // pixel buffer is exactly as large as the stride and height ask.
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = wic.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let decoder = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        // An .ico holds several sizes: the largest is wanted.
        let (mut frame, mut w, mut h) = (decoder.GetFrame(0)?, 0u32, 0u32);
        frame.GetSize(&mut w, &mut h)?;
        for i in 1..decoder.GetFrameCount()?.min(16) {
            let (other, mut ow, mut oh) = (decoder.GetFrame(i)?, 0u32, 0u32);
            other.GetSize(&mut ow, &mut oh)?;
            if ow > w {
                (frame, w, h) = (other, ow, oh);
            }
        }
        // A small file can hold a picture that fills the memory.
        if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 50_000_000 {
            return Err(E_INVALIDARG.into());
        }
        let k = (max as f32 / w.max(h).max(1) as f32).min(1.0);
        let (width, height) = (((w as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1));
        let scaler = wic.CreateBitmapScaler()?;
        scaler.Initialize(&frame, width, height, WICBitmapInterpolationModeFant)?;
        let conv = wic.CreateFormatConverter()?;
        conv.Initialize(&scaler, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)?;
        let mut bgra = vec![0u8; (width * height * 4) as usize];
        conv.CopyPixels(std::ptr::null(), width * 4, &mut bgra)?;
        Ok(Picture { width, height, bgra }.upright(how_held(&frame)))
    }
}

/// An icon Windows gave, as it is.
pub(crate) fn of_icon(icon: HICON) -> Result<Picture> {
    // SAFETY: the caller keeps the icon; the buffer is as large as asked.
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let bitmap = wic.CreateBitmapFromHICON(icon)?;
        let (mut width, mut height) = (0, 0);
        bitmap.GetSize(&mut width, &mut height)?;
        if width == 0 || height == 0 || width.max(height) > 1024 {
            return Err(E_INVALIDARG.into());
        }
        let conv = wic.CreateFormatConverter()?;
        conv.Initialize(&bitmap, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)?;
        let mut bgra = vec![0u8; (width * height * 4) as usize];
        conv.CopyPixels(std::ptr::null(), width * 4, &mut bgra)?;
        Ok(Picture { width, height, bgra })
    }
}

/// Cuts an encoded picture to exactly `to` pixels, from its middle, and
/// saves it as a JPEG.
pub fn save_cut(bytes: &[u8], to: (u32, u32), file: &std::path::Path) -> Result<()> {
    // SAFETY: as in `decode`; the quality's name lives until the options
    // are written.
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = wic.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let decoder = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        let frame = decoder.GetFrame(0)?;
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h)?;
        if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 100_000_000 {
            return Err(E_INVALIDARG.into());
        }
        if (w, h) == to && bytes.starts_with(&[0xff, 0xd8, 0xff]) && bytes.ends_with(&[0xff, 0xd9]) {
            return std::fs::write(file, bytes).map_err(|_| windows::Win32::Foundation::E_FAIL.into());
        }
        let (x, y, cw, ch) = hdx_core::wallpapers::middle((w, h), to);
        let cut = wic.CreateBitmapClipper()?;
        cut.Initialize(&frame, &WICRect { X: x as i32, Y: y as i32, Width: cw as i32, Height: ch as i32 })?;
        let conv = wic.CreateFormatConverter()?;
        conv.Initialize(&cut, &GUID_WICPixelFormat24bppBGR, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)?;
        let scaler = wic.CreateBitmapScaler()?;
        scaler.Initialize(&conv, to.0, to.1, WICBitmapInterpolationModeFant)?;
        let out = wic.CreateStream()?;
        out.InitializeFromFilename(&HSTRING::from(file.as_os_str()), GENERIC_WRITE.0)?;
        let encoder = wic.CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null())?;
        encoder.Initialize(&out, WICBitmapEncoderNoCache)?;
        let (mut page, mut options) = (None, None);
        encoder.CreateNewFrame(&mut page, &mut options)?;
        let page = page.ok_or_else(windows::core::Error::from_thread)?;
        if let Some(o) = &options {
            let mut name: Vec<u16> = w!("ImageQuality").as_wide().iter().copied().chain([0]).collect();
            let quality = PROPBAG2 { pstrName: PWSTR(name.as_mut_ptr()), ..Default::default() };
            o.Write(1, &quality, &VARIANT::from(0.93_f32))?;
        }
        page.Initialize(options.as_ref())?;
        page.SetSize(to.0, to.1)?;
        page.SetPixelFormat(&mut GUID_WICPixelFormat24bppBGR.clone())?;
        page.WriteSource(&scaler, std::ptr::null())?;
        page.Commit()?;
        encoder.Commit()
    }
}
