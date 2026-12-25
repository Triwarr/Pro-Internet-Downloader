//! 0.5.0: File > Import links (many addresses at once) and the limits in Options > Connection.

use egui::{RichText, vec2};

use super::*;
use crate::theme::*;

/// All http(s) addresses in a text, in order, each one once.
pub(crate) fn find_links(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for word in text.split(|c: char| c.is_whitespace() || "<>\"'`".contains(c)) {
        let lower = word.to_ascii_lowercase();
        let Some(start) = ["http://", "https://", "magnet:?"].iter().filter_map(|p| lower.find(p)).min() else { continue };
        let link = word[start..].trim_end_matches([',', ';', ')', ']', '}']);
        if reqwest::Url::parse(link).is_ok_and(|u| u.host_str().is_some() || u.scheme() == "magnet") && !found.iter().any(|f| f == link) {
            found.push(link.to_string());
        }
    }
    found
}

impl App {
    pub(crate) fn import_window(&mut self, ctx: &egui::Context) {
        let Some(mut text) = self.import.take() else { return };
        let (mut open, mut add, mut cancel) = (true, false, false);
        let links = find_links(&text);
        let known = links.iter().filter(|l| self.jobs.iter().any(|j| j.url == **l)).count();
        egui::Window::new(RichText::new("Import links").family(semibold()).size(15.0).color(TEXT()))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .frame(Self::modal_frame())
            .show(ctx, |ui| {
                ui.set_width(600.0);
                ui.label(RichText::new("Paste download links, one per line. Other text is ignored.").color(TEXT()));
                ui.add_space(6.0);
                egui::ScrollArea::vertical().id_salt("pim_import").max_height(230.0).show(ui, |ui| {
                    ui.add(egui::TextEdit::multiline(&mut text).desired_width(f32::INFINITY).desired_rows(11).font(egui::FontId::monospace(12.0)).margin(vec2(8.0, 6.0)));
                });
                ui.add_space(6.0);
                let mut count = format!("{} link(s) found", links.len());
                if known > 0 {
                    count.push_str(&format!(", {known} already in the list"));
                }
                ui.label(RichText::new(count).size(12.0).color(DIM()));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let new = links.len() - known;
                    add = ui.add_enabled_ui(new > 0, |ui| action_button(ui, &format!("Add {new} download(s)"), true)).inner.clicked();
                    if action_button(ui, "Open text file\u{2026}", false).clicked() {
                        self.browse(files_ui::Purpose::LinkList);
                    }
                    if let Some(path) = self.browser.picked_list.take() {
                        {
                            match fs::File::open(&path).and_then(|f| {
                                let mut bytes = Vec::new();
                                f.take(4 * 1024 * 1024).read_to_end(&mut bytes).map(|_| bytes)
                            }) {
                                Ok(bytes) => text = find_links(&String::from_utf8_lossy(&bytes)).join("\n"),
                                Err(error) => self.status = format!("The file could not be opened: {error}"),
                            }
                        }
                    }
                    if action_button(ui, "Paste", false).clicked() {
                        if let Some(clip) = platform::read_clipboard_text() {
                            if !text.is_empty() && !text.ends_with('\n') {
                                text.push('\n');
                            }
                            text.push_str(&clip);
                        }
                    }
                    cancel = action_button(ui, "Cancel", false).clicked();
                });
            });
        if add {
            let mut added = 0;
            for link in links {
                if !self.jobs.iter().any(|j| j.url == link) && self.add_url(link, Vec::new(), None) {
                    added += 1;
                }
            }
            if added > 0 {
                self.status = format!("{added} download(s) added.");
            }
        } else if open && !cancel {
            self.import = Some(text);
        }
    }

    /// Options > Connection: speed and connections per server.
    pub(crate) fn limit_options(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        let mut limited = self.speed_limit > 0;
        ui.horizontal(|ui| {
            if check_box(ui, &mut limited, "Limit the total download speed").changed() {
                self.speed_limit = if limited { 1024 } else { 0 };
                changed = true;
            }
            if self.speed_limit > 0 {
                changed |= ui.add(egui::DragValue::new(&mut self.speed_limit).range(10..=10_000_000).speed(16.0).suffix(" KB/s")).changed();
            }
        });
        ui.label(RichText::new("For all downloads together. A change also works for downloads that are running; YouTube takes it over at the next start, and streams (HLS, DASH) are not limited.").size(11.5).color(DIM()));
        ui.add_space(8.0);
        let mut limited = self.host_limit > 0;
        ui.horizontal(|ui| {
            if check_box(ui, &mut limited, "Limit the connections per server").changed() {
                self.host_limit = if limited { 8 } else { 0 };
                changed = true;
            }
            if self.host_limit > 0 {
                changed |= ui.add(egui::DragValue::new(&mut self.host_limit).range(1..=64)).changed();
            }
        });
        ui.label(RichText::new("For servers that refuse too many connections at once. Other connections wait for their turn.").size(11.5).color(DIM()));
        if changed {
            self.apply_limits();
            self.save_config();
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn links() {
        let text = "See https://a.example/x.zip, (http://b.example/y?z=1) and\r\nhttps://a.example/x.zip\n<a href=\"https://c.example/d.iso\">d</a>\nftp://no.example/f https:// plain";
        assert_eq!(super::find_links(text), ["https://a.example/x.zip", "http://b.example/y?z=1", "https://c.example/d.iso"]);
        assert!(super::find_links("").is_empty());
        assert_eq!(super::find_links("<a href=\"magnet:?xt=urn:btih:00\">x</a>"), ["magnet:?xt=urn:btih:00"]);
    }
}
