<div align="center">

<img src="assets/vividex.svg" alt="Vividex Logo" width="84" height="84" />

# Vividex

**A lightweight, hardware-accelerated desktop media player built with Rust and `libmpv`.**

Pure-Rust `egui` interface — custom titlebar, bottombar OSC, track menus, stats overlay, toast notifications, and Settings modal — paired with the playback engine of `libmpv`. No Lua UI scripts required.

[![Latest Release](https://img.shields.io/github/v/release/vish-1109/Vividex?style=flat-square&color=1c69d4)](https://github.com/vish-1109/Vividex/releases/latest)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-e22718?style=flat-square)](LICENSE)
[![Platform: Linux](https://img.shields.io/badge/platform-Linux%20(x86__64)-3c3c3c?style=flat-square)](#requirements)
[![Built with Rust](https://img.shields.io/badge/built%20with-Rust-000000?style=flat-square&logo=rust)](Cargo.toml)

[Features](#features) · [Download](#download) · [Requirements](#requirements) · [Installation](#installation) · [CLI](#command-line-interface) · [Shortcuts](#keyboard-shortcuts)

<br />

<img src="Homepage.png" alt="Vividex Home Screen" width="100%" />

</div>

---

## Features

- **Pure-Rust Native UI** — Flat `#000000` interface with `Noto Sans`, `Noto Sans Bold`, and `JetBrains Mono` typography, fading playback titlebar (`Pin`, `Settings`, `OPEN`, window controls), native `bottombar` OSC, and native `egui` toasts.
- **Performance Presets (`Settings → PERFORMANCE`)**
  - **Auto** *(default)* — Safe hardware decoding (`hwdec=auto-safe`) with automatic CPU fallback, `spline36` scaling, `vd-lavc-threads=0`, `512 MiB` cache, and native surround channels.
  - **Full Performance** — High-precision `ewa_lanczossharp` scaling, `rgba16f` FBO, linear/sigmoid/correct downscaling, dynamic HDR peak detection, and `2 GiB` cache.
  - **Intel Legacy (CPU)** — Software decoding with `bilinear` scaling, `rgb10_a2` FBO, and automatic 4K deblocking skip for older Intel iGPUs without HEVC/AV1 hardware decode.
- **HDR Tone-Mapping & Color Controls** — SDR plays with untouched original colors by default. Press `T` (or open `VIDEO`) to cycle HDR tone-mapping curves (`Off/Auto`, `Mobius`, `Hable`, `Reinhard`, `BT.2446a`, `BT.2390`, `Spline`, `Clip`) and HDR contrast recovery, plus zoom/crop and Brightness/Contrast/Saturation/Gamma sliders.
- **Track Pickers & JamesDSP-Style Crossfeed** — Selectable audio and subtitle track lists in `AUDIO` and `SUBS`, audio delay chips, subtitle delay/size/position/background-box controls, and FFmpeg `lavfi` headphone crossfeed/surround presets (`Off`, `BS2B Weak`, `BS2B Strong`, `Realistic Surround`, `Out of Head`, `Surround 1`, `Surround 2`).
- **Everyday Controls** — Playback speed picker (`0.5×`–`2×`), repeat & A-B loop (`L`), always-on-top pin, screenshots with active tone-mapping (`S` or camera icon → `~/Pictures/Vividex/`), recent files on Home & `MEDIA`, and a `Home` action inside Settings.
- **Online Streaming & Single-Instance IPC** — Stream URLs via `yt-dlp` (`U` or `Ctrl+V`), quality presets, and Unix domain socket forwarding so opening a new file reuses the active window.
- **mpv-Style CLI** — Familiar flags (`--start`, `--speed`, `--volume`, `--sub-file`, `--mpv-opt`, `--check-update`, and more) for terminal workflows.
- **Built-in Self-Updater** — Silently checks GitHub Releases on startup and manually in `Settings → ABOUT`, verifies `SHA256SUMS` over HTTPS, and atomically swaps the installed binary.
- **System Integration** — Screen-sleep inhibition during playback, automatic resume (`watch_later`), and XDG-compliant persistent settings.

---

## Download

Grab the latest pre-built Linux archive from **[GitHub Releases](https://github.com/vish-1109/Vividex/releases/latest)**:

- **`vividex-linux-x86_64.tar.gz`** — pre-built binary, `install.sh`, `uninstall.sh`, desktop entry, and icons
- **`SHA256SUMS`** — SHA-256 checksum for verification

---

## Requirements

### Runtime Dependencies

| Package | Required? | Purpose |
|---|---|---|
| `libmpv` | **Required** | Playback, decoding, audio output, and rendering engine |
| `yt-dlp` | *Optional* | Online video/stream playback (`U`, `Ctrl+V`, or URL arguments) |

```bash
# Debian / Ubuntu / Linux Mint
sudo apt-get install -y libmpv2 yt-dlp

# Arch Linux
sudo pacman -S mpv yt-dlp

# Fedora
sudo dnf install -y mpv-libs yt-dlp
```

> Local files play normally without `yt-dlp`. Install `yt-dlp` whenever you want YouTube, Twitch, or other web stream support.

### Build Dependencies (Only Needed When Building From Source)

```bash
# Debian / Ubuntu / Linux Mint
sudo apt-get install -y libmpv-dev libgl1-mesa-dev libxkbcommon-dev libwayland-dev pkg-config

# Rust toolchain
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

---

## Installation

### From a Release Archive *(Recommended — No Rust Needed)*

Download `vividex-linux-x86_64.tar.gz` from the [latest release](https://github.com/vish-1109/Vividex/releases/latest), unpack it, and run the bundled installer:

```bash
tar -xzf vividex-linux-x86_64.tar.gz
cd vividex-linux-x86_64
./install.sh
```

This installs under `~/.local` with **no `sudo` required**:

- Binary: `~/.local/bin/vividex`
- Desktop entry: `~/.local/share/applications/vividex.desktop`
- Icons: `~/.local/share/icons/hicolor/*/apps/vividex.png` and `scalable/apps/vividex.svg`

> Use `PREFIX=/path/to/dir ./install.sh` to install elsewhere. If `~/.local/bin` is missing from your `PATH` (or another `vividex` shadows it), the installer prints a warning.

### From Source

```bash
git clone https://github.com/vish-1109/Vividex.git
cd Vividex
./install.sh
```

When run inside a source checkout, `./install.sh` automatically compiles with `cargo build --release` before installing.

### Updating & Uninstalling

- **In-app:** Open `Settings → ABOUT` to check for updates and install automatically (verifies `SHA256SUMS` over HTTPS).
- **Manual:** Re-run `./install.sh` from a newer release archive or after `git pull`. Your settings and watch-later state are preserved.
- **Uninstall:** Run `./uninstall.sh` to remove the binary, desktop entry, and icons.

---

## Command-Line Interface

```text
Usage: vividex [options] [file|URL]

General:
  -h, --help                 Show this help and exit
  -V, --version              Print version and exit
      --check-update         Check GitHub Releases for updates and exit
      --mpv-opt=key=value    Pass any raw libmpv option through

Playback:
      --start=<time>         Start at timestamp (SS, MM:SS, or HH:MM:SS)
      --speed=<factor>       Playback speed (e.g. 0.5, 1.25, 2.0)
      --pause / --no-pause   Start paused or playing
      --loop[=inf|no|yes|N]  Loop the opened file
      --no-resume            Do not resume from saved watch-later position

Video & Window:
  -f, --fs, --fullscreen     Start in fullscreen (--no-fs to disable)
      --ontop / --no-ontop   Keep window always on top
      --tone-mapping=<id>    HDR curve (auto, mobius, hable, reinhard, ...)
      --hwdec=<mode>         Hardware decoding (auto-safe, vaapi, no)

Audio & Subtitles:
      --volume=<0..200>      Initial volume percentage
      --mute / --no-mute     Initial mute state
      --aid=<id|no|auto>     Select audio track
      --audio-profile=<id>   Crossfeed preset (pure, bs2b_weak, bs2b_strong, ...)
      --sid=<id|no|auto>     Select subtitle track
      --sub-file=<path>      Load an external subtitle file (--sub=<path>)

Streaming:
      --ytdl-format=<fmt>    Override yt-dlp format selector

Use '--' before a filename that starts with '-'.
```

---

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| **Space** / **Right Click** | Play / Pause |
| **Left** / **Right** | Seek backward / forward 5 seconds |
| **Up** / **Down** | Seek backward / forward 60 seconds |
| **[** / **]** / **Backspace** | Speed down / up / reset |
| **L** | Cycle Repeat / A-B loop |
| **9** / **0** / **Scroll** | Volume down / up (scroll ±1%) |
| **M** | Mute / Unmute |
| **F** / **F11** / **Double Click** | Fullscreen toggle |
| **O** / **U** | Open local file / Open stream URL |
| **Ctrl + V** | Play pasted URL |
| **T** | Cycle Tone-Mapping *(HDR only)* |
| **N** / **C** | Cycle Crossfeed & Surround profiles |
| **B** | Next audio track |
| **J** / **Shift + J** | Next / previous subtitle track |
| **V** | Toggle subtitles |
| **Z** / **X** | Subtitle delay -100ms / +100ms |
| **Shift + Z** / **Shift + X** | Subtitle size - / + |
| **Alt + Up** / **Alt + Down** | Subtitle vertical position |
| **Ctrl + S** | Load external subtitle |
| **I** | Toggle playback stats overlay |
| **E** / **Q** / **R** (`Ctrl+0`) | Zoom in / out / reset |
| **S** | Take screenshot (active tone-mapping) |
| **Esc** | Exit fullscreen / close modal |
| **Ctrl + Q** | Quit Vividex |

---

## Building & Testing

```bash
cargo build --release
cargo test --workspace
```

## Architecture

3-crate Cargo workspace:

- **`crates/vividex-core`** — CLI parser, typed `Command` layer, config & recent-files persistence, media classification, presets/profiles, IPC server/client, sleep inhibition, and GitHub Releases updater.
- **`crates/vividex-mpv`** — Safe wrapper over `libmpv` FFI bindings, OpenGL render context, track-list reader, and playback/OSD defaults.
- **`crates/vividex-app`** — `eframe` / `egui` Glow frontend — titlebar, OSC, track menus, stats overlay, toasts, Settings modal, and app icon branding.

Vividex follows the XDG Base Directory specification:

- Settings: `$XDG_CONFIG_HOME/vividex/settings.conf`
- Resume data: `$XDG_STATE_HOME/vividex/watch_later`
- Recent files: `$XDG_STATE_HOME/vividex/recent.txt`

---

## License

Licensed under the [GNU General Public License v3.0](LICENSE) (`GPL-3.0-or-later`).
