//! What Windows lists for an app in its own taskbar's menus: read on a
//! thread of its own when a menu opens, and opened by the shell, never as a
//! command line. After PixelPerch `src/taskbar/jumplist.rs` (MIT); what needs
//! no Windows is `hdx_core::jumps`.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use hdx_core::dock::App;
use hdx_core::jumps::{self, Entry, Group, How, KNOWN, Part, Thing};
use hdx_renderer::Picture;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Storage::FileSystem::GetDriveTypeW;
use windows::Win32::System::Com::StructuredStorage::{IStorage, PropVariantToBoolean, StgOpenStorage};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CLSCTX_LOCAL_SERVER, CoCreateInstance, CoTaskMemFree, IPersistStream, IStream, STATFLAG_NONAME, STATSTG, STGM_READ, STGM_SHARE_DENY_WRITE,
    STGM_SHARE_EXCLUSIVE, STREAM_SEEK_CUR, STREAM_SEEK_SET,
};
use windows::Win32::UI::Shell::Common::{IObjectArray, ITEMIDLIST};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::{
    ADLT_FREQUENT, ADLT_RECENT, AO_NONE, APPDOCLISTTYPE, ApplicationActivationManager, ApplicationDocumentLists, CMF_DEFAULTONLY, CMINVOKECOMMANDINFO, FOLDERID_LocalAppData,
    FOLDERID_ProgramFilesX64, FOLDERID_ProgramFilesX86, FOLDERID_RoamingAppData, FOLDERID_System, FOLDERID_SystemX86, FOLDERID_UserProgramFiles, FOLDERID_Windows,
    IApplicationActivationManager, IApplicationDocumentLists, IContextMenu, ILGetSize, IShellItem, IShellLinkW, KF_FLAG_DEFAULT, SEE_MASK_FLAG_NO_UI, SEE_MASK_INVOKEIDLIST,
    SHCreateItemFromIDList, SHCreateMemStream, SHDefExtractIconW, SHELLEXECUTEINFOW, SHGetIDListFromObject, SHGetKnownFolderPath, SHLoadIndirectString, SIGDN, SIGDN_FILESYSPATH,
    SIGDN_NORMALDISPLAY, ShellExecuteExW, ShellLink,
};
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, CreatePopupMenu, DestroyIcon, DestroyMenu, GET_MENU_DEFAULT_ITEM_FLAGS, GetMenuDefaultItem, HICON, SW_SHOWNORMAL,
};
use windows::core::{GUID, HSTRING, Interface, PCSTR, PWSTR};

use crate::taskbar::PKEY_APP_USER_MODEL_ID;
use crate::{News, Post, log, pictures, shelf, spawn};

/// Larger files aren't read, and after so long the menu goes without.
const MOST_BYTES: u64 = 2 * 1024 * 1024;
const MOST_TIME: Duration = Duration::from_millis(600);
/// For 20 units at 200 %, and a little more.
const ICON_PX: u32 = 48;

const TITLE: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xf29f85e0_4ff9_1068_ab91_08002b27b3d9), pid: 2 };
const LIST: GUID = GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3);
const SEPARATOR: PROPERTYKEY = PROPERTYKEY { fmtid: LIST, pid: 6 };
const CONTEXT: PROPERTYKEY = PROPERTYKEY { fmtid: LIST, pid: 20 };
const ARGUMENTS: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x436f2667_14e2_4feb_b30a_146c53b5b674), pid: 100 };

/// How a shell link begins where Windows stores it.
const LINK: [u8; 16] = [0x01, 0x14, 0x02, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46];
const FOOTER: u32 = 0xBABF_FBAB;

/// Looks for `app`'s list; it comes as `News::Jumps`, then its pictures as
/// `News::JumpPicture`, all with `ticket`.
pub fn read(post: Post, app: App, ticket: u64) {
    spawn("jumps", move || {
        let began = Instant::now();
        let found = list(&app, began + MOST_TIME).unwrap_or_default();
        if found.is_empty() {
            return;
        }
        post.send(News::Jumps(ticket, found.clone()));
        for (g, group) in found.iter().enumerate() {
            for (i, t) in group.things.iter().enumerate() {
                if let Some(p) = picture(t) {
                    post.send(News::JumpPicture(ticket, (g, i), p.shrunk(ICON_PX)));
                }
            }
        }
    });
}

