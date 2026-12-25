//! 0.6.0: the "Torrents" tab, the window that adds a torrent, its menu and its options.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use egui::{Color32, Rect, RichText, Sense, Stroke, pos2, vec2};

use super::*;
use crate::theme::*;
use crate::torrents::{Found, Share, Source, Torrent};

#[derive(Default)]
pub(crate) struct State {
    url: String,
    adding: VecDeque<Adding>,
    pub(crate) delete_files: bool,
}

impl State {
    pub(crate) fn is_open(&self) -> bool {
        !self.adding.is_empty()
    }

    /// The folder that was picked for the torrent in the window.
    pub(crate) fn set_folder(&mut self, folder: PathBuf) {
        if let Some(adding) = self.adding.front_mut() {
            adding.folder = folder.display().to_string();
        }
    }
}

enum Step {
    /// The user has to know first that other people can see the IP address.
    Notice,
    Loading,
    Ready(Box<Found>),
    Failed(String),
}

struct Adding {
    source: Source,
    step: Arc<Mutex<Step>>,
    cancel: Arc<AtomicBool>,
    folder: String,
    chosen: Vec<bool>,
    filter: String,
    /// Other files for this download that is already in the list.
    edit: Option<u64>,
}

impl Drop for Adding {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::SeqCst);
    }
}

fn load(adding: &Adding, ctx: Option<egui::Context>) {
    let (source, step, cancel) = (adding.source.clone(), adding.step.clone(), adding.cancel.clone());
    *step.lock().unwrap_or_else(|e| e.into_inner()) = Step::Loading;
    thread::spawn(move || {
        let result = torrents::inspect(&source, &cancel);
        *step.lock().unwrap_or_else(|e| e.into_inner()) = match result {
            Ok(found) => Step::Ready(Box::new(found)),
            Err(error) => {
                pimlog::warn(format!("Torrent not added: {}: {error}", source.label()));
                Step::Failed(error)
            }
        };
        if let Some(ctx) = ctx {
            ctx.request_repaint();
        }
    });
}

impl App {
    pub(crate) fn show_tab(&mut self, tab: Tab) {
        if self.tab != tab {
            self.tab = tab;
            self.filter = Filter::All;
            self.selection.clear();
            self.search.clear();
        }
    }

