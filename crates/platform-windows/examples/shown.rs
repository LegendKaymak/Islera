//! Counts what the main screen really shows for some seconds: how many
//! pictures, and how many of them came how long after the one before.
//! `shown.exe 20`
#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() -> windows::core::Result<()> {
    use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0};
    use windows::Win32::Graphics::Direct3D11::{D3D11_CREATE_DEVICE_FLAG, D3D11_SDK_VERSION, D3D11CreateDevice};
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, DXGI_OUTDUPL_FRAME_INFO, IDXGIAdapter, IDXGIFactory1, IDXGIOutput1};
    use windows::Win32::System::Performance::QueryPerformanceFrequency;
    use windows::core::Interface;
    let secs = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(10);
    // SAFETY: plain COM calls; every picture is given back.
    unsafe {
        let a = CreateDXGIFactory1::<IDXGIFactory1>()?.EnumAdapters1(0)?;
        let mut d = None;
        D3D11CreateDevice(
            &a.cast::<IDXGIAdapter>()?,
            D3D_DRIVER_TYPE_UNKNOWN,
            Default::default(),
            D3D11_CREATE_DEVICE_FLAG(0),
            Some(&[D3D_FEATURE_LEVEL_11_0]),
            D3D11_SDK_VERSION,
            Some(&mut d),
            None,
            None,
        )?;
        let dup = a.EnumOutputs(0)?.cast::<IDXGIOutput1>()?.DuplicateOutput(&d.unwrap())?;
        let mut hz = 0;
        QueryPerformanceFrequency(&mut hz)?;
        let (mut last, mut n, mut gaps) = (0, 0, [0u32; 7]);
        let until = std::time::Instant::now() + std::time::Duration::from_secs(secs);
        while std::time::Instant::now() < until {
            let (mut i, mut p) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
            if dup.AcquireNextFrame(200, &mut i, &mut p).is_err() {
                continue;
            }
            if i.LastPresentTime != 0 {
                n += i.AccumulatedFrames;
                let ms = (i.LastPresentTime - last) as f64 * 1000.0 / hz as f64;
                let at = [20.0, 28.0, 36.0, 53.0, 80.0, 200.0].iter().position(|m| ms < *m).unwrap_or(6);
                gaps[at] += 1;
                last = i.LastPresentTime;
            }
            drop(p);
            let _ = dup.ReleaseFrame();
        }
        println!("{n} pictures in {secs} s; after <20 ms {}, <28 {}, <36 {}, <53 {}, <80 {}, <200 {}, later {}", gaps[0], gaps[1], gaps[2], gaps[3], gaps[4], gaps[5], gaps[6]);
    }
    Ok(())
}
