//! Desktop pictures: where they come from, what they are called here, and
//! which of the files kept for them may go. Windows' side is in the
//! platform crate. Adapted from PixelPerch `src/wallpaper/sources.rs` and
//! `src/wallpaper/mod.rs` (MIT).
//!
//! A picture's name says which service has it: `OHR.…` Bing's picture of
//! the day, `wh-…` Wallhaven, `ps-…` Unsplash photos through Picsum. None of
//! them is told anything about the user; they only learn which section is
//! looked at.

use serde::{Deserialize, Serialize};
use serde_json::Value;

const BING: &str = "https://www.bing.com";
/// Bing lists at most 8 days at a time, from up to 7 days back.
const BING_PAGES: [&str; 2] = ["idx=0&n=8", "idx=7&n=8"];
const WALLHAVEN: &str = "https://wallhaven.cc/api/v1/search";
const PICSUM: &str = "https://picsum.photos";
const PHOTOS: i64 = 24;
/// A section goes through this many pages of its best pictures, one a day.
pub const DAYS: i64 = 30;
pub const THUMB: (u32, u32) = (320, 180);
/// Asked for at least this much, however large the screen.
const ENOUGH: (u32, u32) = (3840, 2160);
/// Copies of the user's own wallpaper start with this.
pub const YOURS: &str = "yours-";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Section {
    #[default]
    Calm,
    Nature,
    Space,
    City,
    Minimal,
    Anime,
    Today,
    Photos,
}

impl Section {
    pub const ALL: [Section; 8] = [Section::Calm, Section::Nature, Section::Space, Section::City, Section::Minimal, Section::Anime, Section::Today, Section::Photos];

    pub fn name(self) -> &'static str {
        match self {
            Section::Calm => "calm",
            Section::Nature => "nature",
            Section::Space => "space",
            Section::City => "city",
            Section::Minimal => "minimal",
            Section::Anime => "anime",
            Section::Today => "today",
            Section::Photos => "photos",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Section::Calm => "wall.calm",
            Section::Nature => "wall.nature",
            Section::Space => "wall.space",
            Section::City => "wall.city",
            Section::Minimal => "wall.minimal",
            Section::Anime => "wall.anime",
            Section::Today => "wall.today",
            Section::Photos => "wall.photos",
        }
    }

    /// Wallhaven's kind (100 general, 010 anime) and what to look for. The
    /// anime ones leave out pictures of women, which keeps them to scenery.
    fn search(self) -> Option<(&'static str, &'static str)> {
        match self {
            Section::Calm => Some(("010", "landscape -women")),
            Section::Nature => Some(("100", "nature landscape -women")),
            Section::Space => Some(("100", "space -women")),
            Section::City => Some(("100", "cityscape -women")),
            Section::Minimal => Some(("100", "minimalism -women")),
            Section::Anime => Some(("010", "anime scenery -women")),
            Section::Today | Section::Photos => None,
        }
    }

    /// Whether the list can change within a day.
    pub fn changes_any_time(self) -> bool {
        self == Section::Today
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Picture {
    /// Its name here; safe as (part of) a file name.
    pub id: String,
    pub title: String,
}

/// A wallpaper the tab shows.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum Pick {
    /// The user's own, from before ours.
    #[default]
    Yours,
    Picture(String),
}

/// Only plain names: an id becomes part of a path and of an address.
pub fn safe_id(id: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
    let known = ["OHR.", "wh-", "ps-"].iter().any(|p| id.starts_with(p));
    known && id.len() <= 120 && id.chars().all(plain) && !id.contains("..")
}

fn picture(id: String, title: &str) -> Option<Picture> {
    safe_id(&id).then(|| Picture { id, title: title.trim().chars().take(120).collect() })
}

fn list<'a>(v: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    v.get(key).and_then(Value::as_array).into_iter().flatten()
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or_default()
}

pub fn parse_bing(v: &Value) -> Vec<Picture> {
    list(v, "images").filter_map(|i| picture(text(i, "urlbase").strip_prefix("/th?id=")?.to_string(), text(i, "title"))).collect()
}

