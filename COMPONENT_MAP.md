# Component map

What Islera takes from where. Licences were read from the licence file at
the commit given; all nineteen references are permissive (MIT or Apache-2.0).

## Code in use

Everything below comes from **PixelPerch** (MIT, commit
`381c065de381e8d59f2e541142ecf1f2f8b2ea22`), the strongest
implementation of these parts among the references: native Rust, no framework,
and commented with what its author learned on real PCs.

| PixelPerch file | Here | What was changed |
|---|---|---|
| `src/render/device.rs` | `crates/platform-windows/src/graphics.rs` | Falls back to any GPU and then to software; shared by every window |
| `src/render/island.rs` | `crates/platform-windows/src/graphics.rs` | Only the visual tree's set-up and the host-backdrop blur. Springs, highlight and bars are ours and live elsewhere |
| `src/ui/painter.rs` | `crates/platform-windows/src/paint.rs` | Surface placement, text formats and gradients; draws a `Scene` instead of being called by panels. Layers, pictures and paths are new |
| `src/render/image.rs` | `crates/platform-windows/src/pictures.rs`, `crates/core/src/color.rs` | Decoding, and the accent taken from a picture (other limits) |
| `src/config/accent.rs` | `crates/core/src/color.rs` | `readable_on`, simplified to one contrast rule |
| `src/music/session.rs` | `crates/platform-windows/src/media.rs` | Same service with our types; tells whether a player can seek |
| `src/music/timeline.rs` | `crates/media/src/lib.rs` | Session choice, position and late artwork |
| `src/popups/sources.rs`, `src/controls/audio.rs` | `crates/platform-windows/src/audio.rs` | Volume only; the level meter is new |
| `src/popups/osd.rs`, `src/popups/volume_keys.rs` | `crates/platform-windows/src/osd.rs`, `crates/island/src/model.rs` | Hiding Windows' level sign by class and size, for a moment after a change; the next even percent. The keys are registered with Windows instead of being taken by a keyboard hook; the language flyout is ours |
| `src/taskmgr/sys.rs` | `crates/platform-windows/src/monitor.rs` | CPU, memory, network, GPU load; the thread lives only while somebody looks |
| `src/monitors.rs`, `src/window/foreground.rs` | `crates/platform-windows/src/desktop.rs`, `window.rs` | Fullscreen test and the hooks behind it, shortened |
| `src/render/shoulder.rs` | `crates/platform-windows/src/shoulders.rs` | The blur under a notch's shoulders; upper edge only, placed per picture |
| `src/config/mod.rs` | `crates/core/src/theme.rs` | Colours of the glass theme and of ocean, forest, sunset, rose and violet |
| `src/layout.rs`, `src/ui/tabs.rs`, `src/music/panel.rs`, `src/ui/curves.rs` | `crates/island/src/view.rs`, `crates/renderer/src/path.rs` | Layout, measures and the song's wave, drawn anew with our scenes |
| `src/settings/widgets.rs`, `src/setup/window.rs` | `crates/settings/src/window.rs`, `welcome.rs` | Measures of list, cards and switches; the night sky behind the setup |
| `src/taskmgr/sys.rs`, `src/taskmgr/endtask.rs` | `crates/platform-windows/src/programs.rs` | Snapshot of the processes, asking windows to close before ending by force |
| `src/clipboard/watch.rs` | `crates/platform-windows/src/clipboard.rs` | What is left out of the history |
| `src/search/shell.rs` | `crates/platform-windows/src/finder.rs` | The list of programs |
| `src/window/tray.rs`, `src/autostart.rs` | `crates/platform-windows/src/tray.rs`, `system.rs` | Our own entries and names |
| `src/wallpaper/` | `crates/core/src/wallpapers.rs`, `crates/platform-windows/src/wallpapers.rs`, `net.rs` | Sources, cutting, keeping the user's own, tidying |
| `src/widgets/weather.rs` | `crates/core/src/weather.rs`, `crates/platform-windows/src/online.rs` | Open-Meteo only, asked only for a city the user typed; no location is read |
| `src/music/lyrics.rs` | `crates/core/src/lyrics.rs`, `crates/platform-windows/src/online.rs` | LRCLIB, opt-in; timed lines only |
| `src/shelf/`, `src/clipboard/dragout.rs`, `src/taskbar/drop.rs` | `crates/core/src/shelf.rs`, `crates/platform-windows/src/shelf.rs` | Drop target that always copies, never moves; drag out; shell thumbnails |
| `src/taskbar/jumplist.rs` | `crates/core/src/jumps.rs`, `crates/platform-windows/src/jumps.rs` | Reading Windows' jump lists and opening from them. What needs no Windows is apart and tested everywhere; read on a thread of its own, network drives are left alone; logos of Store tasks are left out. The menu that shows them is ours |
| `src/taskbar/tasks.rs` | `crates/core/src/dock.rs` | Which windows get a button and what a click does; joining windows to pins by program or app id is ours |
| `src/taskbar/winwatch.rs`, `pins.rs`, `explorer.rs`, `watchdog.rs`, `appbar.rs` | `crates/platform-windows/src/taskbar.rs` | Window facts and app ids, Windows' pins, hiding and giving back the taskbar with its marker file, the watchdog, the app bar; polled instead of a shell hook, one dock on the selected edge and monitor. Local ordering, pin overrides, DWM previews and the renderer layout use original Islera code |
| `src/tools/convert.rs`, `media.rs`, `pdf.rs`, `capture.rs` | `crates/core/src/shelf.rs`, `crates/platform-windows/src/tools.rs` | Pictures through WIC, sound and video through Windows' own transcoder, one-page PDF written by hand; documents are left out |
| `src/taskbar/tray/` (`host.rs`, `parse.rs`, `store.rs`, `click.rs`, `mod.rs`) | `crates/core/src/corner.rs`, `crates/platform-windows/src/corner.rs` | The programs' icons next to the clock: the message they come in, the list of them, the clicks sent back, and the window they are sent to, which passes everything on to Windows' own taskbar. What needs no Windows is apart and tested everywhere |