fn known_path(id: &GUID) -> Option<String> {
    // SAFETY: the string is the caller's to free, which `owned` does.
    unsafe { owned(SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?) }
}

/// A string the shell allocated, copied and freed.
///
/// # Safety
/// `p` comes from the shell and is not used afterwards.
unsafe fn owned(p: PWSTR) -> Option<String> {
    // SAFETY: as said above.
    unsafe {
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.filter(|s| !s.is_empty())
    }
}

fn folders() -> Vec<(String, &'static str)> {
    [
        (&FOLDERID_System, "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}"),
        (&FOLDERID_SystemX86, "{D65231B0-B2F1-4857-A4CE-A8E7C6EA7D27}"),
        (&FOLDERID_Windows, "{F38BF404-1D43-42F2-9305-67DE0B28FC23}"),
        (&FOLDERID_ProgramFilesX64, "{6D809377-6AF0-444B-8957-A3773F02200E}"),
        (&FOLDERID_ProgramFilesX86, "{7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E}"),
        (&FOLDERID_UserProgramFiles, "{5CD7AEE2-2219-4A67-B85D-6C9CE15660CB}"),
        (&FOLDERID_LocalAppData, "{F1B32785-6FBA-4FCF-9D55-7B8E7F157091}"),
        (&FOLDERID_RoamingAppData, "{3EB685DB-65F9-4CF6-A03A-E3EF65729F3D}"),
    ]
    .into_iter()
    .filter_map(|(id, name)| Some((known_path(id)?, name)))
    .collect()
}

fn list(app: &App, until: Instant) -> Option<Vec<Group>> {
    let recent = PathBuf::from(std::env::var_os("APPDATA")?).join(r"Microsoft\Windows\Recent");
    let shortcut = app.shortcut.as_deref().unwrap_or_default();
    let of_link = shortcut.to_lowercase().ends_with(".lnk").then(|| app_of_link(shortcut)).flatten();
    let window = app.windows.first();
    let mut apps: Vec<&str> = window.map(|w| w.app.as_str()).into_iter().chain(of_link.as_deref()).collect();
    apps.extend(Some(shortcut).filter(|s| s.starts_with("shell:AppsFolder")));
    let programs = [window.map_or("", |w| w.program.as_str()), app.icon_of.as_str()];
    let programs: Vec<&str> = programs.into_iter().filter(|p| p.get(1..2) == Some(":")).collect();
    let ids = jumps::ids(&apps, &programs, &folders());
    let files = |id: &str| {
        let name = jumps::file_of(id);
        (recent.join(format!(r"CustomDestinations\{name}.customDestinations-ms")), recent.join(format!(r"AutomaticDestinations\{name}.automaticDestinations-ms")))
    };
    let id = ids.iter().find(|id| [files(id).0, files(id).1].iter().any(|f| f.is_file())).or(ids.first())?;
    let (own, kept) = files(id);
    let small = |f: &Path| std::fs::metadata(f).is_ok_and(|m| m.is_file() && m.len() <= MOST_BYTES);
    let set_down = own.is_file();
    let parts = if small(&own) { std::fs::read(&own).ok().and_then(|b| parts(&b, until)).unwrap_or_default() } else { Vec::new() };
    let often = parts.contains(&Part::Frequent);
    // Windows' own service first; what it won't say is read from its file.
    let mut last = documents(id, ADLT_RECENT, until);
    let mut most = if often { documents(id, ADLT_FREQUENT, until) } else { Vec::new() };
    let mut pinned = Vec::new();
    if small(&kept)
        && let Some([p, r, f]) = kept_things(&kept, [true, last.is_empty() && !set_down, often && most.is_empty()], until)
    {
        pinned = p;
        last = if last.is_empty() { r } else { last };
        most = if most.is_empty() { f } else { most };
    }
    Some(jumps::groups(parts, set_down, pinned, last, most))
}

