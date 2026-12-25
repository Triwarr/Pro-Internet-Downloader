<p align="center"><img src="header/icon.png" width="96" alt=""></p>

<h1 align="center">Pro Internet Manager user guide</h1>

<p align="center">For version 0.6.0 on Windows, Linux and Mac.</p>

**New here?** Install the [browser extension](#browser-extension), open a page with a file or video, and click the
globe. That is all you need for a first download. Something not clear? Look at the [questions](#questions-and-answers).

- [Add downloads](#add-downloads)
- [Torrents and magnet links](#torrents-and-magnet-links)
- [Browser extension](#browser-extension)
- [Work with the list](#work-with-the-list)
- [When a link has expired](#when-a-link-has-expired)
- [Check a download (SHA-256)](#check-a-download-sha-256)
- [Sleep or shut down when everything is finished](#sleep-or-shut-down-when-everything-is-finished)
- [Limits](#limits)
- [File browser](#file-browser)
- [Updates](#updates)
- [Where files are](#where-files-are)
- [When something goes wrong](#when-something-goes-wrong)
- [Questions and answers](#questions-and-answers)

## Add downloads

- **One link:** paste it in the **URL** field and click **Add download**.
- **Many links:** **File > Import links**. Paste a text or open a text file; every http(s) link in it is found, and links that are already in the list are left out.
- **Videos:** paste the address of the YouTube page. Streams (`.m3u8`, `.mpd`) work too, except when they are protected (DRM).

If a file with the same name exists, the new one is called `name (2).zip`. An existing file is never replaced.

## Torrents and magnet links

![The Torrents tab with a list of torrents](screenshots/torrents.png)

Torrents have their own tab at the top left. The buttons, the categories and the search box work on the list you are looking at.

1. Paste a magnet link in the **Link** field and click **Add torrent**. For a `.torrent` file: click **Open file**, or drop the file on the window.
2. The app gets the list of files. For a magnet link it comes from other people, which can take a minute.
3. Choose the files and the folder, and click **Add torrent**.

![The window to choose the files of a torrent](screenshots/torrent-add.png)

**Good to know:** with a torrent you download from other people, and they can see your IP address. While you download, parts are also uploaded to others. That stops when the download is finished.

**Open magnet links with this app:** click **Options > Torrents > Open magnet links and torrent files with this app**. After that, a click on a magnet link in your browser opens Pro Internet Manager.

| Right-click a torrent | What it does |
| --- | --- |
| Choose files | Add files that you skipped, or leave files out |
| Check files again | Reads everything from the disk, and downloads what is damaged or missing |
| Ask for peers again | When a download is slow or stands still |
| Share with others / Stop sharing | For a finished torrent |
| Move in the list | The place in the queue |
| Copy | Name, magnet link, info hash or folder |
| Save the torrent file | To use it somewhere else |
| Remove | From the list; tick the box to delete the files too |

**Options > Torrents**

![Options, Torrents tab](screenshots/options-torrents.png)

- **Upload to others:** while downloading, keep sharing until a ratio (1 x = as much as you downloaded), or never.
- **Limit the upload speed.** The limit for the download speed is in **Options > Connection** and counts for everything together.
- **Let others connect through the router (UPnP):** more people can connect, so downloads can be faster.
- **Only use this connection** (Linux and Mac): with a VPN, choose its connection, for example `tun0` or `wg0`. When the VPN is off, torrents stop with an error and nothing goes out another way.

## Browser extension

![Options, Browser bridge tab, with the steps for each browser](screenshots/options-browser-bridge.png)

With the extension you send downloads straight from the browser, together with your login for that site.

- **Firefox, Zen, LibreWolf, Floorp:** install [Pro Internet Manager Bridge](https://addons.mozilla.org/en-US/firefox/addon/pro-internet-manager-bridge/).
- **Chrome, Edge, Brave:** open `chrome://extensions`, switch on Developer mode, click **Load unpacked** and choose the `chromium-extension` folder. **Options > Browser bridge** shows where it is.
- **Safari:** there is no extension.

Right-click a link or magnet link and choose **Download with Pro Internet Manager**, or click the globe that appears on pages with video or audio.

## Work with the list

![Two downloads selected, with the buttons for the selection above the list](screenshots/selection.png)

| To do this | Do this |
| --- | --- |
| Find a download | Type in the search box (Ctrl+F). It looks at the name, the site and the status, for example `example.org paused` |
| Select several | Ctrl-click (Command on a Mac) adds one, Shift-click selects everything in between, Ctrl+A selects all that are shown |
| Resume, pause, retry or remove the selection | The buttons above the list, the right-click menu, or Delete |
| See the connections of a download | Double-click it |

The list is saved. After a restart, unfinished downloads come back as **Paused**. Your logins (cookies) are not saved, so a site that needs one may ask for a new link: see the next part.

Streams (HLS, DASH) cannot continue halfway: after a pause they start again.

## When a link has expired

![The window for a new download address](screenshots/refresh-address.png)

Many sites give links that only work for a short time. The download then stops with HTTP 401, 403 or 410.

1. Click **Refresh address** in the download window, or the link icon in the list.
2. Your browser opens the page the download came from. Start the same download there again. With extension 0.3.5 or newer that is enough; with an older one, right-click the link and choose **Download with Pro Internet Manager**. You can also paste the new link.
3. The app checks that it is the same file and continues where it stopped.

If it is another file, your download is left alone and the new link is added as a separate download.

## Check a download (SHA-256)

![The window with the calculated and the expected checksum](screenshots/checksum.png)

Many sites show a checksum next to a download. Click **Checksum** in the download window and paste it.

- During the download: it is compared as soon as the file is complete.
- Afterwards: the app calculates the checksum, and you can also copy it.

## Sleep or shut down when everything is finished

![Options, Scheduler tab](screenshots/options-scheduler.png)

**Downloads > When the queue finishes**, or **Options > Scheduler**. A countdown of 30 seconds appears first, and you can cancel it. The choice is used once and is not saved. If you pause the last download yourself, nothing happens.

On a Mac, the first shutdown asks for permission to control System Events.

## Limits

**Options > Connection**:

- **Limit the total download speed:** for all downloads together. YouTube downloads take a change over at their next start; streams are not limited.
- **Limit the connections per server:** for sites that refuse too many connections at once.

## File browser

![The file browser of the app](screenshots/file-browser.png)

**View > File browser** shows your files inside the app. Double-click to open a folder or file, and right-click to rename or delete. Only empty folders can be deleted. The same browser opens for **Browse** and **Open file**; its button **System dialog** opens the window of your system instead. **Options > General** has a setting for which one you get first (on Linux the app's own, on Windows and Mac the system's).

On a Linux without a file manager, **Open folder** opens this browser too.

## Updates

The app looks for a new version at every start. Click **Update**, then **Apply update**: it closes, replaces itself and starts again. **Changelog** shows what is new. The old version is kept as a backup.

An update is only installed when it is signed with the key of the publisher.

## Where files are

| | Settings, log and list of downloads |
| --- | --- |
| Windows | `%APPDATA%\Pro Internet Manager` |
| Linux | `~/.config/Pro Internet Manager` |
| Mac | `~/Library/Application Support/Pro Internet Manager` |

Up to version 0.4.0 this folder was called `Pro Internet Downloader`; it is renamed at the first start.

Unfinished parts are in a hidden folder `.pim` in your download folder. It disappears when all downloads are finished or removed. A file of 0 bytes with the name of your download is normal: it keeps the name free until the download is complete.

## When something goes wrong

- **Open log** in the download window shows the full reason. Logins are never written to it.
- **"Bridge not connected":** start the app first, then wait 30 seconds. **Options > Browser bridge > Test connection** shows what is missing.
- **The download starts again from 0:** the file on the server changed, or the server cannot continue downloads. The app never mixes an old and a new file.
- **YouTube errors:** **Options > Streams > Update yt-dlp now** often helps.

Still stuck? [Open an issue](https://github.com/Triwarr/Pro-Internet-Manager/issues) and add the last lines of the log.

## Questions and answers

<details>
<summary><b>Is it free?</b></summary>

Yes. It is free software under the GNU GPL v3, without an account, ads or a paid version.

</details>

<details>
<summary><b>I closed the window. Where is the app?</b></summary>

It keeps running in the system tray, or in the menu bar on a Mac. Click the icon to open it again. To quit, choose **Exit** there.

</details>

<details>
<summary><b>Can I close the window of a download?</b></summary>

Yes, the download goes on. Double-click it in the list to open the window again. **Options > General** can switch these windows off.

</details>

<details>
<summary><b>Why does a download use only one connection?</b></summary>

The server decides: some servers don't allow more than one connection, or don't tell how large the file is. Such a download may also start again after a pause.

</details>

<details>
<summary><b>Can I move an unfinished download to another computer?</b></summary>

No. Copy the link and start it there.

</details>

<details>
<summary><b>My torrent does not start. What can I do?</b></summary>

It needs people who share it. Right-click it and choose **Ask for peers again**. If it keeps **Looking for peers**, probably nobody shares it now. With a VPN, check that the connection in **Options > Torrents** is on.

</details>

<details>
<summary><b>Can I download a film from Netflix or another streaming service?</b></summary>

No. Those videos are protected (DRM), and the app doesn't remove protection.

</details>

<details>
<summary><b>Windows or macOS warns me about the app. Is that normal?</b></summary>

Yes. The app isn't signed with a paid certificate. The [main page](../README.md#download) shows what to click, and how to check that you have the real file.

</details>

<details>
<summary><b>Is there a Safari extension?</b></summary>

No. On a Mac you can use Firefox, Zen, Chrome, Edge or Brave, or paste links in the app.

</details>

<details>
<summary><b>What does the app send over the internet?</b></summary>

Only what it needs: the downloads themselves, a question to GitHub for the newest version, and updates of yt-dlp. **Options > Streams** can switch the updates of yt-dlp off. Torrents also contact other people, the trackers of the torrent, and the public network that finds peers (DHT).

</details>
