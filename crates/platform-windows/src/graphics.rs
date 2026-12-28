//! The graphics devices and the canvas of a window.
//!
//! Device creation and the compositor set-up are adapted from PixelPerch
//! `src/render/device.rs` and `src/render/island.rs` (MIT).
//!
//! ```text
//! root
//! ├── backdrop  (the desktop, blurred; cut to the body's rounded shape)
//! ├── shoulders (the same beside a notch; only there)
//! └── content   (one Direct2D surface: the scene)
//! ```

use std::sync::{Mutex, PoisonError};
use std::thread::JoinHandle;

use hdx_core::RectF;
use hdx_renderer::path::Shape;
use hdx_renderer::scene::{Cmd, changed};
use hdx_renderer::{Images, Path, Scene};
use windows::Foundation::Numerics::{Matrix3x2, Vector2, Vector3};
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    CompositionBrush, CompositionDrawingSurface, CompositionGeometricClip, CompositionGraphicsDevice, CompositionRoundedRectangleGeometry, CompositionStretch, Compositor,
    SpriteVisual,
};
use windows::Win32::Foundation::{E_FAIL, HMODULE, POINT, RECT};
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1CreateFactory,
    ID2D1Device, ID2D1DeviceContext, ID2D1Factory1,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_11_0,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
};
use windows::Win32::Graphics::DirectWrite::{DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory, IDWriteFactory};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, DXGI_GPU_PREFERENCE_MINIMUM_POWER, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL,
    DXGI_QUERY_VIDEO_MEMORY_INFO, IDXGIAdapter, IDXGIAdapter1, IDXGIAdapter3, IDXGIDevice, IDXGIDevice3, IDXGIFactory1, IDXGIFactory6,
};
use windows::Win32::System::Memory::{HeapOptimizeResources, HeapSetInformation};
use windows::Win32::System::SystemServices::{HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION, HEAP_OPTIMIZE_RESOURCES_INFORMATION};
use windows::Win32::System::WinRT::Composition::{ICompositionDrawingSurfaceInterop, ICompositorDesktopInterop, ICompositorInterop};
use windows::core::{Interface, Result};

use crate::liquid::Liquid;
use crate::paint::{Cut, Painter, Resources, Soft};
use crate::shoulders::{self, Shoulders};
use crate::{Handle, log};

pub struct Graphics {
    /// Kept so that the devices built on it stay valid.
    d3d: ID3D11Device,
    d2d: ID2D1Device,
    factory: ID2D1Factory1,
    dwrite: IDWriteFactory,
    compositor: Compositor,
    device: CompositionGraphicsDevice,
    resources: Resources,
}

pub(crate) fn d3d(adapter: Option<&IDXGIAdapter>, kind: D3D_DRIVER_TYPE) -> Result<ID3D11Device> {
    let mut d = None;
    // The driver's own threads would be there for a game's thousand calls a
    // picture. For ours they cost twenty megabytes and more time than they
    // save.
    // SAFETY: the out pointer is to a local; with an adapter the kind is
    // UNKNOWN, as the call asks.
    unsafe {
        D3D11CreateDevice(
            adapter,
            kind,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS,
            Some(&[D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_0]),
            D3D11_SDK_VERSION,
            Some(&mut d),
            None,
            None,
        )?;
    }
    d.ok_or_else(|| E_FAIL.into())
}

/// The chip the main screen is plugged into: what another one draws has to be
/// carried over for every picture, and Windows 10 is slow at that. In a laptop
/// with two it is the frugal one, so the gaming card can sleep.
fn of_the_screen() -> Result<ID3D11Device> {
    // SAFETY: plain COM calls; counting up ends with an error.
    unsafe {
        let f: IDXGIFactory1 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
        for i in 0.. {
            let Ok(a) = f.EnumAdapters1(i) else { break };
            for j in 0.. {
                let Ok(o) = a.EnumOutputs(j) else { break };
                let r = o.GetDesc()?.DesktopCoordinates;
                if (r.left, r.top) == (0, 0) && r.right > 0 {
                    return d3d(Some(&a.cast()?), D3D_DRIVER_TYPE_UNKNOWN);
                }
            }
        }
    }
    Err(E_FAIL.into())
}

/// The name of the chip that draws, for the log, and whether there is one:
/// Windows' own renderer has a number of its own.
fn name(d: &ID3D11Device) -> Option<(String, bool)> {
    // SAFETY: plain queries.
    let of = unsafe { d.cast::<IDXGIDevice>().ok()?.GetAdapter().ok()?.GetDesc().ok()? };
    Some((String::from_utf16_lossy(of.Description.split(|c| *c == 0).next()?), (of.VendorId, of.DeviceId) != (0x1414, 0x8C)))
}

