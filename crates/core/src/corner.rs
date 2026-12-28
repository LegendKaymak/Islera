//! The notification area: the icons programs put next to the clock with
//! `Shell_NotifyIcon`. What they send, how it is kept by Windows' own rules,
//! and which messages a click becomes. Pure, so all of it is tested here;
//! the window that receives it is the platform's.
//!
//! Adapted from PixelPerch `src/taskbar/tray/{parse,store,mod,click}.rs`
//! (MIT).

/// What a payload of theirs begins with.
pub const SIGNATURE: u32 = 0x3475_3423;

pub const ADD: u32 = 0;
pub const MODIFY: u32 = 1;
pub const DELETE: u32 = 2;
pub const SET_FOCUS: u32 = 3;
pub const SET_VERSION: u32 = 4;

pub const HAS_MESSAGE: u32 = 0x1;
pub const HAS_ICON: u32 = 0x2;
pub const HAS_TIP: u32 = 0x4;
pub const HAS_STATE: u32 = 0x8;
pub const HAS_GUID: u32 = 0x20;

const HIDDEN: u32 = 0x1;

/// Which icon: by its GUID when it has one, else by its window and number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Id {
    Guid(u128),
    Window(u32, u32),
}

/// One `Shell_NotifyIcon` call. Handles are 32 bits wide in it, whatever the
/// program is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Call {
    pub op: u32,
    pub flags: u32,
    pub hwnd: u32,
    pub uid: u32,
    pub callback: u32,
    pub icon: u32,
    pub tip: String,
    pub state: u32,
    pub state_mask: u32,
    pub version: u32,
    pub guid: Option<u128>,
}

impl Call {
    pub fn id(&self) -> Id {
        self.guid.map_or(Id::Window(self.hwnd, self.uid), Id::Guid)
    }
}

// The signature and the operation, then a NOTIFYICONDATAW in its 32-bit form.
const HEAD: usize = 8;
const TIP: usize = 24;
const TIP_CHARS: usize = 128;

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn u128_at(b: &[u8], at: usize) -> Option<u128> {
    Some(u128::from_le_bytes(b.get(at..at + 16)?.try_into().ok()?))
}

fn text_at(b: &[u8], at: usize) -> String {
    let units: Vec<u16> = b.get(at..).unwrap_or_default().as_chunks::<2>().0.iter().take(TIP_CHARS).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|u| *u != 0).collect();
    String::from_utf16_lossy(&units)
}

/// Reads a call; `None` when it isn't one, or is cut short.
pub fn read_call(bytes: &[u8]) -> Option<Call> {
    if bytes.len() < HEAD + TIP || u32_at(bytes, 0)? != SIGNATURE {
        return None;
    }
    let block = &bytes[HEAD..];
    // No more than both the program's size and the payload cover.
    let block = &block[..(u32_at(block, 0)? as usize).min(block.len())];
    let field = |at: usize| u32_at(block, at).unwrap_or(0);
    let flags = field(12);
    Some(Call {
        op: u32_at(bytes, 4)?,
        flags,
        hwnd: field(4),
        uid: field(8),
        callback: field(16),
        icon: field(20),
        tip: text_at(block, TIP),
        state: field(280),
        state_mask: field(284),
        version: field(800),
        guid: if flags & HAS_GUID != 0 { u128_at(block, 936) } else { None },
    })
}

/// "Where is my icon?": what of it is asked for, and which icon.
pub fn read_question(bytes: &[u8]) -> Option<(u32, Id)> {
    // Signature, question, size, padding, window, number, GUID.
    let what = u32_at(bytes, 4)?;
    let (hwnd, uid) = (u32_at(bytes, 16)?, u32_at(bytes, 20)?);
    Some((what, u128_at(bytes, 24).filter(|g| *g != 0).map_or(Id::Window(hwnd, uid), Id::Guid)))
}

/// The same question, as a program would ask it.
pub fn question(what: u32, hwnd: u32, uid: u32) -> Vec<u8> {
    [SIGNATURE, what, 32, 0, hwnd, uid, 0, 0, 0, 0].iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// Its corner, or its size: two halves of 16 bits; 0 when it isn't shown.
pub fn answer(what: u32, r: Option<crate::RectI>) -> isize {
    let pack = |a: i32, b: i32| (u32::from(a as u16) | u32::from(b as u16) << 16) as isize;
    match (what, r) {
        (1, Some(r)) => pack(r.left, r.top),
        (2, Some(r)) => pack(r.width(), r.height()),
        _ => 0,
    }
}

/// One icon; `P` is its picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Icon<P> {
    pub id: Id,
    pub hwnd: u32,
    pub uid: u32,
    /// The message its program wants clicks as.
    pub callback: u32,
    pub picture: Option<P>,
    pub tip: String,
    pub hidden: bool,
    pub version: u32,
    /// The program it belongs to.
    pub program: String,
}

