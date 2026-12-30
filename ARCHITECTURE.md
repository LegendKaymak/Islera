# Architecture

One main UI thread and an optional watchdog process. No web view. Rust throughout.

```text
            facts                 Scene                 pixels
platform ─────────► Model ─► island ─────► renderer ─────────► screen
windows  ◄───────── Effect ◄─┘     (a list of shapes and words)
```

## The idea that carries the rest

Components don't draw. They describe themselves as a `Scene`, a plain list of
shapes and words. That buys three things:

- **Equal scenes skip drawing.** The next timer, input, animation or glass sample determines when the UI thread wakes. The dock scans windows in the background while the display is awake. Behind glass the screen is looked at by a thread of its own, every 350 ms while somebody uses the PC and every 1.5 s when nobody does, and never for more than a twelfth of the time.
- **Looks can be tested anywhere.** The same scene is drawn by Direct2D on
  Windows and by a small software renderer into PNG files, which is how the
  layouts here were checked.
- **A second platform is a second crate.** Only `platform-windows` knows
  Windows, and it is the only crate with `unsafe` code. All others forbid it
  or have no use for it.

## Crates

| Crate | What it holds |
|---|---|
| `core` | Geometry, colours, themes, settings file, languages, dates, timers |
| `animation` | Springs, solved exactly, so frame rate never changes the motion; `Eases` hands them out by key to whoever draws |
| `renderer` | `Scene`, icons, paths, the edge light; `preview` draws to PNG |
| `media` | What plays and which player to follow (no Windows in it) |
| `system-monitor` | Rates and history from raw counters |
| `island` | Behaviour and looks of the island, its thirteen tabs |
| `settings` | Every setting as a row of data, and the window's contents |
| `platform-windows` | Windows 10 and 11: windows, compositor, Direct2D, media, audio, counters, tray |
| `app` | Puts them together; the exe |
| `demo` | The same island and settings in a web page, with sample data (`crates/demo/build.sh`) |

Crates of the plan that don't exist yet, because there is nothing to put in
them: `taskbar`, `dock`, `launcher`, `system-tray`, `window-manager` (phase 3
and 4), `widgets`, `notifications`, `clipboard`, `productivity` (phase 4), `ai`,
`plugins` (phase 5), `platform-linux-*` (2.0).

## One thread

`app.rs` loops over: Windows' messages, news from services, the clock, the
picture. It then sleeps until a message arrives or `Island::wake_in` is over.

- **The window procedure only takes notes** (`window.rs`). They are handled
  after Windows' call has returned. Menus, dialogs and COM calls pump messages
  of their own, and this way none of our code is ever entered twice.
- **Services** (media, counters, wallpaper) work on other threads and send
  `News`. The counters' thread exists only while the Widgets or System tab is
  open.
- **Frames** are timed with a high-resolution timer at 30, 60 or 120 per
  second, only while a spring moves.

## Two windows make an island

The one that is *seen* has the size of the largest state, never moves while the
island grows, and lets clicks through. The one that is *felt* is all but
invisible (opacity 1 of 255), has exactly the body's size and takes the
pointer. Growing never flickers, and a click beside the island reaches what
lies there.

## Glass

While a drop parts from the closed island, `Shape::drop` (`crates/renderer/src/drop.rs`) describes both as one outline made of arcs, and how deep any point lies inside it. The scene's fill, edge and shadow, the lens's maps and the compositor's clip all come from that one description; `Island::part` moves it.

The compositor's host-backdrop brush is reserved for Windows 11 with
transparency enabled. On Windows 10, `desktop_theme` makes both stops of a
blur theme opaque. Transparent is a separate, explicit theme. The Dock raises
the minimum opacity and edge contrast only for its own body.

Liquid Glass reads the screen independently on build 19041 and above. The
app checks Windows transparency, the blur preference, power and fullscreen
conditions. It reads back WDA_EXCLUDEFROMCAPTURE for each visible surface
before sampling, including surfaces created later. A failure resets all
surfaces to WDA_NONE and selects opaque paint. A transient desktop read
failure uses a clipped solid fill and retries through normal sampling.
The settings window does not sample the desktop.