/// The chip of the main screen; failing that the one that uses the least
/// power; failing that any; failing that Windows' own software renderer.
fn best_device() -> Result<ID3D11Device> {
    let d = any_device()?;
    let (name, card) = name(&d).unwrap_or(("?".into(), true));
    log::write(&format!("drawn by {name}"));
    crate::beat::without_card(!card);
    Ok(d)
}

fn any_device() -> Result<ID3D11Device> {
    let frugal = || -> Result<ID3D11Device> {
        // SAFETY: plain COM calls.
        let a: IDXGIAdapter1 = unsafe { CreateDXGIFactory2::<IDXGIFactory6>(DXGI_CREATE_FACTORY_FLAGS(0))?.EnumAdapterByGpuPreference(0, DXGI_GPU_PREFERENCE_MINIMUM_POWER)? };
        d3d(Some(&a.cast()?), D3D_DRIVER_TYPE_UNKNOWN)
    };
    of_the_screen()
        .or_else(|_| frugal())
        .or_else(|e| {
            log::write(&format!("graphics: no frugal device ({e})"));
            d3d(None, D3D_DRIVER_TYPE_HARDWARE)
        })
        .or_else(|e| {
            log::write(&format!("graphics: no hardware device ({e}), using software"));
            d3d(None, D3D_DRIVER_TYPE_WARP)
        })
}

/// The first device, made while the main thread does something else: after
/// signing in its driver comes from a cold disk.
static AHEAD: Mutex<Option<JoinHandle<Result<ID3D11Device>>>> = Mutex::new(None);

pub fn ahead() {
    let made = std::thread::Builder::new().name("graphics".into()).spawn(|| {
        let d = best_device();
        // SAFETY: a plain call; the factory is shared, so this only has its
        // library read already.
        let _ = unsafe { DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED) };
        d
    });
    *AHEAD.lock().unwrap_or_else(PoisonError::into_inner) = made.ok();
}

impl Graphics {
    /// Needs `system::main_thread` on this thread.
    pub fn new() -> Result<Self> {
        let ahead = AHEAD.lock().unwrap_or_else(PoisonError::into_inner).take();
        Self::over(ahead.and_then(|a| a.join().ok()?.ok()).map_or_else(best_device, Ok)?)
    }

    /// The same over a device that is there already.
    pub fn over(d3d: ID3D11Device) -> Result<Self> {
        // SAFETY: plain COM calls; the factory stays on this thread, as
        // single-threaded asks.
        unsafe {
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d2d = factory.CreateDevice(&d3d.cast::<IDXGIDevice>()?)?;
            // What effects draw into on their way; more is made as it is needed.
            d2d.SetMaximumTextureMemory(32 << 20);
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let compositor = Compositor::new()?;
            let device = compositor.cast::<ICompositorInterop>()?.CreateGraphicsDevice(&d2d)?;
            let resources = Resources::new(&factory)?;
            Ok(Self { d3d, d2d, factory, dwrite, compositor, device, resources })
        }
    }

    /// Gives back what wasn't drawn with for a while: Direct2D's textures, the
    /// driver's spare memory, and what the heaps hold for later.
    pub fn rest(&self) {
        let info = HEAP_OPTIMIZE_RESOURCES_INFORMATION { Version: HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION, Flags: 0 };
        // SAFETY: plain calls on our own device, outside of any drawing;
        // `info` is of the size given, and no heap means all of them.
        unsafe {
            self.d2d.ClearResources(4_000);
            if let Ok(d) = self.d3d.cast::<IDXGIDevice3>() {
                d.Trim();
            }
            let _ = HeapSetInformation(None, HeapOptimizeResources, Some((&raw const info).cast()), size_of_val(&info));
        }
    }

    /// What the program holds on the graphics card and of the memory shared
    /// with it, in bytes.
    pub fn held(&self) -> Option<(u64, u64)> {
        // SAFETY: plain queries.
        unsafe {
            let a: IDXGIAdapter3 = self.d3d.cast::<IDXGIDevice>().ok()?.GetAdapter().ok()?.cast().ok()?;
            let of = |segment| {
                let mut i = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
                a.QueryVideoMemoryInfo(0, segment, &mut i).ok().map(|()| i.CurrentUsage)
            };
            Some((of(DXGI_MEMORY_SEGMENT_GROUP_LOCAL)?, of(DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL)?))
        }
    }

