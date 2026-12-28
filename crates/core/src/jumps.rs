//! What Windows lists for an app when its button is clicked with the right
//! mouse button: files it had open, and tasks the app offers itself. Here is
//! what can be said about them without Windows; reading and opening them is
//! `jumps` on Windows. After PixelPerch `src/taskbar/jumplist.rs` (MIT).

/// So many of the files last or most used, of an app's own list, and in all.
pub const KNOWN: usize = 5;
const OWN: usize = 10;
const ALL: usize = 14;

/// How one of them is opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum How {
    /// A shell link, as Windows stores it.
    Link(Vec<u8>),
    /// A shell item, by its list of ids.
    Item(Vec<u8>),
    /// A Store app, with what it is to do.
    App { app: String, args: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thing {
    pub name: String,
    /// Where its picture is: a file, and which one in it.
    pub icon: Option<(String, i32)>,
    pub file: Option<String>,
    /// The ids of what a link leads to, for its picture.
    pub item: Option<Vec<u8>>,
    pub how: How,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Title {
    Pinned,
    Recent,
    Frequent,
    Tasks,
    /// The app's own words.
    Own(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub title: Title,
    pub things: Vec<Thing>,
}

/// What an app has set down for its list, in its order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    Own(String, Vec<Thing>),
    Recent,
    Frequent,
    Tasks(Vec<Thing>),
}

/// One entry of the files Windows keeps for an app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: u64,
    pub times: u32,
    pub last: u64,
    /// Its place among the pinned ones; below 0 for the others.
    pub pinned: i32,
    pub name: String,
}

/// The name of the files Windows keeps for an app: a CRC-64 of its id in
/// capitals, as UTF-16, without leading zeros.
pub fn file_of(app: &str) -> String {
    let mut crc = u64::MAX;
    for b in app.to_uppercase().encode_utf16().flat_map(u16::to_le_bytes) {
        crc ^= u64::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0x92C6_4265_D321_39A4 } else { crc >> 1 };
        }
    }
    format!("{crc:x}")
}

/// `program` with the longest of `folders` (a path, and its id in braces)
/// replaced by its id, as Windows names apps that name themselves not.
pub fn by_folder(program: &str, folders: &[(String, &str)]) -> Option<String> {
    let lower = program.to_lowercase();
    folders
        .iter()
        .map(|(dir, id)| (dir.trim_end_matches('\\'), id))
        .filter(|(dir, _)| !dir.is_empty() && lower.starts_with(&format!("{}\\", dir.to_lowercase())))
        .max_by_key(|(dir, _)| dir.len())
        .and_then(|(dir, id)| program.get(dir.len()..).map(|rest| format!("{id}{rest}")))
}

/// The ids an app may have, the likeliest first: `apps` are ids that are
/// known, `programs` paths.
pub fn ids(apps: &[&str], programs: &[&str], folders: &[(String, &str)]) -> Vec<String> {
    fn add(out: &mut Vec<String>, s: &str) {
        if !s.is_empty() && !out.iter().any(|x| x.eq_ignore_ascii_case(s)) {
            out.push(s.to_string());
        }
    }
    let mut out = Vec::new();
    for id in apps {
        let id = id.strip_prefix("shell:AppsFolder\\").unwrap_or(id);
        add(&mut out, id);
        // `Family!App.Work` keeps its list under `Family!App`.
        if let Some((family, mut app)) = id.split_once('!') {
            while let Some((base, _)) = app.rsplit_once('.').filter(|(b, _)| !b.is_empty()) {
                add(&mut out, &format!("{family}!{base}"));
                app = base;
            }
        }
    }
    for p in programs {
        if last(p).eq_ignore_ascii_case("explorer.exe") {
            add(&mut out, "Microsoft.Windows.Explorer");
        }
        if let Some(n) = by_folder(p, folders) {
            add(&mut out, &n);
        }
        add(&mut out, p);
    }
    out
}

fn last(path: &str) -> &str {
    path.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or(path)
}

