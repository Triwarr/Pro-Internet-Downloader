//! Small OS helpers so the rest of the app has one code path for Windows, Linux and macOS:
//! opening folders, files and web pages, reading the clipboard, and (Linux) the window backend.

use std::path::Path;
use std::process::Command;

/// Opens files, folders and web pages with the default app.
#[cfg(target_os = "macos")]
const OPENER: &str = "/usr/bin/open";
#[cfg(not(any(windows, target_os = "macos")))]
const OPENER: &str = "xdg-open";

#[cfg(not(windows))]
pub const MAC_BUNDLE_ID: &str = "io.github.triwarr.pro-internet-manager";

/// Open a folder (or a file with its default app).
pub fn open_path(path: &Path) {
    #[cfg(windows)]
    let result = Command::new("explorer").arg(path).spawn();
    #[cfg(not(windows))]
    let result = {
        // 0.6.0: without a desktop the browser of the app shows the folder.
        let path = path.to_path_buf();
        std::thread::spawn(move || {
            // Without a file manager xdg-open gives a folder to the web browser.
            #[cfg(target_os = "linux")]
            if path.is_dir() {
                let manager = Command::new("xdg-mime").args(["query", "default", "inode/directory"]).output();
                if !manager.is_ok_and(|o| !o.stdout.trim_ascii().is_empty()) {
                    *NOT_OPENED.lock().unwrap_or_else(|e| e.into_inner()) = Some(path);
                    return;
                }
            }
            let asked = std::time::Instant::now();
            let done = Command::new(OPENER).arg(&path).stderr(std::process::Stdio::null()).status();
            if !done.as_ref().is_ok_and(|s| s.success()) && asked.elapsed().as_secs() < 5 {
                crate::pimlog::warn(format!("No app of the system opened {}: {done:?}", path.display()));
                *NOT_OPENED.lock().unwrap_or_else(|e| e.into_inner()) = Some(path);
            }
        });
        Ok::<(), std::io::Error>(())
    };
    if let Err(error) = result {
        crate::pimlog::warn(format!("Could not open {}: {error}", path.display()));
    }
}

/// A file or folder that no app of the system could open.
#[cfg(not(windows))]
pub static NOT_OPENED: std::sync::Mutex<Option<std::path::PathBuf>> = std::sync::Mutex::new(None);

/// Show a file in its folder (Explorer /select on Windows; the file manager on Linux).
pub fn open_folder_select(path: &Path) {
    #[cfg(windows)]
    {
        let _ = Command::new("explorer").arg(format!("/select,{}", path.display())).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new(OPENER).arg("-R").arg(path).spawn();
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        // org.freedesktop.FileManager1.ShowItems selects the file in Dolphin, Nautilus, Nemo, ...
        let uri = format!("file://{}", path.display().to_string().replace(' ', "%20"));
        let shown = Command::new("dbus-send")
            .args([
                "--session",
                "--dest=org.freedesktop.FileManager1",
                "--type=method_call",
                "/org/freedesktop/FileManager1",
                "org.freedesktop.FileManager1.ShowItems",
                &format!("array:string:{uri}"),
                "string:",
            ])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !shown {
            open_path(path.parent().unwrap_or(path));
        }
    }
}

/// Open a web page in the default browser.
pub fn open_url(url: &str) {
    #[cfg(windows)]
    let result = Command::new("rundll32").arg("url.dll,FileProtocolHandler").arg(url).spawn();
    #[cfg(not(windows))]
    let result = Command::new(OPENER).arg(url).spawn();
    if let Err(error) = result {
        crate::pimlog::warn(format!("Could not open the browser: {error}"));
    }
}

/// Open a text file (the log) in a text editor. Returns false when nothing could be started.
pub fn open_text_file(path: &Path) -> bool {
    #[cfg(windows)]
    {
        Command::new("notepad.exe").arg(path).spawn().is_ok()
    }
    #[cfg(not(windows))]
    {
        Command::new(OPENER).arg(path).spawn().is_ok()
    }
}