    /// The two tabs at the top left.
    pub(crate) fn tab_row(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for (tab, label, kind) in [(Tab::Downloads, "Downloads", Icon::Down), (Tab::Torrents, "Torrents", Icon::Magnet)] {
                let count = self.jobs.iter().filter(|j| j.torrent.is_some() == (tab == Tab::Torrents)).count();
                let on = self.tab == tab;
                let text = ui.painter().layout_no_wrap(label.into(), egui::FontId::new(13.5, semibold()), if on { TEXT() } else { DIM() });
                let number = ui.painter().layout_no_wrap(count.to_string(), egui::FontId::new(11.0, semibold()), if on { ACCENT_TEXT() } else { TEXT2() });
                let badge = (number.size().x + 12.0).max(22.0);
                let (rect, resp) = ui.allocate_exact_size(vec2(text.size().x + badge + 58.0, 32.0), Sense::click());
                resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, label));
                let p = ui.painter();
                let (fill, border) = if on {
                    (alpha(ACCENT(), 34), alpha(ACCENT(), 190))
                } else if resp.hovered() {
                    (BTN_HOVER(), BTN_BORDER())
                } else {
                    (alpha(CARD(), 230), CARD_BORDER())
                };
                p.rect(rect, 10.0, fill, Stroke::new(1.0, border), egui::StrokeKind::Inside);
                if on {
                    p.rect_filled(Rect::from_min_max(pos2(rect.left() + 12.0, rect.bottom() - 2.5), pos2(rect.right() - 12.0, rect.bottom())), 1.0, ACCENT());
                }
                let cy = rect.center().y;
                icon(p, kind, Rect::from_center_size(pos2(rect.left() + 21.0, cy), vec2(18.0, 18.0)), if on { ACCENT() } else { DIM() });
                let right = rect.left() + 38.0 + text.size().x + 8.0;
                p.galley(pos2(rect.left() + 38.0, cy - text.size().y / 2.0), text, TEXT());
                let r = Rect::from_min_size(pos2(right, cy - 9.0), vec2(badge, 18.0));
                p.rect_filled(r, 9.0, if on { ACCENT() } else { BTN() });
                p.galley(r.center() - number.size() / 2.0, number, TEXT());
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    self.show_tab(tab);
                }
            }
        });
    }

    pub(crate) fn torrent_address(&mut self, ui: &mut egui::Ui) {
        egui::Grid::new("torrent_address").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
            field_label(ui, "Link");
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 244.0).max(180.0);
                let edit = ui.add_sized([w, 32.0], egui::TextEdit::singleline(&mut self.torrent_ui.url).id(egui::Id::unique("pim_torrent")).hint_text("magnet:?xt=\u{2026} or https://example.com/file.torrent").margin(vec2(10.0, 7.0)));
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.add_sized([106.0, 32.0], button_widget("Open file\u{2026}", false, 13.0)).on_hover_text("Open a .torrent file").clicked() {
                    self.browse(files_ui::Purpose::Torrent);
                }
                if ui.add_sized([124.0, 32.0], button_widget("Add torrent", true, 13.0)).clicked() || (enter && !self.torrent_ui.url.trim().is_empty()) {
                    self.add_torrent_clicked();
                }
            });
            ui.end_row();
            field_label(ui, "Save to");
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 104.0).max(160.0);
                if ui.add_sized([w, 30.0], egui::TextEdit::singleline(&mut self.folder_text).margin(vec2(10.0, 6.0))).lost_focus() {
                    let folder = PathBuf::from(self.folder_text.trim());
                    if folder.is_dir() {
                        self.folder = folder;
                        self.save_config();
                    } else {
                        self.folder_text = self.folder.display().to_string();
                    }
                }
                if ui.add_sized([92.0, 30.0], button_widget("Browse", false, 13.0)).clicked() {
                    self.browse(files_ui::Purpose::DownloadFolder);
                }
            });
            ui.end_row();
        });
    }

    /// Button "Add torrent": the link in the field, or else a file.
    pub(crate) fn add_torrent_clicked(&mut self) {
        let text = self.torrent_ui.url.trim().to_string();
        if text.is_empty() {
            self.browse(files_ui::Purpose::Torrent);
            return;
        }
        // Every web link is accepted here: many do not end with ".torrent".
        let source = Source::of(&text, Vec::new()).or_else(|| (text.starts_with("http://") || text.starts_with("https://")).then(|| Source::Link(text, Vec::new())));
        match source {
            Some(source) => {
                self.torrent_ui.url.clear();
                self.add_torrent(source);
            }
            None => self.status = "This is not a magnet link or a link to a .torrent file.".into(),
        }
    }

    pub(crate) fn no_torrents(&mut self, ui: &mut egui::Ui) {
        ui.add_space(24.0);
        ui.vertical_centered(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
            icon(ui.painter(), Icon::Magnet, r, ACCENT());
            ui.label(RichText::new("No torrents yet").family(semibold()).size(17.0).color(TEXT()));
            ui.label(RichText::new("Paste a magnet link above, open a .torrent file, or drop one on this window.").color(DIM()));
            ui.add_space(8.0);
            if ui.add_sized([250.0, 36.0], button_widget("Open a torrent file\u{2026}", true, 13.5)).clicked() {
                self.browse(files_ui::Purpose::Torrent);
            }
            ui.add_space(12.0);
            ui.label(RichText::new("Tip: Options > Torrents makes this the app for all magnet links and torrent files.").size(11.5).color(DIM()));
        });
    }

    /// Opens the window where the files are chosen.
    pub(crate) fn add_torrent(&mut self, source: Source) {
        pimlog::info(format!("Torrent: {}", source.label()));
        self.show_tab(Tab::Torrents);
        crate::tray::show_main();
        if self.torrent_ui.adding.len() >= 50 {
            self.status = "Too many torrents are waiting to be added.".into();
            return;
        }
        let adding = Adding {
            source,
            step: Arc::new(Mutex::new(Step::Notice)),
            cancel: Default::default(),
            folder: self.folder.display().to_string(),
            chosen: Vec::new(),
            filter: String::new(),
            edit: None,
        };
        if torrents::settings().notice_read {
            load(&adding, None);
        }
        self.torrent_ui.adding.push_back(adding);
    }

    fn choose_files(&mut self, job: &Job) {
        let Some(torrent) = &job.torrent else { return };
        let found = Found { name: job.name.clone(), hash: torrent.hash.clone(), files: torrent.files.clone(), single: torrent.single, bytes: Vec::new(), magnet: String::new() };
        self.torrent_ui.adding.push_front(Adding {
            source: Source::Magnet(job.url.clone()),
            step: Arc::new(Mutex::new(Step::Ready(Box::new(found)))),
            cancel: Default::default(),
            folder: job.dest.display().to_string(),
            chosen: (0..torrent.files.len()).map(|i| torrent.chosen.contains(&i)).collect(),
            filter: String::new(),
            edit: Some(job.id),
        });
    }

    pub(crate) fn torrent_windows(&mut self, ctx: &egui::Context) {
        let Some(mut adding) = self.torrent_ui.adding.pop_front() else { return };
        let waiting = self.torrent_ui.adding.len();
        let step = adding.step.clone();
        let mut step = step.lock().unwrap_or_else(|e| e.into_inner());
        let (mut open, mut close, mut add, mut read) = (true, false, false, false);
        let mut browse = false;
        egui::Window::new(RichText::new(if adding.edit.is_some() { "Choose files" } else { "Add torrent" }).family(semibold()).size(15.0).color(TEXT()))
            .id(egui::Id::unique("pim_add_torrent"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .frame(Self::modal_frame())
            .show(ctx, |ui| {
                ui.set_width(640.0);
                if let Step::Ready(found) = &*step {
                    let name = truncated(ui, &found.name, 15.0, TEXT(), 620.0, true);
                    ui.add(egui::Label::new(name).sense(Sense::hover())).on_hover_text(&found.name);
                } else {
                    let label = adding.source.label();
                    let name = truncated(ui, &label, 15.0, TEXT(), 620.0, true);
                    ui.add(egui::Label::new(name).sense(Sense::hover())).on_hover_text(label);
                }
                ui.add_space(6.0);
                match &*step {
                    Step::Notice => {
                        ui.label(RichText::new("Good to know, before your first torrent").family(semibold()).color(ACCENT()));
                        ui.label(RichText::new("With a torrent you download from other people, and they can see your IP address.").color(TEXT()));
                        ui.label(RichText::new("While you download, parts of it are also uploaded to others. That stops when the download is finished; Options > Torrents can change this.").color(TEXT()));
                        ui.label(RichText::new("Sharing work that is protected by copyright without permission is against the law in most countries.").color(TEXT()));
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            read = action_button(ui, "Continue", true).clicked();
                            close = action_button(ui, "Cancel", false).clicked();
                        });
                    }
                    Step::Loading => {
                        ui.horizontal(|ui| {
                            ui.add(egui::Spinner::new().size(16.0).color(ACCENT()));
                            ui.label(RichText::new("Getting the list of files\u{2026}").color(TEXT()));
                        });
                        if matches!(adding.source, Source::Magnet(_)) {
                            ui.label(RichText::new("For a magnet link it comes from other people. That can take a minute, or longer when nobody shares it.").size(11.5).color(DIM()));
                        }
                        ui.add_space(10.0);
                        close = action_button(ui, "Cancel", false).clicked();
                    }
                    Step::Failed(error) => {
                        ui.add(egui::Label::new(RichText::new(error).color(ERR())).wrap());
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if action_button(ui, "Try again", true).clicked() {
                                read = true;
                            }
                            close = action_button(ui, "Close", false).clicked();
                        });
                    }
                    Step::Ready(found) => {
                        let edit = adding.edit;
                        let known = self.jobs.iter().any(|j| j.torrent.as_ref().is_some_and(|t| t.hash == found.hash) && Some(j.id) != edit);
                        let (a, c, b) = file_choice(ui, found, &mut adding, known);
                        (add, close, browse) = (a, c, b);
                    }
                }
                if waiting > 0 {
                    ui.add_space(6.0);
                    ui.label(RichText::new(format!("{waiting} more after this one")).size(11.5).color(DIM()));
                }
            });
        if read {
            *step = Step::Loading;
            let mut settings = torrents::settings();
            if !settings.notice_read {
                settings.notice_read = true;
                torrents::set_settings(settings);
                self.save_config();
            }
            drop(step);
            load(&adding, Some(ctx.clone()));
            for other in &self.torrent_ui.adding {
                if matches!(*other.step.lock().unwrap_or_else(|e| e.into_inner()), Step::Notice) {
                    load(other, Some(ctx.clone()));
                }
            }
        } else if add {
            let Step::Ready(found) = &*step else { return };
            let chosen: Vec<usize> = adding.chosen.iter().enumerate().filter(|(_, on)| **on).map(|(i, _)| i).collect();
            if let Some(id) = adding.edit {
                if let Some(job) = self.jobs.iter_mut().find(|j| j.id == id) {
                    torrents::choose_again(job, chosen);
                    start(job);
                }
                return;
            }
            let folder = PathBuf::from(adding.folder.trim());
            match torrents::new_job(found, chosen, &folder) {
                Ok(job) => {
                    pimlog::info(format!("Torrent queued: '{}' in {}, {} of {} files", job.name, folder.display(), job.torrent.as_ref().map_or(0, |t| t.chosen.len()), found.files.len()));
                    self.jobs.push(job);
                    self.status = if self.auto_start { "Torrent added.".into() } else { "Torrent added; auto-start is off.".into() };
                    if self.auto_start {
                        self.schedule();
                    }
                }
                Err(error) => {
                    self.status = format!("The folder cannot be used: {}", short_reason(&error.to_string()));
                    pimlog::error(format!("Torrent not added, {}: {error}", folder.display()));
                    drop(step);
                    self.torrent_ui.adding.push_front(adding);
                }
            }
            return;
        } else {
            drop(step);
        }
        if open && !close {
            self.torrent_ui.adding.push_front(adding);
        }
        if browse {
            self.browse(files_ui::Purpose::TorrentFolder);
        }
    }

    /// .torrent files that are dropped on the window.
    pub(crate) fn dropped_files(&mut self, ctx: &egui::Context) {
        let files: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        for file in files {
            match Source::of(&file.display().to_string(), Vec::new()) {
                Some(source) => self.add_torrent(source),
                None => self.status = "Only .torrent files can be dropped here.".into(),
            }
        }
    }

    /// Actions of the torrent menu and buttons; false = not one of these.
    pub(crate) fn torrent_action(&mut self, job: &Job, action: &str) -> bool {
        match action {
            "share" if torrents::settings().share == Share::Never => self.status = "Uploading is switched off in Options > Torrents.".into(),
            "share" => torrents::share(job),
            "unshare" => torrents::stop_sharing(job),
            "check" => torrents::check_again(job),
            "peers" => {
                torrents::ask_again(job);
                self.status = "Asking for peers again\u{2026}".into();
            }
            "choose" => self.choose_files(job),
            "details" => self.progress.show(job.id),
            "open-file" => crate::platform::open_path(&job.dest.join(&job.name)),
            "export" => self.browse(files_ui::Purpose::SaveTorrent(job.id)),
            "move-top" | "move-up" | "move-down" | "move-bottom" => {
                // Only between the downloads of the same list.
                let mine: Vec<usize> = (0..self.jobs.len()).filter(|i| self.in_tab(&self.jobs[*i])).collect();
                let Some(at) = mine.iter().position(|i| self.jobs[*i].id == job.id) else { return true };
                let to = match action {
                    "move-top" => 0,
                    "move-up" => at.saturating_sub(1),
                    "move-down" => (at + 1).min(mine.len() - 1),
                    _ => mine.len() - 1,
                };
                let moved = self.jobs.remove(mine[at]);
                self.jobs.insert(mine[to], moved);
            }
            _ => return false,
        }
        true
    }

    /// Options > Torrents.
    pub(crate) fn torrent_options(&mut self, ui: &mut egui::Ui) {
        section_header(ui, "Torrents", "Sharing with others, and which app opens magnet links.");
        let before = torrents::settings();
        let mut s = before.clone();
        field_label(ui, "Upload to others");
        ui.radio_value(&mut s.share, Share::WhileDownloading, RichText::new("While downloading; stop when it is finished").color(TEXT()));
        ui.horizontal(|ui| {
            ui.radio_value(&mut s.share, Share::KeepSharing, RichText::new("Keep sharing after that").color(TEXT()));
            if s.share == Share::KeepSharing {
                ui.label(RichText::new("until").color(DIM()));
                ui.add(egui::DragValue::new(&mut s.ratio).range(0.0..=100.0).speed(0.05).max_decimals(1).suffix(" x"));
                ui.label(RichText::new(if s.ratio > 0.0 { "the size is uploaded" } else { "(0 = no end)" }).color(DIM()));
            }
        });
        ui.radio_value(&mut s.share, Share::Never, RichText::new("Never (downloads can be slower)").color(TEXT()));
        ui.add_space(6.0);
        let mut limited = s.upload_limit > 0;
        ui.horizontal(|ui| {
            if check_box(ui, &mut limited, "Limit the upload speed").changed() {
                s.upload_limit = if limited { 500 } else { 0 };
            }
            if s.upload_limit > 0 {
                ui.add(egui::DragValue::new(&mut s.upload_limit).range(32..=1_000_000).speed(8.0).suffix(" KB/s"));
            }
        });
        check_box(ui, &mut s.router, "Let others connect through the router (UPnP)").on_hover_text("Asks the router to open a port while torrents run. More people can connect, so downloads can be faster.");
        #[cfg(not(windows))]
        {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                field_label(ui, "Only use this connection");
                egui::ComboBox::from_id_salt("pim_network").selected_text(if s.network.is_empty() { "All connections" } else { s.network.as_str() }).show_ui(ui, |ui| {
                    ui.selectable_value(&mut s.network, String::new(), "All connections");
                    for name in torrents::networks() {
                        ui.selectable_value(&mut s.network, name.clone(), name);
                    }
                });
            });
            ui.label(RichText::new("With a VPN: choose its connection (for example tun0 or wg0). Torrents then stop when the VPN is off.").size(11.5).color(DIM()));
        }
        if s != before {
            torrents::set_settings(s);
            self.save_config();
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if action_button(ui, "Open magnet links and torrent files with this app", false).clicked() && !crate::autostart::is_demo() {
                self.status = match default_app::register() {
                    Ok(text) => text,
                    Err(error) => {
                        pimlog::error(format!("Default app: {error}"));
                        format!("That did not work: {error}")
                    }
                };
            }
        });
        ui.label(RichText::new("The limit for the download speed is in Options > Connection.").size(11.5).color(DIM()));
    }

    /// Preview: sample torrents.
    pub(crate) fn demo_torrents(&mut self, args: &[String]) {
        let rows: [(&str, &[(&str, u64)], Status, f64, u32, u64, u64, bool); 5] = [
            ("ubuntu-26.04-desktop-amd64.iso", &[("ubuntu-26.04-desktop-amd64.iso", 6_650_000_000)], Status::Downloading, 0.66, 38, 13_800_000, 430_000, false),
            ("Blender open movies", &[("Big Buck Bunny.mkv", 3_100_000_000), ("Sintel.mkv", 2_900_000_000), ("Tears of Steel.mkv", 3_000_000_000), ("Posters/Big Buck Bunny.jpg", 4_200_000), ("Posters/Sintel.jpg", 3_800_000), ("Read me.txt", 2_100)], Status::Downloading, 0.13, 14, 4_200_000, 98_000, false),
            ("archlinux-2026.12.01-x86_64.iso", &[("a", 1_390_000_000)], Status::Done, 1.0, 9, 0, 1_150_000, true),
            ("LibreOffice_26.2_Linux_x86-64.tar.gz", &[("a", 367_000_000)], Status::Paused, 0.6, 0, 0, 0, false),
            ("debian-13.2.0-amd64-netinst.iso", &[("a", 696_000_000)], Status::Done, 1.0, 0, 0, 0, false),
        ];
        for (name, files, status, part, peers, down, up, sharing) in rows {
            let mut job = Job::new("magnet:?xt=urn:btih:0000000000000000000000000000000000000000".into(), self.folder.clone(), name.into(), 1, Vec::new(), false, false, None);
            let files: Vec<torrents::TorrentFile> = files.iter().map(|(path, len)| torrents::TorrentFile { path: path.to_string(), len: *len, padding: false }).collect();
            let torrent = Torrent::new("0000000000000000000000000000000000000000".into(), files.clone(), (0..files.len()).collect(), files.len() == 1);
            torrent.peers.store(peers, Ordering::Relaxed);
            torrent.up_speed.store(up, Ordering::Relaxed);
            torrent.uploaded.store(if peers > 0 { 212_000_000 } else { 0 }, Ordering::Relaxed);
            torrent.sharing.store(sharing, Ordering::Relaxed);
            *torrent.progress.lock().unwrap_or_else(|e| e.into_inner()) = files.iter().enumerate().map(|(i, f)| if i == 5 { f.len } else { (f.len as f64 * (part + i as f64 * 0.02)).min(f.len as f64) as u64 }).collect();
            let size = torrent.size();
            job.total.store(size, Ordering::Relaxed);
            job.done.store((size as f64 * part) as u64, Ordering::Relaxed);
            job.ext_speed.store(down, Ordering::Relaxed);
            job.torrent = Some(Arc::new(torrent));
            job.set_status(status);
            self.jobs.push(job);
        }
        if args.iter().any(|a| a == "--demo-files") {
            self.browse(files_ui::Purpose::Look);
        }
        if !args.iter().any(|a| a == "--torrents" || a.starts_with("--demo-torrent=")) {
            return;
        }
        self.show_tab(Tab::Torrents);
        self.selection = self.jobs.iter().find(|j| j.torrent.is_some()).map(|j| j.id).into_iter().collect();
        self.status = "Torrent added.".into();
        match args.iter().find_map(|a| a.strip_prefix("--demo-torrent=")) {
            Some("add") => {
                let job = self.jobs.iter().filter(|j| j.torrent.is_some()).nth(1).cloned().unwrap();
                self.choose_files(&job);
                let adding = self.torrent_ui.adding.front_mut().unwrap();
                adding.edit = None;
                adding.chosen[2] = false;
                adding.folder = self.folder_text.clone();
                if let Step::Ready(found) = &mut *adding.step.lock().unwrap() {
                    found.hash.clear();
                }
            }
            Some("notice") => {
                torrents::set_settings(Default::default());
                self.add_torrent(Source::Magnet("magnet:?dn=ubuntu-26.04-desktop-amd64.iso".into()));
            }
            Some("window") => {
                let id = self.jobs.iter().filter(|j| j.torrent.is_some()).nth(1).unwrap().id;
                self.progress.show(id);
            }
            _ => {}
        }
    }
}