impl<P> Icon<P> {
    /// What to call it: the first line it says of itself, or its program.
    pub fn name(&self) -> String {
        let first = self.tip.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
        if !first.is_empty() {
            return first.chars().take(80).collect();
        }
        let file = self.program.rsplit(['\\', '/']).next().unwrap_or_default();
        file.rsplit_once('.').map_or(file, |(stem, _)| stem).to_string()
    }

    fn with(self, c: &Call, picture: Option<P>) -> Self {
        let has = |f: u32| c.flags & f != 0;
        Self {
            // One with a GUID may move to another window.
            hwnd: if c.guid.is_some() && c.hwnd != 0 { c.hwnd } else { self.hwnd },
            callback: if has(HAS_MESSAGE) { c.callback } else { self.callback },
            picture: if has(HAS_ICON) { picture } else { self.picture },
            tip: if has(HAS_TIP) { c.tip.clone() } else { self.tip },
            hidden: if has(HAS_STATE) && c.state_mask & HIDDEN != 0 { c.state & HIDDEN != 0 } else { self.hidden },
            ..self
        }
    }
}

/// Every icon, in the order they were added.
#[derive(Debug)]
pub struct Corner<P> {
    icons: Vec<Icon<P>>,
    /// Taken from Windows' taskbar; their programs haven't sent them here.
    taken: Vec<Id>,
}

impl<P> Default for Corner<P> {
    fn default() -> Self {
        Self { icons: Vec::new(), taken: Vec::new() }
    }
}

impl<P: Clone> Corner<P> {
    pub fn icons(&self) -> &[Icon<P>] {
        &self.icons
    }

    /// One call: whether Windows would say yes to it, and whether there is
    /// something new to show.
    pub fn apply(&mut self, c: &Call, picture: Option<P>, program: &str) -> (bool, bool) {
        let id = c.id();
        let at = self.icons.iter().position(|i| i.id == id);
        match (c.op, at) {
            (ADD, None) => {
                let blank = Icon { id, hwnd: c.hwnd, uid: c.uid, callback: 0, picture: None, tip: String::new(), hidden: false, version: 0, program: program.into() };
                self.icons.push(blank.with(c, picture));
                (true, true)
            }
            (ADD, Some(i)) if self.taken.contains(&id) => {
                self.taken.retain(|t| *t != id);
                // Its version was a guess; its program says it next.
                self.icons[i] = Icon { version: 0, ..self.icons[i].clone().with(c, picture) };
                (true, true)
            }
            (MODIFY, Some(i)) => {
                self.icons[i] = self.icons[i].clone().with(c, picture);
                (true, true)
            }
            (DELETE, Some(i)) => {
                self.icons.remove(i);
                self.taken.retain(|t| *t != id);
                (true, true)
            }
            (SET_FOCUS, _) => (true, false),
            (SET_VERSION, Some(i)) => {
                self.icons[i].version = c.version;
                (true, false)
            }
            _ => (false, false),
        }
    }

    /// One that only Windows' taskbar was told of; whether it was new here.
    pub fn take(&mut self, icon: Icon<P>) -> bool {
        if self.icons.iter().any(|i| i.id == icon.id) {
            return false;
        }
        self.taken.push(icon.id);
        self.icons.push(icon);
        true
    }

    /// Taken ones nobody has said where to send clicks to.
    pub fn silent(&self) -> Vec<Id> {
        self.icons.iter().filter(|i| i.callback == 0 && self.taken.contains(&i.id)).map(|i| i.id).collect()
    }

    /// The taken ones: which, their window, their number.
    pub fn taken(&self) -> Vec<(Id, u32, u32)> {
        self.icons.iter().filter(|i| self.taken.contains(&i.id)).map(|i| (i.id, i.hwnd, i.uid)).collect()
    }

    /// Windows let go of `ids`: those that are only taken go here too.
    pub fn let_go(&mut self, ids: &[Id]) -> bool {
        let before = self.icons.len();
        let taken = std::mem::take(&mut self.taken);
        self.icons.retain(|i| !(ids.contains(&i.id) && taken.contains(&i.id)));
        self.taken = taken.into_iter().filter(|t| !ids.contains(t)).collect();
        self.icons.len() != before
    }

