//! Words in the user's language, from `assets/locales/*.json`. A new language
//! is a new file and a line here.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    /// As Windows is.
    #[default]
    Auto,
    Tr,
    En,
}

type Words = HashMap<String, String>;

fn table(json: &str) -> Words {
    serde_json::from_str(json).unwrap_or_default()
}

fn tr_words() -> &'static Words {
    static W: OnceLock<Words> = OnceLock::new();
    W.get_or_init(|| table(include_str!("../../../assets/locales/tr.json")))
}

fn en_words() -> &'static Words {
    static W: OnceLock<Words> = OnceLock::new();
    W.get_or_init(|| table(include_str!("../../../assets/locales/en.json")))
}

/// The words of one language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tr(Lang);

impl Tr {
    /// `system`: Windows' own locale name, for `Lang::Auto`.
    pub fn new(lang: Lang, system: &str) -> Self {
        Tr(match lang {
            Lang::Auto if system.to_ascii_lowercase().starts_with("tr") => Lang::Tr,
            Lang::Auto => Lang::En,
            l => l,
        })
    }

    pub fn is_turkish(self) -> bool {
        self.0 == Lang::Tr
    }

    pub fn locale(self) -> &'static str {
        if self.is_turkish() { "tr-TR" } else { "en-US" }
    }

    /// The words for `key`; the key itself when a file lacks it.
    pub fn get(self, key: &'static str) -> &'static str {
        let own = if self.is_turkish() { tr_words() } else { en_words() };
        own.get(key).or_else(|| en_words().get(key)).map_or(key, String::as_str)
    }

    /// A number with this language's decimal mark.
    pub fn decimal(self, v: f64, places: usize) -> String {
        let s = format!("{v:.places$}");
        if self.is_turkish() { s.replace('.', ",") } else { s }
    }

    /// With one digit after the comma, for small shares.
    pub fn percent_one(self, v: f32) -> String {
        let n = self.decimal(f64::from(v), 1);
        if self.is_turkish() { format!("%{n}") } else { format!("{n}%") }
    }

    /// Percent signs go before the number in Turkish.
    pub fn percent(self, v: f32) -> String {
        let n = v.round() as i32;
        if self.is_turkish() { format!("%{n}") } else { format!("{n}%") }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_languages_have_the_same_words() {
        let (tr, en) = (tr_words(), en_words());
        assert!(en.len() > 80, "the files were read");
        let mut missing: Vec<_> = en.keys().filter(|k| !tr.contains_key(*k)).collect();
        missing.extend(tr.keys().filter(|k| !en.contains_key(*k)));
        assert!(missing.is_empty(), "only in one file: {missing:?}");
        assert!(tr.values().chain(en.values()).all(|v| !v.trim().is_empty()));
    }

    #[test]
    fn auto_follows_windows() {
        assert!(Tr::new(Lang::Auto, "tr-TR").is_turkish());
        assert!(!Tr::new(Lang::Auto, "de-DE").is_turkish());
        assert!(!Tr::new(Lang::En, "tr-TR").is_turkish());
    }

    #[test]
    fn numbers_are_written_the_local_way() {
        let (tr, en) = (Tr::new(Lang::Tr, ""), Tr::new(Lang::En, ""));
        assert_eq!((tr.decimal(7.25, 1), en.decimal(7.25, 1)), ("7,2".into(), "7.2".into()));
        assert_eq!((tr.percent(41.6), en.percent(41.6)), ("%42".into(), "42%".into()));
    }
}
