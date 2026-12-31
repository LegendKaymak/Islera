//! Store icons are addressed by family AND application. Two apps (for
//! example Mail and Calendar) may be shipped in the same package.
use std::path::{Component, Path, PathBuf};

use hdx_renderer::Picture;
use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS};
use windows::Win32::Storage::Packaging::Appx::{AppxFactory, GetPackagePathByFullName, GetPackagesByPackageFamily, IAppxFactory};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, STGM_READ, STGM_SHARE_DENY_NONE};
use windows::Win32::UI::Shell::{IShellItem, IShellItem2, SHCreateStreamOnFileEx};
use windows::core::{HSTRING, Interface, PWSTR, w};

use crate::taskbar::{PKEY_APP_USER_MODEL_ID, shell_string};

#[path = "icon_variant.rs"]
mod variant;

/// The id of the app a shortcut opens, where its program doesn't tell: Store
/// apps, and web pages as apps.
pub(crate) fn item_id(item: &IShellItem) -> Option<String> {
    let item: IShellItem2 = item.cast().ok()?;
    // SAFETY: GetString hands the caller a COM allocation.
    unsafe { shell_string(item.GetString(&PKEY_APP_USER_MODEL_ID).ok()?) }.filter(|s| s.contains('!') || s.contains("_crx_"))
}

/// Look only in the current user's installed packages. Include resource
/// packages, which may hold the higher scale images for the main package.
fn roots(family: &str) -> Vec<PathBuf> {
    let family = HSTRING::from(family);
    let (mut count, mut length) = (0, 0);
    // SAFETY: use the sizes returned by the first query. If registration
    // changes between calls, discard the result. Names point into storage.
    unsafe {
        if GetPackagesByPackageFamily(&family, &mut count, None, &mut length, None) != ERROR_INSUFFICIENT_BUFFER || count == 0 || length == 0 {
            return vec![];
        }
        let mut names = vec![PWSTR::null(); count as usize];
        let mut storage = vec![0u16; length as usize];
        if GetPackagesByPackageFamily(&family, &mut count, Some(names.as_mut_ptr()), &mut length, Some(PWSTR(storage.as_mut_ptr()))) != ERROR_SUCCESS {
            return vec![];
        }
        names
            .into_iter()
            .take(count as usize)
            .filter_map(|name| {
                let mut n = 0;
                if name.is_null() || GetPackagePathByFullName(name, &mut n, None) != ERROR_INSUFFICIENT_BUFFER || n < 2 {
                    return None;
                }
                let mut path = vec![0u16; n as usize];
                if GetPackagePathByFullName(name, &mut n, Some(PWSTR(path.as_mut_ptr()))) != ERROR_SUCCESS {
                    return None;
                }
                Some(PathBuf::from(String::from_utf16(path.get(..n.checked_sub(1)? as usize)?).ok()?))
            })
            .collect()
    }
}

fn logo(root: &Path, id: &str) -> Option<PathBuf> {
    let file = root.join("AppxManifest.xml");
    // SAFETY: COM is initialized by the icon reader. The stream is read-only.
    // Both strings returned by Appx are freed once, including non-matches.
    unsafe {
        let stream = SHCreateStreamOnFileEx(&HSTRING::from(file.as_os_str()), (STGM_READ | STGM_SHARE_DENY_NONE).0, 0, false, None).ok()?;
        let factory: IAppxFactory = CoCreateInstance(&AppxFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let apps = factory.CreateManifestReader(&stream).ok()?.GetApplications().ok()?;
        while apps.GetHasCurrent().ok()?.as_bool() {
            let app = apps.GetCurrent().ok()?;
            if app.GetAppUserModelId().ok().and_then(|p| shell_string(p)).is_some_and(|s| s.eq_ignore_ascii_case(id)) {
                for key in [w!("Square44x44Logo"), w!("Square30x30Logo"), w!("SmallLogo")] {
                    if let Some(value) = app.GetStringValue(key).ok().and_then(|p| shell_string(p)) {
                        let path = PathBuf::from(value);
                        if path.components().all(|c| matches!(c, Component::Normal(_))) && !path.to_string_lossy().contains(':') {
                            return Some(path);
                        }
                    }
                }
                return None;
            }
            if !apps.MoveNext().ok()?.as_bool() {
                break;
            }
        }
    }
    None
}

pub(crate) fn picture(id: &str) -> Option<Picture> {
    let (family, app) = id.split_once('!')?;
    if !family.contains('_') || app.is_empty() || id.contains(['\\', '/', ':', '\0']) {
        return None;
    }
    let roots = roots(family);
    let relative = roots.iter().find_map(|dir| logo(dir, id))?;
    let stem = relative.file_stem()?.to_str()?;
    let mut choices = Vec::new();
    for dir in roots {
        let path = dir.join(&relative);
        for entry in std::fs::read_dir(path.parent()?).into_iter().flatten().flatten() {
            if let Some(rank) = entry.file_name().to_str().and_then(|name| variant::rank(stem, name)) {
                choices.push((rank, entry.path()));
            }
        }
    }
    choices.sort_unstable_by(|a, b| b.cmp(a));
    for ((kind, _), path) in choices {
        let Ok(meta) = path.symlink_metadata() else { continue };
        if !meta.is_file() || meta.len() > 8 * 1024 * 1024 {
            continue;
        }
        if let Some(p) = std::fs::read(path).ok().and_then(|b| crate::pictures::decode(&b, 512).ok())
            && p.bgra.iter().skip(3).step_by(4).any(|&a| a > 12)
            && (kind > 0 || p.bgra.iter().skip(3).step_by(4).any(|&a| a < 12))
        {
            // WIC already returns premultiplied BGRA. Crop before scaling.
            return Some(p.trimmed());
        }
    }
    None
}
