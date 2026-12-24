//! Newer versions of Islera: what the page of its releases says, and what is
//! told of it.

use crate::i18n::Tr;

/// Where the newest release is described. Nothing about the user goes there.
pub const LATEST: &str = "https://api.github.com/repos/LegendKaymak/Islera/releases/latest";
/// A file of a release comes from nowhere else.
const FILES: &str = "https://github.com/LegendKaymak/Islera/releases/download/";
/// The program itself among them.
const PROGRAM: &str = "islera.exe";
const MOST: u64 = 64 << 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub url: String,
    pub size: u64,
    pub sha256: [u8; 32],
}

fn numbers(version: &str) -> Option<(u32, u32, u32)> {
    let mut n = version.split('.').map(|p| p.parse().ok());
    let all = (n.next()??, n.next()??, n.next()??);
    n.next().is_none().then_some(all)
}

/// Whether `version` comes after `own`. What is no version does not.
pub fn newer(version: &str, own: &str) -> bool {
    numbers(version).zip(numbers(own)).is_some_and(|(a, b)| a > b)
}

fn checksum(digest: &str) -> Option<[u8; 32]> {
    let hex = digest.strip_prefix("sha256:").filter(|h| h.len() == 64 && h.is_ascii())?;
    let mut sum = [0; 32];
    for (i, b) in sum.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(sum)
}

impl Release {
    /// From GitHub's description of a release. One without a checksum, or with
    /// its file anywhere else, is none.
    pub fn read(v: &serde_json::Value) -> Option<Release> {
        let set = |k: &str| v[k].as_bool().unwrap_or(false);
        let version = v["tag_name"].as_str()?.trim_start_matches('v').to_string();
        numbers(&version).filter(|_| !set("draft") && !set("prerelease"))?;
        let file = v["assets"].as_array()?.iter().find(|a| a["name"] == PROGRAM)?;
        let url = file["browser_download_url"].as_str().filter(|u| u.starts_with(FILES) && !u.contains(".."))?.to_string();
        let size = file["size"].as_u64().filter(|n| (1..=MOST).contains(n))?;
        Some(Release { version, url, size, sha256: checksum(file["digest"].as_str()?)? })
    }
}

/// How far it is with a newer version. What went wrong is a key of words.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Unasked,
    Looking,
    Newest,
    Found(String),
    Fetching(String),
    /// It lies beside the program and goes in when nobody is disturbed.
    Ready(String),
    Failed(&'static str),
}

impl State {
    pub fn words(&self, tr: Tr) -> String {
        let of = |k: &'static str, v: &str| tr.get(k).replace("{}", v);
        match self {
            State::Unasked => tr.get("up.unasked").into(),
            State::Looking => tr.get("up.looking").into(),
            State::Newest => tr.get("up.newest").into(),
            State::Found(v) => of("up.found", v),
            State::Fetching(v) => of("up.fetching", v),
            State::Ready(v) => of("up.ready", v),
            State::Failed(why) => tr.get(why).into(),
        }
    }

    pub fn busy(&self) -> bool {
        matches!(self, State::Looking | State::Fetching(_))
    }

    /// There is one to put in.
    pub fn there(&self) -> bool {
        matches!(self, State::Found(_) | State::Ready(_))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn answer(url: &str, digest: &str) -> serde_json::Value {
        json!({"tag_name": "v2.7.0", "draft": false, "prerelease": false, "assets": [
            {"name": "Islera-2.7.0.zip", "size": 5, "browser_download_url": url, "digest": digest},
            {"name": "islera.exe", "size": 6_000_000, "browser_download_url": url, "digest": digest},
        ]})
    }

    const URL: &str = "https://github.com/LegendKaymak/Islera/releases/download/v2.7.0/islera.exe";

    #[test]
    fn versions_are_numbers_not_words() {
        assert!(newer("2.10.0", "2.9.9") && newer("3.0.0", "2.99.99"));
        assert!(!newer("2.6.0", "2.6.0") && !newer("2.5.9", "2.6.0"));
        assert!(!newer("neu", "2.6.0") && !newer("2.7", "2.6.0") && !newer("2.7.0.1", "2.6.0"));
    }

    #[test]
    fn a_release_is_taken_only_whole_and_from_its_own_page() {
        let sum = format!("sha256:{}", "0a".repeat(32));
        let r = Release::read(&answer(URL, &sum)).unwrap();
        assert_eq!((r.version.as_str(), r.size, r.sha256), ("2.7.0", 6_000_000, [10; 32]));
        for url in ["http://github.com/LegendKaymak/Islera/releases/download/v2.7.0/islera.exe", "https://github.com/someone/Islera/releases/download/v2.7.0/islera.exe"] {
            assert_eq!(Release::read(&answer(url, &sum)), None, "{url}");
        }
        for sum in ["", "sha256:", "md5:0a", &sum[..70], &sum.replace('a', "ğ")] {
            assert_eq!(Release::read(&answer(URL, sum)), None, "{sum}");
        }
        let mut early = answer(URL, &sum);
        early["prerelease"] = json!(true);
        assert_eq!(Release::read(&early), None);
        assert_eq!(Release::read(&json!({"message": "Not Found"})), None);
    }
}
