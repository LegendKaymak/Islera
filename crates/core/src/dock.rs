//! The dock at the bottom of the screen, as far as it needs no Windows: which
//! windows get a button, how they join their pinned app, what a click does,
//! and how the buttons grow under the pointer.
//!
//! The rules for which windows count and what a click does follow PixelPerch
//! (MIT; `src/taskbar/tasks.rs`), which follows Alt+Tab and Windows' own
//! taskbar.

use serde::{Deserialize, Serialize};

/// Classes that never get a button: Windows' shell and our own windows.
pub const IGNORED_CLASSES: [&str; 5] = ["Shell_TrayWnd", "Shell_SecondaryTrayWnd", "Progman", "WorkerW", "Windows.UI.Core.CoreWindow"];

/// What the rules need to know about a window.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct WinFacts {
    pub visible: bool,
    /// On another virtual desktop, or a suspended app.
    pub cloaked: bool,
    pub owned: bool,
    pub tool: bool,
    pub app_window: bool,
    /// Its program has taken it off the taskbar.
    pub taken_off: bool,
    pub no_activate: bool,
    pub class: String,
    pub title: String,
}

/// A window that gets a button, as a taskbar would give it one.
pub fn counts(f: &WinFacts) -> bool {
    f.visible
        && !f.cloaked
        && !f.title.trim().is_empty()
        && !IGNORED_CLASSES.contains(&f.class.as_str())
        && !f.class.starts_with("Islera.")
        && !f.taken_off
        && (f.app_window || (!f.owned && !f.tool && !f.no_activate))
}

/// A pinned app: a shortcut and the program it starts.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct Pin {
    pub name: String,
    /// What a click opens.
    pub shortcut: String,
    /// Its program, if the shortcut says; empty when it doesn't.
    pub program: String,
}

/// An open window.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Window {
    pub id: u64,
    pub title: String,
    /// Its program; empty when unknown.
    pub program: String,
    /// `shell:AppsFolder\<app id>` when the window or its process names
    /// its app (Store apps, and programs such as File Explorer); else empty.
    pub app: String,
    /// What the app is called; empty when it doesn't say.
    pub name: String,
    /// What opens it anew, when that isn't `app`: some name an app that
    /// Windows can't start. Empty when it is.
    pub opens: String,
    pub minimized: bool,
}

impl Window {
    /// What opens another one of it, and has its picture.
    fn source(&self) -> &str {
        [&self.opens, &self.app, &self.program].into_iter().find(|s| !s.is_empty()).map_or("", |s| s)
    }

    /// A web page with a window of its own. It runs in the browser, but is no
    /// window of the browser's.
    fn is_page(&self) -> bool {
        self.app.contains("_crx_")
    }
}

/// One button: a pinned app, or an app with open windows.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct App {
    /// The same from one look to the next: its program, else its shortcut,
    /// else its window.
    pub key: String,
    pub name: String,
    /// The shortcut a click opens when it has no window.
    pub shortcut: Option<String>,
    /// Where its picture comes from: the program, else the shortcut.
    pub icon_of: String,
    /// In the order they came.
    pub windows: Vec<Window>,
    pub pinned: bool,
}

fn same(a: &str, b: &str) -> bool {
    !a.is_empty() && a.eq_ignore_ascii_case(b)
}

/// Programs that bring themselves up to date (Discord, Slack) lie in a folder
/// named after their version, which is another one after each update:
/// `C:\D\app-1.0.9\D.exe` → `C:\D` and `D.exe`. `None` for all others.
pub fn versioned(path: &str) -> Option<(&str, &str)> {
    let (dir, file) = path.rsplit_once('\\')?;
    let (base, version) = dir.rsplit_once('\\')?;
    let v = version.strip_prefix("app-").filter(|v| v.starts_with(|c: char| c.is_ascii_digit()))?;
    (!v.is_empty() && !file.is_empty()).then_some((base, file))
}

/// The program without its version, the same before and after an update.
fn settled(path: &str) -> std::borrow::Cow<'_, str> {
    versioned(path).map_or(path.into(), |(base, file)| format!("{base}\\{file}").into())
}

