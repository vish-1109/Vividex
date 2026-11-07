#!/usr/bin/env bash
set -e

# Vividex Uninstaller
echo "=== Uninstalling Vividex ==="

BIN_DIR="${HOME}/.local/bin"
APPS_DIR="${HOME}/.local/share/applications"
ICONS_BASE="${HOME}/.local/share/icons/hicolor"
PIXMAPS_DIR="${HOME}/.local/share/pixmaps"

rm -f "${BIN_DIR}/vividex"
rm -f "${APPS_DIR}/vividex.desktop"
rm -f "${PIXMAPS_DIR}/vividex.png"

for size in 16 32 48 64 128 256 512; do
    rm -f "${ICONS_BASE}/${size}x${size}/apps/vividex.png"
done

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "${APPS_DIR}" || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "${ICONS_BASE}" >/dev/null 2>&1 || true
fi

echo "=== Vividex Uninstalled Successfully ==="
