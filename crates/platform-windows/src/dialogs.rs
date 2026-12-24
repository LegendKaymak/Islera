//! Windows' own dialogs.

use std::path::PathBuf;

use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{FOS_FORCEFILESYSTEM, FileOpenDialog, FileSaveDialog, IFileDialog, IFileOpenDialog, IFileSaveDialog, SIGDN_FILESYSPATH};
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK, MessageBoxW};
use windows::core::{HSTRING, Interface, Result, w};

use crate::Handle;

/// Asks for a settings file to write or to read; `None` when called off.
pub fn settings_file(owner: Handle, save: bool) -> Option<PathBuf> {
    let ask = || -> Result<PathBuf> {
        // SAFETY: plain COM calls; the name Windows gives is freed once.
        unsafe {
            let d: IFileDialog = if save {
                CoCreateInstance::<_, IFileSaveDialog>(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?.cast()?
            } else {
                CoCreateInstance::<_, IFileOpenDialog>(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?.cast()?
            };
            d.SetOptions(d.GetOptions()? | FOS_FORCEFILESYSTEM)?;
            d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("Islera (*.json)"), pszSpec: w!("*.json") }])?;
            d.SetDefaultExtension(w!("json"))?;
            if save {
                d.SetFileName(w!("Islera.json"))?;
            }
            d.Show(Some(owner.hwnd()))?;
            let p = d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0.cast()));
            Ok(PathBuf::from(s))
        }
    };
    ask().ok().filter(|p| !p.as_os_str().is_empty())
}

pub fn warn(owner: Option<Handle>, text: &str) {
    // SAFETY: the strings outlive the call.
    unsafe { MessageBoxW(owner.map(Handle::hwnd), &HSTRING::from(text), w!("Islera"), MB_OK | MB_ICONWARNING) };
}