The icon worker resolves packaged targets by family and application ID using
the installed Appx manifest, then ranks PNG variants of that exact logo.
Unplated assets take precedence. WIC decodes and trims before the existing
size-specific cache. Ordinary shortcuts and missing assets retain the shell
path. No package images are bundled with Islera.

## Memory

Most of what a small program with a graphics device holds is its driver's: some 60 MB that are filled once. Three things
keep the rest down.

- `crates/platform-windows/src/icons.rs`: the shell is asked for icons by a second process (`islera.exe --pictures`,
  one line in, one line out) that ends when it is done; the icons themselves lie in `icons` beside the settings.
- `graphics.rs` creates the device without the driver's own helper threads.
- Eight seconds after the last thing was closed `system::let_go_of_memory` lets Windows have the pages nobody touches.
  Those that are needed, 10 MB or so, come back by themselves.

`cargo run -p hdx-platform-windows --example measure` makes each part in a process of its own and writes what it takes.

## Games

`crates/core/src/game.rs` says whether what fills the screen is a game; `desktop::game_in_front` asks Windows for what it
needs. Something has to speak for it: Windows' own list of games, the folder it lies in, the class of its window, a
screen of its own, or the user (Ctrl+Alt+F). A presentation or a film is none. `Played` adds up the time in front and
the pictures a second until the game's process has ended.

## Newer versions

`crates/core/src/update.rs` reads GitHub's description of the newest release; one without a SHA-256, or whose file lies
anywhere but on this project's release page, is none. `crates/platform-windows/src/update.rs` fetches the file, compares
size and checksum, and puts it beside the program as `islera.new.exe`.

1. While nobody touches the PC for five minutes and nothing plays, runs or is open, the running exe is renamed to
   `islera.old.exe` and the new one takes its name. The same happens as Islera quits.
2. The new one starts with `--after <pid>` and asks that process to make room, as any other version does.
3. If it hasn't asked within 30 seconds, both files get their old names back and that version isn't tried again.
4. A minute after a good start the old file is deleted.

The checksum comes from the same place as the file: it finds a broken download, not a stolen account.

## When things go wrong

- The settings file is written whole or not at all, with a backup. A broken one
  is put aside as `config.json.bad`.
- A lost graphics device is made anew, up to five times in a row.
- `islera.log` notes the Windows build, start-up time, errors and, now and then, what was used since the last note:
  memory, graphics memory, processor time and how often each window was drawn. No titles or names.

## The taskbar

The dock (`crates/core/src/dock.rs` for the rules, `crates/island/src/dock.rs`
for the pictures, `crates/platform-windows/src/taskbar.rs` for Windows,
`crates/app/src/dock.rs` putting them together) keeps no part of the screen for itself: windows go down
to the screen's foot, and the dock lies on them in the shape it always has. With
the taskbar showing, it stands above that. Once the taskbar is away, a bar one
pixel high comes and goes if Windows still keeps the taskbar's strip free.

`crates/platform-windows/src/winkey.rs` gives the dock the keys that would open
Windows' own Start, search and panels. It is a low-level keyboard hook on a
thread of its own; it keeps nothing of what is typed, and is taken out while a
game or anything else has the whole screen. A program that runs as administrator
hides its keys from it: with one in front the keys do what Windows does.

The dock takes the taskbar's place while it is on, unless its switch says to
keep both. Hiding it goes in this order:

1. The taskbar's auto-hide setting is written to `taskbar-hidden.txt` in the
   data folder before anything changes (an existing file is kept, so the
   original setting is never overwritten).
2. A watchdog, `islera.exe --watchdog <pid>`, starts and waits for Islera to
   end; if the file is still there, it gives the taskbar back (not while
   Windows shuts down, when the next start does it).
3. Only then: auto-hide on, the taskbar's windows hidden, and a hook that hides
   them again when Explorer shows them.