    /// The user's font, or "" for Windows' own.
    pub fn set_font(&mut self, name: &str) {
        self.resources.set_font(name);
    }
}

/// How it shows through.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum How {
    /// Blurred by the compositor.
    Blurred,
    /// Taken from the screen, diffused by `soft` units and bent; see `liquid`.
    Liquid { soft: f32, fallback: hdx_core::Rgba },
}

/// Where the desktop shows through, in units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glass {
    pub shape: Shape,
    pub how: How,
    /// How many of the scene's commands belong to the pane; the light on its
    /// rim comes after them, and what follows stands in front of it.
    pub pane: usize,
}

/// Another pane of liquid glass in the same window, with holes in it: the
/// dock's window cards.
pub struct Another<'a> {
    pub glass: Glass,
    pub outline: &'a Path,
    /// 0 to 1.
    pub seen: f32,
    pub liquid: &'a mut Liquid,
}

/// What one window shows.
pub struct Canvas {
    /// A window takes one at a time.
    target: Option<DesktopWindowTarget>,
    backdrop: SpriteVisual,
    shape: CompositionRoundedRectangleGeometry,
    /// Its clip, and the outline that takes its place while a drop parts.
    rounded: CompositionGeometricClip,
    parting: Option<(Shape, f32)>,
    shoulders: Shoulders,
    content: SpriteVisual,
    surface: CompositionDrawingSurface,
    size: (i32, i32),
    blurred: bool,
    /// What the surface shows, at which scale and in which font: then only
    /// what is different has to be drawn.
    shows: Option<(Vec<Cmd>, f32, String)>,
    /// The soft layers of what it shows, and what draws them.
    soft: Vec<Soft>,
    softener: Option<ID2D1DeviceContext>,
    /// Whose pictures it counts.
    of: log::Work,
}

impl Canvas {
    pub fn new(g: &Graphics, window: Handle, size: (i32, i32), of: log::Work) -> Result<Self> {
        let c = &g.compositor;
        // SAFETY: the window is ours and on this thread.
        let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(window.hwnd(), true)? };
        let root = c.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(Vector2 { x: 1.0, y: 1.0 })?;
        target.SetRoot(&root)?;

        let backdrop = c.CreateSpriteVisual()?;
        let shape = c.CreateRoundedRectangleGeometry()?;
        let rounded = c.CreateGeometricClipWithGeometry(&shape)?;
        backdrop.SetClip(&rounded)?;
        let content = c.CreateSpriteVisual()?;
        let kids = root.Children()?;
        kids.InsertAtTop(&backdrop)?;
        let shoulders = Shoulders::new(c, &root)?;
        kids.InsertAtTop(&content)?;

