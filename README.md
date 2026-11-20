# Vividex

A lightweight, hardware-accelerated desktop media player built with Rust and libmpv.

Vividex combines a minimal, responsive dark UI written in `egui` with the playback engine of `libmpv`. Engineered for high efficiency, low memory footprint, and smooth 4K 60fps playback even on older hardware (such as 4th-generation Intel Haswell integrated graphics).

---

## Key Features

- **High-Throughput Playback Engine**: OpenGL rendering with asynchronous PBO texture transfers, zero-copy direct rendering (`vd-lavc-dr`), and dynamic loop-filter adaptation that delivers smooth real-time 4K 60fps playback without sacrificing 1080p SDR deblocking quality.
- **Single-Instance IPC**: Opening media files from the terminal or file manager forwards playback instantly to the active player window via Unix domain sockets in under 1ms, preventing duplicate sessions.
- **Color Fidelity & HDR Tone-Mapping**: SDR content plays with 100% untouched native colors by default. For HDR10 and Dolby Vision content, press `T` to cycle through tone-mapping algorithms (Mobius, Hable, Reinhard, BT.2446a, and Auto/Off).
- **Cinema Audio Profiles**: Cycle through calibrated audio processing modes with `N` or `C`:
  - **Pure**: Bit-accurate, unmodified sound.
  - **Dialogue Boost**: Bandpass-filtered vocal clarity for action mixes.
  - **Dynamic Normalizer**: Real-time compression for late-night listening.
  - **JBL Cinema Impact**: Expanded spatial stereo stage with Bauer crossfeed for headphones.
- **Context-Aware Subtitles**: Fuzzy subtitle autoloading (`sub-auto=fuzzy`), drag-and-drop subtitle loading during playback, on-the-fly timing adjustments (`Z` / `X`), scaling, and secondary subtitle track support.
- **Online Stream Playback**: Native `yt-dlp` integration with an in-app URL prompt (`U`) and stream resolution selector.
- **Resume Playback**: Automatically persists position, volume, and track preferences across restarts following the XDG State specification.

---

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| **Space** / **Left Click** | Play / Pause |
| **Left** / **Right** | Seek backward / forward 5 seconds |
| **Up** / **Down** | Volume up / down |
| **F** / **F11** | Fullscreen toggle |
| **T** | Cycle Tone-Mapping (`Auto/Off` -> `Mobius` -> `Hable` -> `Reinhard` -> `BT.2446a`) |
| **N** / **C** | Cycle Cinema Audio Profiles (`Pure` -> `Dialogue Boost` -> `Normalizer` -> `Cinema Impact`) |
| **Shift + N** | Open Audio Profile selector menu |
| **Z** / **X** | Subtitle delay (-100ms / +100ms) |
| **Shift + Z** / **Shift + X** | Subtitle font size (- / +) |
| **Ctrl + S** | Open external subtitle file |
| **U** | Open online streaming URL prompt |
| **Q** / **E** | Video zoom and crop toggle |
| **M** / **Right Click** | Open contextual control menu |
| **Ctrl + Q** / **Esc** | Quit Vividex |

---

## Installation

### Prerequisites (Debian / Ubuntu / Linux Mint)

```bash
sudo apt-get install -y libmpv-dev libgl1-mesa-dev libx11-dev pkg-config
```

Ensure a modern Rust toolchain is installed (1.75+):

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

### Install to User Space

Run the included installer to build the release binary and register system desktop entries and icons (no `sudo` required):

```bash
./install.sh
```

This installs:
- Binary: `~/.local/bin/vividex`
- Desktop entry: `~/.local/share/applications/vividex.desktop`
- Icons: `~/.local/share/icons/hicolor/*/apps/vividex.png`

---

## Building from Source

To compile the release binary manually:

```bash
cargo build --release
```

Run tests:

```bash
cargo test
```

Launch with a file:

```bash
./target/release/vividex /path/to/video.mp4
```

---

## Architecture

- **UI Layer**: Immediate-mode GUI built with [egui](https://github.com/emilk/egui) and [eframe](https://github.com/emilk/egui/tree/master/crates/eframe) using OpenGL glow.
- **Playback Core**: Direct FFI bindings to `libmpv` with lock-free atomic repaint signaling.
- **IPC Subsystem**: Unix domain socket forwarding layer (`src/ipc.rs`) for single-instance lifecycle management.
- **Scripting & Controls**: Custom embedded Lua module (`scripts/vividex_menu.lua`) for OSD menus, HDR metadata inspection, and dynamic decoder adaptation.
- **Standards Compliance**: Follows the XDG Base Directory specification for configurations (`$XDG_CONFIG_HOME/vividex`) and watch-later state (`$XDG_STATE_HOME/vividex`).

---

## License

MIT License. See project source for details.