    /// The icons of windows that are gone.
    pub fn sweep(&mut self, alive: impl Fn(u32) -> bool) -> bool {
        let before = self.icons.len();
        self.icons.retain(|i| alive(i.hwnd));
        let icons = &self.icons;
        self.taken.retain(|t| icons.iter().any(|i| i.id == *t));
        self.icons.len() != before
    }
}

/// What Windows' settings say of an icon: whether it stands on the taskbar
/// itself, or under the arrow with the others.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice {
    pub guid: Option<u128>,
    pub uid: Option<u32>,
    pub program: String,
    pub out: bool,
}

/// Whether `i` is to be in sight: as chosen for its GUID, else for its program
/// with its number, or without one.
pub fn stands_out<P>(all: &[Choice], i: &Icon<P>) -> bool {
    let guid = if let Id::Guid(g) = i.id { all.iter().find(|c| c.guid == Some(g)) } else { None };
    let own = || all.iter().find(|c| !c.program.is_empty() && c.program.eq_ignore_ascii_case(&i.program) && c.uid.is_none_or(|u| u == i.uid));
    guid.or_else(own).is_some_and(|c| c.out)
}

/// Windows' own signs come as icons as well.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    /// Volume, network, battery, Meet Now: the dock has signs for them.
    Known,
    /// "Microphone in use", "location in use": always in sight.
    Privacy,
}

/// Which of them it is. Their GUIDs are {7820aeNN-23e3-4229-82c1-e41cb67d5b9c}.
pub fn sign(id: Id) -> Option<Sign> {
    const FAMILY: u128 = 0x9c5b_7db6_1ce4_c182_4229_23e3;
    let Id::Guid(g) = id else { return None };
    if g >> 32 != FAMILY {
        return None;
    }
    match g as u32 {
        0x7820_ae73 | 0x7820_ae74 | 0x7820_ae75 | 0x7820_ae83 => Some(Sign::Known),
        0x7820_ae77 | 0x7820_ae82 => Some(Sign::Privacy),
        _ => None,
    }
}

/// A click on a privacy sign opens this page: a click passed on to Windows'
/// own taskbar would do nothing.
pub fn page(id: Id) -> Option<&'static str> {
    (sign(id) == Some(Sign::Privacy)).then_some(if matches!(id, Id::Guid(g) if g as u32 == 0x7820_ae82) {
        "ms-settings:sound-defaultinputproperties"
    } else {
        "ms-settings:privacy-location"
    })
}

/// A GUID in its text form, as the calls carry it.
pub fn guid(text: &str) -> Option<u128> {
    let hex: String = text.trim().trim_start_matches('{').trim_end_matches('}').split('-').collect();
    if hex.len() != 32 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut b = [0u8; 16];
    for (i, v) in b.iter_mut().enumerate() {
        *v = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
    }
    // Its first three groups have their lowest byte first.
    b[0..4].reverse();
    b[4..6].reverse();
    b[6..8].reverse();
    Some(u128::from_le_bytes(b))
}

/// What the pointer did on an icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    Left,
    Right,
    Double,
}

/// From this version on icons get two more messages, and from the next one
/// the pointer's place with each.
pub const VERSION_3: u32 = 3;

