//! 0.6.0: magnet links and .torrent files from the system: making this the app for them, and
//! handing them to the copy that is already running.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
#[cfg(not(target_os = "macos"))]
use std::process::Command;
use std::time::Duration;

/// A file name on the command line becomes a full path; links stay as they are.
pub(crate) fn absolute(argument: &str) -> String {
    let file = argument.strip_prefix("file://").map(crate::download::percent_decode).unwrap_or_else(|| argument.to_string());
    match std::path::absolute(&file) {
        Ok(path) if Path::new(&file).is_file() => path.display().to_string(),
        _ => argument.to_string(),
    }
}

/// Sends a link to the running copy, the same way as the browser extension.
pub(crate) fn hand_over(link: &str) {
    let body = serde_json::json!({ "url": link }).to_string();
    // The other copy may still be starting.
    for _ in 0..30 {
        let sent = TcpStream::connect(("127.0.0.1", crate::api_port())).and_then(|mut stream| {
            stream.set_read_timeout(Some(Duration::from_secs(5)))?;
            write!(stream, "POST /add HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())?;
            let mut answer = String::new();
            stream.read_to_string(&mut answer)?;
            Ok(answer)
        });
        if let Ok(answer) = sent {
            if !answer.starts_with("HTTP/1.1 200") {
                crate::pimlog::warn(format!("The running copy did not accept {}", crate::pimlog::short_url(link)));
            }
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    crate::pimlog::warn("The running copy could not be reached");
}

#[cfg(target_os = "linux")]
const DESKTOP: &str = "pro-internet-manager.desktop";
#[cfg(target_os = "linux")]
const TYPES: &str = "x-scheme-handler/magnet;application/x-bittorrent;";

/// Adds what is missing for magnet links to the menu entry, or makes a new entry.
#[cfg(target_os = "linux")]
fn desktop_entry(old: Option<String>, exe: &str) -> String {
    let old = old.unwrap_or_else(|| {
        format!("[Desktop Entry]\nType=Application\nName=Pro Internet Manager\nGenericName=Download Manager\nComment=Download files, videos and torrents\nExec=\"{exe}\"\nIcon=pro-internet-manager\nTerminal=false\nCategories=Network;FileTransfer;\nStartupWMClass=pro-internet-manager\nStartupNotify=true\n")
    });
    let mut out = String::new();
    for line in old.lines().filter(|l| !l.starts_with("MimeType=")) {
        out.push_str(line);
        if line.starts_with("Exec=") && !line.contains("%") {
            out.push_str(" %U");
        }
        out.push('\n');
        if line.starts_with("Exec=") {
            out.push_str(&format!("MimeType={TYPES}\n"));
        }
    }
    out
}

/// Makes this the app for magnet links and .torrent files, for this user. Returns what to tell.
#[cfg(target_os = "linux")]
pub(crate) fn register() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let data = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()).map(std::path::PathBuf::from).unwrap_or_else(|| crate::platform::home().join(".local/share"));
    let folder = data.join("applications");
    let file = folder.join(DESKTOP);
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    std::fs::write(&file, desktop_entry(std::fs::read_to_string(&file).ok(), &exe.display().to_string())).map_err(|e| e.to_string())?;
    let _ = Command::new("update-desktop-database").arg(&folder).status();
    for kind in TYPES.split(';').filter(|t| !t.is_empty()) {
        let done = Command::new("xdg-mime").args(["default", DESKTOP, kind]).status().map_err(|e| format!("xdg-mime: {e}"))?;
        if !done.success() {
            return Err(format!("xdg-mime did not accept {kind}"));
        }
    }
    Ok("Magnet links and torrent files now open with Pro Internet Manager.".into())
}

#[cfg(windows)]
pub(crate) fn register() -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?.display().to_string();
    let command = format!("\"{exe}\" \"%1\"");
    let icon = format!("\"{exe}\",0");
    let classes = r"HKCU\Software\Classes";
    let capabilities = r"HKCU\Software\ProInternetManager\Capabilities";
    let add = |key: String, name: Option<&str>, value: &str| -> Result<(), String> {
        let mut reg = Command::new("reg");
        reg.creation_flags(0x08000000).args(["add", &key]);
        match name {
            Some(name) => reg.args(["/v", name]),
            None => reg.arg("/ve"),
        };
        let out = reg.args(["/t", "REG_SZ", "/d", value, "/f"]).output().map_err(|e| format!("reg add: {e}"))?;
        if out.status.success() { Ok(()) } else { Err(format!("reg add: {}", String::from_utf8_lossy(&out.stderr).trim())) }
    };
    for (id, text) in [("ProInternetManager.magnet", "Magnet link"), ("ProInternetManager.torrent", "Torrent file")] {
        add(format!(r"{classes}\{id}"), None, text)?;
        add(format!(r"{classes}\{id}\DefaultIcon"), None, &icon)?;
        add(format!(r"{classes}\{id}\shell\open\command"), None, &command)?;
    }
    add(format!(r"{classes}\ProInternetManager.magnet"), Some("URL Protocol"), "")?;
    // Without another torrent app these are enough; otherwise Windows lets only the user choose.
    add(format!(r"{classes}\magnet"), None, "URL:magnet")?;
    add(format!(r"{classes}\magnet"), Some("URL Protocol"), "")?;
    add(format!(r"{classes}\magnet\shell\open\command"), None, &command)?;
    add(format!(r"{classes}\.torrent"), None, "ProInternetManager.torrent")?;
    add(format!(r"{classes}\.torrent\OpenWithProgids"), Some("ProInternetManager.torrent"), "")?;
    add(capabilities.into(), Some("ApplicationName"), "Pro Internet Manager")?;
    add(capabilities.into(), Some("ApplicationDescription"), "Downloads files, videos and torrents")?;
    add(format!(r"{capabilities}\UrlAssociations"), Some("magnet"), "ProInternetManager.magnet")?;
    add(format!(r"{capabilities}\FileAssociations"), Some(".torrent"), "ProInternetManager.torrent")?;
    add(r"HKCU\Software\RegisteredApplications".into(), Some("Pro Internet Manager"), r"Software\ProInternetManager\Capabilities")?;
    // SAFETY: no pointers. 0x08000000 = SHCNE_ASSOCCHANGED.
    unsafe { windows_sys::Win32::UI::Shell::SHChangeNotify(0x08000000, 0, std::ptr::null(), std::ptr::null()) };
    let chosen = |key: &str| Command::new("reg").creation_flags(0x08000000).args(["query", key, "/v", "ProgId"]).output().is_ok_and(|o| o.status.success() && !String::from_utf8_lossy(&o.stdout).contains("ProInternetManager"));
    if chosen(r"HKCU\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\magnet\UserChoice") || chosen(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.torrent\UserChoice") {
        crate::platform::open_url("ms-settings:defaultapps?registeredAppUser=Pro Internet Manager");
        return Ok("Windows uses another app for these now. Choose Pro Internet Manager in the window that opened.".into());
    }
    Ok("Magnet links and torrent files now open with Pro Internet Manager.".into())
}

#[cfg(target_os = "macos")]
pub(crate) fn register() -> Result<String, String> {
    crate::tray::default_app()?;
    Ok("Magnet links and torrent files now open with Pro Internet Manager.".into())
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    #[test]
    fn menu_entry() {
        let old = "[Desktop Entry]\nName=X\nExec=\"/a b/pim\"\nMimeType=old;\nIcon=i\n";
        let new = super::desktop_entry(Some(old.into()), "/other");
        assert_eq!(new, "[Desktop Entry]\nName=X\nExec=\"/a b/pim\" %U\nMimeType=x-scheme-handler/magnet;application/x-bittorrent;\nIcon=i\n");
        assert_eq!(super::desktop_entry(Some(new.clone()), "/other"), new);
        assert!(super::desktop_entry(None, "/x y/pim").contains("Exec=\"/x y/pim\" %U\n"));
    }
}
