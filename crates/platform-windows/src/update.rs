//! Fetches a newer version of the program and puts it in the place of this
//! one. A program that runs can't be written over, but it can be renamed: the
//! new file takes its name, starts, and asks this one to make room as any
//! other version does. If it never asks, everything goes back.

use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};

use hdx_core::update::{LATEST, Release};
use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
use windows::core::HRESULT;

use crate::net::Net;
use crate::{News, Post, log, spawn, system};

/// "Not found", from a server.
const NOT_FOUND: HRESULT = HRESULT(0x8019_0194_u32 as i32);

/// How long ago the user last touched keyboard or mouse, in milliseconds.
pub fn idle_ms() -> u32 {
    crate::watch::idle_ms()
}

/// Asks for the newest release; the answer comes as `News::Latest`.
pub fn look(post: Post) {
    spawn("update", move || {
        let latest = Net::new().and_then(|n| n.json(LATEST));
        post.send(News::Latest(match latest {
            Ok(v) => Ok(v.as_ref().and_then(Release::read)),
            Err(e) if e.code() == NOT_FOUND => Err("up.none"),
            Err(e) => {
                log::write(&format!("update: {e}"));
                Err("up.net")
            }
        }));
    });
}

/// Fetches it; it comes as `News::Fetched`.
pub fn fetch(post: Post, r: Release) {
    spawn("update", move || post.send(News::Fetched(get(&r).inspect_err(|e| log::write(&format!("update {}: {}", r.version, e.1))).map_err(|e| e.0))));
}

fn get(r: &Release) -> std::result::Result<Waiting, (&'static str, String)> {
    let w = Waiting::beside(system::program_to_keep());
    // From a run before, maybe.
    if std::fs::read(&w.new).is_ok_and(|b| is_right(&b, r)) {
        return Ok(w);
    }
    let bytes = Net::new().and_then(|n| n.bytes(&r.url, r.size as usize, 600)).map_err(|e| ("up.net", e.to_string()))?;
    if !is_right(&bytes, r) {
        return Err(("up.bad", format!("{} bytes that are not what the release says", bytes.len())));
    }
    let kept = w.new.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&w.new, &bytes));
    kept.map_err(|e| ("up.place", format!("{}: {e}", w.new.display())))?;
    Ok(w)
}

fn sha256(bytes: &[u8]) -> Option<[u8; 32]> {
    let mut sum = [0; 32];
    // SAFETY: plain slices, and one of Windows' own standing handles.
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, bytes, &mut sum) }.is_ok().then_some(sum)
}

fn is_right(bytes: &[u8], r: &Release) -> bool {
    bytes.len() as u64 == r.size && bytes.starts_with(b"MZ") && sha256(bytes) == Some(r.sha256)
}

/// A newer version that lies beside the program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waiting {
    place: PathBuf,
    new: PathBuf,
    old: PathBuf,
}

impl Waiting {
    fn beside(place: PathBuf) -> Self {
        Self { new: place.with_extension("new.exe"), old: place.with_extension("old.exe"), place }
    }

    /// The new file takes the program's name, and the old one another.
    pub fn go_in(&self) -> Result<()> {
        if !self.new.is_file() {
            return Err(Error::new(ErrorKind::NotFound, "the new file has gone"));
        }
        let _ = std::fs::remove_file(&self.old);
        let there = self.place.exists();
        if there {
            std::fs::rename(&self.place, &self.old)?;
        }
        std::fs::rename(&self.new, &self.place).inspect_err(|_| {
            if there {
                let _ = std::fs::rename(&self.old, &self.place);
            }
        })
    }

    /// After `go_in`: as it was before. The new file isn't tried again.
    pub fn go_back(&self) {
        let away = std::fs::remove_file(&self.place).or_else(|_| std::fs::rename(&self.place, &self.new));
        if let Err(e) = away.and_then(|()| std::fs::rename(&self.old, &self.place)) {
            log::write(&format!("update: not taken back: {e}"));
        }
    }

    /// Starts what is in place now; it asks us to go.
    pub fn start(&self) -> Result<()> {
        let mut c = std::process::Command::new(&self.place);
        c.arg("--after").arg(std::process::id().to_string());
        if let Some(d) = self.place.parent() {
            c.current_dir(d);
        }
        c.spawn().map(|_| ())
    }
}

/// Once the new version has run for a while, the one before it can go.
pub fn tidy() {
    if let Ok(exe) = std::env::current_exe() {
        remove_old(&exe);
    }
}

fn remove_old(exe: &Path) {
    let _ = std::fs::remove_file(exe.with_extension("old.exe"));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("islera-update-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn only_the_very_file_of_the_release_is_right() {
        // SHA-256 of "abc", from the standard.
        let abc = sha256(b"abc").unwrap();
        assert_eq!(abc[..4], [0xBA, 0x78, 0x16, 0xBF]);
        let file = b"MZ and the rest";
        let r = Release { version: "9.9.9".into(), url: String::new(), size: file.len() as u64, sha256: sha256(file).unwrap() };
        assert!(is_right(file, &r));
        assert!(!is_right(b"MZ and the resT", &r));
        assert!(!is_right(b"MZ", &r));
        assert!(!is_right(b"<html>", &Release { size: 6, sha256: sha256(b"<html>").unwrap(), ..r }));
    }

    #[test]
    fn a_running_program_is_replaced_and_brought_back() {
        let d = folder("swap");
        let place = d.join("Islera (2).exe");
        // This very test, running under the program's name.
        std::fs::copy(std::env::current_exe().unwrap(), &place).unwrap();
        let mut child = std::process::Command::new(&place).args(["update::tests::waits_a_moment", "--exact", "--ignored"]).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(400));
        let was = std::fs::metadata(&place).unwrap().len();
        let w = Waiting::beside(place.clone());
        assert!(w.go_in().is_err(), "nothing to put in");
        assert_eq!(std::fs::metadata(&place).unwrap().len(), was);

        std::fs::write(&w.new, b"MZ new").unwrap();
        w.go_in().unwrap();
        assert_eq!(std::fs::read(&place).unwrap(), b"MZ new");
        assert!(w.old.exists() && !w.new.exists());
        w.go_back();
        assert_eq!(std::fs::metadata(&place).unwrap().len(), was);
        assert!(!w.old.exists());

        std::fs::write(&w.new, b"MZ new").unwrap();
        w.go_in().unwrap();
        child.wait().unwrap();
        remove_old(&place);
        assert!(!w.old.exists() && place.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    #[ignore = "it is the program that runs in the test above"]
    fn waits_a_moment() {
        std::thread::sleep(std::time::Duration::from_secs(3));
    }
}
