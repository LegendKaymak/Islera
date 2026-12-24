//! How many pictures a second reach a screen. Nothing goes into the game:
//! Windows itself counts how often the screen's picture was made anew, and
//! is asked for that number through the desktop duplication interface. The
//! pictures themselves are handed back unread. It needs no administrator;
//! what the screen can't show, it can't count: the number ends at the
//! screen's own rate.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use hdx_core::RectI;
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO, IDXGIAdapter, IDXGIFactory1, IDXGIOutput1, IDXGIOutputDuplication};
use windows::core::{Interface, Result};

use crate::{News, Post, graphics, log, spawn};

/// Counts until it is dropped.
pub struct Counter(#[allow(dead_code)] Sender<()>);

/// Between two looks; Windows adds up what comes in between.
const LOOK: Duration = Duration::from_millis(100);
/// Between two numbers.
const TELL: Duration = Duration::from_secs(1);

impl Counter {
    pub fn start(post: Post, screen: RectI) -> Self {
        let (stop, stopped) = channel();
        spawn("frames", move || {
            let mut said = false;
            // A game that changes the resolution ends it; it begins anew.
            while let Err(e) = count(&post, screen, &stopped) {
                if !std::mem::replace(&mut said, true) {
                    log::write(&format!("frames: {e}"));
                }
                post.send(News::Frames(None));
                if stopped.recv_timeout(TELL) != Err(RecvTimeoutError::Timeout) {
                    return;
                }
            }
        });
        Self(stop)
    }
}

/// `Ok` once it is told to stop.
fn count(post: &Post, screen: RectI, stopped: &Receiver<()>) -> Result<()> {
    let d = duplicate(screen)?;
    // The first picture is the one that was there already.
    next(&d)?;
    let (mut n, mut since) = (0, Instant::now());
    while stopped.recv_timeout(LOOK) == Err(RecvTimeoutError::Timeout) {
        n += next(&d)?;
        let t = since.elapsed();
        if t >= TELL {
            post.send(News::Frames(Some(n as f32 / t.as_secs_f32())));
            (n, since) = (0, Instant::now());
        }
    }
    Ok(())
}

/// The pictures since the last call.
fn next(d: &IDXGIOutputDuplication) -> Result<u32> {
    let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
    let mut picture = None;
    // SAFETY: both pointers are to locals; a picture that was acquired is
    // released before the next is asked for.
    unsafe {
        match d.AcquireNextFrame(0, &mut info, &mut picture) {
            Ok(()) => {
                drop(picture);
                d.ReleaseFrame()?;
                // Without a time only the pointer has moved.
                Ok(if info.LastPresentTime == 0 { 0 } else { info.AccumulatedFrames })
            }
            Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => Ok(0),
            Err(e) => Err(e),
        }
    }
}

/// The screen at `at`, on the graphics chip it is plugged into.
fn duplicate(at: RectI) -> Result<IDXGIOutputDuplication> {
    // SAFETY: plain COM calls; counting up ends with an error.
    unsafe {
        let f: IDXGIFactory1 = CreateDXGIFactory1()?;
        for i in 0.. {
            let Ok(a) = f.EnumAdapters1(i) else { break };
            for j in 0.. {
                let Ok(o) = a.EnumOutputs(j) else { break };
                let r = o.GetDesc()?.DesktopCoordinates;
                if (r.left, r.top) == (at.left, at.top) {
                    let device = graphics::d3d(Some(&a.cast::<IDXGIAdapter>()?), D3D_DRIVER_TYPE_UNKNOWN)?;
                    return o.cast::<IDXGIOutput1>()?.DuplicateOutput(&device);
                }
            }
        }
    }
    Err(E_FAIL.into())
}
