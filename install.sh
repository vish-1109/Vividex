#!/usr/bin/env bash
set -euo pipefail

# Vividex Installer (User Space by default - no sudo needed)
# Supports both:
#   1. Extracted release archive (uses pre-built ./vividex next to install.sh)
#   2. Source checkout (builds via cargo build --release)
# Override install prefix with: PREFIX=/path/to/dir ./install.sh

echo "=== Installing Vividex ==="

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PREFIX="${PREFIX:-${HOME}/.local}"
BIN_DIR="${PREFIX}/bin"
APPS_DIR="${PREFIX}/share/applications"
ICONS_BASE="${PREFIX}/share/icons/hicolor"
PIXMAPS_DIR="${PREFIX}/share/pixmaps"

# 1. Locate pre-built binary or build from source
if [ -x "${SCRIPT_DIR}/vividex" ]; then
    echo "[1/5] Using pre-built binary from release archive..."
    SRC_BIN="${SCRIPT_DIR}/vividex"
elif [ -f "${SCRIPT_DIR}/Cargo.toml" ]; then
    if ! command -v cargo >/dev/null 2>&1; then
        echo "Error: cargo not found. Install Rust or download a pre-built release archive." >&2
        exit 1
    fi
    echo "[1/5] Building release binary from source..."
    cargo build --release --manifest-path "${SCRIPT_DIR}/Cargo.toml"
    SRC_BIN="${SCRIPT_DIR}/target/release/vividex"
else
    echo "Error: Neither pre-built 'vividex' nor 'Cargo.toml' found in ${SCRIPT_DIR}." >&2
    exit 1
fi

# 2. Install executable binary
mkdir -p "${BIN_DIR}"
echo "[2/5] Installing binary to ${BIN_DIR}/vividex..."
install -m 0755 "${SRC_BIN}" "${BIN_DIR}/vividex"

# 3. Install desktop launcher
mkdir -p "${APPS_DIR}"
echo "[3/5] Installing desktop launcher to ${APPS_DIR}/vividex.desktop..."
install -m 0644 "${SCRIPT_DIR}/assets/vividex.desktop" "${APPS_DIR}/vividex.desktop"

# 4. Install icons across all standard resolutions
echo "[4/5] Installing icons..."
mkdir -p "${PIXMAPS_DIR}"
install -m 0644 "${SCRIPT_DIR}/assets/vividex.png" "${PIXMAPS_DIR}/vividex.png"

for size in 16 32 48 64 128 256 512; do
    target_dir="${ICONS_BASE}/${size}x${size}/apps"
    mkdir -p "${target_dir}"
    if [ -f "${SCRIPT_DIR}/assets/icons/${size}x${size}/vividex.png" ]; then
        install -m 0644 "${SCRIPT_DIR}/assets/icons/${size}x${size}/vividex.png" "${target_dir}/vividex.png"
    elif [ "${size}" -eq 512 ]; then
        install -m 0644 "${SCRIPT_DIR}/assets/vividex.png" "${target_dir}/vividex.png"
    fi
done

if [ -f "${SCRIPT_DIR}/assets/vividex.svg" ]; then
    scalable_dir="${ICONS_BASE}/scalable/apps"
    mkdir -p "${scalable_dir}"
    install -m 0644 "${SCRIPT_DIR}/assets/vividex.svg" "${scalable_dir}/vividex.svg"
fi

# 5. Refresh desktop and icon caches
echo "[5/5] Refreshing system caches..."
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "${APPS_DIR}" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "${ICONS_BASE}" >/dev/null 2>&1 || true
fi

# Warn if another vividex wins on PATH or BIN_DIR is missing from PATH
case ":${PATH}:" in
    *":${BIN_DIR}:"*)
        resolved="$(command -v vividex || true)"
        if [ -n "${resolved}" ] && [ "${resolved}" != "${BIN_DIR}/vividex" ]; then
            echo ""
            echo "Warning: '${resolved}' takes precedence over '${BIN_DIR}/vividex' on PATH."
            echo "Put '${BIN_DIR}' earlier in your PATH so the installed build runs by default."
        fi
        ;;
    *)
        echo ""
        echo "Warning: '${BIN_DIR}' is not in your PATH."
        echo "Add this to your shell config: export PATH=\"${BIN_DIR}:\$PATH\""
        ;;
esac

echo ""
echo "=== Vividex Successfully Installed! ==="
echo "You can now:"
echo "  1. Launch Vividex from your application menu or search launcher."
echo "  2. Right-click any video file -> 'Open With' -> 'Vividex'."
echo "  3. Run 'vividex [options] [file|URL]' directly from any terminal."