Integration strategy: adapted by hand into our crates, file by file, with the
origin named at the top of each. Nothing is linked, started or downloaded from
PixelPerch.

Liquid Glass: the optics in `crates/renderer/src/lens.rs` (edge factor,
dispersion, Fresnel and glare, with their default values) are adapted from
liquid-glass-studio `src/shaders/fragment-main.glsl` (MIT): from a shader that
runs for every pixel to pictures worked out once for a size, with the thin dark
edge and the fading diffusion of iOS 27 added. How the screen gets there
(`crates/platform-windows/src/liquid.rs`) is our own code. That a plain BitBlt works once the
window is left out of captures was learned from v-notch (Apache-2.0); none of its
code or shaders is used. The ideas for some features come from NotchPixel, whose
code is closed; nothing of it was used.

Written for Islera: the scene list and both of its renderers' structure,
the spring engine, the two-window island, the island's behaviour and its three
types, the code of all six tabs, the edge light, the icons, the other themes,
the settings program and the setup's steps, the languages.

## What was looked at, and what it is kept for

| Reference | Commit | Licence | Built with | Verdict |
|---|---|---|---|---|
| PixelPerch | `381c065de381` | MIT | Rust, Direct2D, Windows compositor | Foundation, see above. Phase 3: `src/taskbar/` (hide and restore, watchdog, work area, jump lists, tray host) |
| DynamicWinNotch | `c8c7b756e62f` | MIT | Rust, software rendering | Phase 4: `launcher.rs` (parallel file search), `shelf.rs`. Its CPU renderer is not needed |
| wisp-island | `07a511650df4` | MIT | Rust, GDI and software | Phase 4: `tasks.rs`, `pages/calendar.rs` |
| liquid-glass-studio | `33a9ae2b2dda` | MIT | TypeScript, GLSL | Liquid Glass's optics, see above |
| v-notch | `30a338db65a0` | Apache-2.0 | C#, WPF, some C++ | Ideas for refraction (`LiquidGlassController.cs`) and the mixer; WPF code doesn't carry over |
| Holm | `4cbd48ff4354` | Apache-2.0 | C# | Phase 4: the local sharing protocol as a design to study |
| qnotch | `7764d77d4a7d` | MIT | C#, WPF | Phase 5: `Modules/` as a model for extensions and agent status |
| Muelle | `8d355a1876ab` | MIT | Rust, native dock; Tauri for settings only | Phase 3, dock: magnification, `muelle-shell` (taskband, jump lists, tracker) |
| wisp-dock | `16035bc82c1e` | MIT | Rust, Direct2D | Phase 3: `taskbar.rs`, `tray_host/`, `dock/dodge.rs`, `dock/thumbnails.rs`. First choice to compare PixelPerch's taskbar with |
| glintbar | `4a04cd0add38` | MIT | Tauri, web view | Its always-on web view is ruled out; `services/shell/watchdog.rs` and the zone layout are worth reading |
| WinRust | `8325e5f06253` | MIT or Apache-2.0 | Rust | Phase 3: `plugins/topbar/`. Anything touching services or replacing Explorer stays out |
| aero-dock | `6b3080aa0c93` | MIT | Tauri, web view | Same limit; `platform/windows/running.rs` as a short example of window tracking |
| Lucent | `9e8d504266a0` | MIT | Tauri, web view | Same limit; `win32/window_previews.rs`, `win32/appbar.rs` |
| RetroBar | `c6e84b05afc5` | Apache-2.0 | C#, WPF | Behaviour to test against: years of edge cases in its notification area |
| ManagedShell | `6c1586d8e931` | Apache-2.0 | C# | Phase 3 reference for AppBar, tasks and tray; to be ported by hand where PixelPerch lacks something |
| cairoshell | `8a589397a20d` | Apache-2.0 | C#, WPF | A whole shell, too broad for this; its taskbar builds on ManagedShell |
| rwaybar | `036805d0a2c3` | MIT | Rust | Linux, Wayland, version 2.0 |
| Zenith | `8803034025ba` | MIT | Rust | Linux, Wayland, version 2.0 |
| zero-dock | `4fe759340e15` | MIT | Rust | Linux, X11, version 2.0 |
| polybar | `f99e0b1c7a5b` | MIT | C++ | Linux, X11, behaviour only |

