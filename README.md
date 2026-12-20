# Vividex

A lightweight, hardware-accelerated desktop media player built with Rust and `libmpv`.

Vividex pairs a pure-Rust `egui` interface — custom titlebar, bottombar OSC, menus, stats overlay, toast notifications, and Settings modal — with the playback engine of `libmpv`. No Lua UI scripts required.

---

## Key Features

- **Pure-Rust Native UI**: Custom `#000000` flat interface with `Noto Sans`, `Noto Sans Bold`, and `JetBrains Mono` typography, fading playback titlebar (`Pin`, `Settings`, `OPEN`, window controls), native `bottombar` OSC, and native `egui` toasts.
- **Performance Presets (`Settings -> PERFORMANCE`)**:
  - **Auto** *(default)*: Safe hardware decoding (`hwdec=auto-safe`) with automatic CPU fallback, `spline36` scaling, `vd-lavc-threads=0`, `512 MiB` cache, and native surround channels (`auto-safe`).
  - **Full Performance**: High-precision `ewa_lanczossharp` scaling, `rgba16f` FBO, linear/sigmoid/correct downscaling, dynamic HDR peak detection, and `2 GiB` cache.
  - **Intel Legacy (CPU)**: Software decoding with `bilinear` scaling, `rgb10_a2` FBO, and automatic 4K deblocking skip for older Intel iGPUs without HEVC/AV1 hardware decode.
- **HDR Tone-Mapping & Color Controls**: SDR plays with untouched original colors by default. Press `T` (or use `VIDEO`) to cycle tone-mapping curves (`Off/Auto`, `Mobius`, `Hable`, `Reinhard`, `BT.2446a`, `BT.2390`, `Spline`, `Clip`), plus HDR contrast recovery, aspect ratio override, zoom/crop, and Brightness/Contrast/Saturation/Gamma sliders.
- **Track Pickers & JamesDSP-Style Crossfeed**: Direct selectable audio and subtitle track lists in `AUDIO` and `SUBS`, subtitle delay/size/position/background-box controls, audio delay chips, and FFmpeg `lavfi` crossfeed/surround presets (`Off`, `BS2B Weak`, `BS2B Strong`, `Realistic Surround`, `Out of Head`, `Surround 1`, `Surround 2`).
- **Everyday Controls**: Playback speed picker (`0.5x`–`2x`), repeat & A-B loop (`L`), always-on-top pin, screenshots with active tone-mapping (`S` or camera icon -> `~/Pictures/Vividex/`), recent files box on Home & `MEDIA`, and a `Home` action inside Settings.
- **Online Streams & Single-Instance IPC**: Native `yt-dlp` streaming (`U` or `Ctrl+V`), quality presets, and Unix domain socket forwarding so opening a new file reuses the active window.
- **Native Stats Overlay (`I`)**: Clean flat panel displaying file, cache, display/VO, dropped frames, video codec/colorimetry, and audio details.
- **System Integration**: Screen-sleep inhibition during playback, resume playback (`watch_later`), and persistent settings (`~/.config/vividex/settings.conf`).
- **Built-in Self-Updater**: Checks GitHub Releases silently on startup and manually in `Settings -> ABOUT`, verifies SHA-256 checksums over HTTPS, and atomically swaps the installed binary.

---

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| **Space** / **Right Click** | Play / Pause |
| **Left** / **Right** | Seek backward / forward 5 seconds |
| **Up** / **Down** | Seek backward / forward 60 seconds |
| **[** / **]** / **Backspace** | Speed down / up / reset |
| **L** | Cycle Repeat / A-B loop |
| **9** / **0** / **Scroll** | Volume down / up (scroll +-1%) |
| **M** | Mute / Unmute |
| **F** / **F11** / **Double Click** | Fullscreen toggle |
| **O** / **U** | Open local file / Open stream URL |
| **Ctrl + V** | Play pasted URL |
| **T** | Cycle Tone-Mapping |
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

## Installation

### From a Release Archive (Recommended — No Rust Needed)

Download `vividex-linux-x86_64.tar.gz` from the [Releases](https://github.com/vish-1109/Vividex/releases) page, then unpack and run the bundled installer:

```bash
tar -xzf vividex-linux-x86_64.tar.gz
cd vividex-linux-x86_64
./install.sh
```

This installs the binary, desktop entry, and icons under `~/.local` (no `sudo` required). Override the target prefix with `PREFIX=/path ./install.sh`.

### From Source

Prerequisites (Debian / Ubuntu / Linux Mint):

```bash
sudo apt-get install -y libmpv-dev libgl1-mesa-dev libxkbcommon-dev libwayland-dev pkg-config
```

Install a current Rust toolchain:

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Clone and run the installer (builds the release binary automatically):

```bash
./install.sh
```

This installs:
- Binary: `~/.local/bin/vividex`
- Desktop entry: `~/.local/share/applications/vividex.desktop`
- Icons: `~/.local/share/icons/hicolor/*/apps/vividex.png` and `scalable/apps/vividex.svg`

To remove Vividex:

```bash
./uninstall.sh
```

---

## Building & Testing

```bash
cargo build --release
cargo test --workspace
```

Launch with a file or URL:

```bash
./target/release/vividex /path/to/video.mkv
```

---

## Architecture

3-crate Cargo workspace:

- **`crates/vividex-core`**: Typed `Command` layer, config/recent-files persistence, media classification, presets/profiles, IPC server/client, sleep inhibition, and GitHub Releases updater.
- **`crates/vividex-mpv`**: Safe wrapper over `libmpv` FFI bindings, OpenGL render context, track-list reader, and playback/OSD defaults.
- **`crates/vividex-app`**: `eframe` / `egui` Glow frontend — titlebar, OSC, track menus, stats overlay, toasts, Settings modal, and app icon branding.

Vividex follows the XDG Base Directory specification for settings (`$XDG_CONFIG_HOME/vividex/settings.conf`), resume data (`$XDG_STATE_HOME/vividex/watch_later`), and recent files (`$XDG_STATE_HOME/vividex/recent.txt`).

---

## License

Licensed under the [GNU General Public License v3.0](LICENSE) (`GPL-3.0-or-later`).