/// The list of files with a check box for each; returns (add, cancel, browse).
fn file_choice(ui: &mut egui::Ui, found: &Found, adding: &mut Adding, known: bool) -> (bool, bool, bool) {
    let real = |i: usize| !found.files[i].padding;
    if adding.chosen.len() != found.files.len() {
        adding.chosen = (0..found.files.len()).map(real).collect();
    }
    let filter = adding.filter.to_lowercase();
    let shown: Vec<usize> = (0..found.files.len()).filter(|i| real(*i) && (filter.is_empty() || found.files[*i].path.to_lowercase().contains(&filter))).collect();
    let mut shown = shown;
    shown.sort_by(|a, b| files_ui::natural(&found.files[*a].path, &found.files[*b].path));
    let all = (0..found.files.len()).filter(|i| real(*i)).count();
    if all > 1 {
        ui.horizontal(|ui| {
            if action_button(ui, "Select all", false).clicked() {
                shown.iter().for_each(|i| adding.chosen[*i] = true);
            }
            if action_button(ui, "Select none", false).clicked() {
                shown.iter().for_each(|i| adding.chosen[*i] = false);
            }
            ui.add_space(6.0);
            ui.add(egui::TextEdit::singleline(&mut adding.filter).desired_width(220.0).hint_text("Filter, for example .mkv").margin(vec2(8.0, 6.0)));
        });
        ui.add_space(4.0);
    }
    egui::Frame::new().fill(FIELD()).stroke(Stroke::new(1.0, CARD_BORDER())).corner_radius(9.0).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 3.0;
        ui.spacing_mut().interact_size.y = 20.0;
        ui.spacing_mut().button_padding.y = 1.0;
        let rows = shown.len().clamp(1, 10) as f32;
        egui::ScrollArea::vertical().id_salt("pim_torrent_files").max_height(rows * 25.0).min_scrolled_height(rows * 25.0).auto_shrink([false, true]).show_rows(ui, 22.0, shown.len(), |ui, range| {
            for &i in &shown[range] {
                let file = &found.files[i];
                ui.horizontal(|ui| {
                    ui.set_height(22.0);
                    ui.checkbox(&mut adding.chosen[i], "");
                    let size = ui.painter().layout_no_wrap(human_compact(file.len), egui::FontId::proportional(12.0), DIM());
                    let width = ui.available_width() - 96.0;
                    let (name, cut) = middle_ellipsis(ui, &file.path, 12.5, TEXT(), width, false);
                    let resp = ui.add(egui::Label::new(name).sense(Sense::click()));
                    if resp.clicked() {
                        adding.chosen[i] = !adding.chosen[i];
                    }
                    if cut {
                        resp.on_hover_text(&file.path);
                    }
                    let right = ui.max_rect().right() - 10.0;
                    let y = ui.max_rect().center().y;
                    ui.painter().galley(pos2(right - size.size().x, y - size.size().y / 2.0), size, DIM());
                });
            }
        });
    });
    ui.add_space(4.0);
    let count = adding.chosen.iter().filter(|c| **c).count();
    let size: u64 = found.files.iter().zip(&adding.chosen).filter(|(_, on)| **on).map(|(f, _)| f.len).sum();
    let mut text = format!("{count} of {all} files, {}", human_compact(size));
    if all == 1 {
        text = human_compact(size);
    }
    ui.label(RichText::new(text).size(12.0).color(DIM()));
    ui.add_space(4.0);
    let mut browse = false;
    if adding.edit.is_none() {
        ui.horizontal(|ui| {
            field_label(ui, "Save to");
            ui.add_sized([ui.available_width() - 106.0, 30.0], egui::TextEdit::singleline(&mut adding.folder).margin(vec2(10.0, 6.0)));
            browse = ui.add_sized([92.0, 30.0], button_widget("Browse", false, 13.0)).clicked();
        });
    }
    let folder = std::path::Path::new(adding.folder.trim()).is_dir() || crate::autostart::is_demo();
    let problem = if known {
        "This torrent is already in the list."
    } else if !folder {
        "This folder does not exist."
    } else if count == 0 {
        "Choose at least one file."
    } else {
        ""
    };
    if !problem.is_empty() {
        ui.label(RichText::new(problem).size(12.0).color(WARN()));
    }
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let label = if adding.edit.is_some() { "Download these files" } else { "Add torrent" };
        let add = ui.add_enabled_ui(problem.is_empty(), |ui| action_button(ui, label, true)).inner.clicked();
        (add, action_button(ui, "Cancel", false).clicked(), browse)
    })
    .inner
}