/// The app id a shortcut carries.
fn app_of_link(path: &str) -> Option<String> {
    use windows::Win32::System::Com::IPersistFile;
    // SAFETY: COM calls on a file that may be anything, which only fails them.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(path), STGM_READ).ok()?;
        let id = link.cast::<IPropertyStore>().ok()?.GetValue(&PKEY_APP_USER_MODEL_ID).ok()?.to_string();
        Some(id).filter(|s| !s.is_empty())
    }
}

/// The files Windows knows an app had open.
fn documents(id: &str, which: APPDOCLISTTYPE, until: Instant) -> Vec<Thing> {
    // SAFETY: COM calls; what they give is owned here.
    unsafe {
        let all = || -> windows::core::Result<IObjectArray> {
            let docs: IApplicationDocumentLists = CoCreateInstance(&ApplicationDocumentLists, None, CLSCTX_INPROC_SERVER)?;
            docs.SetAppID(&HSTRING::from(id))?;
            docs.GetList(which, 2 * KNOWN as u32)
        };
        let Ok(all) = all() else { return Vec::new() };
        (0..all.GetCount().unwrap_or(0).min(2 * KNOWN as u32))
            .take_while(|_| Instant::now() < until)
            .filter_map(|i| match all.GetAt::<IShellItem>(i) {
                Ok(item) => of_item(&item),
                Err(_) => {
                    let link = all.GetAt::<IShellLinkW>(i).ok()?;
                    of_link(&link, None, &stored(&link)?)
                }
            })
            .collect()
    }
}

/// # Safety
/// `item` is a live shell item.
unsafe fn shown(item: &IShellItem, how: SIGDN) -> Option<String> {
    // SAFETY: the string is ours to free.
    unsafe { owned(item.GetDisplayName(how).ok()?) }
}

/// # Safety
/// `item` is a live shell item.
unsafe fn of_item(item: &IShellItem) -> Option<Thing> {
    // SAFETY: the list of ids is ours to free.
    unsafe {
        let name = jumps::named(&shown(item, SIGDN_NORMALDISPLAY)?);
        let ids = SHGetIDListFromObject(item).ok()?;
        let copy = ids_of(ids);
        CoTaskMemFree(Some(ids.cast()));
        (!name.is_empty() && !jumps::is_address(&name) && !copy.is_empty()).then(|| Thing {
            name,
            icon: None,
            file: shown(item, SIGDN_FILESYSPATH),
            item: None,
            how: How::Item(copy),
        })
    }
}

/// # Safety
/// `ids` is null or a list the shell made.
unsafe fn ids_of(ids: *const ITEMIDLIST) -> Vec<u8> {
    if ids.is_null() {
        return Vec::new();
    }
    // SAFETY: the shell says how long its own list is.
    unsafe {
        match ILGetSize(Some(ids)) as usize {
            n @ 1..=65_536 => std::slice::from_raw_parts(ids.cast::<u8>(), n).to_vec(),
            _ => Vec::new(),
        }
    }
}

/// The ids aligned as the shell wants them, with zeros to end them.
fn aligned(ids: &[u8]) -> Vec<u16> {
    let mut out: Vec<u16> = ids.chunks(2).map(|c| u16::from_le_bytes([c[0], c.get(1).copied().unwrap_or(0)])).collect();
    out.extend([0, 0]);
    out
}

fn stored(link: &IShellLinkW) -> Option<Vec<u8>> {
    // SAFETY: a stream of our own.
    unsafe {
        let s = SHCreateMemStream(None)?;
        link.cast::<IPersistStream>().ok()?.Save(&s, false).ok()?;
        s.Seek(0, STREAM_SEEK_SET, None).ok()?;
        whole(&s)
    }
}

fn whole(s: &IStream) -> Option<Vec<u8>> {
    // SAFETY: the buffer is as long as said.
    unsafe {
        let mut about = STATSTG::default();
        s.Stat(&mut about, STATFLAG_NONAME).ok()?;
        let mut buf = vec![0u8; usize::try_from(about.cbSize).ok()?.min(MOST_BYTES as usize)];
        let mut read = 0;
        s.Read(buf.as_mut_ptr().cast(), buf.len() as u32, Some(&mut read)).ok().ok()?;
        buf.truncate(read as usize);
        Some(buf)
    }
}