/// What such a program's shortcut really starts: it names `Update.exe`, and the
/// program itself only as an argument.
pub fn started_by(target: &str, args: &str) -> Option<String> {
    let (dir, file) = target.rsplit_once('\\')?;
    let rest = args.split_once("--processStart").filter(|_| file.eq_ignore_ascii_case("Update.exe"))?.1;
    let rest = rest.trim_start_matches([' ', '=']);
    let exe = match rest.strip_prefix('"') {
        Some(r) => r.split('"').next()?,
        None => rest.split_whitespace().next()?,
    };
    (!exe.is_empty() && !exe.contains(['\\', '/', ':'])).then(|| format!("{dir}\\{exe}"))
}

/// Of the folders beside each other the one with the newest version.
pub fn newest(folders: &[String]) -> Option<&String> {
    let numbers = |f: &str| f.strip_prefix("app-").map(|v| v.split(['.', '-']).map_while(|n| n.parse::<u64>().ok()).collect::<Vec<_>>()).filter(|n| !n.is_empty());
    folders.iter().filter_map(|f| Some((numbers(f)?, f))).max_by(|a, b| a.0.cmp(&b.0)).map(|f| f.1)
}

fn same_program(a: &str, b: &str) -> bool {
    same(&settled(a), &settled(b))
}

fn key_of_pin(p: &Pin) -> String {
    settled(if p.program.is_empty() { &p.shortcut } else { &p.program }).to_lowercase()
}

/// `C:\a\Notes.exe` → `Notes`.
fn stem(path: &str) -> &str {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
    file.rsplit_once('.').map_or(file, |(s, _)| s)
}

/// What a pin was called when nothing but its target was known: for an app
/// that may be no name at all, as `Helium.OKVN2SQU2AAZMVBXOM4D6TJ7KE`.
fn raw_name(target: &str) -> &str {
    if is_app(target) { target.rsplit(['!', '\\']).next().unwrap_or(target) } else { stem(target) }
}

fn is_app(target: &str) -> bool {
    target.get(..APPS.len()).is_some_and(|h| h.eq_ignore_ascii_case(APPS))
}
const APPS: &str = "shell:AppsFolder\\";

/// The part of a target one can read, for when Windows knows no name:
/// `Helium.OKVN2SQU2AAZMVBXOM4D6TJ7KE` → `Helium`,
/// `Microsoft.WindowsCalculator_8wekyb3d8bbwe!App` → `WindowsCalculator`.
pub fn plain_name(target: &str) -> &str {
    if !is_app(target) {
        return stem(target);
    }
    let id = &target[APPS.len()..];
    // Desktop programs in the Applications folder go by their path.
    if id.contains('\\') {
        return stem(id);
    }
    let id = match id.split_once('!') {
        Some((family, _)) => family.rsplit_once('_').map_or(family, |f| f.0),
        None => id,
    };
    let made_up = |s: &str| {
        let digits = s.chars().filter(char::is_ascii_digit).count();
        s.len() >= 12 && digits > 0 && s.chars().all(|c| c.is_ascii_alphanumeric()) && (digits * 4 >= s.len() || !s.chars().any(|c| c.is_ascii_lowercase()))
    };
    let mut parts = id.split('.').rev().filter(|p| !p.is_empty());
    parts.find(|p| !made_up(p) && !p.chars().all(|c| c.is_ascii_digit())).unwrap_or(id)
}

/// The window's own app key: Store apps all run in one host, so each of
/// their windows stands alone.
fn key_of(w: &Window) -> String {
    if !w.app.is_empty() {
        return w.app.to_lowercase();
    }
    let host = stem(&w.program).eq_ignore_ascii_case("ApplicationFrameHost");
    if w.program.is_empty() || host { format!("window:{}", w.id) } else { settled(&w.program).to_lowercase() }
}

