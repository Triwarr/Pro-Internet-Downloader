# Pro Internet Manager

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/header-still.webp">
    <img src="docs/header.webp" width="100%" alt="Animation: a download starts in the browser, comes in through several connections, continues after an expired link, and is checked with SHA-256. For Windows, Linux and Mac.">
  </picture>
</p>

Pro Internet Manager (by Triwar Design) is a free, fast and modern download manager for Windows, Linux and Mac. It downloads regular files and videos from sites such as YouTube, and picks up links straight from your browser with the "Pro Internet Manager Bridge" extension. **[Download](https://github.com/Triwarr/Pro-Internet-Manager/releases/latest)** · **[User guide](docs/USER-GUIDE.md)**

Everything runs on your own computer. It is free software under the GNU General Public License v3 (see [Source code](#source-code) and [License](#license)).

## What it does

- Downloads files and videos (video downloads use yt-dlp and ffmpeg, with a bundled JavaScript runtime, so you never have to install anything yourself).
- Browser extension for Firefox and Chromium browsers (Chrome, Edge, Brave) that lists the downloadable sources on the page you are on, with type and quality.
- Several connections per file, pause and resume, also after a restart. An expired link can be replaced by a new one without starting again.
- A window for every download with its speed, time left and all connections; close it whenever you like, the download goes on.
- Safe results: every part is checked, so a download is either complete and correct or it ends with a clear error. Optional SHA-256 check.
- Download list with search, selecting several downloads at once, importing many links, a scheduler, and sleep or shut down when everything is finished.
- Limits for the total speed and for the connections per server.
- Four themes (Pro Lime, Midnight, Graphite, Azeroth) plus Paper and Compact.
- Closes to the system tray (menu bar on a Mac) and keeps running in the background.
- Signed updates inside the app, with automatic rollback if something goes wrong.
- A real log file so you can see why something failed.

## Screenshots

> **Note:** all data in these screenshots is demo data: sample files, sample download states and sample statuses (for example "Bridge not connected" and the preview update prompt). The screenshots show the look of the app only and contain no relevant information about how the program itself works.

![Main window with the Pro Lime theme](docs/screenshots/main-pro-lime.png)
*Main window (Pro Lime theme) with sample downloads. Screenshots are taken in preview mode, so no browser is connected.*

| Midnight | Graphite | Azeroth |
| --- | --- | --- |
| ![Midnight theme](docs/screenshots/theme-midnight.png) | ![Graphite theme](docs/screenshots/theme-graphite.png) | ![Azeroth theme](docs/screenshots/theme-azeroth.png) |

![Download window](docs/screenshots/download-window.png)
*Every download has its own window: progress, speed, time left and what each connection is doing. Double-click a download in the list to open it again.*

![SHA-256 check](docs/screenshots/checksum.png)
*Paste the checksum from the website: the app tells you if the file is complete and unchanged.*

![Several downloads selected](docs/screenshots/selection.png)
*Select several downloads with Ctrl or Shift and resume, pause, retry or remove them together.*

![Refresh download address](docs/screenshots/refresh-address.png)
*An expired link: get a new one from the browser and continue where the download stopped.*

![Import links](docs/screenshots/import-links.png)
*File > Import links: add many downloads at once.*

![Options, General tab](docs/screenshots/options-general.png)
*Options > General: download folder, queue and log file.*

![Options, Connection tab](docs/screenshots/options-connection.png)
*Options > Connection: connections per file, speed limit and connections per server.*

![Options, Scheduler tab](docs/screenshots/options-scheduler.png)
*Options > Scheduler: download in a daily time window, and sleep or shut down when the queue is finished.*

![Options, Browser bridge tab](docs/screenshots/options-browser-bridge.png)
*Options > Browser bridge: connection status and setup steps for Firefox and Chromium browsers.*

![Help, Updates window](docs/screenshots/help-updates.png)
*Help > Updates: installed version and update check.*

![Update available prompt](docs/screenshots/update-available.png)
*The in-app prompt when a new version is available (preview).*

![Updated to a new version](docs/screenshots/updated.png)
*After an update, the app shows once what changed.*

## Install

All files for Windows, Linux and Mac are in one release: [latest version](https://github.com/Triwarr/Pro-Internet-Manager/releases/latest).

### Windows

**Installer (recommended):** `ProInternetManager-<version>-Setup.exe`
- Run it and follow the steps. The default location is `C:\Program Files\Pro Internet Manager` (Windows asks for administrator permission once).
- The browser extensions are optional components: the Chromium extension (Chrome, Edge, Brave) is placed as a folder, and the last screen links to the signed Firefox add-on on [addons.mozilla.org](https://addons.mozilla.org/en-US/firefox/addon/pro-internet-manager-bridge/).
- Adds Start menu and desktop shortcuts and an entry in Installed apps, with an uninstaller.

**Portable zip (alternative):** `ProInternetManager-<version>-portable.zip`
- No installer: unpack the zip to any folder and start `Pro Internet Manager.exe`. yt-dlp, ffmpeg and the JavaScript runtime are included.
- Close a running Pro Internet Manager first (also from the system tray).
- Settings and logs are stored in `%APPDATA%\Pro Internet Manager`, the same place the installed version uses.

### Linux

`ProInternetManager-<version>-linux-x86_64.tar.gz` is a native build for x86_64. It is made for CachyOS / Arch with KDE Plasma and should run on other modern x86_64 distributions (glibc 2.39 or newer). Automated tests run on Ubuntu 24.04 (X11).

```sh
tar -xzf ProInternetManager-0.5.0-linux-x86_64.tar.gz
cd ProInternetManager-0.5.0-linux-x86_64
./install.sh        # per-user install: ~/.local/opt, menu entry and icon, no root needed
```

- Or run it portable: `./pro-internet-manager` from the unpacked folder. yt-dlp, ffmpeg and Deno are included; you can also delete them and use the system packages (`sudo pacman -S yt-dlp ffmpeg deno`).
- Settings and logs: `~/.config/Pro Internet Manager`. Autostart ("Start on login"): `~/.config/autostart`.
- The tray icon uses StatusNotifierItem (works out of the box on KDE Plasma; GNOME needs the AppIndicator extension).
- The browser extensions are the same as on Windows: the signed Firefox add-on ([Pro Internet Manager Bridge](https://addons.mozilla.org/en-US/firefox/addon/pro-internet-manager-bridge/)) works in Firefox, Zen, LibreWolf and Floorp; the `chromium-extension` folder is included for Chrome, Brave and Chromium.
- Updates: the app checks the releases in this repository at every start. **Update**, then **Apply update**, replaces and restarts the app. If a version also changes the bundled tools, it downloads the full tar.gz: unpack it and run `./install.sh` again.

### Mac

For macOS 11 or newer. Take `apple-silicon.dmg` for a Mac with an M1 or newer, `intel.dmg` for an Intel Mac.

1. Open the file and drag **Pro Internet Manager** to Applications.
2. Open it. The first time, macOS warns that it cannot check the app, because it is not registered with Apple (that needs a paid developer account). Click Done.
3. Open **System Settings > Privacy & Security** and click **Open Anyway**. This is needed once.

- Closing the window keeps the app running in the menu bar (top right). To quit, choose Exit there.
- Browsers: the signed add-on for Firefox and Zen, the `chromium-extension` folder for Chrome, Brave and Edge (Options > Browser bridge). There is no Safari extension.
- Updates: **Update**, then **Apply update**. Settings and log: `~/Library/Application Support/Pro Internet Manager`.
- Tested automatically on macOS 15 (Intel) and macOS 26 (Apple silicon).

## Firefox extension

The signed Firefox add-on, **Pro Internet Manager Bridge**, is listed on [addons.mozilla.org](https://addons.mozilla.org/en-US/firefox/addon/pro-internet-manager-bridge/). A version-independent [signed `.xpi`](https://addons.mozilla.org/firefox/downloads/latest/pro-internet-manager-bridge/latest.xpi) is also available. It also works in Firefox-based browsers such as Zen, LibreWolf and Floorp. The source is in `extensions/firefox/`.

## Source code

| Folder | Contents |
| --- | --- |
| `app/` | The app (Rust, egui), shared by Windows, Linux and macOS: `src/`, `Cargo.toml`, `Cargo.lock`, `build.rs`, `build-restyle.bat`, icons in `assets/`. System-only code: `src/tray.rs` (Windows), `src/tray_linux.rs`, `src/tray_mac.rs`; OS helpers: `src/platform.rs` |
| `macos/` | Mac packaging: `build-macos.sh`, signing, patch, `Info.plist`, README and notices |
| `linux/` | Linux packaging: `build-linux.sh`, `install.sh`, `uninstall.sh`, README and notices, and `version.txt` (only read by the first Linux versions) |
| `extensions/firefox/` | Source of the Firefox extension "Pro Internet Manager Bridge" |
| `extensions/chromium/` | Source of the Chromium extension (Chrome, Edge, Brave) |
| `installer/` | Source of the Windows installer (`InstallerPIM.cs`, C# / WinForms) and its build script `build.ps1` |
| `installer/signatures/` | Public key and signatures of the releases, and how to sign one |
| `docs/` | [User guide](docs/USER-GUIDE.md) and the screenshots of this README (made with `tests/screenshots_windows.ps1`). The animation at the top is made with `docs/animation/render.py` |
| `tests/` | Tests of the finished packages. The tests of the download engine are in `app/src/download_tests.rs` (`cargo test`) |

Build the app (Windows):
1. Install Rust (stable, MSVC toolchain, via rustup) and the Visual Studio Build Tools with the Windows SDK.
2. `cd app` and run `cargo build --release`, or run `build-restyle.bat`, which builds and copies the result to `Pro Internet Manager_restyle.exe` (log in `build.log`). Optional variables such as `VCVARS`, `PIM_SDKROOT` and `CARGO` are described at the top of the script.
3. yt-dlp, ffmpeg and Deno are not in this repository. Put `yt-dlp.exe`, `ffmpeg.exe` and `deno.exe` next to the built exe.

How a download works: `app/src/download.rs`. Every download has a folder `.pim/<uuid>/` with one file per connection and a manifest (size, ETag, Last-Modified, ranges). Resuming uses `If-Range`, checks `Content-Range` exactly and compares the last bytes on disk with the server; if anything differs the download starts again from byte 0. The file gets its name only when every part is complete and written to the disk.

Update source: at every start the app reads the releases of this repository and offers the newest one (tag `v<version>`) that has a file for its system. The small update files (`-patch.zip` for Windows, `-update.zip` for Linux and Mac) are installed by the app itself; without one it downloads the Setup, tar.gz or dmg. `SHA256SUMS.txt` must have a valid Ed25519 signature, see [`installer/signatures`](installer/signatures/README.md). For your own fork, set `PIM_VERSION_URL` to `https://api.github.com/repos/<owner>/<repo>/releases` and `PIM_UPDATE_KEY` to your own public key (hex) when you build.

Build the Linux release (on Linux): install Rust (stable) and ImageMagick, then run `linux/build-linux.sh`. It builds the app, downloads yt-dlp, ffmpeg and Deno, and writes `linux/dist/ProInternetManager-<version>-linux-x86_64.tar.gz` and a small `-update.zip` for the built-in updater. On CachyOS / Arch: `sudo pacman -S rustup imagemagick unzip && rustup default stable`.

Make a complete release for Windows, Linux and Mac: run the "Release" workflow in the Actions tab. It builds and tests everything. After you sign the checksums, the "Publish" workflow puts the files on one GitHub release. The steps are at the top of `.github/workflows/release.yml`.

Build only the installer yourself: run `installer\build.ps1` in PowerShell after building the app. Put `yt-dlp.exe`, `ffmpeg.exe`, `deno.exe`, `FFMPEG-NOTICE.txt` and `YT-DLP-NOTICE.txt` in `installer\payload-src` (or set `PIM_PAYLOAD_DIR`). The background picture of the official installer is not included; without `installer\assets\background.jpg` Setup uses a plain background.

## License

Copyright (C) Triwar Design.

Pro Internet Manager is free software: you can redistribute it and/or modify it under the terms of the GNU General Public License as published by the Free Software Foundation, either version 3 of the License, or (at your option) any later version. It is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See [LICENSE](LICENSE) for the full text of the GNU GPL v3.

Third-party components keep their own licenses: yt-dlp (Unlicense), ffmpeg (GPL), Deno (MIT) and the Rust crates listed in `app/Cargo.lock`.

## Patch notes

### 0.5.0 (Windows, Linux and Mac)
- New: "Refresh download address". When a link has expired (HTTP 401, 403 or 410) the app opens the page it came from, takes the new link from the browser extension and continues where the download stopped.
- New: a search box, and selecting several downloads with Ctrl or Shift to resume, pause, retry or remove them together. Right-click a download for all actions.
- New: the list of downloads is kept after a restart. Unfinished downloads come back as paused. Cookies and logins are never saved.
- New: Downloads > "When the queue finishes": sleep or shut down, after a countdown that you can cancel.
- New: SHA-256 check. Paste the checksum from the website, before or after the download, or copy the calculated one.
- New: File > "Import links", a limit for the total speed and a limit for the connections per server.
- Safer downloads: every download has its own folder for its parts, and every part is checked. Two files with the same name, a file that changes on the server, a quick pause and resume, or old leftovers can no longer end in a damaged file.
- Safer updates: the app only installs updates that are signed by the publisher.
- Pausing a stream or a YouTube video now really stops it. A stream with a missing piece is reported as an error.
- Fixed: a crash with some links that have a % and special characters, and names that Windows does not allow (such as con.txt).
- Browser extension 0.3.5: a web page can no longer press its buttons, and it helps with expired links.
- The settings folder is now called "Pro Internet Manager"; your settings are moved. The files for Windows, Linux and Mac are now in one release on GitHub.
- Easier to read error texts in the Azeroth theme. The number of active downloads is shown only once.

### 0.4.0 (Windows, Linux and Mac)
- New: Pro Internet Manager for Mac (Apple silicon and Intel): menu bar icon, progress windows, start on login, browser bridge and built-in updates.
- New: a Changelog button on the update screen (also in the Help menu) shows what changed in every version. When an update is waiting it also shows what is new in that version.
- Fixed: a long error text pushed the buttons out of the "Download failed" window.

### 0.3.1 (Windows and Linux)
- Fixed: the app crashed when a download started while its main window was hidden in the tray (for example a download from the browser extension). The progress window now opens there too.
- Includes everything from 0.3.0: a progress window for every download, downloads that use all connections, and new Clear finished / Clear failed menu items.
- Updates now come straight from the releases on GitHub, on Windows and Linux; the app looks for a new one at every start.
- New: Help > "Sync with latest GitHub version" checks, downloads, installs and restarts in one click, for when you skipped an update.
- Linux: the app can now install updates itself (Update, then Apply update) and restarts afterwards.

### 0.3.0 (Windows and Linux)
- Every download now gets its own progress window (like IDM): address, status, size, downloaded part, transfer rate, time left and resume capability, a progress bar, Pause/Resume and Cancel, and "Show details" with the start position and progress of every connection plus a table of the connections. When the download finishes the window shows "Download complete" with Open, Open folder and Close; when it fails it shows the reason with Retry and Open log. Closing the window keeps the download running; double-click a download in the list to open it again. Options > General can turn the window and the "Download complete" view off.
- Much faster downloads: the size of a file was read wrongly from most servers, so downloads used only one connection. They now use all connections set in Options (8 by default).
- Downloads menu: "Clear finished", "Clear failed" and "Clear finished and failed" (with counts). The "Clear done" button now removes finished and failed downloads; failed ones also lose their leftover partial data.
- Fixed: a server error (for example HTTP 403 or 404) was saved as the downloaded file and shown as Done; it is now reported as an error.
- Pro Internet Manager is now free software under the GNU General Public License v3.
- Also available for Linux (x86_64, made for CachyOS / Arch).

### Linux 0.2.5
- First Linux build (x86_64, made for CachyOS / Arch): system tray, close to tray, single instance, start on login, browser bridge, yt-dlp auto-update and update check.
- New (all platforms): Downloads > "Clear finished", "Clear failed" and "Clear finished and failed" (with counts). The "Clear done" toolbar button now removes finished and failed downloads; failed ones also lose their leftover partial data.
- Fixed (all platforms): a server error (for example HTTP 403 or 404) on a single-connection download was saved as the downloaded file and shown as Done; it is now reported as an error.

### 0.2.5
- Fixed the app showing "Bridge not connected" while downloads from the browser extension did arrive. Pings and downloads from the Firefox and Chromium extensions now both count, and the status stays "Bridge connected" while the extension is active.

Patch notes of older versions (0.2.0 to 0.2.4) are in [PATCHNOTES_ARCHIVE.md](PATCHNOTES_ARCHIVE.md).

---

<a href="https://www.opensourcealternatives.to"><img src="https://www.opensourcealternatives.to/badge-osa.svg" alt="As seen on Open Source Alternatives"></a>
