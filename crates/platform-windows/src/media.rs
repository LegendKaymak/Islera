//! What plays, from Windows' media sessions: everything that shows up in its
//! own volume flyout. Adapted from PixelPerch `src/music/session.rs` (MIT).
//!
//! All of it happens on Windows' and our own background threads; the main
//! thread gets `News::Media` and calls `act`, which never waits.

use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use hdx_media::{ART_LOOKS, Candidate, Command, Track, artist_and_album, choose_art, pick};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionMediaProperties as Properties, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::DataReader;
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::core::Result;

use crate::system::now;
use crate::{News, Post, log, spawn};

const MAX_ART_BYTES: u64 = 4 * 1024 * 1024;
const TICKS_PER_MS: i64 = 10_000;
/// Between looks for a picture that comes after the title.
const ART_WAIT: Duration = Duration::from_millis(700);

struct Tracked {
    session: Session,
    id: String,
    playing: bool,
    active_ms: u64,
    tokens: [i64; 3],
}

#[derive(Default)]
struct State {
    manager: Option<Manager>,
    sessions: Vec<Tracked>,
    /// (title, artist) the picture belongs to.
    song: Option<(String, String)>,
    art: Option<Arc<Vec<u8>>>,
    art_before: Option<Arc<Vec<u8>>>,
    looks: u8,
    looking: bool,
    sent: Option<Option<Track>>,
}

/// The session the buttons act on, apart from `State`, so that the main
/// thread never waits for a player that is slow to answer.
#[derive(Default)]
struct Shown {
    session: Option<Session>,
    start: i64,
    duration_ms: u64,
}

struct Shared {
    post: Post,
    state: Mutex<State>,
    shown: Mutex<Shown>,
}

pub struct MediaService(Arc<Shared>);

impl MediaService {
    pub fn start(post: Post) -> Self {
        let shared = Arc::new(Shared { post, state: Default::default(), shown: Default::default() });
        let weak = Arc::downgrade(&shared);
        spawn("media", move || {
            if let Err(e) = connect(&weak) {
                log::write(&format!("media sessions: {e}"));
            }
        });
        Self(shared)
    }

    pub fn act(&self, c: Command) {
        let Ok(shown) = self.0.shown.lock() else { return };
        let Some(s) = &shown.session else { return };
        let r = match c {
            Command::PlayPause => s.TryTogglePlayPauseAsync().map(drop),
            Command::Next => s.TrySkipNextAsync().map(drop),
            Command::Previous => s.TrySkipPreviousAsync().map(drop),
            Command::Seek(part) => {
                let ms = (f64::from(part.clamp(0.0, 1.0)) * shown.duration_ms as f64) as i64;
                s.TryChangePlaybackPositionAsync(shown.start + ms * TICKS_PER_MS).map(drop)
            }
        };
        if let Err(e) = r {
            log::write(&format!("media command: {e}"));
        }
    }
}

impl Drop for MediaService {
    fn drop(&mut self) {
        if let Ok(mut st) = self.0.state.lock() {
            st.sessions.drain(..).for_each(|t| unsubscribe(&t));
            st.manager = None;
        }
    }
}

fn connect(weak: &Weak<Shared>) -> Result<()> {
    let manager = Manager::RequestAsync()?.join()?;
    let (a, b) = (weak.clone(), weak.clone());
    manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
        refresh(&a);
        Ok(())
    }))?;
    manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
        refresh(&b);
        Ok(())
    }))?;
    if let Some(s) = weak.upgrade()
        && let Ok(mut st) = s.state.lock()
    {
        st.manager = Some(manager);
    }
    refresh(weak);
    Ok(())
}

fn subscribe(s: &Session, weak: &Weak<Shared>) -> [i64; 3] {
    let (a, b, c) = (weak.clone(), weak.clone(), weak.clone());
    [
        s.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
            refresh(&a);
            Ok(())
        })),
        s.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
            refresh(&b);
            Ok(())
        })),
        s.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
            refresh(&c);
            Ok(())
        })),
    ]
    .map(|r| r.unwrap_or(0))
}

fn unsubscribe(t: &Tracked) {
    let [a, b, c] = t.tokens;
    let _ = t.session.RemoveMediaPropertiesChanged(a);
    let _ = t.session.RemovePlaybackInfoChanged(b);
    let _ = t.session.RemoveTimelinePropertiesChanged(c);
}

