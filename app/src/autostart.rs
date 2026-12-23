//! Pro Internet Manager: "Start with Windows" (per-user Run key, no admin, no extra crates).
//! HKCU\Software\Microsoft\Windows\CurrentVersion\Run, value "ProInternetManager" =
//! "<current exe>" --minimized. Only this one value is ever written or deleted.
//! The state is read from the registry (not stored in config.json).

#[cfg(windows)]
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(windows)]
const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const VALUE_NAME: &str = "ProInternetManager";

/// Set by `--demo`: previews never write to the registry.
static DEMO: AtomicBool = AtomicBool::new(false);
/// Cached checkbox state, refreshed each time the Options window opens.
static ENABLED: AtomicBool = AtomicBool::new(false);
static WAS_OPEN: AtomicBool = AtomicBool::new(false);
static START_MINIMIZED: AtomicBool = AtomicBool::new(false);
/// Last registry error, shown under the checkbox.
static LAST_ERROR: Mutex<Option<String>> = Mutex::new(None);

pub fn set_demo(demo: bool) {
    DEMO.store(demo, Ordering::Relaxed);
}

pub fn is_demo() -> bool {
    DEMO.load(Ordering::Relaxed)
}

pub fn set_start_minimized(on: bool) {
    START_MINIMIZED.store(on, Ordering::Relaxed);
}

/// True once (first frame) when started with `--minimized`.
pub fn take_start_minimized() -> bool {
    START_MINIMIZED.swap(false, Ordering::Relaxed)
}

pub fn last_error() -> Option<String> {
    LAST_ERROR.lock().ok().and_then(|e| e.clone())
}

#[cfg(windows)]
fn reg() -> Command {
    let mut command = Command::new("reg");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    command
}

/// True when the Run value exists.
#[cfg(windows)]
pub fn is_enabled() -> bool {
    reg()
        .args(["query", RUN_KEY, "/v", VALUE_NAME])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Enable (write the Run value) or disable (delete only that value).
#[cfg(windows)]
pub fn set_enabled(enabled: bool) -> Result<(), String> {
    if enabled {
        let exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
        let data = format!("\"{}\" --minimized", exe.display());
        let out = reg()
            .args(["add", RUN_KEY, "/v", VALUE_NAME, "/t", "REG_SZ", "/d", &data, "/f"])
            .output()
            .map_err(|e| format!("reg add: {e}"))?;
        if !out.status.success() {
            return Err(format!("reg add failed: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
    } else if is_enabled() {
        let out = reg()
            .args(["delete", RUN_KEY, "/v", VALUE_NAME, "/f"])
            .output()
            .map_err(|e| format!("reg delete: {e}"))?;
        if !out.status.success() {
            return Err(format!("reg delete failed: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
    }
    Ok(())
}

/// Linux: `~/.config/autostart/pro-internet-manager.desktop` (XDG autostart, used by KDE,
/// GNOME, XFCE, ...). macOS: a launch agent, `~/Library/LaunchAgents/<id>.plist`.
/// Only this one file is ever written or deleted.
#[cfg(not(windows))]
fn desktop_file() -> std::path::PathBuf {
    if cfg!(target_os = "macos") {
        return crate::platform::home().join("Library/LaunchAgents").join(format!("{}.plist", crate::platform::MAC_BUNDLE_ID));
    }
    crate::platform::config_base().join("autostart").join("pro-internet-manager.desktop")
}

#[cfg(not(windows))]
fn launch_agent(exe: &str) -> String {
    let exe = exe.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let id = crate::platform::MAC_BUNDLE_ID;
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>{id}</string>
	<key>AssociatedBundleIdentifiers</key>
	<string>{id}</string>
	<key>ProgramArguments</key>
	<array>
		<string>{exe}</string>
		<string>--minimized</string>
	</array>
	<key>RunAtLoad</key>
	<true/>
	<key>ProcessType</key>
	<string>Interactive</string>
</dict>
</plist>
"#
    )
}

/// True when the autostart entry exists.
#[cfg(not(windows))]
pub fn is_enabled() -> bool {
    desktop_file().is_file()
}

/// Enable (write the autostart entry) or disable (delete only that file).
#[cfg(not(windows))]
pub fn set_enabled(enabled: bool) -> Result<(), String> {
    let path = desktop_file();
    if enabled {
        let exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
        let exe_text = exe.display().to_string().replace('\\', "\\\\").replace('"', "\\\"");
        let desktop = format!(
            "[Desktop Entry]\nType=Application\nName=Pro Internet Manager\nComment=Download manager\nExec=\"{exe_text}\" --minimized\nIcon=pro-internet-manager\nTerminal=false\nX-GNOME-Autostart-enabled=true\n"
        );
        let text = if cfg!(target_os = "macos") { launch_agent(&exe.display().to_string()) } else { desktop };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
        }
        std::fs::write(&path, text).map_err(|e| format!("could not write {}: {e}", path.display()))?;
    } else if path.exists() {
        std::fs::remove_file(&path).map_err(|e| format!("could not delete {}: {e}", path.display()))?;
    }
    Ok(())
}

/// Call every frame with the Options window state; re-reads the registry when it opens.
pub fn sync_on_open(open: bool) {
    let was = WAS_OPEN.swap(open, Ordering::Relaxed);
    if open && !was {
        ENABLED.store(is_enabled(), Ordering::Relaxed);
    }
}

pub fn cached() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Checkbox changed: apply to the registry (skipped in demo), then re-read the real state.
pub fn toggle(enabled: bool) {
    if is_demo() {
        ENABLED.store(enabled, Ordering::Relaxed);
        return;
    }
    let result = set_enabled(enabled);
    ENABLED.store(is_enabled(), Ordering::Relaxed);
    if let Ok(mut slot) = LAST_ERROR.lock() {
        *slot = result.err();
    }
}
