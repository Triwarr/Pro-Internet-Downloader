#!/usr/bin/env bash
# Removes the per-user install made by install.sh. Settings and logs in
# ~/.config/Pro Internet Downloader are kept (delete that folder yourself if you want).
set -euo pipefail
DATA="${XDG_DATA_HOME:-$HOME/.local/share}"
DEST="$HOME/.local/opt/pro-internet-manager"
rm -f "$DATA/applications/pro-internet-manager.desktop" \
      "$DATA/icons/hicolor/128x128/apps/pro-internet-manager.png" \
      "${XDG_CONFIG_HOME:-$HOME/.config}/autostart/pro-internet-manager.desktop"
[ -L "$HOME/.local/bin/pro-internet-manager" ] && rm -f "$HOME/.local/bin/pro-internet-manager"
[ -d "$DEST" ] && rm -rf "$DEST"
update-desktop-database "$DATA/applications" >/dev/null 2>&1 || true
echo "Pro Internet Manager removed. Settings kept in ${XDG_CONFIG_HOME:-$HOME/.config}/Pro Internet Downloader"