/// The buttons: the pins in their order, each with its windows, then the
/// other open apps in the order their first window came.
pub fn apps(pins: &[Pin], windows: &[Window], show_running: bool) -> Vec<App> {
    let mut out: Vec<App> = pins
        .iter()
        .map(|p| App {
            key: key_of_pin(p),
            name: p.name.clone(),
            shortcut: Some(p.shortcut.clone()),
            icon_of: if p.program.is_empty() { p.shortcut.clone() } else { p.program.clone() },
            windows: Vec::new(),
            pinned: true,
        })
        .collect();
    for w in windows {
        // The first pin and the first app of a program are one button each.
        let of = |what: &str| pins.iter().position(|p| same_program(&p.program, what));
        if let Some(i) = of(&w.app).or_else(|| of(&w.program).filter(|_| !w.is_page())) {
            out[i].windows.push(w.clone());
            continue;
        }
        if !show_running {
            continue;
        }
        let key = key_of(w);
        match out.iter_mut().find(|a| a.key == key) {
            Some(a) => a.windows.push(w.clone()),
            None => out.push(App {
                name: if !w.name.is_empty() {
                    w.name.clone()
                } else if key.starts_with("window:") || !w.app.is_empty() || w.program.is_empty() {
                    w.title.clone()
                } else {
                    stem(&w.program).to_string()
                },
                key,
                shortcut: None,
                icon_of: w.source().to_string(),
                windows: vec![w.clone()],
                pinned: false,
            }),
        }
    }
    out
}

impl App {
    pub fn launch_target(&self) -> Option<&str> {
        self.shortcut.as_deref().filter(|s| !s.is_empty()).or_else(|| self.windows.first().map(Window::source).filter(|s| !s.is_empty()))
    }
}

impl crate::config::Dock {
    /// A shared theme or settings file cannot replace device-local launch
    /// targets, nor put the taskbar away where the dock wasn't in use.
    pub fn for_transfer(&self, local: &Self) -> Self {
        Self { pins: local.pins.clone(), unpinned: local.unpinned.clone(), order: local.order.clone(), hide_taskbar: local.enabled && local.hide_taskbar, ..self.clone() }
    }

    pub fn buttons(&self, system: &[Pin], windows: &[Window]) -> Vec<App> {
        let mut pins = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for pin in system.iter().chain(&self.pins) {
            let key = key_of_pin(pin);
            if !key.is_empty() && !self.unpinned.contains(&key) && seen.insert(key) {
                pins.push(pin.clone());
            }
        }
        let mut buttons = apps(&pins, windows, self.show_running);
        buttons.sort_by_key(|a| self.order.iter().position(|k| *k == a.key).unwrap_or(usize::MAX));
        buttons
    }

    pub fn toggle_pin(&mut self, app: &App) {
        let Some(target) = app.launch_target() else { return };
        let key = if app.pinned { app.key.clone() } else { settled(target).to_lowercase() };
        self.pins.retain(|p| !same_program(&p.program, &key) && !same_program(&p.shortcut, &key));
        if app.pinned {
            if !self.unpinned.contains(&key) {
                self.unpinned.push(key);
            }
        } else {
            self.unpinned.retain(|k| *k != key);
            // Never persist the title of a document as the application name.
            let name = app.windows.iter().map(|w| w.name.as_str()).find(|n| !n.is_empty()).unwrap_or_else(|| plain_name(target));
            self.pins.push(Pin { name: name.to_owned(), program: target.into(), shortcut: target.into() });
        }
    }

    /// The pins of its own that have no real name yet, by what they open.
    pub fn unnamed(&self) -> Vec<String> {
        self.pins.iter().filter(|p| p.name.is_empty() || p.name == raw_name(&p.shortcut)).map(|p| p.shortcut.clone()).collect()
    }

    /// Gives them the names that were found. True when one is new.
    pub fn name_pins(&mut self, names: &[(String, String)]) -> bool {
        let mut new = false;
        for p in &mut self.pins {
            if (p.name.is_empty() || p.name == raw_name(&p.shortcut))
                && let Some((_, n)) = names.iter().find(|(t, n)| *t == p.shortcut && !n.is_empty() && *n != p.name)
            {
                p.name.clone_from(n);
                new = true;
            }
        }
        new
    }

    /// Pins a program that is known by name, or takes it away again.
    pub fn pin_known(&mut self, name: &str, target: &str, on: bool) {
        let key = target.to_lowercase();
        self.pins.retain(|p| !same(&p.program, target) && !same(&p.shortcut, target));
        self.unpinned.retain(|k| *k != key);
        if on {
            self.pins.push(Pin { name: name.to_owned(), program: target.into(), shortcut: target.into() });
        } else {
            self.unpinned.push(key);
        }
    }

