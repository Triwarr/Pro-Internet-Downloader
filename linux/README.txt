Pro Internet Manager 0.6.0 for Linux (x86_64) - by Triwar Design
================================================================

Made for CachyOS / Arch with KDE Plasma. Should work on other modern x86_64
distributions too (glibc 2.39 or newer). Tested on Ubuntu 24.04 (X11).

Install (recommended, no root needed)
  tar -xzf ProInternetManager-0.6.0-linux-x86_64.tar.gz
  cd ProInternetManager-0.6.0-linux-x86_64
  ./install.sh
Then start "Pro Internet Manager" from the application menu (or run pro-internet-manager).
install.sh copies the app to ~/.local/opt/pro-internet-manager, adds a menu entry and an
icon. Run it again from a newer version to update. ./uninstall.sh removes it.

Portable
  Unpack anywhere and run ./pro-internet-manager. Keep all files together:
  - pro-internet-manager   the app
  - yt-dlp                 YouTube and other video sites (official yt-dlp_linux build)
  - deno                   JavaScript runtime that yt-dlp uses
  - ffmpeg                 merges video and audio, HLS/DASH streams
  If you prefer the system packages, delete the bundled tools and install them:
    sudo pacman -S yt-dlp ffmpeg deno

Settings, logs and list of downloads: ~/.config/Pro Internet Manager (up to 0.4.0 this folder
was called "Pro Internet Downloader"; it is renamed at the first start).
yt-dlp auto-updates in place, or in ~/.local/share/ProInternetManager/bin when the app
folder is not writable.

Linux notes
- Tray: closing the window keeps the app running in the system tray (StatusNotifierItem;
  works out of the box on KDE Plasma; GNOME needs the "AppIndicator" extension). Without a
  tray, closing the window exits the app.
- The window uses X11/XWayland so "close to tray" can really hide it. To run as a native
  Wayland window, start it with PIM_WAYLAND=1 (closing then minimizes instead of hiding).
- Options > General > "Start on login" writes ~/.config/autostart/pro-internet-manager.desktop.
- "When the queue finishes" uses systemctl suspend / systemctl poweroff.
- Magnet links and .torrent files: install.sh adds the app to the list of your desktop;
  Options > Torrents makes it the default.
- File browser: the app has its own (View > File browser), so no file manager is needed. The
  app does need a graphical screen (X11 or Wayland).
- Only one copy runs at a time; starting it again brings the running window to the front.

Browser extension (same extensions as on Windows; they talk to 127.0.0.1:18500)
- Firefox and Firefox-based browsers (Zen, LibreWolf, Floorp): Options > Browser bridge >
  install the signed add-on from addons.mozilla.org.
- Chromium, Chrome, Brave, Vivaldi: open chrome://extensions, turn on Developer mode,
  "Load unpacked" and choose the chromium-extension folder in the install folder.

Updates: the app checks GitHub at every start. Click Update, then Apply update: it closes,
replaces itself (the old version is kept in _backup_<version>) and starts again. When a new
version also changes the bundled tools it downloads the full tar.gz instead: exit the app,
unpack the file and run ./install.sh.

User guide: https://github.com/Triwarr/Pro-Internet-Manager/blob/main/docs/USER-GUIDE.md
License: GNU General Public License v3 or later (LICENSE.txt).
Notices: FFMPEG-NOTICE.txt, YT-DLP-NOTICE.txt, DENO-NOTICE.txt. Patch notes: patchnotes.txt.