/// Looks at every session again and tells what is new.
fn refresh(weak: &Weak<Shared>) {
    let Some(shared) = weak.upgrade() else { return };
    let Ok(mut st) = shared.state.lock() else { return };
    let Some(manager) = st.manager.clone() else { return };
    let at = now();

    let mut old = std::mem::take(&mut st.sessions);
    let list: Vec<Session> = manager.GetSessions().map(|v| v.into_iter().collect()).unwrap_or_default();
    for s in list {
        let mut t = match old.iter().position(|t| t.session == s) {
            Some(i) => old.swap_remove(i),
            None => {
                Tracked { id: s.SourceAppUserModelId().map(|h| h.to_string_lossy()).unwrap_or_default(), tokens: subscribe(&s, weak), session: s, playing: false, active_ms: at }
            }
        };
        let playing = t.session.GetPlaybackInfo().and_then(|p| p.PlaybackStatus()).is_ok_and(|s| s == Status::Playing);
        if playing && !t.playing {
            t.active_ms = at;
        }
        t.playing = playing;
        st.sessions.push(t);
    }
    old.iter().for_each(unsubscribe);

    let current = manager.GetCurrentSession().ok().and_then(|s| st.sessions.iter().position(|t| t.session == s));
    let list: Vec<Candidate> = st.sessions.iter().map(|t| Candidate { id: t.id.clone(), playing: t.playing, active_ms: t.active_ms }).collect();
    let picked = pick(&list, current.map(|i| list[i].id.as_str()));
    // Browser tabs share an id: while nothing plays, take Windows' own.
    let picked = picked.map(|i| if list[i].playing { i } else { current.unwrap_or(i) });

    let track = picked.and_then(|i| read(&mut st, i));
    if let Ok(mut shown) = shared.shown.lock() {
        *shown = match (&track, picked) {
            (Some(t), Some(i)) => {
                let s = st.sessions[i].session.clone();
                let start = s.GetTimelineProperties().and_then(|t| t.StartTime()).map_or(0, |t| t.duration);
                Shown { session: Some(s), start, duration_ms: t.duration_ms }
            }
            _ => Shown::default(),
        };
    }
    let again = track.is_some() && !st.looking && st.looks < ART_LOOKS;
    if again {
        st.looks += 1;
        st.looking = true;
    }
    let new = st.sent.as_ref() != Some(&track);
    if new {
        st.sent = Some(track.clone());
    }
    drop(st);
    if new {
        shared.post.send(News::Media(track));
    }
    if again {
        let weak = weak.clone();
        spawn("media-art", move || {
            std::thread::sleep(ART_WAIT);
            if let Some(s) = weak.upgrade()
                && let Ok(mut st) = s.state.lock()
            {
                st.looking = false;
            }
            refresh(&weak);
        });
    }
}

/// A WinRT time (100 ns since 1601) on our own clock.
fn to_clock(universal: i64) -> u64 {
    // SAFETY: no arguments, can't fail.
    let f = unsafe { GetSystemTimeAsFileTime() };
    let here = (i64::from(f.dwHighDateTime) << 32) | i64::from(f.dwLowDateTime);
    if universal <= 0 || universal > here { now() } else { now().saturating_sub(((here - universal) / TICKS_PER_MS) as u64) }
}

fn read(st: &mut State, i: usize) -> Option<Track> {
    let t = &st.sessions[i];
    let p = t.session.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
    let title = p.Title().map(|h| h.to_string_lossy()).unwrap_or_default();
    let artist = p.Artist().map(|h| h.to_string_lossy()).unwrap_or_default();
    let album = p.AlbumTitle().map(|h| h.to_string_lossy()).unwrap_or_default();
    let (artist, album) = artist_and_album(&t.id, &artist, &album);
    let info = t.session.GetPlaybackInfo().ok();
    let rate = info.as_ref().and_then(|p| p.PlaybackRate().ok()).and_then(|r| r.Value().ok()).unwrap_or(1.0);
    let can_seek = info.as_ref().and_then(|p| p.Controls().ok()).and_then(|c| c.IsPlaybackPositionEnabled().ok()).unwrap_or(false);
    let (position_ms, duration_ms, updated_at_ms) = t.session.GetTimelineProperties().map_or((0, 0, now()), |l| {
        let start = l.StartTime().map_or(0, |d| d.duration);
        let ms = |v: i64| ((v - start).max(0) / TICKS_PER_MS) as u64;
        (ms(l.Position().map_or(0, |d| d.duration)), ms(l.EndTime().map_or(0, |d| d.duration)), to_clock(l.LastUpdatedTime().map_or(0, |d| d.universal_time)))
    });
    let (app_id, playing) = (t.id.clone(), t.playing);

    let song = (title.clone(), artist.clone());
    if st.song.as_ref() != Some(&song) {
        st.art_before = st.art.take().or(st.art_before.take());
        st.song = Some(song);
        st.looks = 0;
    }
    if st.looks <= ART_LOOKS {
        let last = st.looks == ART_LOOKS && !st.looking;
        st.art = choose_art(picture(&p).map(Arc::new), st.art.take(), st.art_before.as_ref(), last);
        if last {
            st.looks += 1;
        }
    }
    Some(Track { app_id, title, artist, album, playing, position_ms, duration_ms, updated_at_ms, rate, can_seek, art: st.art.clone() })
}

fn picture(p: &Properties) -> Option<Vec<u8>> {
    let stream = p.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
    let size = stream.Size().ok().filter(|s| (1..=MAX_ART_BYTES).contains(s))?;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
    let n = reader.LoadAsync(size as u32).ok()?.join().ok()?;
    let mut bytes = vec![0u8; n as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    Some(bytes)
}
