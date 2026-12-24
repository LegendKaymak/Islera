//! Synced lyrics from LRCLIB, for the song that plays. Only its title,
//! artist, album and length are sent. Adapted from PixelPerch
//! `src/music/lyrics.rs` (MIT).

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub at_ms: u32,
    pub text: String,
}

/// A hit of the search must be this close to the song's length.
pub const SLACK_MS: u64 = 3_000;

/// "[mm:ss]", "[mm:ss.xx]", "[mm:ss.xxx]", several to a line; others, like
/// "[ar:…]", are left out.
pub fn parse_lrc(s: &str) -> Vec<Line> {
    let mut out = Vec::new();
    let mut offset = 0i32;
    for raw in s.strip_prefix('\u{feff}').unwrap_or(s).lines() {
        if let Some(value) = raw.trim().strip_prefix("[offset:").and_then(|s| s.strip_suffix(']')) {
            if let Ok(ms) = value.trim().parse() {
                offset = ms;
            }
            continue;
        }
        let mut rest = raw;
        let mut stamps = Vec::new();
        while let Some(after) = rest.trim_start().strip_prefix('[') {
            let Some(end) = after.find(']') else { break };
            match stamp(&after[..end]) {
                Some(ms) => stamps.push(ms),
                None => break,
            }
            rest = &after[end + 1..];
        }
        let text = rest.trim();
        out.extend(stamps.into_iter().map(|at_ms| Line { at_ms, text: text.to_string() }));
    }
    out.sort_by_key(|l| l.at_ms);
    // A positive offset brings the words sooner.
    if offset != 0 {
        for l in &mut out {
            l.at_ms = (i64::from(l.at_ms) - i64::from(offset)).clamp(0, i64::from(u32::MAX)) as u32;
        }
    }
    out
}

fn stamp(t: &str) -> Option<u32> {
    let (mm, rest) = t.split_once(':')?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(mm.trim()) || rest.ends_with('.') {
        return None;
    }
    let mm: u32 = mm.trim().parse().ok()?;
    let (ss, frac) = rest.split_once('.').unwrap_or((rest, ""));
    if !digits(ss) || !frac.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let ss: u32 = ss.parse().ok()?;
    if ss >= 60 {
        return None;
    }
    let frac_ms = match frac.len() {
        0 => 0,
        1 => frac.parse::<u32>().ok()? * 100,
        2 => frac.parse::<u32>().ok()? * 10,
        _ => frac[..3].parse::<u32>().ok()?,
    };
    u32::try_from(u64::from(mm) * 60_000 + u64::from(ss) * 1000 + u64::from(frac_ms)).ok()
}

/// The line being sung at `ms`: the last one that has begun.
pub fn current(lines: &[Line], ms: u64) -> Option<usize> {
    lines.partition_point(|l| u64::from(l.at_ms) <= ms).checked_sub(1)
}

const NOISE: [&str; 6] = ["official", "video", "audio", "lyric", "visuali", "remaster"];

/// "(Official Video)" and the like go.
fn without_noise(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find(['(', '[']) {
        let close = if rest.as_bytes()[i] == b'(' { ')' } else { ']' };
        let Some(j) = rest[i..].find(close) else { break };
        let inner = rest[i + 1..i + j].to_lowercase();
        out.push_str(&rest[..i]);
        let short = inner.split(|c: char| !c.is_alphanumeric()).any(|w| matches!(w, "hd" | "4k" | "mv"));
        if !short && !NOISE.iter().any(|w| inner.contains(w)) {
            out.push_str(&rest[i..=i + j]);
        }
        rest = &rest[i + j + 1..];
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What to look for: a video's "Artist - Title" is taken apart.
pub fn terms(title: &str, artist: &str) -> (String, String) {
    let mut t = without_noise(title);
    if let Some((left, _)) = t.split_once(" | ") {
        t = left.trim().to_string();
    }
    let mut a = artist.trim().trim_end_matches(" - Topic").to_string();
    if a.len() > 4 && a.to_ascii_lowercase().ends_with("vevo") {
        a.truncate(a.len() - 4);
        a = a.trim().to_string();
    }
    if let Some((left, right)) = [" - ", " – ", " — "].iter().filter_map(|sep| t.split_once(sep)).min_by_key(|(left, _)| left.len()) {
        a = left.trim().to_string();
        t = right.trim().to_string();
    }
    (t, a)
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub fn exact_url(title: &str, artist: &str, album: &str, duration_ms: u64) -> String {
    format!("https://lrclib.net/api/get?artist_name={}&track_name={}&album_name={}&duration={}", encode(artist), encode(title), encode(album), duration_ms / 1000)
}

pub fn search_url(title: &str, artist: &str) -> String {
    format!("https://lrclib.net/api/search?artist_name={}&track_name={}", encode(artist), encode(title))
}

/// The synced lyrics of one answer.
pub fn synced(v: &serde_json::Value) -> Option<Vec<Line>> {
    let lines = parse_lrc(v.get("syncedLyrics")?.as_str()?);
    (!lines.is_empty()).then_some(lines)
}

/// The first hit of a search that is as long as the song.
pub fn best(hits: &serde_json::Value, duration_ms: u64) -> Option<Vec<Line>> {
    let close = |h: &&serde_json::Value| {
        let d = h.get("duration").and_then(serde_json::Value::as_f64).unwrap_or(0.0) * 1000.0;
        duration_ms == 0 || (d - duration_ms as f64).abs() <= SLACK_MS as f64
    };
    hits.as_array()?.iter().filter(close).find_map(synced)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamps_are_read_and_others_left_out() {
        let l = parse_lrc("[ar:Kaymak]\n[00:01.50]Bir\n[00:03]İki\n[01:00.123][00:02.0]Üç\n[xx:yy]no");
        let at: Vec<u32> = l.iter().map(|l| l.at_ms).collect();
        assert_eq!(at, [1500, 2000, 3000, 60_123]);
        assert_eq!(current(&l, 2500), Some(1));
        assert_eq!(current(&l, 100), None);
        assert_eq!(parse_lrc("[offset:500]\n[00:01]a")[0].at_ms, 500);
    }

    #[test]
    fn a_videos_title_is_taken_apart() {
        assert_eq!(terms("Kaymak - Gece Sürüşü (Official Video) [4K]", "KaymakVEVO"), ("Gece Sürüşü".into(), "Kaymak".into()));
        assert_eq!(terms("Hyper (Remix)", "Kaymak - Topic"), ("Hyper (Remix)".into(), "Kaymak".into()));
        assert!(exact_url("Gece Sürüşü", "Kaymak", "", 214_000).ends_with("&album_name=&duration=214"));
    }

    #[test]
    fn a_search_hit_has_to_be_as_long_as_the_song() {
        let hits = serde_json::json!([{ "duration": 100.0, "syncedLyrics": "[00:01]a" }, { "duration": 214.5, "syncedLyrics": "[00:02]b" }]);
        assert_eq!(best(&hits, 214_000).unwrap()[0].text, "b");
        assert_eq!(best(&hits, 50_000), None);
    }
}