/// Right-click menu of a torrent.
pub(crate) fn menu(ui: &mut egui::Ui, job: &Job, actions: &mut Vec<(u64, &'static str)>) {
    let Some(torrent) = &job.torrent else { return };
    let status = job.status();
    let mut item = |ui: &mut egui::Ui, show: bool, label: &str, action: &'static str| {
        if show && ui.button(label).clicked() {
            actions.push((job.id, action));
            ui.close();
        }
    };
    item(ui, matches!(status, Status::Paused | Status::Queued), "Resume", "start");
    item(ui, status == Status::Downloading, "Pause", "pause");
    item(ui, status == Status::Error, "Retry", "retry");
    item(ui, status == Status::Done && !torrent.is_sharing(), "Share with others", "share");
    item(ui, torrent.is_sharing(), "Stop sharing", "unshare");
    ui.separator();
    item(ui, status == Status::Done && torrent.single, "Open file", "open-file");
    item(ui, true, "Open folder", "open");
    item(ui, true, "Details\u{2026}", "details");
    item(ui, torrent.files.iter().filter(|f| !f.padding).count() > 1, "Choose files\u{2026}", "choose");
    ui.separator();
    item(ui, true, "Check files again", "check");
    item(ui, status == Status::Downloading || torrent.is_sharing(), "Ask for peers again", "peers");
    crate::ui::queue_menu(ui, job, actions);
    ui.menu_button("Copy", |ui| {
        for (label, text) in [("Name", job.name.clone()), ("Magnet link", job.url.clone()), ("Info hash", torrent.hash.clone()), ("Folder and name", job.dest.join(&job.name).display().to_string())] {
            if ui.button(label).clicked() {
                ui.ctx().copy_text(text);
                ui.close();
            }
        }
    });
    let mut item = |ui: &mut egui::Ui, show: bool, label: &str, action: &'static str| {
        if show && ui.button(label).clicked() {
            actions.push((job.id, action));
            ui.close();
        }
    };
    item(ui, true, "Save the torrent file\u{2026}", "export");
    item(ui, status == Status::Error, "Open log", "log");
    ui.separator();
    item(ui, true, "Remove\u{2026}", "remove");
}

