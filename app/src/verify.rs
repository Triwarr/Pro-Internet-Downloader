//! 0.5.0: SHA-256 of a finished download: calculate, copy, and compare with an expected value.

use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use egui::{RichText, vec2};

use super::*;
use crate::theme::*;

#[derive(Clone, Default)]
pub(crate) enum Hash {
    #[default]
    None,
    Running(u64, u64),
    Ready(String),
    Failed(String),
}

pub(crate) type Shared = Arc<Mutex<Hash>>;

pub(crate) fn get(shared: &Shared) -> Hash {
    shared.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn set(shared: &Shared, value: Hash) {
    *shared.lock().unwrap_or_else(|e| e.into_inner()) = value;
}

pub(crate) fn file_sha256(path: &std::path::Path, mut progress: impl FnMut(u64)) -> std::io::Result<String> {
    use sha2::Digest as _;
    let mut file = std::fs::File::open(path)?;
    let mut hash = sha2::Sha256::new();
    let mut buffer = vec![0u8; 1024 * 1024];
    let mut done = 0u64;
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
        done += count as u64;
        progress(done);
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn calculate(shared: &Shared, path: PathBuf) {
    set(shared, Hash::Running(0, 0));
    let shared = shared.clone();
    std::thread::spawn(move || {
        let total = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let result = file_sha256(&path, |done| set(&shared, Hash::Running(done, total)));
        match result {
            Ok(hash) => {
                pimlog::info(format!("SHA-256 of {}: {hash}", path.display()));
                set(&shared, Hash::Ready(hash));
            }
            Err(error) => {
                pimlog::error(format!("SHA-256 of {}: {error}", path.display()));
                set(&shared, Hash::Failed(if error.kind() == std::io::ErrorKind::NotFound { "The file is no longer in the download folder.".into() } else { format!("The file could not be read: {error}") }));
            }
        }
    });
}

#[derive(Debug, PartialEq)]
pub(crate) enum Expected {
    Empty,
    Hash(String),
    Wrong(&'static str),
}

/// Reads a pasted checksum: a bare hash, `sha256:<hash>` or a `<hash>  <file>` line.
pub(crate) fn parse_expected(text: &str) -> Expected {
    if text.trim().is_empty() {
        return Expected::Empty;
    }
    let words = || text.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| w.chars().all(|c| c.is_ascii_hexdigit()));
    if let Some(hash) = words().find(|w| w.len() == 64) {
        return Expected::Hash(hash.to_ascii_lowercase());
    }
    Expected::Wrong(match words().map(str::len).max() {
        Some(32) => "This looks like an MD5 checksum. A SHA-256 has 64 characters.",
        Some(40) => "This looks like a SHA-1 checksum. A SHA-256 has 64 characters.",
        Some(128) => "This looks like a SHA-512 checksum. A SHA-256 has 64 characters.",
        _ => "This is not a SHA-256. It has 64 characters: 0-9 and a-f.",
    })
}

/// Section in the progress window. Before the download is finished only the expected value can be
/// filled in; it is then compared as soon as the file is complete.
pub(crate) fn section(ui: &mut egui::Ui, job: &Job) {
    let state = get(&job.hash);
    let finished = job.status() == Status::Done;
    let mut expected = job.expected();
    if finished && matches!(state, Hash::None) {
        calculate(&job.hash, job.dest.join(&job.name));
    }
    card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 5.0;
        ui.horizontal(|ui| {
            ui.label(RichText::new("SHA-256").family(semibold()).size(12.5).color(TEXT()));
            if let Hash::Ready(hash) = &state {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if action_button(ui, "Copy", false).clicked() {
                        ui.ctx().copy_text(hash.clone());
                    }
                });
            }
        });
        match &state {
            _ if !finished => {}
            Hash::None | Hash::Running(..) => {
                let part = match state {
                    Hash::Running(done, total) if total > 0 => done as f32 / total as f32,
                    _ => 0.0,
                };
                let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 16.0), egui::Sense::hover());
                paint_progress(ui, area, Some(part), &format!("{:.0}%", part * 100.0));
                ui.ctx().request_repaint_after(Duration::from_millis(100));
            }
            Hash::Ready(hash) => {
                ui.add(egui::Label::new(RichText::new(hash).monospace().size(11.5).color(TEXT())).wrap());
            }
            Hash::Failed(error) => {
                ui.add(egui::Label::new(RichText::new(error).size(12.0).color(ERR())).wrap());
                if action_button(ui, "Try again", false).clicked() {
                    set(&job.hash, Hash::None);
                }
            }
        }
        ui.add_space(2.0);
        let edit = ui.add(
            egui::TextEdit::singleline(&mut expected)
                .desired_width(f32::INFINITY)
                .hint_text("Paste the checksum from the website to compare")
                .font(egui::FontId::monospace(11.5))
                .margin(vec2(8.0, 6.0)),
        );
        if edit.changed() {
            *job.expected.lock().unwrap_or_else(|e| e.into_inner()) = expected.clone();
        }
        let (text, color) = match (parse_expected(&expected), &state) {
            (Expected::Wrong(reason), _) => (reason.to_string(), WARN()),
            (Expected::Hash(want), Hash::Ready(hash)) if want == *hash => ("\u{2714} The checksum matches. The file is complete and unchanged.".into(), OK()),
            (Expected::Hash(_), Hash::Ready(_)) => ("\u{2716} The checksum does not match. Do not use this file; download it again.".into(), ERR()),
            (Expected::Hash(_), _) if !finished => ("Compared as soon as the download is finished.".into(), DIM()),
            _ => return,
        };
        ui.add(egui::Label::new(RichText::new(text).family(semibold()).size(12.5).color(color)).wrap());
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expected() {
        let hash = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(parse_expected("  "), Expected::Empty);
        for text in [hash.to_string(), format!("sha256:{hash}"), format!("{}  file.iso\n", hash.to_uppercase()), format!("SHA256 (dead-beef.iso) = {hash}")] {
            assert_eq!(parse_expected(&text), Expected::Hash(hash.into()), "{text}");
        }
        assert!(matches!(parse_expected(&hash[..63]), Expected::Wrong(_)));
        assert!(matches!(parse_expected("d41d8cd98f00b204e9800998ecf8427e"), Expected::Wrong(t) if t.contains("MD5")));
    }

    #[test]
    fn known_hash() {
        let path = std::env::temp_dir().join(format!("pim-hash-{}", std::process::id()));
        std::fs::write(&path, b"abc").unwrap();
        assert_eq!(file_sha256(&path, |_| {}).unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        std::fs::remove_file(path).unwrap();
    }
}
