#!/usr/bin/env bash
# Pro Internet Manager (Linux) - per-user install, no root needed.
# Copies this folder to ~/.local/opt/pro-internet-manager, adds a menu entry and the
# `pro-internet-manager` command (~/.local/bin). Run it again to update.
set -euo pipefail
SRC="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DEST="$HOME/.local/opt/pro-internet-manager"
mkdir -p "$DEST"
APPS="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
ICONS="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/128x128/apps"
BIN="$HOME/.local/bin"

if pgrep -x pro-internet-ma >/dev/null 2>&1; then
    echo "Pro Internet Manager is running. Exit it first (tray icon > Exit), then run install.sh again."
    exit 1
fi

if [ "$SRC" != "$DEST" ]; then
    echo "Installing to $DEST"
    cp -a "$SRC/." "$DEST/"
fi
chmod +x "$DEST/pro-internet-manager" "$DEST/yt-dlp" "$DEST/ffmpeg" "$DEST/deno" 2>/dev/null || true

mkdir -p "$APPS" "$ICONS" "$BIN"
install -m 644 "$DEST/icons/pro-internet-manager.png" "$ICONS/pro-internet-manager.png"
ln -sf "$DEST/pro-internet-manager" "$BIN/pro-internet-manager"
cat > "$APPS/pro-internet-manager.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Pro Internet Manager
GenericName=Download Manager
Comment=Download files, videos and torrents, with browser integration
Exec="$DEST/pro-internet-manager" %U
MimeType=x-scheme-handler/magnet;application/x-bittorrent;
Icon=pro-internet-manager
Terminal=false
Categories=Network;FileTransfer;
StartupWMClass=pro-internet-manager
StartupNotify=true
DESKTOP
update-desktop-database "$APPS" >/dev/null 2>&1 || true
gtk-update-icon-cache -q "${ICONS%/128x128/apps}" >/dev/null 2>&1 || true
kbuildsycoca6 >/dev/null 2>&1 || kbuildsycoca5 >/dev/null 2>&1 || true

echo "Done. Start \"Pro Internet Manager\" from the application menu, or run: pro-internet-manager"
case ":$PATH:" in *":$BIN:"*) ;; *) echo "(Note: $BIN is not on your PATH; the menu entry works anyway.)";; esac
