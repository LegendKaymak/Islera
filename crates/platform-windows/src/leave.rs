//! Locking, sleeping, restarting and switching off, as chosen in the Start
//! menu.

use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::LockWorkStation;

use crate::{log, spawn};

fn told(what: &str, r: windows::core::Result<()>) {
    if let Err(e) = r {
        log::write(&format!("{what}: {e}"));
    }
}

pub fn lock() {
    // SAFETY: a plain call.
    told("lock", unsafe { LockWorkStation() });
}

pub fn sleep() {
    // It comes back only after waking up.
    spawn("sleep", || {
        // SAFETY: a plain call; neither hibernation nor force.
        if unsafe { SetSuspendState(0, 0, 0) } == 0 {
            log::write("sleep: Windows would not");
        }
    });
}

/// By Windows' own program, which asks open apps to save first.
fn shutdown(how: &[&str]) {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    let exe = std::env::var_os("SystemRoot").map_or_else(|| "shutdown.exe".into(), |r| std::path::PathBuf::from(r).join(r"System32\shutdown.exe"));
    if let Err(e) = std::process::Command::new(exe).args(how).args(["/t", "0"]).creation_flags(NO_WINDOW).spawn() {
        log::write(&format!("shutdown: {e}"));
    }
}

pub fn restart() {
    shutdown(&["/r"]);
}

/// As Start does it: Windows is quick to come back.
pub fn off() {
    shutdown(&["/s", "/hybrid"]);
}

/// Signs the user out; Windows lets open apps ask first.
pub fn sign_out() {
    use windows::Win32::System::Shutdown::{EWX_LOGOFF, ExitWindowsEx, SHTDN_REASON_FLAG_PLANNED};
    // SAFETY: a plain call.
    told("sign out", unsafe { ExitWindowsEx(EWX_LOGOFF, SHTDN_REASON_FLAG_PLANNED) });
}

/// Who is signed in, as Windows shows it.
pub fn user() -> String {
    std::env::var("USERNAME").unwrap_or_default()
}