/// Windows' own file of what an app had open: its table. Cut short where it
/// stops making sense.
pub fn entries(b: &[u8]) -> Option<Vec<Entry>> {
    let version = u32_at(b, 0)?;
    let count = u32_at(b, 4)? as usize;
    let head = if version <= 1 { 112 } else { 128 };
    let mut at = 32;
    let mut out = Vec::new();
    for _ in 0..count {
        let one = || -> Option<(Entry, usize)> {
            let from = at + head + 2;
            let to = from + 2 * u16_at(b, at + head)? as usize;
            let name = text(b.get(from..to)?);
            let next = if version <= 1 { to } else { to + 4 + u32_at(b, to)? as usize };
            let times = f32::from_bits(u32_at(b, at + 96)?).max(0.0) as u32;
            Some((Entry { id: u64_at(b, at + 88)?, times, last: u64_at(b, at + 100)?, pinned: u32_at(b, at + 108)? as i32, name }, next))
        };
        let Some((e, next)) = one().filter(|(_, next)| *next <= b.len()) else { break };
        out.push(e);
        at = next;
    }
    Some(out)
}

/// The pinned ones in their order, the last used, the most used.
pub fn sorted(all: &[Entry]) -> [Vec<&Entry>; 3] {
    let (mut pinned, mut recent): (Vec<&Entry>, Vec<&Entry>) = all.iter().partition(|e| e.pinned >= 0);
    pinned.sort_by_key(|e| e.pinned);
    recent.sort_by_key(|e| std::cmp::Reverse(e.last));
    let mut often = recent.clone();
    often.sort_by_key(|e| std::cmp::Reverse((e.times, e.last)));
    [pinned, recent, often]
}

/// An address or a class id rather than a name for people.
pub fn is_address(s: &str) -> bool {
    let s = s.trim();
    if s.starts_with("::{") {
        return true;
    }
    let Some((scheme, rest)) = s.split_once(':') else { return false };
    !s.contains(char::is_whitespace) && scheme.len() >= 2 && !rest.is_empty() && scheme.bytes().all(|b| b.is_ascii_alphanumeric() || b"+-.".contains(&b))
}

/// Of a whole path only its last part.
pub fn named(raw: &str) -> String {
    let s = raw.trim();
    let b = s.as_bytes();
    let drive = b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/');
    if drive && b.len() > 3 || s.starts_with(r"\\") { last(s).to_string() } else { s.to_string() }
}

/// What the menu shows, as Windows does: the pinned ones, the app's own
/// lists, its tasks. The tasks have their room first.
pub fn groups(parts: Vec<Part>, set_down: bool, pinned: Vec<Thing>, recent: Vec<Thing>, frequent: Vec<Thing>) -> Vec<Group> {
    let (mut lists, mut tasks) = (vec![(Title::Pinned, pinned, KNOWN)], Vec::new());
    let mut known = false;
    for p in parts {
        match p {
            Part::Own(t, things) => lists.push((Title::Own(t.trim().to_string()), things, OWN)),
            Part::Recent => lists.push((Title::Recent, recent.clone(), KNOWN)),
            Part::Frequent => lists.push((Title::Frequent, frequent.clone(), KNOWN)),
            Part::Tasks(things) => tasks.extend(things),
        }
        known |= matches!(lists.last(), Some((Title::Recent | Title::Frequent, ..)));
    }
    if !set_down && !known {
        lists.push((Title::Recent, recent, KNOWN));
    }
    tasks.retain(|t| !t.name.is_empty());
    let mut room = ALL - tasks.len().min(ALL);
    let mut seen: Vec<(String, Option<String>)> = Vec::new();
    let mut out = Vec::new();
    lists.push((Title::Tasks, tasks, ALL));
    for (title, things, most) in lists {
        if title == Title::Tasks {
            room = ALL;
        }
        let mut kept = Vec::new();
        for t in things {
            if kept.len() >= most.min(room) {
                break;
            }
            let mut name = t.name.to_lowercase();
            if let How::App { args, .. } = &t.how {
                name = format!("{name}|{}", args.to_lowercase());
            }
            let file = t.file.as_ref().map(|f| f.to_lowercase());
            // Two files of one name in two folders are two; where a file
            // isn't known, its name decides.
            if t.name.is_empty() || seen.iter().any(|(n, f)| *n == name && (f.is_none() || file.is_none() || *f == file)) {
                continue;
            }
            seen.push((name, file));
            kept.push(t);
        }
        room -= kept.len().min(room);
        if !kept.is_empty() {
            out.push(Group { title, things: kept });
        }
    }
    out
}

pub fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

pub fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

fn u64_at(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(at..at.checked_add(8)?)?.try_into().ok()?))
}