/// The two numbers of each message for a click, in order.
pub fn messages(version: u32, click: Click, uid: u32, x: i32, y: i32) -> Vec<(usize, isize)> {
    const SELECT: usize = 0x400;
    const CONTEXT_MENU: usize = 0x7B;
    let mut all = match click {
        // Down and up again, as the button does it.
        Click::Left => vec![0x201, 0x202, SELECT],
        Click::Right => vec![0x204, 0x205, CONTEXT_MENU],
        Click::Double => vec![0x203, 0x202],
    };
    if version < VERSION_3 {
        all.retain(|m| *m != SELECT && *m != CONTEXT_MENU);
    }
    let point = usize::from(x as u16) | usize::from(y as u16) << 16;
    all.into_iter().map(|m| if version > VERSION_3 { (point, (m | usize::from(uid as u16) << 16) as isize) } else { (uid as usize, m as isize) }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RectI;

    /// A payload as Windows 11 sends it, cut to `size`.
    fn payload(op: u32, size: u32, fields: &[(usize, u32)], tip: &str, guid: Option<u128>) -> Vec<u8> {
        let mut b = vec![0u8; HEAD + 956];
        let mut put = |at: usize, v: u32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
        put(0, SIGNATURE);
        put(4, op);
        put(HEAD, size);
        fields.iter().for_each(|(at, v)| put(HEAD + at, *v));
        for (i, u) in tip.encode_utf16().take(127).enumerate() {
            b[HEAD + TIP + i * 2..][..2].copy_from_slice(&u.to_le_bytes());
        }
        if let Some(g) = guid {
            b[HEAD + 936..][..16].copy_from_slice(&g.to_le_bytes());
        }
        b.truncate(HEAD + size as usize);
        b
    }

    const WINDOW: usize = 4;
    const NUMBER: usize = 8;
    const FLAGS: usize = 12;

    fn call(op: u32, window: u32, flags: u32, more: &[(usize, u32)], tip: &str) -> Call {
        let mut f = vec![(WINDOW, window), (NUMBER, 1), (FLAGS, flags)];
        f.extend(more);
        read_call(&payload(op, 956, &f, tip, None)).unwrap()
    }

    #[test]
    fn a_call_is_read_and_a_strange_one_is_not() {
        let c = read_call(&payload(ADD, 956, &[(WINDOW, 0x1234), (NUMBER, 7), (FLAGS, 7), (16, 0x8001), (20, 0x99)], "Merhaba", None)).unwrap();
        assert_eq!((c.op, c.hwnd, c.uid, c.callback, c.icon, c.tip.as_str(), c.id()), (ADD, 0x1234, 7, 0x8001, 0x99, "Merhaba", Id::Window(0x1234, 7)));
        // Old programs send less; what isn't there is nothing.
        let old = read_call(&payload(ADD, 152, &[(WINDOW, 1), (FLAGS, 4), (280, 1), (800, 4)], "Eski", Some(5))).unwrap();
        assert_eq!((old.tip.as_str(), old.state, old.version, old.guid), ("Eski", 0, 0, None));
        // A GUID counts only under its flag.
        let g = payload(MODIFY, 956, &[(FLAGS, HAS_GUID)], "", Some(0xABCD));
        assert_eq!(read_call(&g).unwrap().id(), Id::Guid(0xABCD));
        let mut strange = payload(ADD, 956, &[], "", None);
        assert!(read_call(&strange[..HEAD + TIP - 1]).is_none() && read_call(&[]).is_none());
        strange[0] = 0;
        assert!(read_call(&strange).is_none());
    }

    #[test]
    fn where_an_icon_is_can_be_asked_and_is_answered() {
        assert_eq!(read_question(&question(2, 0xFFFF_0001, 7)), Some((2, Id::Window(0xFFFF_0001, 7))));
        assert_eq!(read_question(&question(1, 5, 6)[..20]), None);
        let r = RectI { left: -40, top: 1000, right: -10, bottom: 1032 };
        assert_eq!(answer(1, Some(r)), (u32::from(-40i32 as u16) | 1000 << 16) as isize);
        assert_eq!(answer(2, Some(r)), 30 | 32 << 16);
        assert_eq!((answer(1, None), answer(7, Some(r))), (0, 0));
    }

    #[test]
    fn icons_come_change_and_go_as_with_windows() {
        let mut c: Corner<u8> = Corner::default();
        let add = call(ADD, 1, HAS_MESSAGE | HAS_ICON | HAS_TIP, &[(16, 0x401)], "bir");
        assert_eq!(c.apply(&add, Some(3), "x.exe"), (true, true));
        assert_eq!(c.apply(&add, Some(3), "x.exe"), (false, false), "only once");
        // Only what a call says it carries changes.
        assert_eq!(c.apply(&call(MODIFY, 1, HAS_TIP, &[(16, 0x999)], "iki"), Some(8), "y.exe"), (true, true));
        let i = &c.icons()[0];
        assert_eq!((i.tip.as_str(), i.callback, i.picture, i.program.as_str()), ("iki", 0x401, Some(3), "x.exe"));
        assert_eq!(c.apply(&call(MODIFY, 9, HAS_TIP, &[], "yok"), None, ""), (false, false));
        assert_eq!(c.apply(&call(SET_VERSION, 1, 0, &[(800, 4)], ""), None, ""), (true, false));
        assert_eq!(c.icons()[0].version, 4);
        c.apply(&call(MODIFY, 1, HAS_STATE, &[(280, 1), (284, 1)], ""), None, "");
        assert!(c.icons()[0].hidden);
        c.apply(&call(MODIFY, 1, HAS_STATE, &[], ""), None, "");
        assert!(c.icons()[0].hidden, "outside its mask a state says nothing");
        assert_eq!(c.apply(&call(DELETE, 1, 0, &[], ""), None, ""), (true, true));
        assert!(c.icons().is_empty());
    }

    #[test]
    fn a_taken_icon_is_its_programs_once_that_speaks_up() {
        let icon = |hwnd| Icon { id: Id::Window(hwnd, 1), hwnd, uid: 1, callback: 0, picture: Some(1), tip: String::new(), hidden: false, version: 3, program: "x.exe".into() };
        let mut c: Corner<u8> = Corner::default();
        assert!(c.take(icon(1)) && c.take(icon(2)) && !c.take(icon(1)));
        assert_eq!(c.silent().len(), 2);
        c.apply(&call(ADD, 2, HAS_MESSAGE, &[(16, 0x401)], ""), None, "");
        assert_eq!((c.silent(), c.icons()[1].version), (vec![Id::Window(1, 1)], 0));
        // Windows let go of both: the one that spoke up stays.
        assert!(c.let_go(&[Id::Window(1, 1), Id::Window(2, 1)]));
        assert_eq!((c.icons().len(), c.icons()[0].hwnd, c.taken().len()), (1, 2, 0));
        assert!(c.sweep(|h| h != 2) && !c.sweep(|h| h != 2) && c.icons().is_empty());
    }

    #[test]
    fn windows_own_signs_are_told_from_programs() {
        let id = |n: &str| Id::Guid(guid(&format!("{{7820ae{n}-23e3-4229-82c1-e41cb67d5b9c}}")).unwrap());
        assert_eq!(["73", "74", "75"].map(|n| sign(id(n))), [Some(Sign::Known); 3]);
        assert_eq!((sign(id("82")), sign(id("77")), sign(id("78")), sign(Id::Window(1, 1))), (Some(Sign::Privacy), Some(Sign::Privacy), None, None));
        assert!(page(id("82")).unwrap().contains("sound") && page(id("77")).unwrap().contains("location") && page(id("73")).is_none());
        assert_eq!(guid("{not one}"), None);
    }

    #[test]
    fn a_click_becomes_what_its_version_expects() {
        let what = |v, c| messages(v, c, 3, 10, 20);
        assert_eq!(what(0, Click::Left), [(3, 0x201), (3, 0x202)]);
        assert_eq!(what(3, Click::Right), [(3, 0x204), (3, 0x205), (3, 0x7B)]);
        assert_eq!(what(4, Click::Left), [0x201, 0x202, 0x400].map(|m| (10 | 20 << 16, m | 3 << 16)));
        assert_eq!(what(0, Click::Double), [(3, 0x203), (3, 0x202)]);
        let (at, _) = messages(4, Click::Right, 1, -5, 7)[0];
        assert_eq!((at as u16 as i16, (at >> 16) as u16), (-5, 7), "left of the main screen");
    }

    #[test]
    fn what_stands_out_is_as_chosen_in_windows_settings() {
        let c = |guid, uid, program: &str, out| Choice { guid, uid, program: program.into(), out };
        let all = [c(Some(9), None, r"C:\A\a.exe", true), c(None, Some(1), r"C:\B\b.exe", true), c(None, Some(2), r"C:\B\b.exe", false), c(None, None, r"C:\C\c.exe", true)];
        let out = |id, uid, program: &str| {
            stands_out(&all, &Icon::<u8> { id, hwnd: 1, uid, callback: 0, picture: None, tip: String::new(), hidden: false, version: 0, program: program.into() })
        };
        assert!(out(Id::Guid(9), 0, "o.exe") && out(Id::Window(1, 1), 1, r"c:\b\B.EXE") && out(Id::Window(1, 42), 42, r"C:\C\c.exe"));
        assert!(!out(Id::Window(1, 2), 2, r"C:\B\b.exe") && !out(Id::Window(1, 3), 3, r"C:\B\b.exe") && !out(Id::Window(1, 1), 1, ""));
    }

    #[test]
    fn an_icon_is_called_what_it_says_or_its_program() {
        let icon = |tip: &str| Icon::<u8> {
            id: Id::Window(1, 1),
            hwnd: 1,
            uid: 1,
            callback: 0,
            picture: None,
            tip: tip.into(),
            hidden: false,
            version: 0,
            program: r"C:\A\Sohbet.exe".into(),
        };
        assert_eq!(icon("Sohbet\r\n3 yeni ileti").name(), "Sohbet");
        assert_eq!(icon(" \n").name(), "Sohbet");
    }
}
