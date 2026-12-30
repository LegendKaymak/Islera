# Islera 2.0

**Your Desktop. Reimagined.** A native Dynamic Island for Windows 11 and Windows 10 22H2, written in Rust.
By Legend Kaymak. [Türkçe](README.tr.md)

![The open island, media](docs/pictures/open-media.png)

> **[Download the newest version](https://github.com/LegendKaymak/Islera/releases/latest)**: take `Islera-2.13.1-portable.zip`, unpack it and start `islera.exe`. Tried on Windows Server 2025 and 2022, which have the desktops of Windows 11 and 10. See [testing notes](TESTING.md).

For Liquid Glass on Windows 10, enable transparency effects in Windows and background blur in Islera, and select Balanced or Smooth. If capture exclusion cannot be verified, the surface stays solid. Other blur themes use solid backgrounds on Windows 10. Active Liquid Glass surfaces may be absent from screen sharing.

| | |
|---|---|
| ![Setup](docs/pictures/welcome-en-1.png) | ![System](docs/pictures/open-system.png) |
| ![Calendar](docs/pictures/open-calendar.png) | ![Widgets](docs/pictures/open-home.png) |

## What it does

- Three types: **Dynamic Island**, a **notch** that hangs from the upper edge, and **Hyper Island**, which comes out only when needed
- Five setup steps cover type, color, appearance, motion and startup preferences
- Shows the time, what plays, and running timers in a small island at the top center of the primary display
- Opens on hover, click or **Ctrl+Alt+H** into thirteen tabs: media, search, AI, calendar, to-dos, notes, widgets, system, timers, clipboard, shelf, wallpapers, controls
- A timer beside a song, or a file being converted, parts from the island as a drop of its own
- If you like, lets a light run around its edge as the song or timer goes on
- Nineteen themes, among them **Liquid Glass** after iOS 27, which bends the desktop behind it, and **M3 Dark** and **M3 Light** after Material 3 Expressive (a scheme grown from your accent, shapes that change, wavy progress lines, thick sliders, switches with a tick), with an accent from the theme, Windows, your wallpaper or the album art
- Turkish and English; settings apply at once
- Four styles of motion: calm, balanced, springy, quick. The cover flies from the small island to the open one, digits roll
- Alerts: Caps Lock, keyboard language, volume, microphone, headset, brightness, battery, USB, internet. Windows' own signs for the volume, the brightness and the language stay away meanwhile (can be turned off)
- Game strip: when a fullscreen game opens, the island becomes a slim strip with FPS, processor, graphics card and memory; after the game it comes back and says how long you played and at how many FPS. Ctrl+Alt+F turns it on and off, and teaches it a game it doesn't know
- Game mode puts the island away; Ctrl+Alt+H or the dock's menu brings it back
- Updates: once a day it looks at this project's releases on GitHub, and a newer version goes in while nobody is at the PC (or only tells you, or never looks)
- AI shortcuts: Claude, ChatGPT, Gemini, Grok, Perplexity and Kimi, and any page you add, with their own logos
- Shelf tab: drop files on the island, drag them out again; convert pictures (PNG, JPG, PDF, BMP, TIFF), sound (MP3, M4A, WAV, FLAC) and video (MP4) with Windows' own tools; screenshots of the whole screen or a region
- Weather and the next three days for a city you type or, if you allow it, for where you are (Open-Meteo)
- Timed song lyrics on the Media tab, opt-in (LRCLIB)
- Ctrl+Alt+M mutes the microphone from any app
- Wallpapers tab: calm, nature, space, city, minimal, anime, Bing's picture of the day and photos, cut to your screen; your own wallpaper is kept and one click away; optionally a new one every day
- No account, no telemetry. It fetches only those logos (from Google's icon service, once, can be switched off) and wallpapers (from Wallhaven, Picsum and Bing, only while you use the tab or Daily is on), the weather (Open-Meteo, only the city you typed or your rough position if you allowed it), lyrics (LRCLIB, only when switched on) and newer versions of itself (GitHub, can be switched off); AI and web search open in your browser

- Dock on the bottom, left or right edge, in the island's theme (opt-in): your Windows pins and open apps, Start and Search, the weather, quick settings (Win+A) and the clock (Win+N) at its end, icons that grow under the pointer and can be dragged to another place; it lies on maximised windows, and its last button puts it away; an app that calls hops
- An app's icon shows how far its download has come and its sign for unread messages, and gets a tick when the work is done
- While Windows' taskbar is hidden, other programs' icons next to the clock stand on the dock
- Every window of an app as a card with a live picture above its dock button; a click goes to it, the cross closes it
- Right-click menus in the same theme: an app's recent files and tasks, run as administrator, close or end it, everything Win+X has on Start, the settings for clock, sound and network, Task Manager
- A Start menu above the dock in the same theme: search, pinned apps, all apps, lock, sleep, restart, shut down
- Quick settings and notifications above the dock in the same theme: Wi-Fi networks, Bluetooth, brightness, sound output, dark mode; what programs have told, and the month

The dock is in beta. It takes the place of the Windows taskbar as soon as it is on, with the programs' icons next to the clock; a switch in setup and Dock settings keeps both. Recovery paths include the Dock menu, normal exit, a watchdog, the next start and `islera.exe --restore-taskbar`. Verify recovery on a test system first. See [architecture](ARCHITECTURE.md).

## Use

For the source archive, build with `cargo build --locked --release -p islera` and run `target/release/islera.exe`. For a packaged release, unpack the ZIP and start `islera.exe`. The exe isn't signed yet, so SmartScreen will ask.
To remove it, turn off "Start with Windows", quit from the tray icon and delete the folder.

`portable.txt` beside the exe keeps the settings in `data` there. Without that file they go to
`%LOCALAPPDATA%\Islera`.

## Build

Rust 1.88 or newer with the MSVC tools, on Windows 10 or 11:

```powershell
cargo test --workspace
cargo build --release          # target\release\islera.exe
packaging\windows\package.ps1  # dist\Islera-<version>-portable.zip
```

The pictures can be drawn on any system:

```sh
cargo run -p hdx-island --example preview -- out /path/to/Inter
cargo run -p hdx-island --example films -- out /path/to/Inter     # what moves, 60 pictures a second
cargo run -p hdx-settings --example settings_preview -- out /path/to/Inter
```

## Licence

[MIT](LICENSE). Parts are adapted from [PixelPerch](https://github.com/Rover1218/PixelPerch) (MIT):
[COMPONENT_MAP.md](COMPONENT_MAP.md), [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

<!-- next -->
## Changes in 2.0

- A progress wave travels one wavelength every 1.4 seconds and meets its track horizontally.
- Media and timer progress use a shallow curve. Static values use rounded bars. The loading shape loops without a size jump.
- New profiles use 36-unit icons, 6-unit spacing and a 46-unit dock. Existing sizes stay unchanged.
- The dock replaces the Windows taskbar while it is on (since 2.0.1), tray included. A switch keeps both. Verify recovery on Windows before enabling this on a daily-use machine.
- Conversion selects a WIC pixel format, stages media with its real extension and reports native errors. Windows codecs are required.
- The wallpaper worker retains six recent files, skips re-encoding matching JPEGs and logs time to confirmation. The 300 ms goal remains unverified.
- The island stays at the top center of the primary monitor, even with old profiles. Dragging files and sliders still works.
- The shelf scrolls independently of volume, preserves file extensions and clips hit regions. Notes adapt to width.
- Drag to reorder, right-click to pin, launch, close or restore the taskbar, and hover for live cards of its windows. One dock can follow the cursor or stay on the primary display, at the bottom, left or right. Optional auto-hide keeps a narrow activation strip. Badges count windows.
- Glass sampling slows down on a still desktop. Shelf thumbnails load on demand. Closing dock apps releases unused images. Shared settings exclude local launch paths and taskbar consent.