        let mut canvas = Self {
            target: Some(target),
            backdrop,
            shape,
            rounded,
            parting: None,
            shoulders,
            content,
            surface: Self::surface(g, size)?,
            size,
            blurred: false,
            shows: None,
            soft: Vec::new(),
            softener: None,
            of,
        };
        canvas.attach(g)?;
        Ok(canvas)
    }

    fn surface(g: &Graphics, size: (i32, i32)) -> Result<CompositionDrawingSurface> {
        g.device.CreateDrawingSurface(
            windows::Foundation::Size { Width: size.0.max(1) as f32, Height: size.1.max(1) as f32 },
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            DirectXAlphaMode::Premultiplied,
        )
    }

    fn attach(&mut self, g: &Graphics) -> Result<()> {
        let brush = g.compositor.CreateSurfaceBrushWithSurface(&self.surface)?;
        brush.SetStretch(CompositionStretch::None)?;
        brush.SetHorizontalAlignmentRatio(0.0)?;
        brush.SetVerticalAlignmentRatio(0.0)?;
        self.content.SetBrush(&brush)?;
        self.content.SetSize(Vector2 { x: self.size.0 as f32, y: self.size.1 as f32 })
    }

    /// Lets go of the window, so that another canvas can have it.
    pub fn let_go(&mut self) {
        self.target = None;
    }

    /// Whether it has changed: then it is empty.
    pub fn resize(&mut self, g: &Graphics, size: (i32, i32)) -> Result<bool> {
        if size == self.size {
            return Ok(false);
        }
        self.surface = Self::surface(g, size)?;
        self.size = size;
        self.shows = None;
        self.attach(g)?;
        Ok(true)
    }

    /// Draws the soft layers of `scene` that have changed, at half its scale.
    fn soften(&mut self, g: &mut Graphics, scene: &Scene, images: &Images, scale: f32) -> Result<()> {
        let layers = scene.cmds.iter().filter_map(|c| if let Cmd::Soft { rect, cmds } = c { Some((rect, cmds)) } else { None });
        let (mut n, scale) = (0, scale / 2.0);
        for (r, cmds) in layers {
            let size = D2D_SIZE_U { width: ((r.w * scale).ceil() as u32).max(1), height: ((r.h * scale).ceil() as u32).max(1) };
            if let Some(s) = self.soft.get_mut(n).filter(|s| s.scale == scale && s.cmds == *cmds) {
                s.cmds = cmds.clone();
                n += 1;
                continue;
            }
            // SAFETY: a context of our own over the shared device, drawn with
            // and done before the window's surface is begun; its bitmap
            // outlives the picture that shows it.
            unsafe {
                let ctx = match &self.softener {
                    Some(c) => c.clone(),
                    None => self.softener.insert(g.d2d.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?).clone(),
                };
                let fits = |s: &&Soft| s.picture.GetPixelSize() == size;
                let picture = match self.soft.get(n).filter(fits) {
                    Some(s) => s.picture.clone(),
                    None => {
                        let how = D2D1_BITMAP_PROPERTIES1 {
                            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                            dpiX: 96.0,
                            dpiY: 96.0,
                            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                            colorContext: std::mem::ManuallyDrop::new(None),
                        };
                        ctx.CreateBitmap(size, None, 0, &how)?
                    }
                };
                ctx.SetTarget(&picture);
                ctx.BeginDraw();
                let offset = POINT { x: -(r.x * scale) as i32, y: -(r.y * scale) as i32 };
                let drawn = Painter::new(&ctx, &g.factory, &g.dwrite, &mut g.resources, scale, offset).and_then(|mut p| p.scene(cmds, images));
                let done = ctx.EndDraw(None, None);
                ctx.SetTarget(None);
                drawn.and(done)?;
                let new = Soft { cmds: cmds.clone(), scale, picture };
                match self.soft.get_mut(n) {
                    Some(s) => *s = new,
                    None => self.soft.push(new),
                }
            }
            n += 1;
        }
        self.soft.truncate(n);
        if n == 0 {
            self.softener = None;
        }
        Ok(())
    }

    /// `r` on the surface, and a pixel more for its soft edge; `None` where
    /// that is most of it anyway.
    fn pixels(&self, r: RectF, scale: f32) -> Option<RECT> {
        let (w, h) = self.size;
        let p = RECT {
            left: ((r.x * scale).floor() as i32 - 1).clamp(0, w),
            top: ((r.y * scale).floor() as i32 - 1).clamp(0, h),
            right: ((r.right() * scale).ceil() as i32 + 1).clamp(0, w),
            bottom: ((r.bottom() * scale).ceil() as i32 + 1).clamp(0, h),
        };
        let part = i64::from(p.right - p.left) * i64::from(p.bottom - p.top);
        (p.right > p.left && p.bottom > p.top && part * 5 < i64::from(w) * i64::from(h) * 4).then_some(p)
    }

    /// Draws `scene` at `scale` pixels to a unit, with the blurred desktop
    /// behind it where `glass` is.
    pub fn draw(&mut self, g: &mut Graphics, scene: &Scene, images: &Images, scale: f32, glass: Option<Glass>, liquid: &mut Liquid) -> Result<()> {
        self.draw_both(g, scene, images, scale, glass, liquid, None)
    }

    /// The same with another pane of liquid glass on it.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_both(
        &mut self,
        g: &mut Graphics,
        scene: &Scene,
        images: &Images,
        scale: f32,
        glass: Option<Glass>,
        liquid: &mut Liquid,
        mut another: Option<Another>,
    ) -> Result<()> {
        let began = std::time::Instant::now();
        let bent = glass.filter(|g| g.how != How::Blurred);
        let glass = glass.filter(|g| g.how == How::Blurred);
        self.soften(g, scene, images, scale)?;
        // What bends the desktop is another picture each time.
        let still = bent.is_none() && another.is_none();
        let before = self.shows.take().filter(|_| still);
        let part = before.filter(|(_, k, font)| *k == scale && font == g.resources.font()).and_then(|(cmds, ..)| self.pixels(changed(&cmds, &scene.cmds)?, scale));
        // SAFETY: BeginDraw and EndDraw are paired on every path; nothing of
        // the context is kept past EndDraw. `part` lies within the surface,
        // which was drawn as a whole before.
        unsafe {
            let interop: ICompositionDrawingSurfaceInterop = self.surface.cast()?;
            let mut offset = POINT::default();
            let ctx: ID2D1DeviceContext = interop.BeginDraw(part.as_ref().map(|r| &raw const *r), &mut offset)?;
            let cut = part.map(|r| {
                // `offset` is where the part begins.
                let to = D2D_RECT_F { left: offset.x as f32, top: offset.y as f32, right: (offset.x + r.right - r.left) as f32, bottom: (offset.y + r.bottom - r.top) as f32 };
                offset = POINT { x: offset.x - r.left, y: offset.y - r.top };
                ctx.SetDpi(96.0, 96.0);
                ctx.SetTransform(&Matrix3x2::identity());
                ctx.PushAxisAlignedClip(&to, D2D1_ANTIALIAS_MODE_ALIASED);
            });
            let drawn = Painter::new(&ctx, &g.factory, &g.dwrite, &mut g.resources, scale, offset).and_then(|mut p| {
                p.soft = &self.soft;
                p.only = part.map(|r| RectF::new(r.left as f32 / scale, r.top as f32 / scale, (r.right - r.left) as f32 / scale, (r.bottom - r.top) as f32 / scale));
                if let Some(b) = bent {
                    p.liquid(liquid, b, Cut::WHOLE, scale, offset)?;
                }
                let (pane, on) = scene.cmds.split_at(bent.map_or(scene.cmds.len(), |b| b.pane.min(scene.cmds.len())));
                p.scene(pane, images)?;
                if let Some(b) = bent {
                    p.rim(liquid, b, Cut::WHOLE, scale, offset)?;
                }
                if let Some(a) = &mut another {
                    p.liquid(a.liquid, a.glass, Cut { outline: Some(a.outline), seen: a.seen }, scale, offset)?;
                }
                p.scene(on, images)?;
                if let Some(a) = &another {
                    p.rim(a.liquid, a.glass, Cut { outline: Some(a.outline), seen: a.seen }, scale, offset)?;
                }
                Ok(())
            });
            if cut.is_some() {
                ctx.PopAxisAlignedClip();
            }
            interop.EndDraw()?;
            drawn?;
        }
        if still {
            self.shows = Some((scene.cmds.clone(), scale, g.resources.font().into()));
        }
        log::count(self.of, began.elapsed());
        if glass.is_some() != self.blurred {
            self.blurred = glass.is_some();
            if self.blurred {
                self.backdrop.SetBrush(&g.compositor.CreateHostBackdropBrush()?)?;
            } else {
                self.backdrop.SetBrush(None::<&CompositionBrush>)?;
            }
        }
        let hangs = glass.and_then(|g| Some((g.shape.rect, g.shape.shoulder?)));
        match hangs {
            Some((r, s)) => self.shoulders.show(&g.compositor, &g.factory, r.x * scale, r.right() * scale, s * scale)?,
            None => self.shoulders.hide()?,
        }
        let parting = glass.map(|g| g.shape).filter(|s| s.drop.is_some());
        if let Some((shape, d)) = parting.and_then(|s| Some((s, s.drop?))) {
            if self.parting != Some((shape, scale)) {
                let b = shape.bounds();
                let figures = d.outline(shape.rect, shape.radius, -0.5).lines();
                let figures = figures.into_iter().map(|f| f.into_iter().map(|(x, y)| Vector2 { x: (x - b.x) * scale, y: (y - b.y) * scale }).collect()).collect();
                self.backdrop.SetOffset(Vector3 { x: b.x * scale, y: b.y * scale, z: 0.0 })?;
                self.backdrop.SetSize(Vector2 { x: b.w * scale, y: b.h * scale })?;
                self.backdrop.SetClip(&shoulders::clip(&g.compositor, &g.factory, figures)?)?;
                self.parting = Some((shape, scale));
            }
            return Ok(());
        }
        if self.parting.take().is_some() {
            self.backdrop.SetClip(&self.rounded)?;
        }
        if let Some(Glass { shape: Shape { rect, radius, shoulder, .. }, .. }) = glass {
            // A hair inside the border, so no blurred pixel peeks out. A
            // notch's upper corners are round too, but off the screen.
            let mut r = rect.inset(0.5);
            if shoulder.is_some() {
                r = RectF { y: rect.y - radius, h: rect.h + radius - 0.5, ..rect };
            }
            let size = Vector2 { x: r.w * scale, y: r.h * scale };
            let radius = (radius - 0.5).max(0.0) * scale;
            self.backdrop.SetOffset(Vector3 { x: r.x * scale, y: r.y * scale, z: 0.0 })?;
            self.backdrop.SetSize(size)?;
            self.shape.SetSize(size)?;
            self.shape.SetCornerRadius(Vector2 { x: radius, y: radius })?;
        }
        Ok(())
    }
}
