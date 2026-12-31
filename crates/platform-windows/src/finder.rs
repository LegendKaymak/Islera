//! What the search can find: Windows' own list of programs, the user's
//! files, and pages of Windows' settings. The list of programs is read as in
//! PixelPerch `src/search/shell.rs` (MIT).

use std::path::{Path, PathBuf};

use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Videos, IEnumShellItems, IShellItem,
    SHCreateItemFromParsingName, SIGDN, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, Result, w};

use crate::{News, Post, log, spawn};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    App,
    File,
    Folder,
    Setting,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Thing {
    pub what: What,
    pub name: String,
    pub place: String,
    /// What `open` takes.
    pub target: String,
}

/// Turkish name, English name, page.
const SETTINGS: [(&str, &str, &str); 24] = [
    ("Ekran ayarları", "Display settings", "display"),
    ("Gece ışığı", "Night light", "nightlight"),
    ("Ses ayarları", "Sound settings", "sound"),
    ("Bildirim ayarları", "Notification settings", "notifications"),
    ("Güç ve pil", "Power and battery", "powersleep"),
    ("Depolama", "Storage", "storagesense"),
    ("Pano ayarları", "Clipboard settings", "clipboard"),
    ("Hakkında", "About this PC", "about"),
    ("Bluetooth ve cihazlar", "Bluetooth and devices", "bluetooth"),
    ("Yazıcılar", "Printers", "printers"),
    ("Fare", "Mouse", "mousetouchpad"),
    ("Wi-Fi", "Wi-Fi", "network-wifi"),
    ("Ağ ve internet", "Network and internet", "network-status"),
    ("VPN", "VPN", "network-vpn"),
    ("Arka plan", "Background", "personalization-background"),
    ("Renkler", "Colors", "personalization-colors"),
    ("Görev çubuğu ayarları", "Taskbar settings", "taskbar"),
    ("Yüklü uygulamalar", "Installed apps", "appsfeatures"),
    ("Varsayılan uygulamalar", "Default apps", "defaultapps"),
    ("Başlangıç uygulamaları", "Startup apps", "startupapps"),
    ("Tarih ve saat", "Date and time", "dateandtime"),
    ("Dil ve bölge", "Language and region", "regionlanguage"),
    ("Oyun modu", "Game mode", "gaming-gamemode"),
    ("Windows Update", "Windows Update", "windowsupdate"),
];

/// Only the programs, before anybody asks: Start is there at once then.
pub fn read_programs(post: Post) {
    spawn("programs", move || {
        crate::quietly();
        match apps() {
            Ok(all) => post.send(News::Found(all)),
            Err(e) => log::write(&format!("list of programs: {e}")),
        }
    });
}

/// Reads everything anew and tells it as `News::Found`.
pub fn read(post: Post, turkish: bool) {
    spawn("finder", move || {
        let mut all = apps().unwrap_or_else(|e| {
            log::write(&format!("list of programs: {e}"));
            Vec::new()
        });
        all.extend(SETTINGS.iter().map(|(tr, en, page)| Thing {
            what: What::Setting,
            name: if turkish { tr } else { en }.to_string(),
            place: String::new(),
            target: format!("ms-settings:{page}"),
        }));
        // Programs are there at once, files a moment later.
        post.send(News::Found(all.clone()));
        all.extend(files());
        post.send(News::Found(all));
    });
}

fn name_of(item: &IShellItem, how: SIGDN) -> Option<String> {
    // SAFETY: Windows gives a string that is freed here.
    unsafe {
        let p = item.GetDisplayName(how).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.filter(|s| !s.is_empty())
    }
}

/// Every program Start knows.
fn apps() -> Result<Vec<Thing>> {
    let mut out = Vec::new();
    // SAFETY: plain COM calls on a thread with COM.
    unsafe {
        let folder: IShellItem = SHCreateItemFromParsingName(w!("shell:AppsFolder"), None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            let mut next = [None];
            let mut got = 0;
            items.Next(&mut next, Some(&mut got))?;
            let Some(item) = next[0].take().filter(|_| got == 1) else { break };
            if let (Some(name), Some(id)) = (name_of(&item, SIGDN_NORMALDISPLAY), name_of(&item, SIGDN_PARENTRELATIVEPARSING)) {
                out.push(Thing { what: What::App, name, place: String::new(), target: format!("shell:AppsFolder\\{id}") });
            }
        }
    }
    Ok(out)
}

