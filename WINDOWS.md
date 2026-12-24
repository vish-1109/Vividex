# Vividex on Windows — Handoff Guide

This branch (`vividex-windows`) holds the initial cross-platform scaffolding so Vividex can be built, tested, and polished on Windows **without touching `main` (Linux)**.

When Windows works end-to-end, open a **Pull Request** from `vividex-windows` into `main`.

---

## What Is Already Cross-Platform

All core logic, UI, and playback already compile cross-platform via `#[cfg(...)]`:

- **`crates/vividex-core/src/config.rs`** — Uses `%APPDATA%\Vividex\settings.conf` and `%LOCALAPPDATA%\Vividex\recent.txt` on Windows (XDG paths on Linux).
- **`crates/vividex-core/src/ipc.rs`** — Unix sockets gated behind `#[cfg(unix)]`; clean no-op stub on Windows.
- **`crates/vividex-core/src/inhibit.rs`** — D-Bus inhibitor gated behind `#[cfg(unix)]`; clean no-op stub on Windows.
- **`crates/vividex-core/src/updater.rs`** — Cleanly reports that in-app updates aren't implemented on Windows yet instead of calling `curl`/`sha256sum`/`tar`.
- **`crates/vividex-mpv/src/render.rs`** — EGL/GLX resolver on Unix; WGL resolver (`wglGetProcAddress` + `opengl32.dll`) on Windows.
- **`crates/vividex-mpv/src/client.rs`** — Uses `%LOCALAPPDATA%\Vividex\watch_later` and `\\.\pipe\vividex_mpv_<pid>` on Windows.
- **`crates/vividex-mpv/build.rs`** — Supports `MPV_LIB_DIR` env var for Windows `libmpv` dev packages.
- **`crates/vividex-app/src/ui/app.rs`** — Uses `USERPROFILE` for screenshots (`%USERPROFILE%\Pictures\Vividex`) and `cmd /C start "" <url>` for external links.
- **`crates/vividex-app/src/ui/settings.rs`** — Uses `%LOCALAPPDATA%\Vividex\watch_later` on Windows.

---

## First-Time Build on Windows

1. Install Rust (MSVC toolchain via [rustup.rs](https://rustup.rs/)).
2. Download a Windows `libmpv` dev archive (e.g. from `shinchiro/mpv-winbuild-cmake` — `mpv-dev-x86_64-*.7z`) and extract it, e.g. to `C:\deps\mpv-dev`.
   - You need `mpv.lib` (or `libmpv.dll.a` matching your toolchain) and `libmpv-2.dll`.
3. Build with `MPV_LIB_DIR`:
   ```powershell
   $env:MPV_LIB_DIR="C:\deps\mpv-dev"
   cargo build --release --workspace
   ```
4. Copy `libmpv-2.dll` next to `target\release\vividex.exe` (or put it on `PATH`), then run:
   ```powershell
   .\target\release\vividex.exe
   ```

*(Tip: `mpv-dev` sometimes names the import lib `libmpv.dll.a` for MinGW/GNU or includes a `.def` file to generate `mpv.lib` for MSVC with `lib /def:mpv.def /out:mpv.lib /machine:x64`.)*

---

## Remaining Windows Tasks (In Priority Order)

1. **Verify first boot & playback** — Confirm Glow/WGL renders video smoothly with `libmpv-2.dll` (`hwdec=auto-safe` should pick D3D11VA/DXVA2 automatically).
2. **Sleep inhibition** (`crates/vividex-core/src/inhibit.rs`) — Replace the non-Unix no-op with Win32 `SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED)` while playing, and clear it on pause/drop.
3. **Single-instance IPC** (`crates/vividex-core/src/ipc.rs`) — Replace the non-Unix stub with Windows named pipes (`\\.\pipe\vividex`).
4. **File dialogs & drag-and-drop** — Verify `rfd` file picker and native Windows drag-and-drop during playback.
5. **Windows release CI** (`.github/workflows/release.yml`) — Add a `build-windows` job (`windows-latest`) that bundles `vividex.exe` + `libmpv-2.dll` into `vividex-windows-x86_64.zip` + `SHA256SUMS`.
6. **In-app updater on Windows** (`crates/vividex-core/src/updater.rs`) — Handle `.zip` download, SHA-256 check, and executable rename on Windows.

---

## Workflow Rules

- Stay on branch `vividex-windows` (never push straight to `main`).
- Keep **one shared codebase** using `#[cfg(target_os = "windows")]` — don't fork Linux UI/core logic.
- Run `cargo test --workspace` before opening a PR to `main`.
