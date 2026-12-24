//! Reads the machine's counters, on a thread that only exists while somebody
//! looks. Adapted from PixelPerch `src/taskmgr/sys.rs` (MIT).

use std::collections::HashMap;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Duration;

use hdx_system_monitor::Raw;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA, PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhOpenQueryW,
};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;
use windows::core::{HSTRING, PCWSTR, w};

use crate::{News, Post, programs, spawn, system};

/// Measures until it is dropped.
pub struct Sampler(#[allow(dead_code)] Sender<()>);

impl Sampler {
    pub fn start(post: Post, every_ms: u32) -> Self {
        let (stop, stopped) = channel();
        spawn("monitor", move || {
            let gpu = Gpu::open();
            let mut programs = programs::Watch::default();
            let mut wait = Duration::from_millis(250);
            loop {
                post.send(News::Monitor(read(gpu.as_ref())));
                let busy = programs.look(12);
                if !busy.is_empty() {
                    post.send(News::Programs(busy));
                }
                // The second reading comes soon: rates need two.
                if stopped.recv_timeout(wait) != Err(RecvTimeoutError::Timeout) {
                    return;
                }
                wait = Duration::from_millis(u64::from(every_ms));
            }
        });
        Self(stop)
    }
}

fn read(gpu: Option<&Gpu>) -> Raw {
    Raw { at_ms: system::now(), cpu: cpu(), memory: memory(), net: network(), gpu: gpu.and_then(Gpu::read), disk: disk(), uptime_ms: system::now() }
}

/// (idle, all) processor time; Windows counts idle time as kernel time too.
fn cpu() -> Option<(u64, u64)> {
    let n = |f: FILETIME| (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime);
    let (mut idle, mut kernel, mut user) = Default::default();
    // SAFETY: writes to locals.
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
    Some((n(idle), n(kernel) + n(user)))
}

fn memory() -> Option<(u64, u64)> {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: `m` announces its size.
    unsafe { GlobalMemoryStatusEx(&mut m) }.ok()?;
    Some((m.ullTotalPhys - m.ullAvailPhys, m.ullTotalPhys))
}

/// The drive Windows is on.
fn disk() -> Option<(u64, u64)> {
    let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let (mut free, mut total) = (0, 0);
    // SAFETY: writes to locals; the string outlives the call.
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(format!("{drive}\\")), Some(&mut free), Some(&mut total), None) }.ok()?;
    Some((free, total))
}

/// Bytes on real network cards that are up. Filter layers and loopback are
/// left out, so nothing counts twice.
fn network() -> Option<(u64, u64)> {
    const HARDWARE: u8 = 1;
    const FILTER: u8 = 2;
    const LOOPBACK: u32 = 24;
    let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    // SAFETY: on success Windows gives a table with `NumEntries` rows, which
    // is freed once and not used after.
    unsafe {
        GetIfTable2(&mut table).ok().ok()?;
        let t = table.as_ref()?;
        let rows = std::slice::from_raw_parts(t.Table.as_ptr(), t.NumEntries as usize);
        let sum = rows
            .iter()
            .filter(|r| {
                let f = r.InterfaceAndOperStatusFlags._bitfield;
                r.Type != LOOPBACK && r.OperStatus == IfOperStatusUp && f & HARDWARE != 0 && f & FILTER == 0
            })
            .fold((0u64, 0u64), |(d, u), r| (d.saturating_add(r.InOctets), u.saturating_add(r.OutOctets)));
        FreeMibTable(table.cast());
        Some(sum)
    }
}

/// Load of the graphics cards, from Windows' performance counters.
struct Gpu {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
}

impl Gpu {
    fn open() -> Option<Self> {
        let mut query = PDH_HQUERY::default();
        let mut counter = PDH_HCOUNTER::default();
        // SAFETY: writes to locals; the query is closed on drop or here.
        unsafe {
            if PdhOpenQueryW(PCWSTR::null(), 0, &mut query) != 0 {
                return None;
            }
            if PdhAddEnglishCounterW(query, w!("\\GPU Engine(*)\\Utilization Percentage"), 0, &mut counter) != 0 {
                PdhCloseQuery(query);
                return None;
            }
            PdhCollectQueryData(query);
        }
        Some(Self { query, counter })
    }

    /// The busiest engine, as Task Manager shows it.
    fn read(&self) -> Option<f32> {
        let (mut size, mut count) = (0u32, 0u32);
        // SAFETY: the first call asks for the size; the buffer then has that
        // many bytes, 8-byte aligned, and Windows writes `count` items.
        unsafe {
            PdhCollectQueryData(self.query);
            if PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut size, &mut count, None) != PDH_MORE_DATA || size == 0 {
                return None;
            }
            let mut buf = vec![0u64; (size as usize).div_ceil(8)];
            let items = buf.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            if PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut size, &mut count, Some(items)) != 0 {
                return None;
            }
            let items = std::slice::from_raw_parts(items, count as usize);
            let good = items.iter().filter(|i| i.FmtValue.CStatus == 0);
            busiest(good.map(|i| (i.szName.to_string().unwrap_or_default(), i.FmtValue.Anonymous.doubleValue)))
        }
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        // SAFETY: opened in `open`, closed once.
        unsafe { PdhCloseQuery(self.query) };
    }
}

/// Every process has its own row for every engine it uses
/// (`pid_42_luid_0x0_0xC1_phys_0_eng_3_engtype_3D`): added up per engine, the
/// highest stands for the card.
fn busiest(rows: impl Iterator<Item = (String, f64)>) -> Option<f32> {
    let mut engines: HashMap<String, f64> = HashMap::new();
    for (name, v) in rows {
        let engine = name.split_once("_luid_").map_or(name.as_str(), |(_, e)| e).to_string();
        *engines.entry(engine).or_default() += v;
    }
    engines.into_values().reduce(f64::max).map(|v| v.clamp(0.0, 100.0) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_busiest_engine_stands_for_the_card() {
        let row = |pid: u32, eng: &str, v: f64| (format!("pid_{pid}_luid_0x0_0xC1_phys_0_eng_{eng}"), v);
        let got = busiest([row(1, "0_engtype_3D", 20.0), row(2, "0_engtype_3D", 15.0), row(1, "3_engtype_VideoDecode", 30.0)].into_iter());
        assert_eq!(got, Some(35.0));
        assert_eq!(busiest(std::iter::empty()), None);
    }
}