The verdicts on everything but PixelPerch come from reading structure,
dependencies and selected files, not from running the programs. None of the
references has been benchmarked yet.

## Islera 2.4.0 changes

`crates/core/src/band.rs` (what programs say of their buttons) adapts the message numbers and the rules a progress bar follows from Muelle `crates/muelle-shell/src/taskband.rs` (MIT). That a window with the property `ITaskList_Deleted` gets no button follows PixelPerch `src/taskbar/winwatch.rs` (MIT).

## Islera 2.3.0 changes

The window cards (`crates/island/src/cards.rs`) are original. That live pictures lie behind the composition visuals of a topmost target, so that a card needs a hole for them, was learned from PixelPerch's `src/taskbar/peek.rs` (MIT); no code was taken from it.

## Islera 2.2.0 changes

The menus and their contents are original; the jump list reader and the hiding of Windows' level sign are adapted from PixelPerch, see the table. No new binary assets were imported.

## Islera 2.1.0 changes

The Start menu, the dock's status corner, the glass beads (built on the lens adapted from liquid-glass-studio, see above) and the icon trimming are original. No new upstream code or binary assets were imported.

## Islera 2.0.0 changes

The periodic Hermite path, sampling deadlines, preview matrix, local pin rules and conversion staging tests are original changes. Native features use existing Windows bindings for DWM, the Shell, WIC, WinRT and desktop wallpaper. No new upstream code or binary assets were imported.
