#!/bin/sh
# Installs Ferrum Launcher for the current user (no root needed).
set -e
cd "$(dirname "$0")"
BIN="$HOME/.local/bin/ferrum-launcher"
install -Dm755 ferrum-launcher "$BIN"
install -Dm644 ferrum-launcher.svg "$HOME/.local/share/icons/hicolor/scalable/apps/ferrum-launcher.svg"
mkdir -p "$HOME/.local/share/applications"
sed "s|^Exec=.*|Exec=$BIN|" ferrum-launcher.desktop > "$HOME/.local/share/applications/ferrum-launcher.desktop"
chmod 644 "$HOME/.local/share/applications/ferrum-launcher.desktop"
update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true
echo "Installed. Find \"Ferrum Launcher\" in your app menu, or run: $BIN"
