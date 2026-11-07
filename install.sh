#!/usr/bin/env bash
set -e

# Vividex System Installer (User Space - No sudo needed)
echo "=== Installing Vividex ==="

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN_DIR="${HOME}/.local/bin"
APPS_DIR="${HOME}/.local/share/applications"
ICONS_BASE="${HOME}/.local/share/icons/hicolor"
PIXMAPS_DIR="${HOME}/.local/share/pixmaps"

# 1. Build release binary if needed
if [ ! -f "${SCRIPT_DIR}/target/release/vividex" ]; then
    echo "[1/5] Building release binary..."
    cargo build --release --manifest-path "${SCRIPT_DIR}/Cargo.toml"
else
    echo "[1/5] Release binary already built."
fi

# 2. Install executable binary to ~/.local/bin
mkdir -p "${BIN_DIR}"
echo "[2/5] Installing binary to ${BIN_DIR}/vividex..."
cp -f "${SCRIPT_DIR}/target/release/vividex" "${BIN_DIR}/vividex"
chmod +x "${BIN_DIR}/vividex"

# 3. Install desktop launcher
mkdir -p "${APPS_DIR}"
echo "[3/5] Installing desktop launcher to ${APPS_DIR}/vividex.desktop..."
cp -f "${SCRIPT_DIR}/assets/vividex.desktop" "${APPS_DIR}/vividex.desktop"

# 4. Install icons across all standard resolutions
echo "[4/5] Installing icons..."
mkdir -p "${PIXMAPS_DIR}"
cp -f "${SCRIPT_DIR}/assets/vividex.png" "${PIXMAPS_DIR}/vividex.png"

for size in 16 32 48 64 128 256 512; do
    target_dir="${ICONS_BASE}/${size}x${size}/apps"
    mkdir -p "${target_dir}"
    if [ -f "${SCRIPT_DIR}/assets/icons/${size}x${size}/vividex.png" ]; then
        cp -f "${SCRIPT_DIR}/assets/icons/${size}x${size}/vividex.png" "${target_dir}/vividex.png"
    elif [ "${size}" -eq 512 ]; then
        cp -f "${SCRIPT_DIR}/assets/vividex.png" "${target_dir}/vividex.png"
    fi
done

# 5. Refresh system caches
echo "[5/5] Refreshing system caches..."
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "${APPS_DIR}" || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "${ICONS_BASE}" >/dev/null 2>&1 || true
fi

echo ""
echo "=== Vividex Successfully Installed! ==="
echo "You can now:"
echo "  1. Launch Vividex from your application menu or search launcher."
echo "  2. Right-click any video file -> 'Open With' -> 'Vividex'."
echo "  3. Run 'vividex [video_file]' directly from any terminal."
