//! Data folder of the app: `%APPDATA%\Pro Internet Manager` (Linux `~/.config/...`, macOS
//! `~/Library/Application Support/...`) with logs/pim.log, config.json, pim_restyle.json,
//! update.json and ytdlp_update.json.
//!
//! - 0.2.3 to 0.4.0 called it `Pro Internet Downloader`. 0.5.0 renames that folder once.
//! - Up to 0.2.2 the files were in `RustDownloadManager`, the folder of another download manager.
//!   Those are copied once and that folder is never changed.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub const DATA_DIR_NAME: &str = "Pro Internet Manager";
const OLD_DIR_NAME: &str = "Pro Internet Downloader";
const LEGACY_DIR_NAME: &str = "RustDownloadManager";
/// Files copied from the oldest folder (relative paths).
const MIGRATE: [&str; 5] = ["config.json", "pim_restyle.json", "update.json", "ytdlp_update.json", if cfg!(windows) { "logs\\pim.log" } else { "logs/pim.log" }];
const MARKER: &str = "migrated.json";

pub fn data_dir() -> PathBuf {
    crate::platform::config_base().join(DATA_DIR_NAME)
}

/// Path of an own file, e.g. `data_file("config.json")`.
pub fn data_file(name: &str) -> PathBuf {
    data_dir().join(name)
}

/// Creates the data folder and takes over (once) the files of an older version.
/// Returns log lines; called before the logger writes anything.
pub fn prepare() -> Vec<String> {
    prepare_in(&crate::platform::config_base())
}

fn prepare_in(base: &Path) -> Vec<String> {
    let mut lines = Vec::new();
    let dir = base.join(DATA_DIR_NAME);
    rename_old(&base.join(OLD_DIR_NAME), &dir, &mut lines);
    let fresh = !dir.exists();
    if let Err(e) = fs::create_dir_all(dir.join("logs")) {
        lines.push(format!("Data folder {} could not be created: {e}", dir.display()));
        return lines;
    }
    if fresh {
        lines.push(format!("Data folder created: {}", dir.display()));
    }
    if dir.join(MARKER).exists() {
        return lines;
    }
    let legacy = base.join(LEGACY_DIR_NAME);
    let mut copied = Vec::new();
    if legacy.is_dir() {
        for rel in MIGRATE {
            let from = legacy.join(rel);
            let to = dir.join(rel);
            if !from.is_file() {
                continue;
            }
            if to.exists() {
                lines.push(format!("Migration: {rel} already exists in the new folder, kept"));
                continue;
            }
            match fs::copy(&from, &to) {
                Ok(bytes) => {
                    lines.push(format!("Migration: copied {rel} ({bytes} bytes) from {}", legacy.display()));
                    copied.push(rel);
                }
                Err(e) => lines.push(format!("Migration: could not copy {rel}: {e}")),
            }
        }
        lines.push(format!("Migration: the files in {} are left unchanged", legacy.display()));
    }
    let marker = serde_json::json!({
        "from": legacy.display().to_string(),
        "copied": copied,
        "time": chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        "version": env!("CARGO_PKG_VERSION"),
    });
    let _ = fs::write(dir.join(MARKER), marker.to_string());
    lines
}

/// 0.5.0: `Pro Internet Downloader` becomes `Pro Internet Manager`. When the new folder is
/// already in use, only files that it does not have yet are moved. The updater of version 0.4.0
/// can still write a last line to its own log after this version has started: that line is added
/// to the new log at the next start, and the old folder is removed when nothing is left in it.
fn rename_old(old: &Path, new: &Path, lines: &mut Vec<String>) {
    if !old.is_dir() {
        return;
    }
    if !new.exists() && fs::rename(old, new).is_ok() {
        lines.push(format!("Data folder renamed: {} is now {}", old.display(), new.display()));
        return;
    }
    merge(old, new, lines);
    if !old.exists() {
        lines.push(format!("Data folder: {} was merged into {}", old.display(), new.display()));
    }
}

fn merge(from: &Path, to: &Path, lines: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(from) else { return };
    let _ = fs::create_dir_all(to);
    for entry in entries.flatten() {
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        if source.is_dir() {
            merge(&source, &target, lines);
        } else if !target.exists() {
            if fs::rename(&source, &target).is_err() && fs::copy(&source, &target).is_ok() {
                let _ = fs::remove_file(&source);
            }
        } else if entry.file_name() == "pim.log" {
            let text = fs::read(&source).unwrap_or_default();
            let added = fs::OpenOptions::new().append(true).open(&target).and_then(|mut log| log.write_all(&text));
            if added.is_ok() {
                let _ = fs::remove_file(&source);
            }
        } else if fs::read(&source).ok() == fs::read(&target).ok() || entry.file_name() == MARKER {
            let _ = fs::remove_file(&source);
        } else {
            lines.push(format!("Data folder: {} was kept, the new folder has its own", source.display()));
        }
    }
    let _ = fs::remove_dir(from);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pim-paths-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn put(base: &Path, file: &str, text: &str) {
        let path = base.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn renames_the_old_folder_and_adds_a_late_log_line() {
        let b = base("rename");
        put(&b, "Pro Internet Downloader/config.json", "old settings");
        put(&b, "Pro Internet Downloader/logs/pim.log", "one\n");
        put(&b, "Pro Internet Downloader/migrated.json", "{}");
        prepare_in(&b);
        assert!(!b.join("Pro Internet Downloader").exists());
        assert_eq!(fs::read_to_string(b.join("Pro Internet Manager/config.json")).unwrap(), "old settings");
        // the updater of 0.4.0 writes one more line
        put(&b, "Pro Internet Downloader/logs/pim.log", "two\n");
        prepare_in(&b);
        assert!(!b.join("Pro Internet Downloader").exists());
        assert_eq!(fs::read_to_string(b.join("Pro Internet Manager/logs/pim.log")).unwrap(), "one\ntwo\n");
        fs::remove_dir_all(b).unwrap();
    }

    #[test]
    fn never_overwrites_newer_settings() {
        let b = base("both");
        put(&b, "Pro Internet Manager/config.json", "new");
        put(&b, "Pro Internet Downloader/config.json", "old");
        put(&b, "Pro Internet Downloader/update.json", "u");
        prepare_in(&b);
        assert_eq!(fs::read_to_string(b.join("Pro Internet Manager/config.json")).unwrap(), "new");
        assert_eq!(fs::read_to_string(b.join("Pro Internet Manager/update.json")).unwrap(), "u");
        assert_eq!(fs::read_to_string(b.join("Pro Internet Downloader/config.json")).unwrap(), "old");
        fs::remove_dir_all(b).unwrap();
    }

    #[test]
    fn copies_from_the_oldest_folder_once() {
        let b = base("legacy");
        put(&b, "RustDownloadManager/config.json", "legacy");
        prepare_in(&b);
        assert_eq!(fs::read_to_string(b.join("Pro Internet Manager/config.json")).unwrap(), "legacy");
        fs::remove_file(b.join("Pro Internet Manager/config.json")).unwrap();
        prepare_in(&b);
        assert!(!b.join("Pro Internet Manager/config.json").exists() && b.join("RustDownloadManager/config.json").exists());
        fs::remove_dir_all(b).unwrap();
    }
}