/// A link from its bytes, and how many of them it took.
fn link_from(b: &[u8]) -> Option<(IShellLinkW, usize)> {
    // SAFETY: the stream keeps a copy of `b`.
    unsafe {
        let s = SHCreateMemStream(Some(b))?;
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistStream>().ok()?.Load(&s).ok()?;
        let mut took = 0;
        s.Seek(0, STREAM_SEEK_CUR, Some(&mut took)).ok()?;
        Some((link, usize::try_from(took).ok()?))
    }
}

/// What an app has set down for itself, `….customDestinations-ms`. Read as
/// far as it makes sense.
fn parts(b: &[u8], until: Instant) -> Option<Vec<Part>> {
    if jumps::u32_at(b, 0)? != 2 {
        return None;
    }
    let count = jumps::u32_at(b, 4)?.min(16);
    let mut at = 12;
    let mut out = Vec::new();
    let things = |at: &mut usize| -> Option<Vec<Thing>> {
        let n = jumps::u32_at(b, *at)?.min(32);
        *at += 4;
        let mut all = Vec::new();
        for _ in 0..n {
            if Instant::now() >= until || b.get(*at..*at + 16)? != LINK {
                return None;
            }
            let rest = &b[*at + 16..];
            let (link, took) = link_from(rest).filter(|(_, n)| *n > 0 && *n <= rest.len())?;
            *at += 16 + took;
            // SAFETY: a live link of ours.
            all.extend(unsafe { of_link(&link, None, &rest[..took]) });
        }
        Some(all)
    };
    let mut one = || -> Option<Part> {
        let kind = jumps::u32_at(b, at)?;
        at += 4;
        let part = match kind {
            0 => {
                let n = usize::from(jumps::u16_at(b, at)?) * 2;
                let title = resolved(&jumps::text(b.get(at + 2..at + 2 + n)?));
                at += 2 + n;
                Part::Own(title, things(&mut at)?)
            }
            1 => {
                let which = jumps::u32_at(b, at)?;
                at += 4;
                if which == 1 { Part::Frequent } else { Part::Recent }
            }
            2 => Part::Tasks(things(&mut at)?),
            _ => return None,
        };
        if jumps::u32_at(b, at) == Some(FOOTER) {
            at += 4;
        }
        Some(part)
    };
    for _ in 0..count {
        let Some(p) = one() else { break };
        out.push(p);
    }
    Some(out)
}

/// From `….automaticDestinations-ms`: the pinned, the last and the most
/// used, as far as `want` asks for them.
fn kept_things(path: &Path, want: [bool; 3], until: Instant) -> Option<[Vec<Thing>; 3]> {
    // SAFETY: the storage is opened to be read and closed with its handles.
    unsafe {
        let all: IStorage = StgOpenStorage(&HSTRING::from(path), None, STGM_READ | STGM_SHARE_DENY_WRITE, None, 0).ok()?;
        let stream = |name: &str| whole(&all.OpenStream(&HSTRING::from(name), None, STGM_READ | STGM_SHARE_EXCLUSIVE, 0).ok()?);
        let table = jumps::entries(&stream("DestList")?)?;
        let load = |list: Vec<&Entry>| -> Vec<Thing> {
            list.into_iter()
                .take(2 * KNOWN)
                .take_while(|_| Instant::now() < until)
                .filter_map(|e| {
                    let b = stream(&format!("{:x}", e.id))?;
                    of_link(&link_from(&b)?.0, Some(&e.name), &b)
                })
                .take(KNOWN)
                .collect()
        };
        let [pinned, recent, often] = jumps::sorted(&table);
        Some([(pinned, want[0]), (recent, want[1]), (often, want[2])].map(|(l, on)| if on { load(l) } else { Vec::new() }))
    }
}

