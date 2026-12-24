//! The AI shortcuts: pages the user opens with one click.

use serde::{Deserialize, Serialize};

use crate::Rgba;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Link {
    pub name: String,
    pub url: String,
}

/// Name, page, and the colour of its tile while there is no logo. The first
/// six are there from the start, the others are suggested.
const KNOWN: [(&str, &str, u32); 14] = [
    ("Claude", "https://claude.ai/new", 0xD97757),
    ("ChatGPT", "https://chatgpt.com/", 0x10A37F),
    ("Gemini", "https://gemini.google.com/app", 0x4285F4),
    ("Grok", "https://grok.com/", 0x6B7280),
    ("Perplexity", "https://www.perplexity.ai/", 0x1FB8CD),
    ("Kimi", "https://www.kimi.com/", 0x3B82F6),
    ("Copilot", "https://copilot.microsoft.com/", 0x0F6CBD),
    ("DeepSeek", "https://chat.deepseek.com/", 0x4D6BFE),
    ("Mistral", "https://chat.mistral.ai/", 0xFA520F),
    ("Meta AI", "https://www.meta.ai/", 0x8B3DFF),
    ("Qwen", "https://chat.qwen.ai/", 0x615CED),
    ("NotebookLM", "https://notebooklm.google.com/", 0x34A853),
    ("Poe", "https://poe.com/", 0x9B51E0),
    ("HuggingChat", "https://huggingface.co/chat/", 0xE0A500),
];
const FIRST: usize = 6;

fn link(k: &(&str, &str, u32)) -> Link {
    Link { name: k.0.into(), url: k.1.into() }
}

pub fn first() -> Vec<Link> {
    KNOWN[..FIRST].iter().map(link).collect()
}

/// Known ones that aren't among `have`.
pub fn suggested(have: &[Link]) -> Vec<Link> {
    KNOWN.iter().filter(|k| !have.iter().any(|l| l.host() == host(k.1))).map(link).collect()
}

/// The host in `url`, without the port.
fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |r| r.1);
    let rest = rest.split(['/', '?', '#']).next().unwrap_or("");
    rest.split(':').next().unwrap_or("")
}

impl Link {
    pub fn host(&self) -> &str {
        host(&self.url)
    }

