# Changelog

What changed in every version of Pro Internet Manager. The app shows this too: **Help > Changelog**.

## 0.6.0 — 2026-12-25

**Torrents and magnet links, and a file browser in the app** (Windows, Linux and Mac)

- New: torrents. The tab "Torrents" next to "Downloads" has its own list, with peers and the speed down and up. Paste a magnet link, open or drop a .torrent file, or let your browser open magnet links with this app (Options > Torrents).
- Choose which files of a torrent you want, before the download or later on. Files you did not choose are not left behind on the disk.
- Uploading stops when a torrent is finished. Options > Torrents can keep sharing up to a ratio, limit the upload speed, or never upload. On Linux and Mac torrents can be tied to one network connection, for example a VPN.
- Right-click a torrent for all actions: check files again, ask for peers again, share, choose files, copy the magnet link or info hash, save the torrent file, move in the list.
- New: a file browser in the app (View > File browser). It opens, renames and deletes files, and chooses folders, also on a Linux without a desktop environment. Options > General can switch back to the window of the system.
- Remove can also delete the downloaded files, when you tick that box.
- The right-click menu of normal downloads can now move them in the list, open the file and copy the name or folder.
- Browser extension 0.3.6: "Download with Pro Internet Manager" also works on magnet links.
- Links on the command line are passed on to the copy that is already running.
- Fixed: check marks were drawn as coloured emoji on Windows.

## 0.5.0 — 2026-12-24

**Safer downloads, expired links, search, SHA-256 and signed updates** (Windows, Linux and Mac)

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

## 0.4.0 — 2026-12-23

**Pro Internet Manager for Mac** (Windows, Linux and Mac)

- New: Pro Internet Manager for Mac (Apple silicon and Intel): menu bar icon, progress windows, start on login, browser bridge and built-in updates.
- New: a Changelog button on the update screen (also in the Help menu) shows what changed in every version. When an update is waiting it also shows what is new in that version.
- Fixed: a long error text pushed the buttons out of the "Download failed" window.

## 0.3.1 — 2026-12-22

**Updates straight from GitHub** (Windows and Linux)

- Fixed: the app crashed when a download started while its main window was hidden in the tray (for example a download from the browser extension). The progress window now opens there too.
- Includes everything from 0.3.0: a progress window for every download, downloads that use all connections, and new Clear finished / Clear failed menu items.
- Updates now come straight from the releases on GitHub, on Windows and Linux; the app looks for a new one at every start.
- New: Help > "Sync with latest GitHub version" checks, downloads, installs and restarts in one click, for when you skipped an update.
- Linux: the app can now install updates itself (Update, then Apply update) and restarts afterwards.

## 0.3.0 — 2026-12-21

**A window for every download, and all connections in use** (Windows and Linux)

- Every download now gets its own progress window (like IDM): address, status, size, downloaded part, transfer rate, time left and resume capability, a progress bar, Pause/Resume and Cancel, and "Show details" with the start position and progress of every connection plus a table of the connections. When the download finishes the window shows "Download complete" with Open, Open folder and Close; when it fails it shows the reason with Retry and Open log. Closing the window keeps the download running; double-click a download in the list to open it again. Options > General can turn the window and the "Download complete" view off.
- Much faster downloads: the size of a file was read wrongly from most servers, so downloads used only one connection. They now use all connections set in Options (8 by default).
- Downloads menu: "Clear finished", "Clear failed" and "Clear finished and failed" (with counts). The "Clear done" button now removes finished and failed downloads; failed ones also lose their leftover partial data.
- Fixed: a server error (for example HTTP 403 or 404) was saved as the downloaded file and shown as Done; it is now reported as an error.
- Pro Internet Manager is now free software under the GNU General Public License v3.
- Also available for Linux (x86_64, made for CachyOS / Arch).

## 0.2.5 for Linux — 2026-12-02

**The first Linux version**

- First Linux build (x86_64, made for CachyOS / Arch): system tray, close to tray, single instance, start on login, browser bridge, yt-dlp auto-update and update check.
- New (all platforms): Downloads > "Clear finished", "Clear failed" and "Clear finished and failed" (with counts). The "Clear done" toolbar button now removes finished and failed downloads; failed ones also lose their leftover partial data.
- Fixed (all platforms): a server error (for example HTTP 403 or 404) on a single-connection download was saved as the downloaded file and shown as Done; it is now reported as an error.

## 0.2.5 — 2026-11-02

**A bridge status that is right**

- Fixed the app showing "Bridge not connected" while downloads from the browser extension did arrive. Pings and downloads from the Firefox and Chromium extensions now both count, and the status stays "Bridge connected" while the extension is active.

## 0.2.4

- Fixed the browser bridge sometimes showing "not connected": a dropped browser connection could freeze the local connection to the extension. Every connection now has its own time limit.
- Starting the app while it is already running brings the existing window to the front instead of starting a second copy.
- Options always opens on the General tab.
- A leftover tray icon from an earlier session is cleaned up at start.

## 0.2.3

- The app checks for updates once at every start and shows an in-app prompt when a new version is available.
- After an update, a window shows "This app has been updated" with a scrollable list of the fixes.
- Update links are never shown anywhere in the app, its messages or its log.
- The "Open update folder" button is removed from Help.
- Logs and settings now live in their own `Pro Internet Downloader` folder in AppData. Existing settings are copied over once.
- The uninstaller no longer touches the folder of the original Rust Download Manager.

## 0.2.2

- YouTube downloads show progress, size, time left and speed in the row, and the status bar shows the total speed. "Merging" is shown while video and audio are combined.
- Pause really stops a video download.
- "Test connection" button for the browser bridge and the update link.
- "Retry" button on failed downloads with a link to the log.
- yt-dlp keeps itself up to date automatically (can be switched off in Options).

## 0.2.1

- Compact header and toolbar, bottom row always visible, scrollbar always visible.
- Completed downloads show the total size, long file names are shortened in the middle with a tooltip.
- Better contrast in every theme, status labels with icons.
- Row actions appear on hover or selection, and delete asks for confirmation.
- Empty list with "Paste URL from clipboard" and "Type a URL" buttons.
- "Bridge connected / not connected" label, with browser steps under Options.
- Scheduler fields are greyed out when the scheduler is off.
- Updates window shows clearly whether you are up to date and has an "Apply update" button.
- Patch updates with backup and automatic rollback.

## 0.2.0

- New look and feel with themes, including a globe icon that follows the theme colour.
- Close to tray, single instance, start with Windows option.
- "Check for updates" under Help with download of the update.
- Log file with an "Open log" button, secrets are masked.
- yt-dlp and deno are handled automatically, with a cookie fix for the cookie errors.
- Installer in English with optional Firefox and Chromium extensions.