    pub fn reordered(&self, buttons: &[App], from: usize, to: usize) -> Vec<String> {
        let mut keys: Vec<_> = buttons.iter().map(|a| a.key.clone()).collect();
        if from < keys.len() && to < keys.len() {
            let key = keys.remove(from);
            keys.insert(to, key);
        }
        keys.retain(|key| !key.starts_with("window:"));
        keys
    }
}

/// What a click on an app's button does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Click {
    /// No window: open the app.
    Launch(String),
    Focus(u64),
    /// Its window is in front: put it away.
    Minimize(u64),
    /// Nothing can be done: no window and no shortcut.
    Nothing,
}

/// The open windows in the order they came: Windows tells them front first,
/// and the buttons would change places with every window one goes to.
pub fn steady(before: &[Window], mut now: Vec<Window>) -> Vec<Window> {
    // New ones at the end; of several the hindmost came first.
    now.reverse();
    now.sort_by_key(|w| before.iter().position(|b| b.id == w.id).unwrap_or(usize::MAX));
    now
}

/// `front`: the window in front; `recent`: the windows, last used first.
/// With several windows, each click brings the next one, as a taskbar's
/// group does without its list; from another app, the one last used.
pub fn click(app: &App, front: Option<u64>, recent: &[u64]) -> Click {
    match app.windows.as_slice() {
        [] => app.shortcut.clone().map_or(Click::Nothing, Click::Launch),
        [only] if Some(only.id) == front && !only.minimized => Click::Minimize(only.id),
        [only] => Click::Focus(only.id),
        many => match many.iter().position(|w| Some(w.id) == front) {
            Some(i) => Click::Focus(many[(i + 1) % many.len()].id),
            None => {
                let used = |w: &&Window| (w.minimized, recent.iter().position(|r| *r == w.id).unwrap_or(usize::MAX));
                Click::Focus(many.iter().min_by_key(used).map_or(many[0].id, |w| w.id))
            }
        },
    }
}

/// How large each of `n` buttons is (1 is its own size) with the pointer at
/// `x`, in the same units as `step`, the distance from one button's middle
/// to the next one's at rest; `None` when the pointer is away. Buttons grow
/// smoothly near the pointer, as a magnifying dock's do, by `most` at most.
pub fn magnified(n: usize, step: f32, x: Option<f32>, most: f32) -> Vec<f32> {
    (0..n)
        .map(|i| match x {
            Some(x) => {
                let d = (x - (i as f32 + 0.5) * step) / (step * 1.6);
                1.0 + most * (-d * d).exp()
            }
            None => 1.0,
        })
        .collect()
}