    /// From what somebody typed: an address, with a name before it or not.
    pub fn read(typed: &str) -> Option<Link> {
        let words: Vec<&str> = typed.split_whitespace().collect();
        let (address, name) = words.split_last()?;
        let (scheme, rest) = match address.split_once("://") {
            Some((s, r)) if s.eq_ignore_ascii_case("http") || s.eq_ignore_ascii_case("https") => (Some(s.to_ascii_lowercase()), r),
            Some(_) => return None,
            None => (None, *address),
        };
        let cut = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (place, path) = rest.split_at(cut);
        let place = place.to_ascii_lowercase();
        let (h, port) = place.split_once(':').map_or((place.as_str(), None), |(h, p)| (h, Some(p)));
        let own = h == "localhost";
        let parts_fit =
            h.split('.').all(|p| !p.is_empty() && p.len() <= 63 && !p.starts_with('-') && !p.ends_with('-') && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'));
        if !parts_fit || !(own || h.contains('.')) || h.len() > 253 || port.is_some_and(|p| p.parse::<u16>().is_err()) {
            return None;
        }
        if path.len() > 1_500 || path.chars().any(|c| unseen(c) || "\"<>\\^`{|}".contains(c)) {
            return None;
        }
        // Programs on this PC seldom speak https.
        let scheme = scheme.unwrap_or_else(|| if own || numbers(h) { "http" } else { "https" }.into());
        let url = format!("{scheme}://{place}{}", if path.is_empty() { "/" } else { path });
        let name = if name.is_empty() { named(h) } else { name.join(" ").chars().filter(|c| !unseen(*c)).take(40).collect() };
        Some(Link { name, url })
    }

    /// Only what `read` would make is opened, whatever the file says.
    pub fn is_safe(&self) -> bool {
        Link::read(&self.url).is_some_and(|l| l.url == self.url)
    }

    /// Writes the address as `read` does. `false` for what is none.
    pub fn tidy(&mut self) -> bool {
        if self.url.split_whitespace().count() != 1 {
            return false;
        }
        let Some(l) = Link::read(&self.url) else { return false };
        self.url = l.url;
        self.name.retain(|c| !unseen(c));
        if self.name.trim().is_empty() {
            self.name = l.name;
        }
        true
    }

    /// A host the whole world knows. The others are nobody else's business.
    pub fn is_public(&self) -> bool {
        let h = self.host();
        let last = h.rsplit('.').next().unwrap_or("");
        h.contains('.') && !numbers(h) && !["local", "lan", "home", "internal", "localhost", "test", "arpa"].contains(&last)
    }

    /// The tile's colour while there is no logo.
    pub fn color(&self) -> Rgba {
        let h = self.host();
        if let Some(k) = KNOWN.iter().find(|k| host(k.1) == h) {
            return Rgba::rgb(k.2);
        }
        let n = h.bytes().fold(7u32, |n, b| n.wrapping_mul(31).wrapping_add(u32::from(b)));
        Rgba::from_hsl((n % 360) as f32, 0.55, 0.5)
    }
}

/// Characters that show nothing, or turn around what others show.
fn unseen(c: char) -> bool {
    c.is_control() || matches!(c, '\u{ad}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
}

fn numbers(h: &str) -> bool {
    h.split('.').all(|p| p.bytes().all(|b| b.is_ascii_digit()))
}

/// "chat.example.com" is called Example.
fn named(h: &str) -> String {
    if let Some(k) = KNOWN.iter().find(|k| host(k.1).trim_start_matches("www.") == h.trim_start_matches("www.")) {
        return k.0.into();
    }
    if numbers(h) {
        return h.into();
    }
    let mut parts: Vec<&str> = h.split('.').collect();
    while parts.len() > 2 && ["www", "chat", "app", "web", "my"].contains(&parts[0]) {
        parts.remove(0);
    }
    let mut c = parts[0].chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(s: &str) -> Option<(String, String)> {
        Link::read(s).map(|l| (l.name, l.url))
    }

    #[test]
    fn addresses_are_read_as_people_type_them() {
        let is = |s, name: &str, url: &str| assert_eq!(read(s), Some((name.into(), url.into())), "{s}");
        is("copilot.microsoft.com", "Copilot", "https://copilot.microsoft.com/");
        is("  Benim Botum  HTTPS://Chat.Example.com/A?b=1 ", "Benim Botum", "https://chat.example.com/A?b=1");
        is("chat.example.com", "Example", "https://chat.example.com/");
        is("perplexity.ai", "Perplexity", "https://perplexity.ai/");
        is("localhost:3000", "Localhost", "http://localhost:3000/");
        is("192.168.1.20:8080/chat", "192.168.1.20", "http://192.168.1.20:8080/chat");
    }

    #[test]
    fn nothing_but_web_pages_gets_in() {
        for s in [
            "",
            "claude",
            "file:///c:/windows/system32/calc.exe",
            "javascript://a.b/%0aalert(1)",
            "a@b.com",
            "https://",
            "x..com",
            "a.com:99999",
            "a.com/\"x",
            "ms-settings:display",
            "-a.com",
        ] {
            assert_eq!(read(s), None, "{s}");
        }
        let l = |url: &str| Link { name: "x".into(), url: url.into() };
        assert!(l("https://claude.ai/new").is_safe());
        assert!(!l("calc.exe").is_safe() && !l("name https://a.b/").is_safe() && !l("file:///c:/x.y").is_safe());
    }

    #[test]
    fn logos_are_only_asked_for_public_places() {
        let public = |s| Link::read(s).unwrap().is_public();
        assert!(public("claude.ai"));
        assert!(!public("localhost:80") && !public("10.0.0.1") && !public("nas.local") && !public("llm.home.arpa"));
    }

    #[test]
    fn what_a_file_holds_is_tidied() {
        let mut l = Link { name: "a\u{202e}b".into(), url: "HTTPS://NAS.LOCAL".into() };
        assert!(!l.is_safe());
        assert!(l.tidy() && l.is_safe() && !l.is_public());
        assert_eq!((l.name.as_str(), l.url.as_str()), ("ab", "https://nas.local/"));
        assert!(!Link { name: "x".into(), url: "file:///c:/x.y".into() }.tidy());
        assert_eq!(read("a.com/\u{202e}gpj"), None);
    }

    #[test]
    fn six_come_first_and_the_rest_is_suggested() {
        let have = first();
        assert_eq!(have.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["Claude", "ChatGPT", "Gemini", "Grok", "Perplexity", "Kimi"]);
        assert!(have.iter().all(|l| l.is_safe() && l.is_public()));
        assert_eq!(suggested(&have).len(), KNOWN.len() - FIRST);
        assert_eq!(suggested(&[]).len(), KNOWN.len());
    }
}