/// Progress of every file, in the window of a torrent.
pub(crate) fn file_table(ui: &mut egui::Ui, job: &Job, torrent: &Torrent) {
    let progress = torrent.progress.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let chosen: Vec<usize> = torrent.chosen.iter().copied().filter(|i| !torrent.files[*i].padding).collect();
    let finished = job.status() == Status::Done;
    card().inner_margin(egui::Margin::same(6)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
        let right = head.right() - 6.0;
        for (text, x) in [("File", head.left() + 4.0), ("Size", right - 190.0), ("Progress", right - 104.0)] {
            ui.painter().text(pos2(x, head.center().y), egui::Align2::LEFT_CENTER, text, egui::FontId::new(11.5, semibold()), DIM());
        }
        ui.separator();
        let height = chosen.len().clamp(1, 8) as f32 * (20.0 + ui.spacing().item_spacing.y) + 4.0;
        egui::ScrollArea::vertical().max_height(height).min_scrolled_height(height).auto_shrink([false, true]).show_rows(ui, 20.0, chosen.len(), |ui, range| {
            for row in range {
                let file = &torrent.files[chosen[row]];
                let have = if finished { file.len } else { progress.get(chosen[row]).copied().unwrap_or(0) };
                let part = if file.len == 0 { 1.0 } else { have as f32 / file.len as f32 };
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
                if row % 2 == 1 {
                    ui.painter().rect_filled(rect, 4.0, STRIPE());
                }
                let right = rect.right() - 6.0;
                let name = if torrent.single { &job.name } else { &file.path };
                let (galley, cut) = middle_ellipsis(ui, name, 12.0, TEXT(), right - 200.0 - rect.left(), false);
                ui.painter().galley(pos2(rect.left() + 4.0, rect.center().y - galley.size().y / 2.0), galley, TEXT());
                let cell = |x: f32, text: String, color: Color32| ui.painter().text(pos2(x, rect.center().y), egui::Align2::LEFT_CENTER, text, egui::FontId::proportional(12.0), color);
                cell(right - 190.0, human_compact(file.len), DIM());
                let bar = Rect::from_min_size(pos2(right - 104.0, rect.center().y - 4.0), vec2(62.0, 8.0));
                ui.painter().rect_filled(bar, 4.0, FIELD());
                ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * part.clamp(0.0, 1.0), 8.0)), 4.0, if part >= 1.0 { OK() } else { ACCENT() });
                cell(right - 34.0, format!("{:.0}%", (part * 100.0).floor()), if part >= 1.0 { OK() } else { TEXT() });
                if cut {
                    resp.on_hover_text(name);
                }
            }
        });
    });
}
