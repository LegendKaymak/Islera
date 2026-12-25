//! Whether what fills the screen is a game, and how long it was played.

/// Programs that fill the screen and are no games, wherever they lie.
const NO_GAMES: [&str; 34] = [
    "chrome",
    "msedge",
    "firefox",
    "opera",
    "brave",
    "vivaldi",
    "arc",
    "vlc",
    "mpv",
    "mpc-hc64",
    "mpc-be64",
    "potplayermini64",
    "wmplayer",
    "microsoft.media.player",
    "video.ui",
    "netflix",
    "powerpnt",
    "spotify",
    "explorer",
    "mstsc",
    "obs64",
    "blender",
    "wallpaper32",
    "wallpaper64",
    "robloxstudiobeta",
    "steam",
    "steamwebhelper",
    "epicgameslauncher",
    "discord",
    "devenv",
    "code",
    "photoshop",
    "zoom",
    "ms-teams",
];

/// Folders games are installed in.
const HOMES: [&str; 13] = [
    "\\steamapps\\common\\",
    "\\epic games\\",
    "\\riot games\\",
    "\\xboxgames\\",
    "\\gog galaxy\\games\\",
    "\\gog games\\",
    "\\ubisoft game launcher\\games\\",
    "\\ea games\\",
    "\\origin games\\",
    "\\rockstar games\\",
    "\\roblox\\",
    "\\games\\",
    "\\oyunlar\\",
];

/// Games whose guard is strict about whatever else looks at the screen: their
/// pictures aren't counted.
const GUARDED: [&str; 1] = ["\\riot games\\"];

pub fn is_guarded(program: &str) -> bool {
    let path = program.to_lowercase();
    GUARDED.iter().any(|g| path.contains(g))
}

/// Windows as game engines name them.
const ENGINES: [&str; 13] = [
    "unrealwindow",
    "unitywndclass",
    "glfw30",
    "lwjgl",
    "sdl_app",
    "valve001",
    "cryengine",
    "yygamemakeryy",
    "respawn001",
    "grcwindow",
    "riotwindowclass",
    "sdl_window_class",
    "windowsclient",
];

/// What is known of the window that fills the screen.
#[derive(Clone, Copy, Debug, Default)]
pub struct Filling<'a> {
    /// Its program; `None` where it can't be asked, as some games' guards see
    /// to.
    pub program: Option<&'a str>,
    pub class: &'a str,
    /// It has the screen for itself, or Windows has listed it as a game.
    pub listed: bool,
}

/// The file's own name, small and without ".exe".
pub fn name_of(program: &str) -> String {
    let file = program.rsplit('\\').next().unwrap_or(program).to_lowercase();
    file.strip_suffix(".exe").map_or(file.clone(), str::to_owned)
}

/// Something has to speak for it: a presentation or a drawing program that
/// fills the screen is none. `own` are those the user has named.
pub fn is_game(f: Filling, own: &[String]) -> bool {
    let Some(program) = f.program else { return true };
    let name = name_of(program);
    if own.contains(&name) {
        return true;
    }
    if NO_GAMES.contains(&name.as_str()) {
        return false;
    }
    let path = program.to_lowercase();
    f.listed || HOMES.iter().any(|h| path.contains(h)) || ENGINES.contains(&f.class.to_lowercase().as_str())
}

/// One game, from its first picture until its program ends.
#[derive(Clone, Debug, PartialEq)]
pub struct Played {
    /// Its process, 0 where that is not known.
    pub pid: u32,
    /// Milliseconds in front, without the time since `from`.
    ms: u64,
    from: Option<u64>,
    sum: f64,
    n: u32,
}

impl Played {
    /// Shorter than this it isn't worth a word.
    const WORTH: u64 = 3 * 60_000;

    pub fn new(pid: u32, now: u64) -> Self {
        Self { pid, ms: 0, from: Some(now), sum: 0.0, n: 0 }
    }

    pub fn goes_on(&mut self, now: u64) {
        self.from.get_or_insert(now);
    }

    pub fn rests(&mut self, now: u64) {
        self.ms += self.from.take().map_or(0, |f| now.saturating_sub(f));
    }

    /// The pictures of the last second. Next to none is a screen that waits.
    pub fn count(&mut self, fps: f32) {
        if fps >= 5.0 {
            self.sum += f64::from(fps);
            self.n += 1;
        }
    }

    /// Minutes, and pictures a second on average.
    pub fn told(&self) -> Option<(u32, Option<u32>)> {
        (self.ms >= Self::WORTH).then(|| ((self.ms / 60_000) as u32, (self.n >= 30).then(|| (self.sum / f64::from(self.n)).round() as u32)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(program: &str) -> Filling<'_> {
        Filling { program: Some(program), ..Default::default() }
    }

    #[test]
    fn games_are_known_by_where_they_lie_what_they_run_on_or_windows_own_list() {
        let is = |f| is_game(f, &[]);
        assert!(is(at(r"D:\SteamLibrary\steamapps\common\Hades\Hades.exe")));
        assert!(is(at(r"C:\Users\a\AppData\Local\Roblox\Versions\version-1\RobloxPlayerBeta.exe")));
        assert!(is(Filling { class: "UnityWndClass", ..at(r"C:\x\Deneme.exe") }));
        assert!(is(Filling { class: "GLFW30", ..at(r"C:\Program Files\Java\bin\javaw.exe") }));
        assert!(is(Filling { listed: true, ..at(r"C:\x\y.exe") }));
        assert!(is(Filling::default()), "its guard lets nobody ask");
    }

    #[test]
    fn a_strict_guard_is_known_by_its_folder() {
        assert!(is_guarded(r"C:\Riot Games\VALORANT\live\ShooterGame\Binaries\Win64\VALORANT-Win64-Shipping.exe"));
        assert!(!is_guarded(r"D:\SteamLibrary\steamapps\common\Hades\Hades.exe"));
    }

    #[test]
    fn what_only_fills_the_screen_is_none() {
        let is = |f| is_game(f, &[]);
        assert!(!is(at(r"C:\Program Files\Google\Chrome\Application\chrome.exe")));
        assert!(!is(Filling { listed: true, ..at("VLC.EXE") }));
        assert!(!is(at(r"C:\Program Files\Microsoft Office\root\Office16\POWERPNT.EXE")));
        assert!(!is(at(r"C:\Program Files\Draw\draw.exe")), "nothing speaks for it");
        assert!(!is(at(r"D:\SteamLibrary\steamapps\common\Blender\blender.exe")));
        assert!(!is(at(r"C:\Users\a\AppData\Local\Roblox\Versions\version-1\RobloxStudioBeta.exe")));
        // Unless the user says so.
        assert!(is_game(at(r"C:\Program Files\Draw\draw.exe"), &["draw".into()]));
    }

    #[test]
    fn only_the_time_in_front_counts() {
        let mut p = Played::new(7, 1_000);
        for _ in 0..60 {
            p.count(120.0);
        }
        p.count(1.0);
        p.rests(121_000);
        assert_eq!(p.told(), None, "two minutes");
        // Half an hour in another window.
        p.goes_on(1_921_000);
        p.goes_on(1_930_000);
        p.rests(5_521_000);
        p.rests(9_000_000);
        assert_eq!(p.told(), Some((62, Some(120))));
        let mut q = Played::new(0, 0);
        q.rests(200_000);
        assert_eq!(q.told(), Some((3, None)));
    }
}
