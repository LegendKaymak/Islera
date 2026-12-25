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
use hdx_renderer::{Images, Path, Scene};
use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    CompositionBrush, CompositionDrawingSurface, CompositionGeometricClip, CompositionGraphicsDevice, CompositionRoundedRectangleGeometry, CompositionStretch, Compositor,
    SpriteVisual,
};
use windows::Win32::Foundation::{E_FAIL, HMODULE, POINT};
use windows::Win32::Graphics::Direct2D::{D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1CreateFactory, ID2D1Device, ID2D1DeviceContext, ID2D1Factory1};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_11_0,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
};
use windows::Win32::Graphics::DirectWrite::{DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory, IDWriteFactory};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, DXGI_GPU_PREFERENCE_MINIMUM_POWER, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL,
    DXGI_QUERY_VIDEO_MEMORY_INFO, IDXGIAdapter, IDXGIAdapter1, IDXGIAdapter3, IDXGIDevice, IDXGIDevice3, IDXGIFactory6,
};
use windows::Win32::System::Memory::{HeapOptimizeResources, HeapSetInformation};
use windows::Win32::System::SystemServices::{HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION, HEAP_OPTIMIZE_RESOURCES_INFORMATION};
use windows::Win32::System::WinRT::Composition::{ICompositionDrawingSurfaceInterop, ICompositorDesktopInterop, ICompositorInterop};
use windows::core::{Interface, Result};

use crate::liquid::Liquid;
use crate::paint::{Cut, Painter, Resources};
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

/// The graphics chip that uses the least power, so a gaming card can sleep;
/// failing that any; failing that Windows' own software renderer.
fn best_device() -> Result<ID3D11Device> {
    let frugal = || -> Result<ID3D11Device> {
        // SAFETY: plain COM calls.
        let a: IDXGIAdapter1 = unsafe { CreateDXGIFactory2::<IDXGIFactory6>(DXGI_CREATE_FACTORY_FLAGS(0))?.EnumAdapterByGpuPreference(0, DXGI_GPU_PREFERENCE_MINIMUM_POWER)? };
        d3d(Some(&a.cast()?), D3D_DRIVER_TYPE_UNKNOWN)
    };
    frugal()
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
    Liquid { soft: f32 },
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

        let mut canvas = Self { target: Some(target), backdrop, shape, rounded, parting: None, shoulders, content, surface: Self::surface(g, size)?, size, blurred: false, of };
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
        self.attach(g)?;
        Ok(true)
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
        // SAFETY: BeginDraw and EndDraw are paired on every path; nothing of
        // the context is kept past EndDraw.
        unsafe {
            let interop: ICompositionDrawingSurfaceInterop = self.surface.cast()?;
            let mut offset = POINT::default();
            let ctx: ID2D1DeviceContext = interop.BeginDraw(None, &mut offset)?;
            let drawn = Painter::new(&ctx, &g.factory, &g.dwrite, &mut g.resources, scale, offset).and_then(|mut p| {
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
            interop.EndDraw()?;
            drawn?;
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
