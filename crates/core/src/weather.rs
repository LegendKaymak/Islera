//! Weather from Open-Meteo: free, no account. Asked only once the user has
//! typed a place; the place's name and position are all that is sent.
//! Adapted from PixelPerch `src/widgets/weather.rs` (MIT).

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::calendar::Date;

/// Days shown after today.
pub const DAYS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sky {
    Clear,
    Partly,
    Cloudy,
    Fog,
    Rain,
    Snow,
    Storm,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DayAhead {
    pub date: Date,
    pub sky: Sky,
    pub high: f32,
    pub low: f32,
}

/// Temperatures are in °C.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    /// The place's own name, as the service spells it.
    pub place: String,
    /// Its country's two letters.
    pub country: String,
    pub now: f32,
    pub feels: f32,
    pub sky: Sky,
    /// What it is like, as words to translate.
    pub words: &'static str,
    pub is_day: bool,
    /// Today, then the next `DAYS`.
    pub days: Vec<DayAhead>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TempUnit {
    #[default]
    Auto,
    Celsius,
    Fahrenheit,
}

/// A WMO weather code's picture and words.
pub fn describe(code: i64) -> (Sky, &'static str) {
    match code {
        0 => (Sky::Clear, "wx.clear"),
        1 => (Sky::Clear, "wx.mostly-clear"),
        2 => (Sky::Partly, "wx.partly"),
        3 => (Sky::Cloudy, "wx.cloudy"),
        45 | 48 => (Sky::Fog, "wx.fog"),
        51..=57 => (Sky::Rain, "wx.drizzle"),
        61 | 63 | 66 => (Sky::Rain, "wx.rain"),
        65 | 67 => (Sky::Rain, "wx.heavy-rain"),
        80..=82 => (Sky::Rain, "wx.showers"),
        71..=77 | 85 | 86 => (Sky::Snow, "wx.snow"),
        95..=99 => (Sky::Storm, "wx.storm"),
        _ => (Sky::Cloudy, "wx.cloudy"),
    }
}

/// "12°", in the unit shown; never "-0°".
pub fn degrees(celsius: f32, fahrenheit: bool) -> String {
    let t = if fahrenheit { celsius * 9.0 / 5.0 + 32.0 } else { celsius };
    let n = t.round() as i32;
    format!("{}°", if n == 0 { 0 } else { n })
}

/// Where people read temperatures in °F.
const FAHRENHEIT: [&str; 12] = ["US", "PR", "GU", "VI", "AS", "MP", "BS", "KY", "LR", "PW", "FM", "MH"];

/// Whether to show °F: as chosen, or as they do in the place's country.
pub fn fahrenheit(unit: TempUnit, country: &str) -> bool {
    match unit {
        TempUnit::Celsius => false,
        TempUnit::Fahrenheit => true,
        TempUnit::Auto => FAHRENHEIT.contains(&country),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    pub country: String,
    pub at: (f64, f64),
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub fn find_url(asked: &str, lang: &str) -> String {
    format!("https://geocoding-api.open-meteo.com/v1/search?name={}&count=1&language={lang}&format=json", encode(asked.trim()))
}

pub fn forecast_url(p: &Place) -> String {
    let (lat, lon) = p.at;
    format!(
        "https://api.open-meteo.com/v1/forecast?latitude={lat:.2}&longitude={lon:.2}\
         &current=temperature_2m,apparent_temperature,weather_code,is_day\
         &daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days={}",
        DAYS + 1
    )
}

/// A place given by where it is, as the config keeps it: "@38.42,27.14".
/// Two places after the comma are about a kilometre.
pub fn here(lat: f64, lon: f64) -> String {
    format!("@{lat:.2},{lon:.2}")
}

/// Such a place read back. It has no name.
pub fn read_here(s: &str) -> Option<Place> {
    let (lat, lon) = s.trim().strip_prefix('@')?.split_once(',')?;
    let at: (f64, f64) = (lat.trim().parse().ok()?, lon.trim().parse().ok()?);
    ((-90.0..=90.0).contains(&at.0) && (-180.0..=180.0).contains(&at.1)).then(|| Place { name: String::new(), country: String::new(), at })
}

/// What to look for, one after the other until something is found: as typed,
/// then without what may be too much ("İzmir merkez", "Konak / İzmir").
pub fn tries(asked: &str) -> Vec<String> {
    let whole = asked.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = vec![whole.clone()];
    let mut add = |s: &str| {
        let s = s.trim().to_string();
        if s.chars().count() >= 2 && !out.contains(&s) {
            out.push(s);
        }
    };
    let parts: Vec<&str> = whole.split([',', '/', '-', '(', ')']).collect();
    add(parts[0]);
    let mut words: Vec<&str> = parts[0].split(' ').collect();
    while words.len() > 1 {
        words.pop();
        add(&words.join(" "));
    }
    parts.iter().skip(1).for_each(|p| add(p));
    out.truncate(5);
    out
}

/// The best match.
pub fn parse_place(v: &Value) -> Option<Place> {
    let hit = v.get("results")?.get(0)?;
    let text = |key| hit.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    Some(Place { name: hit.get("name")?.as_str()?.to_string(), country: text("country_code"), at: (hit.get("latitude")?.as_f64()?, hit.get("longitude")?.as_f64()?) })
}

/// "2026-12-07"
fn parse_day(s: &str) -> Option<Date> {
    let mut it = s.split('-');
    let d = Date { year: it.next()?.parse().ok()?, month: it.next()?.parse().ok()?, day: it.next()?.parse().ok()? };
    ((1..=12).contains(&d.month) && (1..=31).contains(&d.day)).then_some(d)
}

pub fn parse_report(place: Place, v: &Value) -> Option<Report> {
    let now = v.get("current")?;
    let num = |v: &Value, key: &str| v.get(key)?.as_f64().map(|n| n as f32);
    let (sky, words) = describe(now.get("weather_code")?.as_i64()?);
    let daily = v.get("daily")?;
    let col = |key: &str| daily.get(key).and_then(Value::as_array);
    let (dates, codes) = (col("time")?, col("weather_code")?);
    let (highs, lows) = (col("temperature_2m_max")?, col("temperature_2m_min")?);
    let days = (0..dates.len())
        .filter_map(|i| {
            Some(DayAhead {
                date: parse_day(dates[i].as_str()?)?,
                sky: describe(codes.get(i)?.as_i64()?).0,
                high: highs.get(i)?.as_f64()? as f32,
                low: lows.get(i)?.as_f64()? as f32,
            })
        })
        .collect();
    let is_day = now.get("is_day").and_then(Value::as_i64) != Some(0);
    Some(Report { place: place.name, country: place.country, now: num(now, "temperature_2m")?, feels: num(now, "apparent_temperature")?, sky, words, is_day, days })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &str = r#"{"current":{"time":"2026-12-06T21:00","temperature_2m":9.0,"apparent_temperature":7.1,"weather_code":3,"is_day":0},
        "daily":{"time":["2026-12-06","2026-12-07"],"weather_code":[3,61],"temperature_2m_max":[9.4,8.9],"temperature_2m_min":[8.7,-7.4]}}"#;

    fn izmir() -> Place {
        Place { name: "İzmir".into(), country: "TR".into(), at: (38.42, 27.14) }
    }

    #[test]
    fn reads_the_services_answer() {
        let r = parse_report(izmir(), &serde_json::from_str(ANSWER).unwrap()).unwrap();
        assert_eq!((r.now, r.feels, r.words, r.is_day), (9.0, 7.1, "wx.cloudy", false));
        assert_eq!(r.days[1], DayAhead { date: Date { year: 2026, month: 12, day: 7 }, sky: Sky::Rain, high: 8.9, low: -7.4 });
        assert_eq!(parse_report(izmir(), &serde_json::json!({ "error": true })), None);
        let hit = serde_json::json!({ "results": [{ "name": "İzmir", "country_code": "TR", "latitude": 38.42, "longitude": 27.14 }] });
        assert_eq!(parse_place(&hit), Some(izmir()));
        assert_eq!(parse_place(&serde_json::json!({})), None);
    }

    #[test]
    fn degrees_round_in_either_unit_and_the_unit_is_the_places() {
        assert_eq!((degrees(9.4, false), degrees(-0.4, false), degrees(0.0, true)), ("9°".into(), "0°".into(), "32°".into()));
        assert!(fahrenheit(TempUnit::Auto, "US") && !fahrenheit(TempUnit::Auto, "TR") && !fahrenheit(TempUnit::Celsius, "US"));
    }

    #[test]
    fn a_place_is_kept_by_where_it_is_and_only_roughly() {
        let s = here(38.418_72, 27.143_12);
        assert_eq!(s, "@38.42,27.14");
        assert_eq!(read_here(&s).map(|p| p.at), Some((38.42, 27.14)));
        assert!(["İzmir", "@", "@1", "@91,0", "@0,181", "@a,b"].into_iter().all(|s| read_here(s).is_none()));
    }

    #[test]
    fn a_place_that_is_not_found_is_looked_for_with_less() {
        assert_eq!(tries("  İzmir   merkez "), ["İzmir merkez", "İzmir"]);
        assert_eq!(tries("Konak / İzmir"), ["Konak / İzmir", "Konak", "İzmir"]);
        assert_eq!(tries("Ankara"), ["Ankara"]);
        assert!(tries("a b c d e f g h").len() <= 5);
    }

    #[test]
    fn only_the_place_is_sent() {
        let u = find_url(" Konak, İzmir ", "tr");
        assert!(u.starts_with("https://geocoding-api.open-meteo.com/") && u.contains("name=Konak%2C%20%C4%B0zmir&"));
        assert!(forecast_url(&izmir()).contains("latitude=38.42&longitude=27.14"));
        assert_eq!(describe(1234).0, Sky::Cloudy);
    }
}
