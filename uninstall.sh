#!/usr/bin/env bash
set -euo pipefail

# Vividex Uninstaller
# Override prefix if installed to a custom location: PREFIX=/path/to/dir ./uninstall.sh

echo "=== Uninstalling Vividex ==="

PREFIX="${PREFIX:-${HOME}/.local}"
BIN_DIR="${PREFIX}/bin"
APPS_DIR="${PREFIX}/share/applications"
ICONS_BASE="${PREFIX}/share/icons/hicolor"
PIXMAPS_DIR="${PREFIX}/share/pixmaps"

rm -f "${BIN_DIR}/vividex"
rm -f "${APPS_DIR}/vividex.desktop"
rm -f "${PIXMAPS_DIR}/vividex.png"
rm -f "${ICONS_BASE}/scalable/apps/vividex.svg"

for size in 16 32 48 64 128 256 512; do
    rm -f "${ICONS_BASE}/${size}x${size}/apps/vividex.png"
done

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "${APPS_DIR}" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "${ICONS_BASE}" >/dev/null 2>&1 || true
fi

echo "=== Vividex Uninstalled Successfully ==="
