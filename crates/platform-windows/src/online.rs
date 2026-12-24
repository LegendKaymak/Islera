//! The weather and the song's words, each asked for on a thread of its own.

use hdx_core::lyrics::{self, Line};
use hdx_core::weather;

use crate::net::Net;
use crate::{News, Post, log, spawn};

/// The weather at `place`; `News::Weather` brings it, or why not.
pub fn weather(post: Post, place: String, lang: &'static str) {
    spawn("weather", move || {
        let offline = |step: &'static str| {
            move |e: windows::core::Error| {
                log::write(&format!("weather: {step}: {e}"));
                "wx.err.offline"
            }
        };
        let answer = (|| {
            let net = Net::new().map_err(offline("network"))?;
            let p = match weather::read_here(&place) {
                Some(p) => p,
                None => {
                    let mut found = None;
                    for asked in weather::tries(&place) {
                        found = net.json(&weather::find_url(&asked, lang)).map_err(offline("place"))?.as_ref().and_then(weather::parse_place);
                        if found.is_some() {
                            break;
                        }
                    }
                    found.ok_or("wx.err.nowhere")?
                }
            };
            let v = net.json(&weather::forecast_url(&p)).map_err(offline("forecast"))?.ok_or("wx.err.offline")?;
            weather::parse_report(p, &v).ok_or("wx.err.offline")
        })();
        // Neither the place nor what was typed goes into the log.
        log::write(&match &answer {
            Ok(_) => "weather: up to date".to_string(),
            Err(e) => format!("weather: {e}"),
        });
        post.send(News::Weather(place, answer));
    });
}

/// Asks Windows where the machine is, because the user clicked for it;
/// `News::Located` brings it, or why not. Windows asks for the permission
/// itself and shows its sign while it looks.
pub fn locate(post: Post) {
    use windows::Devices::Geolocation::{Geolocator, PositionAccuracy};
    use windows::Foundation::TimeSpan;
    use windows::Win32::Foundation::E_ACCESSDENIED;
    spawn("place", move || {
        let found = (|| {
            let g = Geolocator::new()?;
            // The town is enough: no satellites.
            g.SetDesiredAccuracy(PositionAccuracy::Default)?;
            // One from the last ten minutes will do; without any, it gives up.
            let of = |s: i64| TimeSpan { duration: s * 10_000_000 };
            let p = g.GetGeopositionAsyncWithAgeAndTimeout(of(600), of(20))?.join()?.Coordinate()?.Point()?.Position()?;
            Ok((p.Latitude, p.Longitude))
        })();
        post.send(News::Located(found.map_err(|e: windows::core::Error| {
            log::write(&format!("place: {e}"));
            if e.code() == E_ACCESSDENIED { "wx.err.denied" } else { "wx.err.no-place" }
        })));
    });
}

/// The words of a song; `News::Lyrics` brings them, empty when there are
/// none.
pub fn lyrics(post: Post, title: String, artist: String, album: String, duration_ms: u64) {
    spawn("lyrics", move || {
        let lines = (|| -> Option<Vec<Line>> {
            let net = Net::new().ok()?;
            let (t, a) = lyrics::terms(&title, &artist);
            if let Some(l) = net.json(&lyrics::exact_url(&t, &a, &album, duration_ms)).ok().flatten().as_ref().and_then(lyrics::synced) {
                return Some(l);
            }
            lyrics::best(&net.json(&lyrics::search_url(&t, &a)).ok()??, duration_ms)
        })();
        post.send(News::Lyrics(title, artist, lines.unwrap_or_default()));
    });
}

/// Mutes the microphone in use, or unmutes it: whether it hears now.
pub fn toggle_microphone() -> Option<bool> {
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eCapture, eConsole};
    use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
    // SAFETY: plain COM calls on a thread ready for COM.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let v: IAudioEndpointVolume = devices.GetDefaultAudioEndpoint(eCapture, eConsole).ok()?.Activate(CLSCTX_ALL, None).ok()?;
        let muted = !v.GetMute().ok()?.as_bool();
        v.SetMute(muted, std::ptr::null()).ok()?;
        Some(!muted)
    }
}