/// UTF-16, the lowest byte first.
pub fn text(b: &[u8]) -> String {
    let units: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    String::from_utf16_lossy(&units)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thing(name: &str, file: Option<&str>) -> Thing {
        Thing { name: name.into(), icon: None, file: file.map(Into::into), item: None, how: How::Item(vec![1]) }
    }

    #[test]
    fn windows_names_its_files_by_the_apps_id() {
        assert_eq!(file_of("Microsoft.Windows.Explorer"), "f01b4d95cf55d32a");
        assert_eq!(file_of("microsoft.windows.explorer"), "f01b4d95cf55d32a");
        assert_eq!(file_of("Chrome"), "5d696d521de238c3");
        assert_eq!(file_of("308046B0AF4A39CB"), "6824f4a902c78fbd");
    }

    #[test]
    fn an_app_is_looked_for_under_every_id_it_may_have() {
        let folders = vec![(r"C:\Windows".to_string(), "{W}"), (r"C:\Windows\System32\".to_string(), "{S}")];
        assert_eq!(by_folder(r"c:\windows\system32\notepad.exe", &folders).unwrap(), r"{S}\notepad.exe");
        assert_eq!(by_folder(r"D:\tool.exe", &folders), None);
        assert_eq!(ids(&[], &[r"C:\Windows\explorer.exe"], &folders), ["Microsoft.Windows.Explorer", r"{W}\explorer.exe", r"C:\Windows\explorer.exe"]);
        assert_eq!(ids(&[r"shell:AppsFolder\Teams_8w!Teams.Work"], &[""], &folders), ["Teams_8w!Teams.Work", "Teams_8w!Teams"]);
    }

    #[test]
    fn the_table_is_read_and_a_cut_one_ends_early() {
        let mut b = Vec::new();
        for n in [6u32, 2, 1, 0, 0, 0, 0, 0] {
            b.extend(n.to_le_bytes());
        }
        for (id, times, at, pinned, name) in [(0x10u64, 2.0f32, 100u64, -1i32, r"C:\a\recent.txt"), (0x20, 5.0, 50, 0, "pinned.txt")] {
            let from = b.len();
            b.resize(from + 128, 0);
            b[from + 88..from + 96].copy_from_slice(&id.to_le_bytes());
            b[from + 96..from + 100].copy_from_slice(&times.to_bits().to_le_bytes());
            b[from + 100..from + 108].copy_from_slice(&at.to_le_bytes());
            b[from + 108..from + 112].copy_from_slice(&pinned.to_le_bytes());
            b.extend((name.len() as u16).to_le_bytes());
            b.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
            b.extend(0u32.to_le_bytes());
        }
        let all = entries(&b).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!((all[0].id, all[0].times, all[0].name.as_str()), (0x10, 2, r"C:\a\recent.txt"));
        let [pinned, recent, often] = sorted(&all);
        assert_eq!((pinned[0].id, recent[0].id, often.len()), (0x20, 0x10, 1));
        assert_eq!(entries(&b[..b.len() - 6]).unwrap().len(), 1);
        for n in 0..b.len() {
            let _ = entries(&b[..n]);
        }
    }

    #[test]
    fn names_are_for_people() {
        assert_eq!(named(r"C:\Users\x\Rapor.docx"), "Rapor.docx");
        assert_eq!(named(r"\\nas\share\"), "share");
        assert_eq!((named(" Yeni sekme ").as_str(), named(r"C:\").as_str()), ("Yeni sekme", r"C:\"));
        assert!(is_address("slack://x") && is_address("::{20D0}") && !is_address("Not: 5") && !is_address(r"C:\a"));
    }

    #[test]
    fn tasks_have_their_room_and_nothing_comes_twice() {
        let many = |n: usize, s: &str| (0..n).map(|i| thing(&format!("{s}{i}"), None)).collect::<Vec<_>>();
        let g = groups(vec![Part::Own("Sık".into(), many(20, "a")), Part::Tasks(many(6, "t"))], true, many(2, "p"), many(9, "r"), vec![]);
        assert_eq!(g.iter().map(|g| g.things.len()).collect::<Vec<_>>(), [2, 6, 6]);
        assert_eq!(g[2].title, Title::Tasks);
        // Nothing set down: what was open last.
        let g = groups(vec![], false, vec![], many(9, "r"), vec![]);
        assert_eq!((g.len(), g[0].things.len(), &g[0].title), (1, KNOWN, &Title::Recent));
        let same = vec![thing("a.txt", Some(r"C:\1\a.txt")), thing("a.txt", Some(r"C:\2\a.txt")), thing("A.TXT", Some(r"c:\1\A.txt"))];
        assert_eq!(groups(vec![], false, vec![], same, vec![])[0].things.len(), 2);
    }
}