/// Names in the user's own folders: no contents are read.
fn files() -> Vec<Thing> {
    const MOST: usize = 30_000;
    const DEEP: u32 = 6;
    let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) else { return Vec::new() };
    // Where Windows has them now: they may have been moved to another drive.
    let own = [
        (FOLDERID_Desktop, "Desktop"),
        (FOLDERID_Documents, "Documents"),
        (FOLDERID_Downloads, "Downloads"),
        (FOLDERID_Pictures, "Pictures"),
        (FOLDERID_Music, "Music"),
        (FOLDERID_Videos, "Videos"),
    ];
    let mut roots: Vec<PathBuf> = own.iter().map(|(id, name)| crate::taskbar::folder(id).map_or_else(|| home.join(name), PathBuf::from)).collect();
    if let Some(one) = std::env::var_os("OneDrive").map(PathBuf::from) {
        roots.push(one);
    }
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut todo: std::collections::VecDeque<(PathBuf, u32)> = roots.into_iter().map(|r| (r, 0)).collect();
    while let Some((dir, deep)) = todo.pop_front() {
        if !seen.insert(dir.clone()) {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        let place = place(&dir, &home);
        for e in entries.flatten() {
            if out.len() >= MOST {
                return out;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            // `file_type` asks nothing more of the disk, and never fetches a
            // file that lies in the cloud.
            let Ok(kind) = e.file_type() else { continue };
            if name.starts_with(['.', '~', '$']) || name.eq_ignore_ascii_case("desktop.ini") {
                continue;
            }
            let path = e.path();
            if kind.is_dir() {
                if deep < DEEP && !matches!(name.as_str(), "node_modules" | "target" | "__pycache__") {
                    todo.push_back((path.clone(), deep + 1));
                }
            } else if !kind.is_file() {
                continue;
            }
            let what = if kind.is_dir() { What::Folder } else { What::File };
            out.push(Thing { what, name, place: place.clone(), target: path.to_string_lossy().into_owned() });
        }
    }
    out
}

/// A folder as seen from the user's own.
fn place(dir: &Path, home: &Path) -> String {
    dir.strip_prefix(home).unwrap_or(dir).to_string_lossy().replace('\\', " › ")
}

/// Opens the folder of `path` in Explorer, with it chosen.
pub fn reveal(path: &str) {
    let args = HSTRING::from(format!("/select,\"{}\"", as_it_is_now(path)));
    // SAFETY: NUL-terminated strings that outlive the call.
    let r = unsafe { ShellExecuteW(None, w!("open"), w!("explorer.exe"), &args, None, SW_SHOWNORMAL) };
    if r.0 as isize <= 32 {
        log::write(&format!("could not show a file in its folder: {}", r.0 as isize));
    }
}

/// Opens a program, a file, a settings page or an address as Explorer would.
/// Windows may take a second over it (it reads the shortcut, asks the virus
/// scanner, starts the program), so it happens on a thread of its own: the
/// dock goes on moving and the click is answered at once.
pub fn open(target: &str) {
    ask(target, false);
}

/// The same with an administrator's rights: Windows asks the user first.
pub fn open_as_admin(target: &str) {
    ask(target, true);
}

/// Windows' terminal, or its older shell where there is none.
pub fn terminal() -> &'static str {
    let there = std::env::var_os("LOCALAPPDATA").is_some_and(|d| std::fs::symlink_metadata(Path::new(&d).join(r"Microsoft\WindowsApps\wt.exe")).is_ok());
    if there { "wt.exe" } else { "powershell.exe" }
}

