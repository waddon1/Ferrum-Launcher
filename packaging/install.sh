#!/bin/sh
# Installs Waddon1's Modpack Launcher for the current user (no root needed).
set -e
cd "$(dirname "$0")"
BIN="$HOME/.local/bin/waddon1-launcher"
install -Dm755 waddon1-launcher "$BIN"
install -Dm644 waddon1-launcher.svg "$HOME/.local/share/icons/hicolor/scalable/apps/waddon1-launcher.svg"
mkdir -p "$HOME/.local/share/applications"
sed "s|^Exec=.*|Exec=$BIN|" waddon1-launcher.desktop > "$HOME/.local/share/applications/waddon1-launcher.desktop"
chmod 644 "$HOME/.local/share/applications/waddon1-launcher.desktop"
update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true
echo "Installed. Find \"Waddon1's Modpack Launcher\" in your app menu, or run: $BIN"
