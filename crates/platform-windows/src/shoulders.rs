//! The blur under a notch's two shoulders: small corner pieces with a hollow
//! edge, where the notch meets the top of the screen.
//!
//! Adapted from PixelPerch `src/render/shoulder.rs` (MIT, Copyright (c) 2026
//! Rover1218; see THIRD_PARTY_NOTICES.md): only the upper edge is kept, and the pieces are placed with each picture instead of by
//! expression animations.

use std::f32::consts::FRAC_PI_2;

use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::Graphics::{IGeometrySource2D, IGeometrySource2D_Impl};
use windows::UI::Composition::{CompositionBrush, CompositionGeometricClip, CompositionPath, Compositor, ContainerVisual, SpriteVisual};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED};
use windows::Win32::Graphics::Direct2D::{ID2D1Factory, ID2D1Factory1, ID2D1Geometry};
use windows::Win32::System::WinRT::Graphics::Direct2D::{IGeometrySource2DInterop, IGeometrySource2DInterop_Impl};
use windows::core::{Interface, Ref, Result, implement};

/// Hands closed polygons to the compositor as a Direct2D geometry, which is
/// how a `CompositionPath` takes one; made anew on whichever factory asks.
#[implement(IGeometrySource2D, IGeometrySource2DInterop)]
struct Source {
    geometry: ID2D1Geometry,
    figures: Vec<Vec<Vector2>>,
}

impl IGeometrySource2D_Impl for Source_Impl {}

impl IGeometrySource2DInterop_Impl for Source_Impl {
    fn GetGeometry(&self) -> Result<ID2D1Geometry> {
        Ok(self.geometry.clone())
    }

    fn TryGetGeometryUsingFactory(&self, factory: Ref<ID2D1Factory>) -> Result<ID2D1Geometry> {
        polygons(factory.ok()?, &self.figures)
    }
}

fn polygons(factory: &ID2D1Factory, figures: &[Vec<Vector2>]) -> Result<ID2D1Geometry> {
    // SAFETY: plain COM calls on this thread; the sink is closed before the
    // geometry is used.
    unsafe {
        let g = factory.CreatePathGeometry()?;
        let sink = g.Open()?;
        for points in figures.iter().filter(|p| p.len() > 2) {
            sink.BeginFigure(points[0], D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLines(&points[1..]);
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        }
        sink.Close()?;
        g.cast()
    }
}

/// A clip in the form of `figures`, for a visual of the compositor.
pub(crate) fn clip(c: &Compositor, factory: &ID2D1Factory1, figures: Vec<Vec<Vector2>>) -> Result<CompositionGeometricClip> {
    let geometry = polygons(&factory.cast()?, &figures)?;
    let source: IGeometrySource2D = Source { geometry, figures }.into();
    c.CreateGeometricClipWithGeometry(&c.CreatePathGeometryWithPath(&CompositionPath::Create(&source)?)?)
}

const UNDER: f32 = 1.0;

/// A shoulder in a square of `s`: filled along the top and the side that
/// touches the body, hollowed by a quarter circle on the outside. It reaches
/// `UNDER` pixels into the body, so that no line shows between the two.
fn points(s: f32, left: bool) -> Vec<Vector2> {
    const STEPS: usize = 24;
    let mirror = |x: f32| if left { x } else { s + UNDER - x };
    let mut p = vec![Vector2 { x: mirror(0.0), y: 0.0 }, Vector2 { x: mirror(s + UNDER), y: 0.0 }, Vector2 { x: mirror(s + UNDER), y: s }, Vector2 { x: mirror(s), y: s }];
    p.extend((1..STEPS).map(|i| {
        let t = -FRAC_PI_2 * i as f32 / STEPS as f32;
        Vector2 { x: mirror(s * t.cos()), y: s + s * t.sin() }
    }));
    p
}

pub struct Shoulders {
    pieces: [SpriteVisual; 2],
    /// In pixels; 0 while they are hidden.
    size: f32,
}

impl Shoulders {
    pub fn new(c: &Compositor, root: &ContainerVisual) -> Result<Self> {
        let piece = || -> Result<SpriteVisual> {
            let v = c.CreateSpriteVisual()?;
            v.SetIsVisible(false)?;
            root.Children()?.InsertAtTop(&v)?;
            Ok(v)
        };
        Ok(Self { pieces: [piece()?, piece()?], size: 0.0 })
    }

    pub fn hide(&mut self) -> Result<()> {
        if self.size > 0.0 {
            self.size = 0.0;
            for p in &self.pieces {
                p.SetIsVisible(false)?;
                p.SetBrush(None::<&CompositionBrush>)?;
            }
        }
        Ok(())
    }

    /// Beside a body from `left` to `right`, `s` large, all in pixels.
    pub fn show(&mut self, c: &Compositor, factory: &ID2D1Factory1, left: f32, right: f32, s: f32) -> Result<()> {
        if (s - self.size).abs() > 0.01 {
            let brush = c.CreateHostBackdropBrush()?;
            for (i, p) in self.pieces.iter().enumerate() {
                p.SetClip(&clip(c, factory, vec![points(s, i == 0)])?)?;
                p.SetSize(Vector2 { x: s + UNDER, y: s })?;
                p.SetBrush(&brush)?;
                p.SetIsVisible(true)?;
            }
            self.size = s;
        }
        self.pieces[0].SetOffset(Vector3 { x: left - s, y: 0.0, z: 0.0 })?;
        self.pieces[1].SetOffset(Vector3 { x: right - UNDER, y: 0.0, z: 0.0 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shoulder_hugs_the_top_and_the_body() {
        let p = points(10.0, true);
        assert_eq!((p[0].x, p[0].y), (0.0, 0.0));
        assert_eq!((p[2].x, p[2].y), (10.0 + UNDER, 10.0));
        assert_eq!((p[3].x, p[3].y), (10.0, 10.0));
        // The hollow lies on the circle around the outer lower corner.
        let mid = p[15];
        assert!((mid.x.hypot(mid.y - 10.0) - 10.0).abs() < 0.01);
        for (a, b) in p.iter().zip(points(10.0, false)) {
            assert!((a.x - (10.0 + UNDER - b.x)).abs() < 1e-4 && (a.y - b.y).abs() < 1e-4);
        }
    }
}