/// Where each button's middle is once they have grown, from the left end;
/// the whole row widens and stays centred on the same middle.
pub fn places(sizes: &[f32], step: f32) -> (Vec<f32>, f32) {
    let mut x = 0.0;
    let mut out = Vec::with_capacity(sizes.len());
    for k in sizes {
        out.push(x + step * k / 2.0);
        x += step * k;
    }
    (out, x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_transfer_keeps_launch_targets_local_and_does_not_consent() {
        use crate::config::{Dock, DockEdge};
        let local = Dock { pins: vec![Pin { shortcut: "notes.exe".into(), ..Default::default() }], order: vec!["notes.exe".into()], ..Default::default() };
        let other = Dock { enabled: true, hide_taskbar: true, pins: vec![Pin { shortcut: "other.exe".into(), ..Default::default() }], edge: DockEdge::Left, ..Default::default() };
        let imported = other.for_transfer(&local);
        assert_eq!(imported.edge, DockEdge::Left);
        assert!(!imported.hide_taskbar, "the dock was off here");
        assert!(other.for_transfer(&Dock { enabled: true, ..local.clone() }).hide_taskbar);
        assert!(!other.for_transfer(&Dock { enabled: true, hide_taskbar: false, ..local.clone() }).hide_taskbar);
        assert_eq!(imported.pins, local.pins);
        assert_eq!(imported.order, local.order);
        assert!(local.for_transfer(&Dock::default()).pins.is_empty());
    }

    fn win(id: u64, program: &str) -> Window {
        Window { id, title: format!("w{id}"), program: program.into(), ..Default::default() }
    }

    #[test]
    fn local_pins_and_order_survive_window_refresh_without_touching_explorer() {
        let mut d = crate::config::Dock::default();
        let sys = [Pin { name: "A".into(), shortcut: "a.lnk".into(), program: "a.exe".into() }];
        let open = [win(4, "b.exe")];
        let buttons = d.buttons(&sys, &open);
        d.toggle_pin(&buttons[1]);
        d.order = d.reordered(&buttons, 1, 0);
        let next = d.buttons(&sys, &[]);
        assert_eq!(next[0].launch_target(), Some("b.exe"));
        d.toggle_pin(&next[1]);
        assert_eq!(d.buttons(&sys, &[]).len(), 1);
        assert_eq!(sys[0].shortcut, "a.lnk");
        d.toggle_pin(&next[0]);
        assert!(d.buttons(&sys, &[]).is_empty());
        assert!(!d.buttons(&sys, &open)[0].pinned);
    }

    #[test]
    fn an_app_goes_by_its_name_and_never_by_its_id() {
        const ID: &str = r"shell:AppsFolder\Helium.OKVN2SQU2AAZMVBXOM4D6TJ7KE";
        for (target, name) in [
            (ID, "Helium"),
            (r"shell:AppsFolder\Chrome", "Chrome"),
            (r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", "WindowsCalculator"),
            (r"shell:AppsFolder\com.squirrel.Discord.Discord", "Discord"),
            (r"shell:AppsFolder\308046B0AF4A39CB", "308046B0AF4A39CB"),
            (r"shell:AppsFolder\{6D809377-6AF0-444B-8957-A3773F02200E}\Git\git-bash.exe", "git-bash"),
            (r"C:\Apps\Notes.exe", "Notes"),
        ] {
            assert_eq!(plain_name(target), name);
        }
        let w = Window { app: ID.into(), title: "New Tab - Helium".into(), name: "Helium".into(), ..win(1, r"C:\Helium\chrome.exe") };
        let open = [w];
        assert_eq!(apps(&[], &open, true)[0].name, "Helium");
        let mut d = crate::config::Dock::default();
        d.toggle_pin(&apps(&[], &open, true)[0]);
        assert_eq!(d.pins[0].name, "Helium");
        assert!(d.unnamed().is_empty());
        // One an older version has pinned.
        d.pins[0].name = "Helium.OKVN2SQU2AAZMVBXOM4D6TJ7KE".into();
        assert_eq!(d.unnamed(), [ID]);
        assert!(d.name_pins(&[(ID.into(), "Helium".into())]));
        assert_eq!(d.pins[0].name, "Helium");
        assert!(!d.name_pins(&[(ID.into(), "Other".into())]), "it has one now");
    }

    #[test]
    fn a_program_is_the_same_after_its_update() {
        let (old, new) = (r"C:\D\app-1.0.9\D.exe", r"C:\D\app-1.0.10\D.exe");
        assert_eq!(versioned(old), Some((r"C:\D", "D.exe")));
        for other in [r"C:\D\D.exe", r"C:\D\app-data\D.exe", "D.exe", r"app-1\D.exe", ""] {
            assert_eq!(versioned(other), None, "{other}");
        }
        assert_eq!(started_by(r"C:\D\Update.exe", "--processStart D.exe").as_deref(), Some(r"C:\D\D.exe"));
        assert_eq!(started_by(r"C:\D\update.exe", r#"--processStart "D E.exe" --process-start-args x"#).as_deref(), Some(r"C:\D\D E.exe"));
        assert_eq!(started_by(r"C:\D\Update.exe", r"--processStart ..\x.exe"), None);
        assert_eq!(started_by(r"C:\D\D.exe", "--processStart D.exe"), None);
        let folders = ["packages", "app-1.0.9", "app-1.0.10", "app-x"].map(String::from);
        assert_eq!(newest(&folders).map(String::as_str), Some("app-1.0.10"));

        let mut d = crate::config::Dock::default();
        d.toggle_pin(&d.buttons(&[], &[win(1, old)])[0]);
        let b = d.buttons(&[], &[win(2, new)]);
        assert_eq!((b.len(), b[0].pinned, b[0].windows.len()), (1, true, 1));
        d.toggle_pin(&b[0]);
        assert!(d.pins.is_empty() && d.buttons(&[], &[]).is_empty());
        // Windows' own pin of it.
        let pin = Pin { name: "D".into(), shortcut: "D.lnk".into(), program: r"C:\D\D.exe".into() };
        assert_eq!(apps(&[pin], &[win(1, new)], true).len(), 1);
    }

    #[test]
    fn a_page_as_an_app_is_no_window_of_the_browser() {
        let browser = r"C:\Chrome\chrome.exe";
        let page = r"shell:AppsFolder\Chrome._crx_abc";
        let pin = |name: &str, p: &str| Pin { name: name.into(), shortcut: format!("{name}.lnk"), program: p.into() };
        let open = [win(1, browser), Window { app: page.into(), name: "Mail".into(), ..win(2, browser) }];
        let a = apps(&[pin("Chrome", browser)], &open, true);
        assert_eq!(a.iter().map(|a| (a.name.as_str(), a.windows.len())).collect::<Vec<_>>(), [("Chrome", 1), ("Mail", 1)]);
        let a = apps(&[pin("Chrome", browser), pin("Mail", page)], &open, true);
        assert_eq!(a.iter().map(|a| a.windows[0].id).collect::<Vec<_>>(), [1, 2]);
    }

    #[test]
    fn an_app_windows_cannot_start_is_pinned_by_its_program() {
        let w = Window { app: r"shell:AppsFolder\Nobody.Knows".into(), name: "Tool".into(), opens: r"D:\Tool\tool.exe".into(), ..win(1, r"D:\Tool\tool.exe") };
        let mut d = crate::config::Dock::default();
        let open = [w];
        d.toggle_pin(&d.buttons(&[], &open)[0]);
        assert_eq!((d.pins[0].name.as_str(), d.pins[0].shortcut.as_str()), ("Tool", r"D:\Tool\tool.exe"));
        let b = d.buttons(&[], &open);
        assert_eq!((b.len(), b[0].windows.len(), b[0].icon_of.as_str()), (1, 1, r"D:\Tool\tool.exe"));
    }

    #[test]
    fn a_window_that_names_its_app_joins_that_app_s_pin() {
        let pins =
            vec![Pin { name: "Files".into(), shortcut: r"shell:AppsFolder\Microsoft.Windows.Explorer".into(), program: r"shell:AppsFolder\Microsoft.Windows.Explorer".into() }];
        let mut w = win(5, r"C:\Windows\explorer.exe");
        w.app = r"shell:AppsFolder\Microsoft.Windows.Explorer".into();
        let calc = Window { app: r"shell:AppsFolder\Calc_8w!App".into(), title: "Calc".into(), ..win(6, r"C:\Program Files\WindowsApps\Calc\Calc.exe") };
        let a = apps(&pins, &[w, calc.clone(), Window { id: 9, ..calc }], true);
        assert_eq!(a.len(), 2);
        assert_eq!(a[0].windows.len(), 1);
        assert_eq!((a[1].name.as_str(), a[1].icon_of.as_str(), a[1].windows.len()), ("Calc", r"shell:AppsFolder\Calc_8w!App", 2));
    }

    #[test]
    fn only_windows_a_taskbar_shows_count() {
        let app = WinFacts { visible: true, class: "Notepad".into(), title: "x".into(), ..Default::default() };
        assert!(counts(&app));
        assert!(!counts(&WinFacts { cloaked: true, ..app.clone() }), "another desktop");
        assert!(!counts(&WinFacts { tool: true, ..app.clone() }));
        assert!(counts(&WinFacts { tool: true, app_window: true, ..app.clone() }), "it asked for a button");
        assert!(!counts(&WinFacts { app_window: true, taken_off: true, ..app.clone() }), "it asked for none");
        assert!(!counts(&WinFacts { owned: true, ..app.clone() }), "a dialog");
        assert!(!counts(&WinFacts { title: " ".into(), ..app.clone() }));
        for c in ["Shell_TrayWnd", "Progman", "Islera.Dock"] {
            assert!(!counts(&WinFacts { class: c.into(), ..app.clone() }), "{c}");
        }
    }

    #[test]
    fn windows_join_their_pin_and_the_rest_follow_in_order() {
        let pins = vec![
            Pin { name: "Notes".into(), shortcut: r"C:\pins\Notes.lnk".into(), program: r"C:\Apps\Notes.exe".into() },
            Pin { name: "Web".into(), shortcut: r"C:\pins\Web.lnk".into(), program: String::new() },
        ];
        let open = vec![win(1, r"c:\apps\notes.exe"), win(2, r"C:\Tools\Term.exe"), win(3, r"C:\Apps\Notes.exe"), win(4, r"C:\Tools\Term.exe")];
        let a = apps(&pins, &open, true);
        assert_eq!(a.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Notes", "Web", "Term"]);
        assert_eq!(a[0].windows.iter().map(|w| w.id).collect::<Vec<_>>(), [1, 3]);
        assert!(a[1].windows.is_empty() && a[1].pinned);
        assert_eq!(a[2].windows.len(), 2);
        assert!(!a[2].pinned);
        assert_eq!(apps(&pins, &open, false).len(), 2, "pins only");
    }

    #[test]
    fn store_apps_sharing_one_host_each_get_a_button() {
        let open = vec![win(7, r"C:\Windows\System32\ApplicationFrameHost.exe"), win(8, r"C:\Windows\System32\ApplicationFrameHost.exe")];
        assert_eq!(apps(&[], &open, true).len(), 2);
    }

    #[test]
    fn a_click_opens_focuses_puts_away_or_steps_through() {
        let pin = App { shortcut: Some("s.lnk".into()), ..Default::default() };
        assert_eq!(click(&pin, None, &[]), Click::Launch("s.lnk".into()));
        assert_eq!(click(&App::default(), None, &[]), Click::Nothing);
        let one = App { windows: vec![win(1, "a")], ..Default::default() };
        assert_eq!(click(&one, None, &[]), Click::Focus(1));
        assert_eq!(click(&one, Some(1), &[]), Click::Minimize(1));
        let hidden = App { windows: vec![Window { minimized: true, ..win(1, "a") }], ..Default::default() };
        assert_eq!(click(&hidden, Some(1), &[]), Click::Focus(1), "a minimised front window comes back");
        let two = App { windows: vec![win(1, "a"), win(2, "a")], ..Default::default() };
        assert_eq!(click(&two, Some(1), &[]), Click::Focus(2));
        assert_eq!(click(&two, Some(2), &[]), Click::Focus(1));
        assert_eq!(click(&two, None, &[2, 1]), Click::Focus(2), "from elsewhere the one used last");
        assert_eq!(click(&two, None, &[1, 2]), Click::Focus(1));
    }

    #[test]
    fn windows_keep_their_places_however_often_one_goes_to_another() {
        let ids = |w: &[Window]| w.iter().map(|w| w.id).collect::<Vec<_>>();
        let first = steady(&[], vec![win(3, "c"), win(2, "b"), win(1, "a")]);
        assert_eq!(ids(&first), [1, 2, 3], "the hindmost came first");
        let next = steady(&first, vec![win(1, "a"), win(3, "c"), win(2, "b")]);
        assert_eq!(ids(&next), [1, 2, 3]);
        let more = steady(&next, vec![win(9, "d"), win(2, "b"), win(1, "a")]);
        assert_eq!(ids(&more), [1, 2, 9]);
        // So three windows of one app are all reached by clicking.
        let app = App { windows: first, ..Default::default() };
        let mut front = 1;
        let mut seen = vec![front];
        for _ in 0..3 {
            let Click::Focus(id) = click(&app, Some(front), &[]) else { panic!() };
            front = id;
            seen.push(id);
        }
        assert_eq!(seen, [1, 2, 3, 1]);
    }

    #[test]
    fn buttons_grow_near_the_pointer_and_the_row_widens_evenly() {
        let rest = magnified(5, 50.0, None, 0.6);
        assert!(rest.iter().all(|k| *k == 1.0));
        let k = magnified(5, 50.0, Some(125.0), 0.6);
        assert!((k[2] - 1.6).abs() < 1e-4, "the one under it grows most");
        assert!(k[1] < k[2] && k[0] < k[1] && (k[1] - k[3]).abs() < 1e-4);
        let (at, w) = places(&k, 50.0);
        assert!(w > 250.0);
        assert!(at.windows(2).all(|p| p[1] > p[0]));
        assert_eq!(places(&rest, 50.0).1, 250.0);
    }
}