/// 0.5.0: shut down or sleep. Returns when the system has accepted (or refused) the request.
/// `PIM_POWER_DRYRUN=1` (tests) only writes the action to the log.
pub fn power(shut_down: bool) -> Result<(), String> {
    if std::env::var_os("PIM_POWER_DRYRUN").is_some() {
        crate::pimlog::info(format!("Power (test, not done): {}", if shut_down { "shut down" } else { "sleep" }));
        return Ok(());
    }
    #[cfg(windows)]
    if !shut_down {
        // SAFETY: plain call without pointers.
        let ok = unsafe { windows_sys::Win32::System::Power::SetSuspendState(false, false, false) };
        return if ok { Ok(()) } else { Err(std::io::Error::last_os_error().to_string()) };
    }
    #[cfg(windows)]
    let (program, args): (&str, &[&str]) = ("shutdown.exe", &["/s", "/t", "0"]);
    #[cfg(target_os = "macos")]
    let (program, args): (&str, &[&str]) =
        if shut_down { ("/usr/bin/osascript", &["-e", "tell application \"System Events\" to shut down"]) } else { ("/usr/bin/pmset", &["sleepnow"]) };
    #[cfg(not(any(windows, target_os = "macos")))]
    let (program, args): (&str, &[&str]) = ("systemctl", if shut_down { &["poweroff"] } else { &["suspend"] });
    let mut command = Command::new(program);
    command.args(args).stdin(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let output = command.output().map_err(|e| format!("{program}: {e}"))?;
    if output.status.success() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&output.stderr);
    Err(text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("the system refused it").to_string())
}

/// Text on the system clipboard, if any.
#[cfg(windows)]
pub fn read_clipboard_text() -> Option<String> {
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    const CF_UNICODETEXT: u32 = 13;
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let mut out = None;
        let handle = GetClipboardData(CF_UNICODETEXT);
        if !handle.is_null() {
            let ptr = GlobalLock(handle) as *const u16;
            if !ptr.is_null() {
                let mut len = 0usize;
                while *ptr.add(len) != 0 && len < 1 << 20 {
                    len += 1;
                }
                out = Some(String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len)));
                GlobalUnlock(handle);
            }
        }
        CloseClipboard();
        out
    }
}

/// Text on the system clipboard, if any (X11 and Wayland).
#[cfg(not(windows))]
pub fn read_clipboard_text() -> Option<String> {
    arboard::Clipboard::new().ok()?.get_text().ok()
}

/// True when the window runs as a native Wayland client (set by `event_loop_hook`).
#[cfg(target_os = "linux")]
static NATIVE_WAYLAND: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);


/// Linux window backend. A Wayland client cannot hide its own window, which "close to tray"
/// needs, so when XWayland is available (DISPLAY is set) the app uses X11. Set
/// `PIM_WAYLAND=1` to force native Wayland (closing then minimizes instead of hiding).
#[cfg(target_os = "linux")]
pub fn event_loop_hook() -> Option<eframe::EventLoopBuilderHook> {
    let has_x = std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty());
    let has_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    let force_wayland = std::env::var("PIM_WAYLAND").is_ok_and(|v| v == "1");
    let use_x11 = has_x && !force_wayland;
    let wayland = !use_x11 && has_wayland;
    NATIVE_WAYLAND.store(wayland, std::sync::atomic::Ordering::SeqCst);
    crate::tray::set_wayland(wayland);
    crate::pimlog::info(format!("Window backend: {}", if use_x11 { "X11" } else if wayland { "Wayland" } else { "default" }));
    if use_x11 {
        Some(Box::new(|builder| {
            use winit::platform::x11::EventLoopBuilderExtX11 as _;
            builder.with_x11();
        }))
    } else {
        None
    }
}

#[cfg(not(windows))]
pub fn home() -> std::path::PathBuf {
    std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir)
}