/// The pictures marked safe for work, and how many pages there are.
pub fn parse_wallhaven(v: &Value) -> (Vec<Picture>, i64) {
    let one = |i: &Value| {
        let ext = match text(i, "file_type") {
            "image/jpeg" => "jpg",
            "image/png" => "png",
            _ => return None,
        };
        let id = text(i, "id");
        let plain = id.len() >= 4 && id.chars().all(|c| c.is_ascii_alphanumeric());
        (plain && text(i, "purity") == "sfw").then(|| picture(format!("wh-{id}-{ext}"), ""))?
    };
    let pages = v.pointer("/meta/last_page").and_then(Value::as_i64).unwrap_or(1);
    (list(v, "data").filter_map(one).collect(), pages.clamp(1, DAYS))
}

pub fn parse_picsum(v: &Value) -> Vec<Picture> {
    let one = |i: &Value| {
        let wide = i.get("width")?.as_u64()? > i.get("height")?.as_u64()?;
        let id: u32 = text(i, "id").parse().ok()?;
        let by: String = text(i, "author").chars().take(60).collect();
        wide.then(|| picture(format!("ps-{id}"), &by))?
    };
    v.as_array().into_iter().flatten().filter_map(one).collect()
}

/// Each picture once, in order.
pub fn once_each(all: Vec<Picture>) -> Vec<Picture> {
    let mut out: Vec<Picture> = Vec::new();
    for p in all {
        if !out.iter().any(|o| o.id == p.id) {
            out.push(p);
        }
    }
    out
}

/// The page for a day, and how many times all pages were gone through.
pub fn page_of(day: i64, pages: i64) -> (i64, usize) {
    let pages = pages.max(1);
    (1 + day.rem_euclid(pages), day.div_euclid(pages).max(0) as usize)
}

/// The shape asked for; the picture is then cut to the screen exactly.
fn ratio((w, h): (u32, u32)) -> &'static str {
    match w as f32 / h.max(1) as f32 {
        r if r < 1.0 => "9x16",
        r if r > 2.0 => "21x9",
        _ => "16x9",
    }
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub fn wallhaven_search(section: Section, page: i64, size: (u32, u32)) -> Option<String> {
    let (kind, query) = section.search()?;
    let (w, h) = (size.0.min(ENOUGH.0), size.1.min(ENOUGH.1));
    let (q, shape) = (encode(query), ratio(size));
    Some(format!("{WALLHAVEN}?q={q}&categories={kind}&purity=100&sorting=favorites&atleast={w}x{h}&ratios={shape}&page={page}"))
}

/// What to ask for a list that isn't Wallhaven's: Bing's pages or Picsum's.
pub fn plain_lists(section: Section, day: i64) -> Vec<String> {
    match section {
        Section::Photos => vec![format!("{PICSUM}/v2/list?page={}&limit={PHOTOS}", page_of(day, DAYS).0)],
        Section::Today => BING_PAGES.iter().map(|p| format!("{BING}/HPImageArchive.aspx?format=js&{p}&mkt=en-US")).collect(),
        _ => Vec::new(),
    }
}

/// Reads what `plain_lists` brought.
pub fn parse_plain(section: Section, answers: &[Value]) -> Vec<Picture> {
    once_each(answers.iter().flat_map(|v| if section == Section::Photos { parse_picsum(v) } else { parse_bing(v) }).collect())
}

/// Wallhaven's pictures for a day, from the page it gave: another one comes
/// first each time round.
pub fn turned(mut pictures: Vec<Picture>, round: usize) -> Vec<Picture> {
    let n = pictures.len().max(1);
    pictures.rotate_left(round % n);
    once_each(pictures)
}

/// Where a picture is, at about this size (Wallhaven has the full one only)
/// or as a small card.
pub fn address(id: &str, (w, h): (u32, u32), small: bool) -> Option<String> {
    if !safe_id(id) {
        return None;
    }
    let (w, h) = if small { THUMB } else { (w, h) };
    if let Some(rest) = id.strip_prefix("wh-") {
        let (name, ext) = rest.split_once('-')?;
        let folder = name.get(..2)?;
        return Some(match small {
            true => format!("https://th.wallhaven.cc/lg/{folder}/{name}.jpg"),
            false => format!("https://w.wallhaven.cc/full/{folder}/wallhaven-{name}.{ext}"),
        });
    }
    if let Some(n) = id.strip_prefix("ps-") {
        return Some(format!("{PICSUM}/id/{n}/{w}/{h}.jpg"));
    }
    Some(format!("{BING}/th?id={id}_UHD.jpg&w={w}&h={h}&rs=1&c=4"))
}

