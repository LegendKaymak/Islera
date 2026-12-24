//! The file shelf: files dropped on the island wait here until they are
//! dragged out again, and can be made into other formats. Only where they
//! are is kept; the files stay where they were. Adapted from PixelPerch
//! `src/shelf/mod.rs`, `src/tools/convert.rs` and `src/tools/pdf.rs` (MIT).

use serde::{Deserialize, Serialize};

pub const MOST: usize = 60;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub path: String,
}

impl Item {
    /// The last part; a whole drive has no name of its own.
    pub fn name(&self) -> &str {
        let p = self.path.trim_end_matches(['\\', '/']);
        match p.rfind(['\\', '/']) {
            Some(i) if i + 1 < p.len() => &p[i + 1..],
            _ => &self.path,
        }
    }

    /// The folder it is in.
    pub fn folder(&self) -> &str {
        self.path.rfind(['\\', '/']).map_or("", |i| &self.path[..i])
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shelf {
    pub items: Vec<Item>,
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

impl Shelf {
    /// `files` at the end, without doubles; false: not all fit.
    pub fn add(&mut self, files: &[String]) -> bool {
        for f in files {
            if self.items.iter().any(|i| same(&i.path, f)) {
                continue;
            }
            if self.items.len() >= MOST {
                return false;
            }
            self.items.push(Item { path: f.clone() });
        }
        true
    }

    pub fn from_json(text: &str) -> Shelf {
        serde_json::from_str(text).unwrap_or_default()
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
}

// ---- Into other formats ------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Picture,
    Sound,
    Video,
}

pub const PICTURE: [&str; 14] = ["png", "jpg", "jpeg", "jfif", "bmp", "gif", "ico", "tif", "tiff", "webp", "heic", "heif", "avif", "jxr"];
pub const SOUND: [&str; 9] = ["mp3", "m4a", "wav", "flac", "wma", "aac", "ogg", "opus", "amr"];
pub const VIDEO: [&str; 10] = ["mp4", "mov", "mkv", "avi", "wmv", "webm", "m4v", "3gp", "mts", "mpg"];

/// What a file can be made into.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum To {
    Png,
    Jpg,
    Pdf,
    Bmp,
    Tiff,
    Mp4,
    /// A smaller film: 720 lines.
    Mp4Small,
    Mp3,
    M4a,
    Wav,
    Flac,
}

impl To {
    pub fn label(self) -> &'static str {
        match self {
            To::Png => "PNG",
            To::Jpg => "JPG",
            To::Pdf => "PDF",
            To::Bmp => "BMP",
            To::Tiff => "TIFF",
            To::Mp4 => "MP4",
            To::Mp4Small => "MP4 720p",
            To::Mp3 => "MP3",
            To::M4a => "M4A",
            To::Wav => "WAV",
            To::Flac => "FLAC",
        }
    }

    pub fn ending(self) -> &'static str {
        match self {
            To::Png => "png",
            To::Jpg => "jpg",
            To::Pdf => "pdf",
            To::Bmp => "bmp",
            To::Tiff => "tiff",
            To::Mp4 | To::Mp4Small => "mp4",
            To::Mp3 => "mp3",
            To::M4a => "m4a",
            To::Wav => "wav",
            To::Flac => "flac",
        }
    }
}

pub fn ending_of(path: &str) -> String {
    let name = Item { path: path.into() }.name().to_string();
    name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default()
}

pub fn kind_of(path: &str) -> Option<Kind> {
    let e = ending_of(path);
    let e = e.as_str();
    if PICTURE.contains(&e) {
        Some(Kind::Picture)
    } else if SOUND.contains(&e) {
        Some(Kind::Sound)
    } else if VIDEO.contains(&e) {
        Some(Kind::Video)
    } else {
        None
    }
}

/// What to offer for a file: not the format it has already.
pub fn offers(path: &str) -> Vec<To> {
    let all: &[To] = match kind_of(path) {
        Some(Kind::Picture) => &[To::Png, To::Jpg, To::Pdf, To::Tiff, To::Bmp],
        Some(Kind::Sound) => &[To::Mp3, To::M4a, To::Wav, To::Flac],
        Some(Kind::Video) => &[To::Mp4, To::Mp4Small, To::Mp3, To::Wav],
        None => &[],
    };
    let e = ending_of(path);
    let same = |to: To| match e.as_str() {
        "jpeg" | "jfif" => to == To::Jpg,
        "tif" => to == To::Tiff,
        e => to != To::Mp4Small && e == to.ending(),
    };
    all.iter().copied().filter(|to| !same(*to)).collect()
}

/// Stage beside the original with a real media extension for WinRT.
/// Use create_new at the call site so stale files are never overwritten.
pub fn staging_name(dir: &str, pid: u32, seq: u64, to: To) -> String {
    format!(r"{}\.islera-{pid}-{seq}.part.{}", dir.trim_end_matches(['\\', '/']), to.ending())
}

/// A name nothing has yet: "a.png", "a (2).png", …
pub fn free_name(dir: &str, stem: &str, ending: &str, taken: impl Fn(&str) -> bool) -> String {
    let join = |name: String| if dir.is_empty() { name } else { format!("{}\\{name}", dir.trim_end_matches(['\\', '/'])) };
    let first = join(format!("{stem}.{ending}"));
    if !taken(&first) {
        return first;
    }
    (2..10_000).map(|n| join(format!("{stem} ({n}).{ending}"))).find(|p| !taken(p)).unwrap_or(first)
}

/// The stem of a file's name.
pub fn stem(path: &str) -> String {
    let name = Item { path: path.into() }.name().to_string();
    name.rsplit_once('.').map_or(name.clone(), |(s, _)| s.to_string())
}

