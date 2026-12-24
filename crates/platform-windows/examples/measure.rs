//! Where the memory goes on this very machine: every part of the program is
//! made in a process of its own, step by step, and what each step takes is
//! written to `islera-olcum.txt` beside the exe. Changes nothing.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let file = std::env::current_exe().unwrap().with_file_name("islera-olcum.txt");
    if let Some(what) = args.first() {
        let mut m = on::Measure::new(&file, what);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| on::part(what, &mut m)));
        m.say(&format!("  -> {}", if r.is_ok() { "bitti" } else { "yarida kaldi" }));
        std::process::exit(0);
    }
    let _ = std::fs::remove_file(&file);
    for what in ["kart", "yazilim", "kart-tek", "yazilim-tek", "kart-seviye10", "kart-seviye9", "kart-96", "yazilim-96", "yazilim-yok"] {
        let _ = std::process::Command::new(std::env::current_exe().unwrap()).arg(what).status();
    }
    on::Measure::new(&file, "HEPSI BITTI");
}

#[cfg(windows)]
mod on {
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    use hdx_core::config::Config;
    use hdx_core::i18n::{Lang, Tr};
    use hdx_core::theme::{Backdrop, Found, resolve};
    use hdx_core::{RectF, RectI};
    use hdx_island::{Answer, Dock, DockModel, Island, Kind, Logo, Model, Start, StartModel};
    use hdx_platform_windows::graphics::{Canvas, Glass, Graphics, How};
    use hdx_platform_windows::liquid::Liquid;
    use hdx_platform_windows::log::Work;
    use hdx_platform_windows::window::IslandWindows;
    use hdx_platform_windows::{News, Post, desktop, finder, icons, system, taskbar};
    use hdx_renderer::path::Shape;
    use hdx_renderer::{Images, Picture, Scene};
    use windows::Win32::Foundation::{HMODULE, HWND};
    use windows::Win32::Graphics::Direct3D::{
        D3D_DRIVER_TYPE_UNKNOWN, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL, D3D_FEATURE_LEVEL_9_1, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_11_0,
    };
    use windows::Win32::Graphics::Direct3D11::{
        D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_FLAG, D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS, D3D11_CREATE_DEVICE_SINGLETHREADED,
        D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
    };
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, DXGI_GPU_PREFERENCE_MINIMUM_POWER, IDXGIAdapter, IDXGIAdapter1, IDXGIFactory1, IDXGIFactory6,
    };
    use windows::Win32::System::Memory::{MEM_COMMIT, MEM_IMAGE, MEM_MAPPED, MEM_PRIVATE, MEMORY_BASIC_INFORMATION, VirtualQuery};
    use windows::Win32::System::ProcessStatus::{
        EmptyWorkingSet, EnumProcessModules, GetModuleBaseNameW, GetModuleInformation, GetProcessMemoryInfo, MODULEINFO, PROCESS_MEMORY_COUNTERS_EX2,
    };
    use windows::Win32::System::Threading::GetCurrentProcess;
    use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, MSG, PM_REMOVE, PeekMessageW};
    use windows::core::Interface;

    pub struct Measure {
        file: PathBuf,
        last: u64,
    }

    impl Measure {
        pub fn new(file: &Path, what: &str) -> Self {
            let m = Self { file: file.into(), last: 0 };
            m.say(&format!("\n== {what}"));
            m
        }

        pub fn say(&self, s: &str) {
            if let Ok(mut f) = std::fs::File::options().append(true).create(true).open(&self.file) {
                let _ = writeln!(f, "{s}");
            }
        }

        fn step(&mut self, name: &str, g: Option<&Graphics>) {
            let u = system::own_usage();
            // SAFETY: the buffer is a local of the size given.
            let seen = unsafe {
                let mut c = PROCESS_MEMORY_COUNTERS_EX2 { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32, ..Default::default() };
                let _ = GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut c).cast(), c.cb);
                c.PrivateWorkingSetSize as u64
            };
            let card = g.and_then(Graphics::held).map_or(String::new(), |(a, b)| format!("  kart {} + {}", a >> 20, b >> 20));
            let more = (u.own as i64 - self.last as i64) / 1024;
            self.last = u.own;
            self.say(&format!("{name:<28} GY {:>4} MB  bellek {:>4} MB  kendi {:>4} MB ({more:+} KB){card}  islemci {} ms", seen >> 20, u.memory >> 20, u.own >> 20, u.cpu));
        }

        /// What lies in the program's own memory, the largest pieces first,
        /// and the libraries that came along.
        fn map(&self) {
            let (mut at, mut all) = (0usize, std::collections::BTreeMap::<usize, (usize, u32, u32)>::new());
            let mut sums = [0usize; 3];
            // SAFETY: only asks about addresses; the buffer is a local.
            unsafe {
                let mut i = MEMORY_BASIC_INFORMATION::default();
                while VirtualQuery(Some(at as *const _), &mut i, size_of_val(&i)) != 0 {
                    if i.State == MEM_COMMIT {
                        let k = [MEM_PRIVATE, MEM_MAPPED, MEM_IMAGE].iter().position(|t| *t == i.Type).unwrap_or(0);
                        sums[k] += i.RegionSize;
                        if k == 0 {
                            let e = all.entry(i.AllocationBase as usize).or_insert((0, i.AllocationProtect.0, 0));
                            e.0 += i.RegionSize;
                            e.2 += 1;
                        }
                    }
                    let next = i.BaseAddress as usize + i.RegionSize;
                    if next <= at {
                        break;
                    }
                    at = next;
                }
            }
            self.say(&format!("  harita: ozel {} MB, eslenen {} MB, kitaplik {} MB", sums[0] >> 20, sums[1] >> 20, sums[2] >> 20));
            let mut big: Vec<_> = all.into_values().collect();
            big.sort_by_key(|b| std::cmp::Reverse(b.0));
            let words: Vec<_> = big.iter().take(14).map(|(n, p, c)| format!("{}K/{p:x}/{c}", n >> 10)).collect();
            self.say(&format!("  en buyuk ozel parcalar ({} adet): {}", big.len(), words.join(" ")));
            // SAFETY: the buffers are locals of the size given.
            unsafe {
                let me = GetCurrentProcess();
                let mut mods = vec![HMODULE::default(); 1024];
                let mut need = 0;
                if EnumProcessModules(me, mods.as_mut_ptr(), (mods.len() * size_of::<HMODULE>()) as u32, &mut need).is_ok() {
                    let mut list: Vec<(u32, String)> = mods[..(need as usize / size_of::<HMODULE>()).min(1024)]
                        .iter()
                        .map(|m| {
                            let (mut i, mut n) = (MODULEINFO::default(), [0u16; 128]);
                            let _ = GetModuleInformation(me, *m, &mut i, size_of::<MODULEINFO>() as u32);
                            let c = GetModuleBaseNameW(me, Some(*m), &mut n) as usize;
                            (i.SizeOfImage, String::from_utf16_lossy(&n[..c]))
                        })
                        .collect();
                    list.sort_by_key(|m| std::cmp::Reverse(m.0));
                    let names: Vec<_> = list.iter().take(45).map(|(n, s)| format!("{s}:{}M", n >> 20)).collect();
                    self.say(&format!("  {} kitaplik: {}", list.len(), names.join(" ")));
                }
            }
        }
    }

    /// Lets time pass, as the program does: with its messages.
    fn pass(ms: u64) {
        let until = Instant::now() + Duration::from_millis(ms);
        let mut m = MSG::default();
        while Instant::now() < until {
            // SAFETY: the usual message loop of this thread.
            unsafe {
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&m);
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn picture(n: u32, px: u32) -> Picture {
        Picture { width: px, height: px, bgra: (0..px * px).flat_map(|i| [(i * n) as u8, (i >> 4) as u8, n as u8, 255]).collect() }
    }

    fn glass(rect: RectF, radius: f32) -> Option<Glass> {
        Some(Glass { shape: Shape { rect, radius, shoulder: None, drop: None }, how: How::Blurred, pane: usize::MAX })
    }

    fn device(kind: &str) -> ID3D11Device {
        let single =
            if kind.ends_with("tek") { D3D11_CREATE_DEVICE_SINGLETHREADED | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS } else { D3D11_CREATE_DEVICE_FLAG(0) };
        let levels: &[D3D_FEATURE_LEVEL] = match kind {
            "kart-seviye10" => &[D3D_FEATURE_LEVEL_10_0],
            "kart-seviye9" => &[D3D_FEATURE_LEVEL_9_1],
            _ => &[D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_0],
        };
        let mut d = None;
        // SAFETY: plain calls with locals.
        unsafe {
            let adapter: Option<IDXGIAdapter> = kind.starts_with("kart").then(|| {
                let f: IDXGIFactory6 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).unwrap();
                let a: IDXGIAdapter1 = f.EnumAdapterByGpuPreference(0, DXGI_GPU_PREFERENCE_MINIMUM_POWER).unwrap();
                a.cast().unwrap()
            });
            let how = if adapter.is_some() { D3D_DRIVER_TYPE_UNKNOWN } else { D3D_DRIVER_TYPE_WARP };
            D3D11CreateDevice(adapter.as_ref(), how, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT | single, Some(levels), D3D11_SDK_VERSION, Some(&mut d), None, None)
                .unwrap();
        }
        d.unwrap()
    }

    fn drawing(kind: &str, m: &mut Measure) {
        let _t = system::main_thread().unwrap();
        let k = desktop::display(false).map_or(1.0, |d| d.scale);
        m.say(&format!("olcek {k}"));
        let mut g = Graphics::over(device(kind)).unwrap();
        m.step("ekran karti + Direct2D", Some(&g));
        let cfg = Config::default();
        let t = resolve(&cfg.appearance, &Found::default());
        let tr = Tr::new(Lang::Tr, "");
        let mut images = Images::default();
        let mut l = Liquid::default();
        let mut show = |m: &mut Measure, g: &mut Graphics, images: &Images, name: &str, w: &mut IslandWindows, scene: &Scene, size: (f32, f32), pane: Option<Glass>, top: i32| {
            let px = ((size.0 * k).ceil() as i32, (size.1 * k).ceil() as i32);
            let mut c = Canvas::new(g, w.seen, px, Work::Island).unwrap();
            let r = RectI { left: 40, top, right: 40 + px.0, bottom: top + px.1 };
            w.place(r, RectI { right: r.left + 1, bottom: r.top + 1, ..r });
            w.opacity(255);
            w.show(true);
            c.draw(g, scene, images, k, pane, &mut l).unwrap();
            pass(400);
            m.step(&format!("{name} {}x{}", px.0, px.1), Some(g));
            let before = system::own_usage().cpu;
            let began = Instant::now();
            for _ in 0..60 {
                c.draw(g, scene, images, k, pane, &mut l).unwrap();
                pass(14);
            }
            let ms = system::own_usage().cpu - before;
            m.step(&format!("  60 kare, {:.1} ms/kare, {} ms", ms as f32 / 60.0, began.elapsed().as_millis()), Some(g));
            c
        };
        let mut w1 = IslandWindows::new().unwrap();
        let mut island = Island::default();
        let model = Model::default();
        island.step(0.016, &model, &cfg, &t, true);
        let f = island.frame(&model, &cfg, &t, tr);
        let _c1 =
            show(m, &mut g, &images, "ada", &mut w1, &f.scene, Island::canvas(&cfg), if t.backdrop == Backdrop::Blur { glass(f.shape().rect, f.shape().radius) } else { None }, 40);
        let px = if kind.ends_with("96") || kind.ends_with("yok") { 96 } else { 256 };
        let mut keep = (IslandWindows::dock().unwrap(), IslandWindows::start().unwrap());
        let mut dc = cfg.clone();
        dc.dock.enabled = true;
        let mut kept = Vec::new();
        if !kind.ends_with("yok") {
            let mut d = Dock::default();
            let mut dm = DockModel::default();
            for i in 0..14u32 {
                let key = format!("p{i}");
                let id = images.keep(picture(i + 1, px));
                dm.images.insert(key.clone(), Logo { id, full: true });
                dm.apps.push(hdx_core::dock::App { key: key.clone(), name: format!("Program {i}"), icon_of: key, pinned: true, ..Default::default() });
            }
            d.step(0.016, &dc, true);
            let f = d.frame(&dm, &dc, &t, tr);
            kept.push(show(m, &mut g, &images, "dock", &mut keep.0, &f.scene, Dock::canvas(&dc, &dm), None, 400));
            let mut sm = StartModel::default();
            for i in 0..167u32 {
                let target = format!("s{i}");
                let id = images.keep(picture(i + 3, 96));
                sm.images.insert(target.clone(), Logo { id, full: true });
                sm.all.push(Answer { kind: Kind::App, name: format!("Program {i}"), detail: String::new(), target });
            }
            let mut s = Start::default();
            s.open(dc.dock.edge);
            for _ in 0..90 {
                s.step(0.016, &dc, true);
            }
            let f = s.frame(&sm, &dc, &t, tr);
            kept.push(show(m, &mut g, &images, "baslat menusu", &mut keep.1, &f.scene, Start::canvas(), None, 300));
        }
        pass(1000);
        g.rest();
        pass(4500);
        g.rest();
        pass(500);
        m.step("dinlenince", Some(&g));
        m.map();
        // SAFETY: our own process.
        let _ = unsafe { EmptyWorkingSet(GetCurrentProcess()) };
        pass(3000);
        m.step("bosaltinca", Some(&g));
        let _c5 = {
            drop(_c1);
            show(m, &mut g, &images, "ada, yeniden", &mut w1, &island.frame(&model, &cfg, &t, tr).scene, Island::canvas(&cfg), None, 40)
        };
    }

    fn heard<T>(news: &std::sync::mpsc::Receiver<News>, secs: u64, mut f: impl FnMut(News) -> Option<T>) -> Option<T> {
        let until = Instant::now() + Duration::from_secs(secs);
        while let Some(left) = until.checked_duration_since(Instant::now()) {
            if let Some(t) = news.recv_timeout(left).ok().and_then(&mut f) {
                return Some(t);
            }
        }
        None
    }

    pub fn part(what: &str, m: &mut Measure) {
        m.step("basta", None);
        match what {
            "makine" => {
                m.say(&format!("Windows {}", system::windows_build()));
                // SAFETY: plain queries.
                unsafe {
                    let f: IDXGIFactory1 = CreateDXGIFactory1().unwrap();
                    for i in 0.. {
                        let Ok(a) = f.EnumAdapters1(i) else { break };
                        let d = a.GetDesc1().unwrap();
                        let name = String::from_utf16_lossy(&d.Description);
                        m.say(&format!("kart {i}: {} - kendi {} MB, paylasilan {} MB", name.trim_end_matches('\0'), d.DedicatedVideoMemory >> 20, d.SharedSystemMemory >> 20));
                    }
                }
            }
            k if k.starts_with("kart") || k.starts_with("yazilim") => drawing(k, m),
            "simgeler" => {
                let _t = system::main_thread().unwrap();
                let (post, news) = Post::new(HWND::default().into());
                m.step("is parcacigi", None);
                let pins = taskbar::pins_now();
                m.step(&format!("{} sabitlenmis", pins.len()), None);
                let open = taskbar::windows_now();
                m.step(&format!("{} pencere", open.len()), None);
                finder::read_programs(post.clone());
                let all = heard(&news, 20, |n| if let News::Found(l) = n { Some(l) } else { None }).unwrap_or_default();
                m.step(&format!("{} program listesi", all.len()), None);
                let of: Vec<String> = all.iter().map(|t| t.target.clone()).take(60).collect();
                let n = of.len();
                icons::for_dock(post, of);
                let mut got = 0;
                heard(&news, 40, |x| {
                    got += usize::from(matches!(x, News::DockPicture(..) | News::NoDockPicture(_)));
                    (got == n).then_some(())
                });
                pass(500);
                m.step(&format!("{got} simge okundu"), None);
                m.map();
            }
            "programlar" => {
                let _t = system::main_thread().unwrap();
                let (post, news) = Post::new(HWND::default().into());
                finder::read(post, true);
                let mut n = 0;
                heard(&news, 15, |x| {
                    if let News::Found(l) = x {
                        n += 1;
                        (n == 2).then_some(l.len())
                    } else {
                        None
                    }
                });
                m.step("arama listesi", None);
                m.map();
            }
            "medya" => {
                let _t = system::main_thread().unwrap();
                let (post, _news) = Post::new(HWND::default().into());
                let _a = hdx_platform_windows::audio::Audio::new(post.clone()).ok();
                m.step("ses", None);
                let _s = hdx_platform_windows::media::MediaService::start(post);
                pass(3000);
                m.step("muzik takibi", None);
                m.map();
            }
            _ => {}
        }
    }
}
