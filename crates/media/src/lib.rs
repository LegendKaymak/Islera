//! What is playing, and which player to follow. Where it comes from is the
//! platform's business (Windows: GSMTC; later Linux: MPRIS).
//!
//! Session choice, position estimation, late artwork and Apple Music's
//! run-together artist are adapted from PixelPerch `src/music/` (MIT); see
//! COMPONENT_MAP.md.
#![forbid(unsafe_code)]

use std::sync::Arc;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    pub app_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    pub position_ms: u64,
    /// 0 when the player doesn't say (live streams).
    pub duration_ms: u64,
    /// When `position_ms` was true.
    pub updated_at_ms: u64,
    pub rate: f64,
    pub can_seek: bool,
    /// The encoded picture.
    pub art: Option<Arc<Vec<u8>>>,
}

impl Track {
    /// Where playback is at `now`: still while paused, never past the end.
    pub fn position(&self, now: u64) -> u64 {
        let mut pos = self.position_ms;
        if self.playing && self.rate.is_finite() && self.rate > 0.0 {
            pos = pos.saturating_add((now.saturating_sub(self.updated_at_ms) as f64 * self.rate) as u64);
        }
        if self.duration_ms > 0 { pos.min(self.duration_ms) } else { pos }
    }

    /// 0 to 1; `None` when the length isn't known.
    pub fn progress(&self, now: u64) -> Option<f32> {
        (self.duration_ms > 0).then(|| self.position(now) as f32 / self.duration_ms as f32)
    }

    pub fn same_song(&self, other: &Track) -> bool {
        self.title == other.title && self.artist == other.artist
    }

    /// The player's name, as far as its id tells.
    pub fn player(&self) -> String {
        let id = self.app_id.to_ascii_lowercase();
        const KNOWN: [(&str, &str); 10] = [
            ("spotify", "Spotify"),
            ("applemusic", "Apple Music"),
            ("msedge", "Microsoft Edge"),
            ("chrome", "Google Chrome"),
            ("firefox", "Firefox"),
            ("308046b0af4a39cb", "Firefox"),
            ("vlc", "VLC"),
            ("opera", "Opera"),
            ("brave", "Brave"),
            ("zunemusic", "Media Player"),
        ];
        if let Some((_, name)) = KNOWN.iter().find(|(k, _)| id.contains(k)) {
            return (*name).into();
        }
        let last = self.app_id.rsplit(['\\', '!', '/']).next().unwrap_or_default();
        last.strip_suffix(".exe").unwrap_or(last).into()
    }
}

/// What a button asks the player for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    PlayPause,
    Next,
    Previous,
    /// 0 to 1.
    Seek(f32),
}

/// One session as the picker sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub id: String,
    pub playing: bool,
    /// When it last started playing.
    pub active_ms: u64,
}

/// A playing session first (the one started last), else the one the system
/// calls current, else the one active last.
pub fn pick(list: &[Candidate], current: Option<&str>) -> Option<usize> {
    let is_current = |s: &Candidate| current.is_some_and(|id| id.eq_ignore_ascii_case(&s.id));
    list.iter().enumerate().max_by_key(|(_, s)| (s.playing, !s.playing && is_current(s), s.active_ms, is_current(s))).map(|(i, _)| i)
}

/// How often to look again for a picture that comes after the title.
pub const ART_LOOKS: u8 = 4;

/// The picture to show after a look: the last track's (`before`) isn't taken
/// for this one's until the last look, and a failed look changes nothing.
pub fn choose_art<T: PartialEq>(read: Option<T>, current: Option<T>, before: Option<&T>, last_look: bool) -> Option<T> {
    match read {
        None => current,
        Some(a) if !last_look && before == Some(&a) => current,
        some => some,
    }
}

/// Apple Music for Windows gives "Artist — Album" as the artist and no album.
pub fn artist_and_album(app_id: &str, artist: &str, album: &str) -> (String, String) {
    let split = || [" \u{2014} ", " \u{2013} "].iter().find_map(|s| artist.split_once(s)).map(|(a, b)| (a.trim().to_string(), b.trim().to_string())).filter(|(a, _)| !a.is_empty());
    let apple = album.is_empty() && app_id.to_ascii_lowercase().contains("applemusic");
    apple.then(split).flatten().unwrap_or_else(|| (artist.into(), album.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(id: &str, playing: bool, active_ms: u64) -> Candidate {
        Candidate { id: id.into(), playing, active_ms }
    }

    #[test]
    fn the_playing_session_wins_then_the_current_one() {
        assert_eq!(pick(&[c("a", false, 50), c("b", true, 10)], Some("a")), Some(1));
        assert_eq!(pick(&[c("a", true, 10), c("b", true, 90)], Some("a")), Some(1));
        assert_eq!(pick(&[c("a", false, 10), c("b", false, 90)], Some("A")), Some(0));
        assert_eq!(pick(&[], None), None);
    }

    #[test]
    fn the_position_moves_only_while_playing_and_never_past_the_end() {
        let t = Track { playing: true, position_ms: 10_000, duration_ms: 12_000, updated_at_ms: 1_000, rate: 1.0, ..Default::default() };
        assert_eq!(t.position(2_000), 11_000);
        assert_eq!(t.position(99_000), 12_000);
        assert_eq!(t.position(0), 10_000, "a clock before the report");
        assert_eq!(Track { playing: false, ..t.clone() }.position(99_000), 10_000);
        for rate in [f64::NAN, f64::INFINITY, -1.0] {
            assert_eq!(Track { rate, ..t.clone() }.position(1_500), 10_000);
        }
        assert_eq!(Track { duration_ms: 0, ..t }.progress(0), None);
    }

    #[test]
    fn the_last_tracks_picture_is_not_shown_for_the_next() {
        assert_eq!(choose_art(Some("old"), None, Some(&"old"), false), None);
        assert_eq!(choose_art(Some("new"), None, Some(&"old"), false), Some("new"));
        assert_eq!(choose_art(Some("old"), None, Some(&"old"), true), Some("old"), "one album, one picture");
        assert_eq!(choose_art(None, Some("new"), Some(&"old"), false), Some("new"));
    }

    #[test]
    fn apple_music_is_taken_apart_and_others_left_alone() {
        let apple = "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App";
        assert_eq!(artist_and_album(apple, "Band \u{2014} Record", ""), ("Band".into(), "Record".into()));
        assert_eq!(artist_and_album("Spotify.exe", "Band \u{2014} X", ""), ("Band \u{2014} X".into(), String::new()));
    }

    #[test]
    fn players_have_names() {
        let name = |id: &str| Track { app_id: id.into(), ..Default::default() }.player();
        assert_eq!(name("Spotify.exe"), "Spotify");
        assert_eq!(name("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), "Spotify");
        assert_eq!(name(r"C:\Apps\foobar2000.exe"), "foobar2000");
    }
}