/// What a link says about itself.
///
/// # Safety
/// `link` is a live shell link; `bytes` are what it was read from.
unsafe fn of_link(link: &IShellLinkW, else_name: Option<&str>, bytes: &[u8]) -> Option<Thing> {
    let store = link.cast::<IPropertyStore>().ok();
    // SAFETY: plain reads of a link into buffers that say how long they are.
    unsafe {
        if store.as_ref().and_then(|s| s.GetValue(&SEPARATOR).ok()).is_some_and(|v| PropVariantToBoolean(&v).is_ok_and(|b| b.as_bool())) {
            return None;
        }
        let says = |k: &PROPERTYKEY| store.as_ref().and_then(|s| s.GetValue(k).ok()).map(|v| v.to_string()).unwrap_or_default();
        let mut buf = [0u16; 1024];
        let file = link.GetPath(&mut buf, std::ptr::null_mut(), 0).ok().map(|()| wide(&buf)).filter(|s| !s.is_empty());
        buf.fill(0);
        let about = link.GetDescription(&mut buf).ok().map(|()| wide(&buf)).unwrap_or_default();
        buf.fill(0);
        let mut n = 0;
        let icon = link.GetIconLocation(&mut buf, &mut n).ok().map(|()| (expanded(&wide(&buf)), n)).filter(|(p, _)| !p.is_empty());
        let ids = match link.GetIDList() {
            Ok(l) if !l.is_null() => {
                let copy = ids_of(l);
                CoTaskMemFree(Some(l.cast()));
                copy
            }
            _ => Vec::new(),
        };
        let app = Some(says(&PKEY_APP_USER_MODEL_ID)).filter(|a| a.contains('!'));
        let of_ids = || item_from(&ids).and_then(|i| shown(&i, SIGDN_NORMALDISPLAY)).unwrap_or_default();
        let of_file = || file.as_deref().map(jumps::named).unwrap_or_default();
        let named = |s: String| Some(jumps::named(&resolved(&s))).filter(|s| !s.is_empty() && !jumps::is_address(s));
        let name = named(says(&TITLE)).or_else(|| named(about)).or_else(|| named(of_ids())).or_else(|| named(else_name?.to_string())).or_else(|| named(of_file()))?;
        let how = match app {
            Some(app) => {
                buf.fill(0);
                let args = link.GetArguments(&mut buf).ok().map(|()| wide(&buf)).unwrap_or_default();
                let args = [args, says(&CONTEXT), says(&ARGUMENTS)].into_iter().find(|a| !a.is_empty()).unwrap_or_default();
                return Some(Thing { name, icon, file: None, item: None, how: How::App { app, args } });
            }
            None => How::Link(bytes.to_vec()),
        };
        Some(Thing { name, icon, file, item: (!ids.is_empty()).then_some(ids), how })
    }
}

fn item_from(ids: &[u8]) -> Option<IShellItem> {
    if ids.is_empty() {
        return None;
    }
    let ids = aligned(ids);
    // SAFETY: a list the shell wrote, aligned and ended by zeros.
    unsafe { SHCreateItemFromIDList(ids.as_ptr().cast::<ITEMIDLIST>()).ok() }
}

fn wide(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())])
}

/// `@shell32.dll,-123` as the words it stands for.
fn resolved(s: &str) -> String {
    let s = s.trim();
    let mut buf = [0u16; 512];
    // SAFETY: the buffer carries its length.
    if s.starts_with('@') && unsafe { SHLoadIndirectString(&HSTRING::from(s), &mut buf, None) }.is_ok() { wide(&buf) } else { s.to_string() }
}

/// `%SystemRoot%\x` with what stands between the signs put in.
fn expanded(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some((before, after)) = rest.split_once('%') {
        out.push_str(before);
        match after.split_once('%').and_then(|(name, after)| Some((std::env::var(name).ok()?, after))) {
            Some((v, after)) => {
                out.push_str(&v);
                rest = after;
            }
            None => {
                out.push('%');
                rest = after;
            }
        }
    }
    out + rest
}

// ---- Their pictures -----------------------------------------------------

/// A drive on the network can take seconds to answer.
fn near(path: &str) -> bool {
    const REMOTE: u32 = 4;
    let b = path.as_bytes();
    if b.len() > 2 && b[1] == b':' && b[0].is_ascii_alphabetic() {
        // SAFETY: a plain query.
        return unsafe { GetDriveTypeW(&HSTRING::from(&path[..2]) as &HSTRING) } != REMOTE;
    }
    !path.starts_with(['\\', '/'])
}