/// Roaming settings base: `%APPDATA%` on Windows, `$XDG_CONFIG_HOME` (or `~/.config`) on Linux,
/// `~/Library/Application Support` on macOS.
pub fn config_base() -> std::path::PathBuf {
    #[cfg(windows)]
    {
        std::env::var_os("APPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir)
    }
    #[cfg(target_os = "macos")]
    {
        home().join("Library/Application Support")
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map(std::path::PathBuf::from).unwrap_or_else(|| home().join(".config"))
    }
}

/// Local (machine) data: `%LOCALAPPDATA%\ProInternetManager` on Windows,
/// `$XDG_DATA_HOME/ProInternetManager` (or `~/.local/share/ProInternetManager`) on Linux.
pub fn local_data_dir() -> Option<std::path::PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA").map(|p| std::path::PathBuf::from(p).join("ProInternetManager"))
    }
    #[cfg(target_os = "macos")]
    {
        Some(home().join("Library/Application Support/ProInternetManager"))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let base = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()).map(std::path::PathBuf::from).unwrap_or_else(|| home().join(".local").join("share"));
        Some(base.join("ProInternetManager"))
    }
}

/// Default download folder: `%USERPROFILE%\Downloads` on Windows; on Linux the XDG download
/// folder (`xdg-user-dir DOWNLOAD`, localized on e.g. Dutch systems), else `~/Downloads`.
pub fn default_download_dir() -> Option<std::path::PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("USERPROFILE").map(|p| std::path::PathBuf::from(p).join("Downloads"))
    }
    #[cfg(target_os = "macos")]
    {
        Some(home().join("Downloads"))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let home = home();
        let xdg = Command::new("xdg-user-dir")
            .arg("DOWNLOAD")
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|p| !p.is_empty() && std::path::Path::new(p) != home.as_path())
            .map(std::path::PathBuf::from);
        Some(xdg.unwrap_or_else(|| home.join("Downloads")))
    }
}

/// The `.app` folder this program runs from.
#[cfg(target_os = "macos")]
fn mac_app() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let app = exe.parent()?.parent()?.parent()?;
    app.extension().is_some_and(|e| e == "app").then(|| app.to_path_buf())
}

/// Start-up steps before any thread runs.
/// - Apps started from Finder do not get the PATH of the terminal: add the Homebrew folders.
/// - The user has allowed this app to run, but macOS keeps a "downloaded" mark on every file in
///   it and would ask again, or refuse, for the bundled tools: remove the mark from those.
#[cfg(target_os = "macos")]
pub fn prepare_mac() {
    let mut paths: Vec<std::path::PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    for dir in ["/opt/homebrew/bin", "/usr/local/bin"] {
        let dir = std::path::PathBuf::from(dir);
        if !paths.contains(&dir) {
            paths.push(dir);
        }
    }
    if let Ok(path) = std::env::join_paths(paths) {
        // SAFETY: called first in main, before other threads exist.
        unsafe { std::env::set_var("PATH", path) };
    }
    if let Some(app) = mac_app() {
        let tools = ["yt-dlp", "ffmpeg", "deno"].map(|t| app.join("Contents/MacOS").join(t));
        let _ = Command::new("/usr/bin/xattr").args(["-d", "com.apple.quarantine"]).args(tools).stderr(std::process::Stdio::null()).status();
    }
}

/// Copy of the Chromium extension in the data folder, renewed when the app has another version.
#[cfg(target_os = "macos")]
pub fn mac_extension_folder() -> Option<std::path::PathBuf> {
    static DONE: std::sync::OnceLock<Option<std::path::PathBuf>> = std::sync::OnceLock::new();
    fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            let dest = to.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                copy(&entry.path(), &dest)?;
            } else {
                std::fs::write(dest, std::fs::read(entry.path())?)?;
            }
        }
        Ok(())
    }
    DONE.get_or_init(|| {
        let from = mac_app()?.join("Contents/Resources/chromium-extension");
        let to = crate::paths::data_file("chromium-extension");
        let manifest = |dir: &Path| std::fs::read(dir.join("manifest.json")).ok();
        if manifest(&to).is_none() || manifest(&to) != manifest(&from) {
            if let Err(e) = copy(&from, &to) {
                crate::pimlog::warn(format!("Chromium extension folder: {e}"));
                return None;
            }
        }
        Some(to)
    })
    .clone()
}