/// Starts as a JPEG or PNG does.
pub fn is_picture(bytes: &[u8]) -> bool {
    bytes.len() > 1024 && (bytes.starts_with(&[0xFF, 0xD8, 0xFF]) || bytes.starts_with(b"\x89PNG\r\n\x1a\n"))
}

pub fn file_name(id: &str, (w, h): (u32, u32)) -> String {
    format!("{id}_{w}x{h}.jpg")
}

/// Which picture a file of ours shows.
pub fn id_of_file(name: &str) -> Option<&str> {
    let id = name.strip_suffix(".jpg")?.rsplit_once('_')?.0;
    safe_id(id).then_some(id)
}

// ---- What is kept ------------------------------------------------------

/// A screen (as Windows names it) and its picture; empty for none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub screen: String,
    pub path: String,
}

/// Kept between runs.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// Screen and file name (in our folder) of the user's own wallpaper.
    pub yours: Vec<(String, String)>,
    /// The last picture put up by itself.
    pub daily: String,
}

/// A section's pictures as last fetched.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Listed {
    /// The day they are for (see `Date::days`).
    pub day: i64,
    pub pictures: Vec<Picture>,
}

/// Windows' paths, by hand: these rules are tested where `\` is no
/// separator of the system's.
fn split(path: &str) -> (&str, &str) {
    path.rfind(['\\', '/']).map_or(("", path), |i| (&path[..i], &path[i + 1..]))
}

fn same(a: &str, b: &str) -> bool {
    let norm = |s: &str| s.trim_end_matches(['\\', '/']).replace('/', "\\").to_lowercase();
    norm(a) == norm(b)
}

pub fn join(folder: &str, name: &str) -> String {
    format!("{}\\{name}", folder.trim_end_matches(['\\', '/']))
}

/// Whether a file is in our folder, or was before the program was moved.
fn in_ours(path: &str, folder: &str) -> bool {
    let (dir, _) = split(path);
    let d = dir.to_lowercase().replace('/', "\\");
    // Also the folder from before the name changed.
    !dir.is_empty() && (same(dir, folder) || d.ends_with("\\islera\\wallpapers") || d.ends_with("\\hyperdeskx\\wallpapers"))
}

/// The picture of ours a desktop path shows; `None` for the user's own.
fn ours(path: &str, folder: &str) -> Option<String> {
    if !in_ours(path, folder) {
        return None;
    }
    id_of_file(split(path).1).map(str::to_string)
}

pub fn current(slots: &[Slot], folder: &str) -> Pick {
    slots.iter().find_map(|s| ours(&s.path, folder)).map_or(Pick::Yours, Pick::Picture)
}

/// The extension for the copy; Windows keeps a JPEG without one when the
/// original is gone.
pub fn copy_ext(path: &str) -> String {
    let name = split(path).1;
    let ext = name.rsplit_once('.').map_or("", |(_, e)| e).to_ascii_lowercase();
    if (2..=5).contains(&ext.len()) && ext.chars().all(|c| c.is_ascii_alphanumeric()) { ext } else { "jpg".into() }
}

/// Whether a screen shows something of the user's that isn't kept yet. A
/// screen without a picture never replaces a picture kept before.
pub fn is_new_own(s: &Slot, kept: &Kept, folder: &str) -> bool {
    if s.path.is_empty() {
        return !kept.yours.iter().any(|(screen, f)| *screen == s.screen || !f.is_empty());
    }
    let is_copy = in_ours(&s.path, folder) && split(&s.path).1.to_lowercase().starts_with(YOURS);
    !is_copy && ours(&s.path, folder).is_none()
}

/// `kept` with a screen's own picture in place of the one before.
pub fn with_own(kept: &Kept, screen: &str, file: String) -> Kept {
    let others = kept.yours.iter().filter(|(s, _)| s != screen).cloned();
    Kept { yours: others.chain([(screen.to_string(), file)]).collect(), ..kept.clone() }
}

/// Whether a file in our folder can go: only pictures we fetched that no
/// screen shows, and only while Windows says what every screen shows. The
/// copies of the user's own always stay.
pub fn can_go(name: &str, slots: &[Slot], elsewhere: &[String], folder: &str) -> bool {
    let known = !slots.is_empty() && slots.iter().all(|s| !s.path.is_empty());
    let here = join(folder, name);
    let shown = slots.iter().map(|s| &s.path).chain(elsewhere).any(|p| same(p, &here));
    known && !shown && (id_of_file(name).is_some() || name.ends_with(".part"))
}