fn picture(t: &Thing) -> Option<Picture> {
    if t.icon.iter().map(|i| &i.0).chain(&t.file).any(|p| !near(p)) {
        return None;
    }
    let from = |(path, n): &(String, i32)| {
        let kind = Path::new(path).extension()?.to_str()?.to_ascii_lowercase();
        if ["png", "jpg", "jpeg", "bmp", "webp"].contains(&kind.as_str()) {
            return pictures::decode(&std::fs::read(path).ok()?, ICON_PX).ok();
        }
        let mut icon = HICON::default();
        // SAFETY: the icon is ours to destroy.
        unsafe {
            if SHDefExtractIconW(&HSTRING::from(path), *n, 0, Some(&mut icon), None, ICON_PX).is_err() || icon.is_invalid() {
                return None;
            }
            let p = pictures::of_icon(icon).ok();
            let _ = DestroyIcon(icon);
            p
        }
    };
    t.icon.as_ref().and_then(from).or_else(|| shelf::icon_of(t.file.as_ref().filter(|f| Path::new(f).exists())?).ok()).or_else(|| {
        let ids = match &t.how {
            How::Item(ids) => ids,
            _ => t.item.as_ref()?,
        };
        shelf::icon_of_item(&item_from(ids)?).ok()
    })
}

// ---- Opening them -------------------------------------------------------

/// Opens it as Windows' own list would, on a thread of its own.
pub fn open(how: How) {
    // SAFETY: a plain call: our window had the click.
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    crate::in_apartment("jump", move || {
        let r = match &how {
            How::App { app, args } => start_app(app, args),
            How::Item(ids) => invoke_item(ids),
            How::Link(b) => invoke_link(b),
        };
        if let Err(e) = r {
            log::write(&format!("could not open from the app's list: {e}"));
        }
    });
}

fn start_app(app: &str, args: &str) -> windows::core::Result<()> {
    // SAFETY: strings that outlive the call.
    unsafe {
        let m: IApplicationActivationManager = CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER)?;
        m.ActivateApplication(&HSTRING::from(app), &HSTRING::from(args), AO_NONE).map(|_| ())
    }
}

fn invoke_item(ids: &[u8]) -> windows::core::Result<()> {
    let mut ids = aligned(ids);
    let mut i = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_INVOKEIDLIST | SEE_MASK_FLAG_NO_UI,
        lpIDList: ids.as_mut_ptr().cast(),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: the ids outlive the call.
    unsafe { ShellExecuteExW(&mut i) }
}

/// The link's own first choice, as a double click would take it.
fn invoke_link(b: &[u8]) -> windows::core::Result<()> {
    let (link, _) = link_from(b).ok_or_else(windows::core::Error::empty)?;
    // SAFETY: the menu is ours and destroyed here.
    unsafe {
        let shell: IContextMenu = link.cast()?;
        let menu = CreatePopupMenu()?;
        let r = shell.QueryContextMenu(menu, 0, 1, 0x7FFF, CMF_DEFAULTONLY).ok().and_then(|()| {
            let first = GetMenuDefaultItem(menu, 0, GET_MENU_DEFAULT_ITEM_FLAGS(0));
            let n = if first == u32::MAX { 0 } else { first.saturating_sub(1) };
            let info = CMINVOKECOMMANDINFO {
                cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
                fMask: SEE_MASK_FLAG_NO_UI,
                lpVerb: PCSTR(n as usize as *const u8),
                nShow: SW_SHOWNORMAL.0,
                ..Default::default()
            };
            shell.InvokeCommand(&info)
        });
        let _ = DestroyMenu(menu);
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_aligned_and_ended_and_signs_put_in() {
        assert_eq!(aligned(&[1, 2, 3]), [0x0201, 3, 0, 0]);
        assert_eq!(expanded("100 % sure"), "100 % sure");
        assert!(expanded(r"%SystemRoot%\x").ends_with(r"\x") && !expanded(r"%SystemRoot%\x").contains('%'));
        assert!(parts(&[2, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0], Instant::now()).unwrap().is_empty());
    }
}