// ---- PDF ---------------------------------------------------------------

/// A JPEG and its size in pixels: a page of a PDF, edge to edge.
pub struct Page {
    pub jpeg: Vec<u8>,
    pub size: (u32, u32),
}

/// An A4 sheet's long side in points.
const LONG_SIDE: f32 = 842.0;

fn page_size((w, h): (u32, u32)) -> (f32, f32) {
    let k = LONG_SIDE / w.max(h).max(1) as f32;
    (w.max(1) as f32 * k, h.max(1) as f32 * k)
}

/// The whole file. Objects: 1 the catalogue, 2 the pages, then for each page
/// itself, what is drawn on it, and its picture.
pub fn pdf(pages: &[Page]) -> Vec<u8> {
    let mut out: Vec<u8> = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut starts = Vec::new();
    let mut object = |out: &mut Vec<u8>, body: &[&[u8]]| {
        starts.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", starts.len()).as_bytes());
        body.iter().for_each(|b| out.extend_from_slice(b));
        out.extend_from_slice(b"\nendobj\n");
    };
    object(&mut out, &[b"<< /Type /Catalog /Pages 2 0 R >>"]);
    let kids: Vec<String> = (0..pages.len()).map(|i| format!("{} 0 R", 3 + i * 3)).collect();
    object(&mut out, &[format!("<< /Type /Pages /Count {} /Kids [{}] >>", pages.len(), kids.join(" ")).as_bytes()]);
    for (i, p) in pages.iter().enumerate() {
        let (w, h) = page_size(p.size);
        let (drawn, picture) = (4 + i * 3, 5 + i * 3);
        let page = format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w:.2} {h:.2}] /Contents {drawn} 0 R /Resources << /XObject << /P {picture} 0 R >> >> >>");
        object(&mut out, &[page.as_bytes()]);
        let draw = format!("q {w:.2} 0 0 {h:.2} 0 0 cm /P Do Q");
        object(&mut out, &[format!("<< /Length {} >>\nstream\n{draw}\nendstream", draw.len()).as_bytes()]);
        let head = format!(
            "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
            p.size.0,
            p.size.1,
            p.jpeg.len()
        );
        object(&mut out, &[head.as_bytes(), &p.jpeg, b"\nendstream"]);
    }
    let table = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", starts.len() + 1).as_bytes());
    for s in &starts {
        out.extend_from_slice(format!("{s:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n", starts.len() + 1).as_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_there_once_and_not_more_than_fit() {
        let mut s = Shelf::default();
        assert!(s.add(&[r"D:\a.txt".into(), r"D:\b.txt".into(), r"d:\A.TXT".into()]));
        assert_eq!(s.items.len(), 2);
        let many: Vec<String> = (0..MOST + 1).map(|i| format!("{i}")).collect();
        assert!(!s.add(&many));
        assert_eq!(s.items.len(), MOST);
        assert_eq!(Shelf::from_json(&s.to_json()), s);
    }

    #[test]
    fn names_and_offers() {
        let i = Item { path: r"C:\Users\K\Pictures\tatil.HEIC".into() };
        assert_eq!((i.name(), i.folder()), ("tatil.HEIC", r"C:\Users\K\Pictures"));
        assert_eq!(Item { path: r"D:\".into() }.name(), r"D:\");
        assert_eq!(offers(&i.path), [To::Png, To::Jpg, To::Pdf, To::Tiff, To::Bmp]);
        assert_eq!(offers("x.jpeg"), [To::Png, To::Pdf, To::Tiff, To::Bmp]);
        assert_eq!(offers("film.mp4"), [To::Mp4Small, To::Mp3, To::Wav]);
        assert!(offers("notes.txt").is_empty());
        assert_eq!(stem(r"C:\a\b.c.png"), "b.c");
    }

    #[test]
    fn staging_preserves_the_format_and_unicode_folder() {
        for to in [To::Mp3, To::Mp4Small, To::Wav, To::Jpg, To::Pdf] {
            let dir = r"D:\Müzik ve görüntü";
            let path = staging_name(dir, 42, 1, to);
            assert_eq!(ending_of(&path), to.ending());
            assert_eq!(Item { path: path.clone() }.folder(), dir);
            assert_ne!(path, staging_name(dir, 42, 2, to));
        }
    }

    #[test]
    fn a_free_name_is_found() {
        let taken = |p: &str| p.ends_with("a.png") || p.ends_with("a (2).png");
        assert_eq!(free_name(r"C:\x", "a", "png", taken), r"C:\x\a (3).png");
        assert_eq!(free_name(r"C:\x\", "b", "png", taken), r"C:\x\b.png");
    }

    #[test]
    fn the_pdfs_table_points_at_every_object() {
        let page = |n: u8| Page { jpeg: vec![0xFF, 0xD8, n, 0xFF, 0xD9], size: (40, 20) };
        let out = pdf(&[page(1), page(2)]);
        let find = |needle: &[u8]| out.windows(needle.len()).position(|w| w == needle).unwrap();
        assert!(out.starts_with(b"%PDF-1.4") && out.ends_with(b"%%EOF\n"));
        let table = find(b"xref\n0 9\n");
        let entries = &out[table + 9 + 20..];
        for i in 0..8 {
            let at: usize = std::str::from_utf8(&entries[i * 20..i * 20 + 10]).unwrap().parse().unwrap();
            assert!(out[at..].starts_with(format!("{} 0 obj", i + 1).as_bytes()));
        }
        assert_eq!(page_size((4000, 2000)), (842.0, 421.0));
    }
}