/// The user's own picture for every screen there is now; one that came later
/// gets another screen's.
pub fn own_slots(kept: &Kept, now: &[Slot], folder: &str) -> Vec<Slot> {
    let full = |f: &str| if f.is_empty() { String::new() } else { join(folder, f) };
    let any = kept.yours.iter().find(|(_, f)| !f.is_empty()).map_or("", |(_, f)| f);
    let of = |screen: &str| kept.yours.iter().find(|(s, _)| s == screen).map_or(any, |(_, f)| f);
    now.iter().map(|s| Slot { screen: s.screen.clone(), path: full(of(&s.screen)) }).collect()
}

pub fn all_show(slots: &[Slot], file: &str) -> bool {
    !slots.is_empty() && slots.iter().all(|s| same(&s.path, file))
}

/// Of a rectangle `w` by `h`, the middle part with the shape of `to`.
pub fn middle((w, h): (u32, u32), to: (u32, u32)) -> (u32, u32, u32, u32) {
    let (tw, th) = (u64::from(to.0.max(1)), u64::from(to.1.max(1)));
    let fit_w = (u64::from(h) * tw / th).clamp(1, u64::from(w.max(1))) as u32;
    let fit_h = (u64::from(w) * th / tw).clamp(1, u64::from(h.max(1))) as u32;
    ((w - fit_w.min(w)) / 2, (h - fit_h.min(h)) / 2, fit_w, fit_h)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const HD: (u32, u32) = (1920, 1080);
    const FOLDER: &str = r"C:\Users\K\AppData\Roaming\Islera\wallpapers";

    fn slot(path: &str) -> Slot {
        Slot { screen: "A".into(), path: path.into() }
    }

    #[test]
    fn lists_are_read_and_what_cannot_be_used_skipped() {
        let got = parse_bing(&json!({ "images": [
            { "urlbase": "/th?id=OHR.OldTown_EN-US123", "title": " An old town " },
            { "urlbase": "/th?id=OHR.../../evil", "title": "x" },
            { "urlbase": "https://elsewhere/OHR.A_1" },
        ]}));
        assert_eq!(got, [Picture { id: "OHR.OldTown_EN-US123".into(), title: "An old town".into() }]);
        let (got, pages) = parse_wallhaven(&json!({ "meta": { "last_page": 99 }, "data": [
            { "id": "ly9qzq", "file_type": "image/jpeg", "purity": "sfw" },
            { "id": "aaaaaa", "file_type": "image/png", "purity": "sketchy" },
            { "id": "../../x", "file_type": "image/png", "purity": "sfw" },
            { "id": "bbbbbb", "file_type": "video/mp4", "purity": "sfw" },
        ]}));
        assert_eq!((got.len(), got[0].id.as_str(), pages), (1, "wh-ly9qzq-jpg", DAYS));
        let got = parse_picsum(&json!([
            { "id": "1015", "author": "Someone", "width": 6000, "height": 4000 },
            { "id": "7", "author": "Other", "width": 3000, "height": 4000 },
        ]));
        assert_eq!(got, [Picture { id: "ps-1015".into(), title: "Someone".into() }]);
    }

    #[test]
    fn every_day_has_another_page_until_all_were_shown() {
        let pages: Vec<i64> = (0..12).map(|d| page_of(20_000 + d, 12).0).collect();
        assert!((1..=12).all(|p| pages.contains(&p)));
        assert_eq!(page_of(20_012, 12).1, page_of(20_000, 12).1 + 1);
        assert_eq!(page_of(5, 0).0, 1);
    }

    #[test]
    fn searches_ask_for_safe_pictures_as_large_as_the_screen() {
        for s in Section::ALL {
            let Some(url) = wallhaven_search(s, 3, HD) else { continue };
            assert!(url.contains("purity=100&") && url.contains("atleast=1920x1080") && url.contains("ratios=16x9") && !url.contains(' '), "{url}");
        }
        assert!(wallhaven_search(Section::Calm, 1, (7680, 4320)).unwrap().contains("atleast=3840x2160"));
        assert_eq!((ratio((3440, 1440)), ratio((1080, 1920))), ("21x9", "9x16"));
        assert!(wallhaven_search(Section::Today, 1, HD).is_none() && plain_lists(Section::Calm, 1).is_empty());
    }

    #[test]
    fn addresses_stay_on_the_services_own_hosts() {
        assert_eq!(address("wh-ly9qzq-png", HD, false).unwrap(), "https://w.wallhaven.cc/full/ly/wallhaven-ly9qzq.png");
        assert_eq!(address("ps-1015", HD, false).unwrap(), "https://picsum.photos/id/1015/1920/1080.jpg");
        assert!(address("OHR.A_1", HD, true).unwrap().starts_with("https://www.bing.com/th?id=OHR.A_1_UHD.jpg&w=320&h=180"));
        for bad in ["wh-ly", "x-1", "OHR.a/../b", "OHR.a&url=evil"] {
            assert_eq!(address(bad, HD, false), None, "{bad}");
        }
        for id in ["OHR.OldTown_EN-US123", "wh-ly9qzq-jpg", "ps-1015"] {
            assert_eq!(id_of_file(&file_name(id, HD)), Some(id));
        }
        assert_eq!(id_of_file("yours-0.jpg"), None);
    }

    #[test]
    fn our_pictures_on_the_desktop_are_recognised() {
        let ours = format!(r"{}\OHR.OldTown_EN-US123_1920x1080.jpg", FOLDER.to_uppercase());
        assert_eq!(current(&[slot(&ours)], FOLDER), Pick::Picture("OHR.OldTown_EN-US123".into()));
        for other in [r"D:\OHR.OldTown_EN-US123_1920x1080.jpg", &join(FOLDER, "yours-1-0.jpg"), ""] {
            assert_eq!(current(&[slot(other)], FOLDER), Pick::Yours, "{other}");
        }
    }

    #[test]
    fn pictures_on_the_desktop_and_the_users_own_are_never_deleted() {
        let shown = [slot(&join(FOLDER, "wh-ly9qzq-jpg_1920x1080.jpg"))];
        assert!(!can_go("wh-ly9qzq-jpg_1920x1080.jpg", &shown, &[], FOLDER));
        assert!(can_go("OHR.Old_EN-US1_1920x1080.jpg", &shown, &[], FOLDER));
        // Another virtual desktop still shows it.
        let elsewhere = [join(&FOLDER.to_lowercase(), "OHR.Old_EN-US1_1920x1080.jpg")];
        assert!(!can_go("OHR.Old_EN-US1_1920x1080.jpg", &shown, &elsewhere, FOLDER));
        for name in ["yours-1-0.jpg", "kept.json", "list-calm.json", "holiday.jpg"] {
            assert!(!can_go(name, &shown, &[], FOLDER), "{name}");
        }
        // Nothing goes while Windows doesn't say what every screen shows.
        for slots in [vec![], vec![slot("")]] {
            assert!(!can_go("wh-ly9qzq-jpg_1920x1080.jpg", &slots, &[], FOLDER));
        }
    }

    #[test]
    fn the_users_own_picture_is_kept_once_and_found_again() {
        let kept = Kept { yours: vec![("A".into(), "yours-1-0.jpg".into())], daily: String::new() };
        assert!(!is_new_own(&slot(""), &kept, FOLDER));
        assert!(is_new_own(&slot(""), &Kept::default(), FOLDER));
        assert!(is_new_own(&slot(r"D:\new.jpg"), &kept, FOLDER));
        assert!(!is_new_own(&slot(&join(FOLDER, "yours-1-0.jpg")), &kept, FOLDER));
        assert!(!is_new_own(&slot(&join(FOLDER, "ps-7_1920x1080.jpg")), &kept, FOLDER));
        let two = with_own(&kept, "B", "yours-2-0.png".into());
        let on = |screen: &str| Slot { screen: screen.into(), path: "x".into() };
        let back = own_slots(&two, &[on("A"), on("C")], FOLDER);
        assert!(back[0].path.ends_with("yours-1-0.jpg") && back[1].path.ends_with("yours-1-0.jpg"));
        assert_eq!((copy_ext(r"C:\a\Holiday.PNG"), copy_ext(r"C:\a\TranscodedWallpaper")), ("png".into(), "jpg".into()));
    }

    #[test]
    fn the_middle_is_cut_to_the_screens_shape() {
        assert_eq!(middle((4000, 2000), (1920, 1080)), (222, 0, 3555, 2000));
        assert_eq!(middle((1000, 1000), (1920, 1080)), (0, 219, 1000, 562));
        assert_eq!(middle((0, 0), HD), (0, 0, 1, 1));
    }
}