/// Where a program is that lay in a folder named after its version, and has
/// been brought up to date since. Everything else is where it was.
pub(crate) fn as_it_is_now(path: &str) -> std::borrow::Cow<'_, str> {
    let drive = path.as_bytes().get(1) == Some(&b':');
    if !drive || !path.to_ascii_lowercase().ends_with(".exe") || Path::new(path).exists() {
        return path.into();
    }
    let Some((base, file)) = hdx_core::dock::versioned(path).or_else(|| path.rsplit_once('\\')) else { return path.into() };
    let there = |e: &std::fs::DirEntry| e.path().join(file).is_file();
    let folders: Vec<String> = std::fs::read_dir(base).into_iter().flatten().flatten().filter(there).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    hdx_core::dock::newest(&folders).map_or(path.into(), |f| format!("{base}\\{f}\\{file}").into())
}

/// Where a program is started: many look for their own files there. Shortcuts
/// say it themselves.
fn starts_in(target: &str) -> Option<String> {
    let low = target.to_ascii_lowercase();
    if ![".exe", ".com", ".bat", ".cmd"].iter().any(|e| low.ends_with(e)) {
        return None;
    }
    match target.rsplit_once('\\') {
        Some((dir, _)) if !low.starts_with("shell:") => Some(format!("{dir}\\")),
        Some(_) => None,
        None => std::env::var("USERPROFILE").ok(),
    }
}

fn ask(target: &str, admin: bool) {
    use windows::Win32::UI::Shell::{SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW};
    use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
    let (target, click) = (target.to_string(), std::time::Instant::now());
    // SAFETY: a plain call. Our window had the click; the new one may come
    // to the front for it.
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    crate::in_apartment("open", move || {
        let target = as_it_is_now(&target);
        let folder = starts_in(&target).map(HSTRING::from);
        let target = HSTRING::from(&*target);
        let mut i = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOASYNC,
            lpVerb: if admin { w!("runas") } else { windows::core::PCWSTR::null() },
            lpFile: windows::core::PCWSTR(target.as_ptr()),
            lpDirectory: folder.as_ref().map_or(windows::core::PCWSTR::null(), |f| windows::core::PCWSTR(f.as_ptr())),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        // The target may be private; how it went is enough.
        // SAFETY: the strings outlive the call, and the size is that of the
        // struct.
        match unsafe { ShellExecuteExW(&mut i) } {
            Ok(()) => log::write(&format!("opened after {} ms", click.elapsed().as_millis())),
            Err(e) => log::write(&format!("could not open: {e}")),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_starts_where_it_lies() {
        assert_eq!(starts_in(r"D:\Game\game.exe").as_deref(), Some(r"D:\Game\"));
        assert_eq!(starts_in(r"D:\game.EXE").as_deref(), Some(r"D:\"));
        for other in [r"C:\a\Game.lnk", r"C:\a\b.txt", "ms-settings:display", r"shell:AppsFolder\{x}\Git\bash.exe", "https://a.b/c.html"] {
            assert_eq!(starts_in(other), None, "{other}");
        }
    }

    #[test]
    fn a_program_is_found_again_after_its_update() {
        let d = std::env::temp_dir().join(format!("islera-versions-{}", std::process::id()));
        for v in ["app-1.0.9", "app-1.0.10", "app-1.0.11"] {
            std::fs::create_dir_all(d.join(v)).unwrap();
        }
        // The newest hasn't come in whole.
        for v in ["app-1.0.9", "app-1.0.10"] {
            std::fs::write(d.join(v).join("D.exe"), b"MZ").unwrap();
        }
        let at = |v: &str| d.join(v).join("D.exe").to_string_lossy().into_owned();
        assert_eq!(as_it_is_now(&at("app-1.0.8")), at("app-1.0.10"));
        assert_eq!(as_it_is_now(&at("app-1.0.9")), at("app-1.0.9"), "still there");
        assert_eq!(as_it_is_now(&d.join("D.exe").to_string_lossy()), at("app-1.0.10"));
        let gone = d.join("other.exe").to_string_lossy().into_owned();
        assert_eq!(as_it_is_now(&gone), gone);
        let _ = std::fs::remove_dir_all(&d);
    }
}
