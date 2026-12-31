//! What is new in this version, from `CHANGELOG.md`: the island says it once
//! after an update.

use crate::i18n::Tr;
use crate::update::newer;

const LOG: &str = include_str!("../../../CHANGELOG.md");
/// More versions than that nobody reads at once.
const MOST: usize = 6;

/// What one version brought.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Brought {
    pub version: String,
    pub things: Vec<String>,
}

/// Everything after the version `old`, the newest first.
pub fn since(old: &str, tr: Tr) -> Vec<Brought> {
    read(LOG, old, if tr.is_turkish() { "Türkçe" } else { "English" })
}

fn read(log: &str, old: &str, lang: &str) -> Vec<Brought> {
    let part = |part: &str| {
        let (head, rest) = part.split_once('\n')?;
        let version = head.split_whitespace().next()?;
        if !newer(version, old) {
            return None;
        }
        // Up to the next language. Versions from before there were two of
        // them have nothing here.
        let own = rest.split("\n### ").find_map(|p| p.trim_start_matches("### ").strip_prefix(lang))?;
        let mut things: Vec<String> = Vec::new();
        for line in own.lines().map(str::trim_end) {
            match (line.strip_prefix("- "), things.last_mut()) {
                (Some(new), _) => things.push(new.trim().into()),
                // A long one goes on in the next line.
                (None, Some(last)) if line.starts_with("  ") => {
                    last.push(' ');
                    last.push_str(line.trim());
                }
                _ => {}
            }
        }
        (!things.is_empty()).then(|| Brought { version: version.into(), things })
    };
    log.split("\n## ").skip(1).filter_map(part).take(MOST).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Lang;

    #[test]
    fn this_version_says_in_both_languages_what_it_brought() {
        let own = env!("CARGO_PKG_VERSION");
        let [tr, en] = [Lang::Tr, Lang::En].map(|l| since("2.13.1", Tr::new(l, "")));
        assert_eq!((tr[0].version.as_str(), en[0].version.as_str()), (own, own), "CHANGELOG.md begins with the version that is built");
        assert_eq!(tr[0].things.len(), en[0].things.len());
        assert_ne!(tr[0].things, en[0].things);
    }

    #[test]
    fn only_what_came_after_the_last_version_is_new() {
        let log = "# Changelog\n\n## 3.1.0 · 2027-01-02\n\n### Türkçe\n\n- Bir\n  uzun.\n- İki.\n\n### English\n\n- One.\n- Two.\n\n## 3.0.0\n\n### Türkçe\n\n- Üç.\n\n### English\n\n- Three.\n\n## 2.9.0\n\n- Only English.\n";
        let b = |version: &str, things: &[&str]| Brought { version: version.into(), things: things.iter().map(|t| t.to_string()).collect() };
        assert_eq!(read(log, "3.0.0", "Türkçe"), [b("3.1.0", &["Bir uzun.", "İki."])]);
        assert_eq!(read(log, "2.8.0", "English"), [b("3.1.0", &["One.", "Two."]), b("3.0.0", &["Three."])]);
        assert_eq!(read(log, "3.1.0", "English"), []);
        assert_eq!(read(log, "", "English"), [], "a version that isn't known");
    }
}