Recovery is requested when the switch or the dock goes off, on quitting,
through the watchdog, at every start when the file is found, and with
`islera.exe --restore-taskbar`. No DLL is patched, Explorer keeps running and
no administrator rights are asked for. Adapted from PixelPerch
`src/taskbar/explorer.rs`, `watchdog.rs`, `appbar.rs`, `winwatch.rs`, `pins.rs`
and `tasks.rs` (MIT).

The watchdog acknowledges an open parent handle before hiding starts. A failed guard, manual restore or crash cancels the request. Recovery keeps its marker if Explorer is unavailable. A new Explorer process requires a fresh hook. The dock's end shows the connection, the volume, the battery and the clock from the island's model, and opens Windows' own panels with their keys.

While Windows' taskbar is away, `platform-windows/src/corner.rs` holds a window of the class programs look for (`Shell_TrayWnd`), never shown, on a thread of its own and before Explorer's. It reads the icons programs hand in and passes every message on, so Explorer's taskbar knows the same; when Islera ends, nothing is missing there. Icons that only Explorer was told of are asked for again with `TaskbarCreated`, which is why our own broadcast is told apart from a restart of Explorer by its window. Adapted from PixelPerch `src/taskbar/tray/` (MIT).

What programs say through `ITaskbarList3` goes to the window named by the property `TaskbandHWND`: a child of ours writes down progress and overlay icons (`core/src/band.rs`) and passes on what Explorer can read. Messages that hand memory to the window's process are not passed on, so a program that starts while Islera runs has no buttons under its picture on Windows' taskbar until it starts again. Adapted from Muelle `crates/muelle-shell/src/taskband.rs` (MIT).

`RegisterShellHookWindow` tells the dock of windows that come, go and flash. The last is kept as `DockModel::calls` until the window is in front.

A second copy of the program looks for the first (`system::only_one`). One from another file is another version: it is ended with `WM_ENDSESSION`, as at the end of a session, and has twelve seconds to give everything back.

The right button's menus (`crates/island/src/menu.rs`, `crates/app/src/menu.rs`) are a pair of windows too. What a menu holds is put together without Windows and tested so; a choice comes out as a `Do`. An app's own list is read by `platform-windows/src/jumps.rs` on a thread of its own and grows in at the top, so that the rows under the pointer stay. Our windows don't take the keyboard when clicked, so a click on any of them closes an open menu.

The volume keys are registered with `RegisterHotKey` only while the island can show the volume (`App::share_volume_keys`). `platform-windows/src/osd.rs` hides Windows' own sign for changes made elsewhere.

The Start menu (`crates/island/src/start.rs`, `crates/app/src/start.rs`) is a third pair of windows, made hidden once the list of programs has been read. It takes the keyboard while it is open and closes when it loses it. Programs are started by `finder::open` on a thread of its own, never on the one that draws.

A scene on liquid glass is drawn in three steps: the pane (`pane` commands), the light on its rim, then what lies on it. Buttons of glass are `lens::Bead`s: they add their own bend, clearness and light to the body's maps, so one pass of the effects draws all of it.

The dock lays out a row in logical units, then maps rectangles to bottom, left or right without rotating glyphs. Each place in the row has a key of its own; `Dock::follow` compares the row with the last one, so that what is new comes, what is missing leaves as a `Gone` in its place, and what changed places is pushed off and springs back (`Eases::push`). One app bar follows the primary or pointer display. A three-pixel trigger is reserved in auto-hide mode. A hovered group requests one live DWM thumbnail after 380 ms. Protected or unavailable windows may have no preview. Local pins and order are stored in the profile, with no writes to Explorer. Badges count open windows.

The island always uses top center on the primary display. Legacy position keys have no effect. Shelf paths load at startup, thumbnails on first use. The dock releases stale icon IDs and ignores late images. Settings transfer excludes local pin paths, order and taskbar consent. Wallpaper changes run on a worker. The last twelve prepared files are kept in addition to protected desktop images. Conversion publishes only a completed, nonempty temporary file through a non-replacing move.
