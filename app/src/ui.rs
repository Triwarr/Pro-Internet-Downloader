//! Layout / presentation of Pro Internet Manager (restyle). Replaces the original ui.rs.
//! Only reads and drives App state through the same calls the original UI used
//! (add, start, remove, save_config, ...). All styling comes from `theme`.

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;

use egui::{Color32, Rect, RichText, Sense, Stroke, pos2, vec2};

use super::*;
use crate::theme::*;

impl App {
    fn settings_window(&mut self, ctx: &egui::Context) {
        crate::autostart::sync_on_open(self.settings_open);
        let mut open = self.settings_open;
        let mut close = false;
        egui::Window::new(RichText::new("Options").family(semibold()).size(15.0).color(TEXT()))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(780.0)
            .min_width(680.0)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .frame(
                egui::Frame::new()
                    .fill(CARD())
                    .stroke(Stroke::new(1.0, alpha(ACCENT(), 110)))
                    .corner_radius(CARD_RADIUS + 2.0)
                    .inner_margin(egui::Margin::same(14))
                    .shadow(egui::epaint::Shadow { offset: [0, 10], blur: 28, spread: 0, color: Color32::from_black_alpha(170) }),
            )
            .show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(170.0);
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.label(RichText::new("SETTINGS").family(semibold()).size(11.0).color(ACCENT()));
                        ui.add_space(4.0);
                        for (tab, label, kind) in [
                            (SettingsTab::General, "General", Icon::Gear),
                            (SettingsTab::Appearance, "Appearance", Icon::Palette),
                            (SettingsTab::Connection, "Connection", Icon::Down),
                            (SettingsTab::Scheduler, "Scheduler", Icon::Clock),
                            (SettingsTab::Streams, "Streams", Icon::Wave),
                            (SettingsTab::Torrents, "Torrents", Icon::Magnet),
                            (SettingsTab::Firefox, "Browser bridge", Icon::Plug),
                            (SettingsTab::About, "About", Icon::Info),
                        ] {
                            if nav_row(ui, kind, label, self.settings_tab == tab) {
                                self.settings_tab = tab;
                            }
                        }
                        ui.add_space(10.0);
                        ui.label(RichText::new("Changes are saved automatically.").size(11.0).color(DIM()));
                    });
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.set_min_width(540.0);
                        card().show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.set_min_height(300.0);
                            match self.settings_tab {
                                SettingsTab::General => {
                                    section_header(ui, "General", "Where files go and how the queue starts.");
                                    field_label(ui, "Default download folder");
                                    ui.horizontal(|ui| {
                                        let edit = ui.add_sized([380.0, 30.0], egui::TextEdit::singleline(&mut self.folder_text).margin(vec2(8.0, 6.0)));
                                        if edit.lost_focus() {
                                            let candidate = PathBuf::from(self.folder_text.trim());
                                            if candidate.is_dir() {
                                                self.folder = candidate;
                                                self.save_config();
                                            } else {
                                                self.folder_text = self.folder.display().to_string();
                                            }
                                        }
                                        if action_button(ui, "Browse", false).clicked() {
                                            self.browse(files_ui::Purpose::DownloadFolder);
                                        }
                                    });
                                    ui.add_space(4.0);
                                    let mut own = self.browser.own;
                                    if check_box(ui, &mut own, "Use the file browser of this app").on_hover_text("Off: the window of the system. The app's own browser always works, also without a desktop environment.").changed() {
                                        self.browser.own = own;
                                        self.save_config();
                                    }
                                    ui.add_space(8.0);
                                    if check_box(ui, &mut self.auto_start, "Start queued downloads automatically").changed() {
                                        self.save_config();
                                    }
                                    ui.add_space(4.0);
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new("Maximum active downloads").color(TEXT()));
                                        if ui.add(egui::DragValue::new(&mut self.max_active).range(1..=8)).changed() {
                                            self.save_config();
                                        }
                                    });
                                    ui.add_space(8.0);
                                    if check_box(ui, &mut self.progress_window, "Show a progress window for every download").changed() {
                                        self.save_config();
                                    }
                                    ui.label(RichText::new("Opens when a download starts or resumes; double-click a download to open it again.").size(11.5).color(DIM()));
                                    ui.add_space(4.0);
                                    if check_box(ui, &mut self.complete_window, "Show \"Download complete\" in the progress window").changed() {
                                        self.save_config();
                                    }
                                    ui.add_space(8.0);
                                    let mut autostart = crate::autostart::cached();
                                    if check_box(ui, &mut autostart, if cfg!(windows) { "Start with Windows" } else { "Start on login" }).changed() {
                                        crate::autostart::toggle(autostart);
                                    }
                                    ui.label(RichText::new("Starts minimized when you sign in, so the browser bridge is ready right away.").size(11.5).color(DIM()));
                                    if let Some(error) = crate::autostart::last_error() {
                                        ui.label(RichText::new(error).size(11.5).color(ERR()));
                                    }
                                    ui.add_space(10.0);
                                    field_label(ui, "Log file");
                                    ui.horizontal(|ui| {
                                        if action_button(ui, "Open log", false).clicked() {
                                            open_log_file();
                                        }
                                        if action_button(ui, "Open log folder", false).clicked() {
                                            let path = crate::pimlog::ensure_exists();
                                            crate::platform::open_path(path.parent().unwrap_or(&path));
                                        }
                                    });
                                    ui.label(
                                        RichText::new(format!(
                                            "{}  -  why a download failed (yt-dlp / ffmpeg output, HTTP codes). Cookie and token values are never written.",
                                            if crate::autostart::is_demo() { PathBuf::from(r"C:\Users\You\AppData\Roaming\Pro Internet Manager\logs\pim.log") } else { crate::pimlog::log_path() }.display()
                                        ))
                                        .size(11.5)
                                        .color(DIM()),
                                    );
                                }
                                SettingsTab::Appearance => {
                                    section_header(ui, "Appearance", "Colour presets. Pro Lime is the default look.");
                                    for kind in ThemeKind::ALL {
                                        if theme_row(ui, kind, self.theme_kind == kind) && self.theme_kind != kind {
                                            self.theme_kind = kind;
                                            self.save_config();
                                            if !crate::autostart::is_demo() {
                                                crate::theme::save_own_theme(kind);
                                            }
                                        }
                                    }
                                    ui.add_space(4.0);
                                    ui.label(RichText::new("All colours, icons and helpers live in src/theme.rs; ui.rs only uses them. The choice is stored in config.json.").size(11.5).color(DIM()));
                                }
                                SettingsTab::Connection => {
                                    section_header(ui, "Connection", "Segmented downloads over HTTP Range.");
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new("Parallel connections per file").color(TEXT()));
                                        if ui.add(egui::DragValue::new(&mut self.connections).range(1..=16)).changed() {
                                            self.save_config();
                                        }
                                    });
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new("Servers without Range support always use one connection. Paused part files are reused when a download resumes.")
                                            .color(DIM()),
                                    );
                                    ui.add_space(12.0);
                                    self.limit_options(ui);
                                }
                                SettingsTab::Scheduler => {
                                    section_header(ui, "Scheduler", "A daily time window for the queue.");
                                    if check_box(ui, &mut self.schedule_enabled, "Enable daily scheduler").changed() {
                                        self.save_config();
                                    }
                                    ui.add_space(6.0);
                                    // 0.2.1: Start / Stop are greyed out while the scheduler is off.
                                    let enabled = self.schedule_enabled;
                                    ui.add_enabled_ui(enabled, |ui| {
                                        ui.horizontal(|ui| {
                                            field_label(ui, "Start");
                                            if ui.add_sized([80.0, 30.0], egui::TextEdit::singleline(&mut self.schedule_start).margin(vec2(8.0, 6.0))).changed() {
                                                self.save_config();
                                            }
                                            ui.add_space(8.0);
                                            field_label(ui, "Stop");
                                            if ui.add_sized([80.0, 30.0], egui::TextEdit::singleline(&mut self.schedule_stop).margin(vec2(8.0, 6.0))).changed() {
                                                self.save_config();
                                            }
                                        });
                                    });
                                    ui.add_space(4.0);
                                    if !enabled {
                                        ui.label(RichText::new("The scheduler is off: downloads start as soon as they are queued.").color(DIM()));
                                    } else if parse_clock(&self.schedule_start).is_none() || parse_clock(&self.schedule_stop).is_none() {
                                        ui.label(RichText::new("Use HH:MM, for example 01:00 and 07:00.").color(ERR()));
                                    } else {
                                        ui.label(RichText::new("Times are local. A start after the stop time runs overnight.").color(TEXT()));
                                        ui.add_space(2.0);
                                        let (c, t) = if self.schedule_active {
                                            (OK(), "Scheduler window is open; queued downloads may start.")
                                        } else {
                                            (WARN(), "Scheduler window is closed; active downloads are paused.")
                                        };
                                        chip(ui, c, t);
                                    }
                                    ui.add_space(8.0);
                                    ui.horizontal(|ui| {
                                        if action_button(ui, "Start queue now", true).clicked() {
                                            for job in &self.jobs {
                                                if matches!(job.status(), Status::Queued | Status::Paused) {
                                                    start(job);
                                                }
                                            }
                                        }
                                        if action_button(ui, "Stop active now", false).clicked() {
                                            self.stop_all();
                                        }
                                    });
                                    ui.add_space(12.0);
                                    field_label(ui, "When the queue finishes");
                                    ui.horizontal(|ui| self.after_queue_choices(ui));
                                    ui.label(RichText::new("Used once, after a countdown of 30 seconds that you can cancel. Not saved: it is \"Do nothing\" again after a restart.").size(11.5).color(DIM()));
                                }
                                SettingsTab::Streams => {
                                    section_header(ui, "HLS / DASH / YouTube", "Streams are handled by ffmpeg, YouTube links by yt-dlp.");
                                    match find_ffmpeg() {
                                        Some(path) => {
                                            chip(ui, OK(), "ffmpeg found");
                                            ui.label(RichText::new(path.display().to_string()).monospace().color(TEXT()));
                                        }
                                        None => {
                                            chip(ui, ERR(), concat!(exe!("ffmpeg"), " not found"));
                                            ui.label(RichText::new(if cfg!(windows) { "Place ffmpeg.exe next to the Pro Internet Manager exe, in bin\\, or on PATH." } else { "Place ffmpeg next to the Pro Internet Manager program, in bin/, or install it (sudo pacman -S ffmpeg; on a Mac: brew install ffmpeg)." }).color(TEXT()));
                                        }
                                    }
                                    ui.add_space(4.0);
                                    match find_ytdlp() {
                                        Some(path) => {
                                            // 0.2.2: version of the yt-dlp that downloads use
                                            let info = crate::ytdlp_update::info();
                                            let label = match &info.version {
                                                Some(v) => format!("yt-dlp {v}"),
                                                None => "yt-dlp found".to_string(),
                                            };
                                            chip(ui, OK(), &label);
                                            ui.label(RichText::new(path.display().to_string()).monospace().color(TEXT()));
                                        }
                                        None => {
                                            chip(ui, ERR(), concat!(exe!("yt-dlp"), " not found"));
                                            ui.label(RichText::new(if cfg!(windows) { "YouTube links need yt-dlp.exe next to the exe, in bin\\, or on PATH." } else { "YouTube links need yt-dlp next to the program, in bin/, or on PATH (sudo pacman -S yt-dlp; on a Mac: brew install yt-dlp)." }).color(TEXT()));
                                        }
                                    }
                                    // 0.2.2: automatic yt-dlp update (at most once per 24 h, never during downloads)
                                    ui.add_space(4.0);
                                    let mut keep = crate::ytdlp_update::enabled();
                                    if check_box(ui, &mut keep, "Keep yt-dlp up to date").changed() {
                                        crate::ytdlp_update::set_enabled(keep);
                                    }
                                    ui.label(
                                        RichText::new(concat!("Checks once a day at start, in the background and never while downloads run. The previous ", exe!("yt-dlp"), " is kept and restored if an update fails."))
                                            .size(11.5)
                                            .color(DIM()),
                                    );
                                    ui.horizontal(|ui| {
                                        let busy = crate::ytdlp_update::is_busy();
                                        let downloads = crate::ACTIVE_DOWNLOADS.load(Ordering::SeqCst) > 0;
                                        let demo = crate::autostart::is_demo();
                                        let r = ui.add_enabled_ui(!busy && !downloads && !demo, |ui| action_button(ui, "Update yt-dlp now", false)).inner;
                                        let r = if downloads { r.on_disabled_hover_text("Not while downloads are running") } else { r };
                                        if r.clicked() {
                                            crate::ytdlp_update::update_async(Some(ctx.clone()));
                                        }
                                        if busy {
                                            ui.add(egui::Spinner::new().size(14.0).color(ACCENT()));
                                            ui.label(RichText::new("Updating yt-dlp\u{2026}").size(12.0).color(DIM()));
                                        }
                                    });
                                    let last = crate::ytdlp_update::info().last_result;
                                    if !last.is_empty() {
                                        let color = if last.starts_with("Update failed") { ERR() } else { DIM() };
                                        ui.label(RichText::new(format!("Last check: {last}")).size(11.5).color(color));
                                    }
                                    ui.add_space(6.0);
                                    if action_button(ui, "Open application folder", false).clicked() {
                                        if let Ok(exe) = std::env::current_exe() {
                                            if let Some(dir) = exe.parent() {
                                                crate::platform::open_path(std::path::Path::new(&dir));
                                            }
                                        }
                                    }
                                    ui.add_space(6.0);
                                    ui.label(RichText::new("Streams are remuxed with ffmpeg -c copy. DRM (Widevine, PlayReady, FairPlay) is not supported.").color(DIM()));
                                }
                                SettingsTab::Torrents => self.torrent_options(ui),
                                SettingsTab::Firefox => {
                                    section_header(ui, "Browser bridge", "Send downloads from Firefox or a Chromium browser (Chrome, Edge, Brave).");
                                    ui.horizontal(|ui| {
                                        field_label(ui, "Status");
                                        match bridge_status() {
                                            Some((ago, browser)) => chip(ui, OK(), &format!("Connected \u{00b7} {browser} extension, last ping {ago} s ago")),
                                            None => chip(ui, WARN(), "Not connected \u{00b7} no extension ping in the last 75 s"),
                                        };
                                    });
                                    ui.horizontal(|ui| {
                                        field_label(ui, "Local API");
                                        match api_state() {
                                            ApiState::Listening => chip(ui, ACCENT(), &format!("127.0.0.1:{API_PORT}")),
                                            ApiState::Failed => chip(ui, ERR(), &format!("127.0.0.1:{API_PORT} is used by another app")),
                                            ApiState::Off => chip(ui, DIM(), &format!("127.0.0.1:{API_PORT} (off in preview)")),
                                        };
                                    });
                                    // 0.2.2: test 127.0.0.1:18500/ping and the update URL
                                    ui.add_space(4.0);
                                    self.connection_test_ui(ui, ctx);
                                    ui.add_space(6.0);
                                    ui.label(RichText::new("Firefox").family(semibold()).size(14.0).color(TEXT()));
                                    numbered(ui, 1, "Install the signed add-on \"Pro Internet Manager Bridge\" (button below, or from the installer's last page).");
                                    numbered(ui, 2, "Keep Pro Internet Manager running. Closing the window keeps it in the tray.");
                                    numbered(ui, 3, "Within about 15 seconds the status above changes to Connected.");
                                    if action_button(ui, "Get the Firefox add-on", false).clicked() {
                                        open_firefox_addon();
                                    }
                                    ui.add_space(8.0);
                                    ui.label(RichText::new("Chrome, Edge, Brave (Chromium)").family(semibold()).size(14.0).color(TEXT()));
                                    let folder = chromium_extension_folder();
                                    numbered(ui, 1, "Open chrome://extensions (edge://extensions in Edge) and switch on Developer mode.");
                                    numbered(ui, 2, "Click \"Load unpacked\" and choose the chromium-extension folder:");
                                    egui::Frame::new().fill(FIELD()).stroke(Stroke::new(1.0, CARD_BORDER())).corner_radius(8.0).inner_margin(egui::Margin::symmetric(8, 5)).show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.label(RichText::new(folder.display().to_string()).size(11.5).color(TEXT()));
                                    });
                                    numbered(ui, 3, "Within about 30 seconds the status above changes to Connected.");
                                    if action_button(ui, "Open Chromium extension folder", false).clicked() {
                                        crate::platform::open_path(std::path::Path::new(&folder));
                                    }
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new("The extensions forward cookies, Referer and User-Agent with each download. Stream takeover is configured in the extension.")
                                            .size(11.5)
                                            .color(DIM()),
                                    );
                                }
                                SettingsTab::About => {
                                    ui.horizontal(|ui| {
                                        if let Some(tex) = &self.icon_tex {
                                            let (rect, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                                            ui.painter().image(tex.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                                        }
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 0.0;
                                            ui.label(RichText::new("Pro Internet Manager").family(semibold()).size(18.0).color(TEXT()));
                                            ui.label(RichText::new("by Triwar Design").family(semibold()).size(12.0).color(ACCENT()));
                                        });
                                    });
                                    ui.add_space(6.0);
                                    ui.label(RichText::new(format!("Version {} - local build  (Help > Check for updates)", crate::update::APP_VERSION)).color(TEXT()));
                                    ui.add_space(4.0);
                                    ui.label(RichText::new("Segmented HTTP downloads, resume, queue, scheduler, HLS/DASH via ffmpeg, YouTube via yt-dlp, Firefox bridge.").color(TEXT()));
                                    ui.add_space(4.0);
                                    ui.label(RichText::new("Clean-room implementation. No Internet Download Manager code or assets are used.").color(DIM()));
                                }
                            }
                        });
                    });
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Pro Internet Manager \u{00b7} by Triwar Design").size(11.0).color(DIM()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if action_button(ui, "Close", true).clicked() {
                            close = true;
                        }
                    });
                });
            });
        self.settings_open = open && !close;
        if !self.settings_open {
            // 0.2.4: Options always opens on General again (buttons that open a specific tab set it themselves).
            self.settings_tab = SettingsTab::General;
        }
    }
}

impl App {
    fn ensure_assets(&mut self, ctx: &egui::Context) {
        if self.themed == Some(self.theme_kind) {
            return;
        }
        crate::theme::apply(self.theme_kind, ctx);
        if self.bg_tex.is_none() {
            self.bg_tex = background_texture(ctx);
        }
        // The globe follows the accent of the active preset (header, About and window icon).
        self.icon_tex = icon_texture(ctx);
        ctx.send_viewport_cmd(egui::ViewportCommand::Icon(Some(std::sync::Arc::new(window_icon_for(self.theme_kind)))));
        crate::theme::set_theme_info(self.theme_kind);
        self.themed = Some(self.theme_kind);
    }

    /// Matches the category and every word in the search box (name, address or status).
    fn visible(&self, job: &Job) -> bool {
        self.in_tab(job) && self.in_category(job) && matches_search(&self.search, &job.name, &job.url, job.status().label())
    }

    fn in_category(&self, job: &Job) -> bool {
        match self.filter {
            Filter::All => true,
            Filter::Active => matches!(job.status(), Status::Downloading | Status::Queued | Status::Paused),
            Filter::Finished => job.status() == Status::Done,
            Filter::Errors => job.status() == Status::Error,
            Filter::Streams => job.stream,
            Filter::Sharing => job.torrent.as_ref().is_some_and(|t| t.is_sharing()),
        }
    }

    /// 0.6.0: the buttons work on the list that is shown.
    pub(crate) fn in_tab(&self, job: &Job) -> bool {
        job.torrent.is_some() == (self.tab == Tab::Torrents)
    }

    fn start_all(&self) {
        for job in self.jobs.iter().filter(|j| self.in_tab(j)) {
            if matches!(job.status(), Status::Paused | Status::Error | Status::Queued) {
                start(job);
            }
        }
    }

    fn stop_all(&self) {
        for job in self.jobs.iter().filter(|j| self.in_tab(j)) {
            if job.status() == Status::Downloading {
                job.pause();
            }
        }
    }

    fn clear_finished(&mut self) {
        let done: Vec<u64> = self.jobs.iter().filter(|j| self.in_tab(j) && j.status() == Status::Done && !j.torrent.as_ref().is_some_and(|t| t.is_sharing())).map(|j| j.id).collect();
        self.remove(&done, false);
    }

    /// Removes every download that ended with an error from the list, including its leftover
    /// partial data (`.<name>.rdm`). Files that were already complete are never touched.
    fn clear_failed(&mut self) {
        let failed: Vec<u64> = self.jobs.iter().filter(|job| self.in_tab(job) && job.status() == Status::Error).map(|job| job.id).collect();
        self.remove(&failed, false);
    }

    /// Downloads > "Clear finished and failed": both of the above in one click.
    fn clear_finished_and_failed(&mut self) {
        self.clear_failed();
        self.clear_finished();
    }

    fn menu_bar(&mut self, root: &mut egui::Ui) {
        let ctx = root.ctx().clone();
        let frame = egui::Frame::new().fill(alpha(BAR(), 235)).inner_margin(egui::Margin { left: 10, right: 10, top: 3, bottom: 3 });
        egui::Panel::top("menu").show_separator_line(false).frame(frame).show(root, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().button_padding = vec2(10.0, 4.0);
                ui.style_mut().visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
                ui.style_mut().visuals.widgets.inactive.bg_stroke = Stroke::NONE;
                ui.menu_button(RichText::new("File").color(TEXT()), |ui| {
                    if ui.button("Add URL").clicked() {
                        ui.memory_mut(|m| m.request_focus(egui::Id::unique("pim_url")));
                        ui.close();
                    }
                    if ui.button("Open torrent file\u{2026}").clicked() {
                        self.browse(files_ui::Purpose::Torrent);
                        ui.close();
                    }
                    if ui.button("Import links\u{2026}").clicked() {
                        self.import = Some(String::new());
                        ui.close();
                    }
                    if ui.button("Options").clicked() {
                        self.settings_open = true;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Exit").clicked() {
                        self.request_exit(&ctx);
                        ui.close();
                    }
                });
                ui.menu_button(RichText::new(if self.tab == Tab::Torrents { "Torrents" } else { "Downloads" }).color(TEXT()), |ui| {
                    if ui.button("Start all").clicked() {
                        self.start_all();
                        ui.close();
                    }
                    if ui.button("Stop all").clicked() {
                        self.stop_all();
                        ui.close();
                    }
                    ui.separator();
                    let done = self.jobs.iter().filter(|j| self.in_tab(j) && j.status() == Status::Done).count();
                    let failed = self.jobs.iter().filter(|j| self.in_tab(j) && j.status() == Status::Error).count();
                    if ui.add_enabled(done > 0, egui::Button::new(format!("Clear finished ({done})"))).clicked() {
                        self.clear_finished();
                        ui.close();
                    }
                    if ui.add_enabled(failed > 0, egui::Button::new(format!("Clear failed ({failed})"))).clicked() {
                        self.clear_failed();
                        ui.close();
                    }
                    if ui.add_enabled(done + failed > 0, egui::Button::new(format!("Clear finished and failed ({})", done + failed))).clicked() {
                        self.clear_finished_and_failed();
                        ui.close();
                    }
                    ui.separator();
                    ui.menu_button("When the queue finishes", |ui| {
                        if self.after_queue_choices(ui) {
                            ui.close();
                        }
                    });
                });
                ui.menu_button(RichText::new("View").color(TEXT()), |ui| {
                    for (tab, label) in [(Tab::Downloads, "Downloads"), (Tab::Torrents, "Torrents")] {
                        if ui.radio(self.tab == tab, label).clicked() {
                            self.show_tab(tab);
                            ui.close();
                        }
                    }
                    ui.separator();
                    if ui.button("File browser").clicked() {
                        self.browse(files_ui::Purpose::Look);
                        ui.close();
                    }
                    if ui.button("Options").clicked() {
                        self.settings_open = true;
                        ui.close();
                    }
                });
                ui.menu_button(RichText::new("Help").color(TEXT()), |ui| {
                    if ui.button("Check for updates\u{2026}").clicked() {
                        self.open_updates(&ctx, true);
                        ui.close();
                    }
                    if ui.button("Sync with latest GitHub version").on_hover_text("Downloads and installs the latest version now and restarts the app").clicked() {
                        self.sync_latest(&ctx);
                        ui.close();
                    }
                    if ui.button("Changelog").clicked() {
                        self.open_changelog(&ctx);
                        ui.close();
                    }
                    if ui.button("About").clicked() {
                        self.settings_tab = SettingsTab::About;
                        self.settings_open = true;
                        ui.close();
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new("F12  Options").size(11.0).color(DIM()));
                    self.update_badge(ui);
                });
            });
        });
    }

    fn header(&mut self, root: &mut egui::Ui, actions: &mut Vec<(u64, &'static str)>) {
        // 0.2.1: compacter header (34 px logo, smaller title and subtitle, smaller toolbar).
        let frame = egui::Frame::new().fill(Color32::TRANSPARENT).inner_margin(egui::Margin { left: 16, right: 16, top: 8, bottom: 0 });
        egui::Panel::top("head").show_separator_line(false).frame(frame).show(root, |ui| {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
                if let Some(tex) = &self.icon_tex {
                    ui.painter().image(tex.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                }
                ui.add_space(2.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(RichText::new("Pro Internet Manager").family(semibold()).size(18.0).color(TEXT()));
                    ui.label(RichText::new("by Triwar Design").family(semibold()).size(10.5).color(ACCENT()));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // 0.2.1: bridge status instead of the port number (the port is in Options > Browser bridge).
                    let (color, text, hint) = match bridge_status() {
                        Some((ago, browser)) => (OK(), "Bridge connected", format!("{browser} extension last seen {ago} s ago.\nOptions > Browser bridge shows the details.")),
                        None => (
                            DIM(),
                            "Bridge not connected",
                            "No browser extension contacted Pro Internet Manager in the last 75 seconds.\nOptions > Browser bridge explains how to install it.".to_string(),
                        ),
                    };
                    let pill = chip(ui, color, text).interact(Sense::click()).on_hover_text(hint);
                    if pill.clicked() {
                        self.settings_tab = SettingsTab::Firefox;
                        self.settings_open = true;
                    }
                    let active = self.jobs.iter().filter(|j| j.status() == Status::Downloading).count();
                    chip(ui, if active > 0 { OK() } else { DIM() }, &format!("{active} active"));
                });
            });
            ui.add_space(6.0);
            // toolbar: one rounded bar with large icon tiles
            let selected: Vec<(u64, Status)> = self.jobs.iter().filter(|j| self.selection.contains(&j.id)).map(|j| (j.id, j.status())).collect();
            let can_resume = selected.iter().any(|(_, s)| matches!(s, Status::Paused | Status::Error | Status::Queued));
            let can_pause = selected.iter().any(|(_, s)| *s == Status::Downloading);
            let any = self.jobs.iter().any(|j| self.in_tab(j));
            egui::Frame::new()
                .fill(alpha(CARD(), 230))
                .stroke(Stroke::new(1.0, CARD_BORDER()))
                .corner_radius(14.0)
                .inner_margin(egui::Margin::symmetric(5, 3))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    egui::ScrollArea::horizontal().id_salt("toolbar").show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            if self.tab == Tab::Torrents {
                                if tool_tile(ui, Icon::Add, "Add torrent", true, true, "Add the magnet link from the address field, or open a torrent file") {
                                    self.add_torrent_clicked();
                                }
                            } else if tool_tile(ui, Icon::Add, "Add URL", true, true, "Add the URL from the address field") {
                                if self.url.trim().is_empty() {
                                    ui.memory_mut(|m| m.request_focus(egui::Id::unique("pim_url")));
                                    self.status = "Paste or type a download link in the URL field.".into();
                                } else {
                                    self.add();
                                }
                            }
                            tool_divider(ui);
                            if tool_tile(ui, Icon::Resume, "Resume", can_resume, false, "Start, resume or retry the selected downloads") {
                                actions.push((0, "bulk-resume"));
                            }
                            if tool_tile(ui, Icon::Pause, "Pause", can_pause, false, "Pause the selected downloads") {
                                actions.push((0, "bulk-pause"));
                            }
                            if tool_tile(ui, Icon::Delete, "Remove", !selected.is_empty(), false, "Remove the selected downloads from the list (asks first)") {
                                actions.push((0, "bulk-remove"));
                            }
                            tool_divider(ui);
                            if tool_tile(ui, Icon::StartAll, "Start all", any, false, "Start all paused, queued and failed downloads") {
                                self.start_all();
                            }
                            if tool_tile(ui, Icon::StopAll, "Stop all", any, false, "Pause every active download") {
                                self.stop_all();
                            }
                            if tool_tile(ui, Icon::Sweep, "Clear done", any, false, "Remove finished and failed downloads from the list") {
                                self.clear_finished_and_failed();
                            }
                            tool_divider(ui);
                            if tool_tile(ui, Icon::Clock, "Scheduler", true, false, "Daily scheduler settings") {
                                self.settings_tab = SettingsTab::Scheduler;
                                self.settings_open = true;
                            }
                            if tool_tile(ui, Icon::Gear, "Options", true, false, "Options (F12)") {
                                self.settings_open = true;
                            }
                        });
                    });
                });
            ui.add_space(6.0);
            green_rule(ui);
            ui.add_space(4.0);
            self.tab_row(ui);
        });
    }

    fn footer(&mut self, root: &mut egui::Ui) {
        let frame = egui::Frame::new().fill(alpha(BAR(), 225)).inner_margin(egui::Margin::symmetric(16, 7));
        egui::Panel::bottom("foot").show_separator_line(false).frame(frame).show(root, |ui| {
            ui.horizontal(|ui| {
                let (c, t) = if self.status.is_empty() { (DIM(), "Ready".to_string()) } else { (TEXT(), self.status.clone()) };
                ui.painter().circle_filled(ui.cursor().left_center() + vec2(4.0, 0.0), 3.5, if self.status.is_empty() { ACCENT() } else { c });
                ui.add_space(12.0);
                ui.label(RichText::new(t).size(12.0).color(c));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(format!("Folder: {}", self.folder.display())).size(11.5).color(DIM()));
                    // 0.2.2: total transfer rate of all running downloads (HTTP and yt-dlp).
                    let running: Vec<&Job> = self.jobs.iter().filter(|j| j.status() == Status::Downloading).collect();
                    if !running.is_empty() {
                        let total: f64 = running.iter().map(|j| j.speed()).sum();
                        let merging = running.iter().filter(|j| j.ytdlp && j.post_processing()).count();
                        ui.add_space(14.0);
                        // 0.5.0: the number of active downloads is only in the pill at the top right.
                        let up: u64 = self.jobs.iter().filter_map(|j| j.torrent.as_ref()).map(|t| t.up_speed.load(Ordering::Relaxed)).sum();
                        let mut text = format!("{}/s", human(total as u64));
                        if up > 0 {
                            text = format!("\u{2193} {text}   \u{2191} {}/s", human(up));
                        }
                        if merging > 0 {
                            text.push_str(&format!(" \u{00b7} {merging} merging"));
                        }
                        ui.label(RichText::new(text).size(12.0).family(semibold()).color(ACCENT())).on_hover_text("Total speed");
                    }
                    if self.after_queue() != crate::power::After::Nothing {
                        ui.add_space(14.0);
                        let text = RichText::new(format!("When finished: {}  \u{2716}", self.after_queue().label().to_lowercase())).size(12.0).family(semibold()).color(WARN());
                        if ui.add(egui::Button::new(text).frame(false)).on_hover_text("Click to turn this off").clicked() {
                            self.set_after_queue(crate::power::After::Nothing);
                        }
                    }
                });
            });
        });
    }

    fn categories(&mut self, root: &mut egui::Ui) {
        let torrents = self.tab == Tab::Torrents;
        let mine = || self.jobs.iter().filter(|j| self.in_tab(j));
        let counts = [
            mine().count(),
            mine().filter(|j| matches!(j.status(), Status::Downloading | Status::Queued | Status::Paused)).count(),
            mine().filter(|j| j.status() == Status::Done).count(),
            mine().filter(|j| j.status() == Status::Error).count(),
            mine().filter(|j| if torrents { j.torrent.as_ref().is_some_and(|t| t.is_sharing()) } else { j.stream }).count(),
        ];
        let frame = egui::Frame::new().fill(Color32::TRANSPARENT).inner_margin(egui::Margin { left: 16, right: 0, top: 12, bottom: 12 });
        egui::Panel::left("cats").resizable(false).exact_size(232.0).show_separator_line(false).frame(frame).show(root, |ui| {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.label(RichText::new("CATEGORIES").family(semibold()).size(11.0).color(ACCENT()));
                ui.add_space(4.0);
                if category_row(ui, Icon::Tray, if torrents { "All Torrents" } else { "All Downloads" }, counts[0], self.filter == Filter::All, 0.0, None) {
                    self.filter = Filter::All;
                }
                let children = [
                    (Icon::Down, "Unfinished", Filter::Active, counts[1]),
                    (Icon::Check, "Finished", Filter::Finished, counts[2]),
                    (Icon::Alert, "Errors", Filter::Errors, counts[3]),
                    if torrents { (Icon::Up, "Sharing", Filter::Sharing, counts[4]) } else { (Icon::Wave, "Streams", Filter::Streams, counts[4]) },
                ];
                for (n, (kind, label, filter, count)) in children.into_iter().enumerate() {
                    if category_row(ui, kind, label, count, self.filter == filter, 26.0, Some(n == 3)) {
                        self.filter = filter;
                    }
                }
            });
            ui.add_space(10.0);
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                    icon(ui.painter(), Icon::Plug, rect, ACCENT());
                    ui.label(RichText::new("Browser bridge").family(semibold()).size(13.0).color(TEXT()));
                });
                match bridge_status() {
                    Some((_, browser)) => ui.label(RichText::new(format!("\u{25cf} Connected ({browser})")).size(11.5).color(OK())),
                    None => ui.label(RichText::new("\u{25cb} Not connected").size(11.5).color(DIM())),
                };
                ui.label(RichText::new(if torrents { "Magnet links from the Firefox or Chromium extension arrive here." } else { "Downloads from the Firefox or Chromium extension arrive here with cookies, Referer and User-Agent." }).size(11.0).color(DIM()));
                if action_button(ui, "Bridge settings", false).clicked() {
                    self.settings_tab = SettingsTab::Firefox;
                    self.settings_open = true;
                }
            });
        });
    }

    fn address_card(&mut self, ui: &mut egui::Ui) {
        card().inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if self.tab == Tab::Torrents {
                self.torrent_address(ui);
                return;
            }
            egui::Grid::new("address").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                field_label(ui, "URL");
                ui.horizontal(|ui| {
                    let w = (ui.available_width() - 132.0).max(180.0);
                    ui.add_sized([w, 32.0], egui::TextEdit::singleline(&mut self.url).id(egui::Id::unique("pim_url")).hint_text("https://example.com/file.zip").margin(vec2(10.0, 7.0)));
                    if ui.add_sized([124.0, 32.0], button_widget("Add download", true, 13.0)).clicked() {
                        self.add();
                    }
                });
                ui.end_row();
                field_label(ui, "Save to");
                ui.horizontal(|ui| {
                    let w = (ui.available_width() - 268.0).max(160.0);
                    let folder_edit = ui.add_sized([w, 30.0], egui::TextEdit::singleline(&mut self.folder_text).margin(vec2(10.0, 6.0)));
                    if folder_edit.lost_focus() {
                        let candidate = PathBuf::from(self.folder_text.trim());
                        if candidate.is_dir() {
                            self.folder = candidate;
                            self.save_config();
                        } else {
                            self.folder_text = self.folder.display().to_string();
                        }
                    }
                    if ui.add_sized([92.0, 30.0], button_widget("Browse", false, 13.0)).clicked() {
                        self.browse(files_ui::Purpose::DownloadFolder);
                    }
                    ui.add_space(6.0);
                    field_label(ui, "Connections");
                    if ui.add_sized([52.0, 30.0], egui::DragValue::new(&mut self.connections).range(1..=16)).changed() {
                        self.save_config();
                    }
                });
                ui.end_row();
            });
        });
    }

    fn table(&mut self, ui: &mut egui::Ui, actions: &mut Vec<(u64, &'static str)>) {
        let visible: Vec<u64> = self.jobs.iter().filter(|j| self.visible(j)).map(|j| j.id).collect();
        let shown = visible.len();
        // Only rows that can be seen are selected, so an action never touches a hidden download.
        self.selection.retain(|id| visible.contains(id));
        let torrents = self.tab == Tab::Torrents;
        let total = self.jobs.iter().filter(|j| self.in_tab(j)).count();
        // 0.2.1: the card gets exactly the remaining height (margins + border included), so the
        // last row is never cut off; the list scrolls inside it with a visible scroll bar.
        let card_h = (ui.available_height() - 2.0).max(140.0);
        card().inner_margin(egui::Margin::same(10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let inner_h = card_h - 22.0;
            ui.set_min_height(inner_h);
            ui.set_max_height(inner_h);
            ui.horizontal(|ui| {
                ui.label(RichText::new(if torrents { "Torrents" } else { "Downloads" }).family(semibold()).size(15.0).color(TEXT()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(format!("{shown} / {total} shown")).size(11.5).color(DIM()));
                    ui.add_space(4.0);
                    self.search_box(ui);
                });
            });
            if self.selection.len() > 1 {
                self.selection_bar(ui, actions);
            }
            ui.add_space(2.0);
            // columns: name (flex), size, status, time left, transfer rate, actions
            // 0.6.0, torrents: name, size, status, peers, time left, down, up, actions
            #[allow(non_snake_case)]
            let FIXED: &[f32] = if torrents { &[116.0, 146.0, 54.0, 78.0, 84.0, 84.0, 108.0] } else { &[150.0, 178.0, 92.0, 108.0, 144.0] };
            let titles: &[&str] = if torrents { &["Name", "Size", "Status", "Peers", "Time left", "Down", "Up", "Actions"] } else { &["File name", "Size", "Status", "Time left", "Transfer rate", "Actions"] };
            let (time, rate, act) = if torrents { (4, 5, 7) } else { (3, 4, 5) };
            let scroll_h = ui.available_height().max(60.0);
            egui::ScrollArea::both().id_salt("downloads").auto_shrink([false, false]).max_height(scroll_h).show(ui, |ui| {
                let full = ui.available_width().max(170.0 + FIXED.iter().sum::<f32>());
                let name_w = full - FIXED.iter().sum::<f32>();
                let mut xs = vec![0.0f32];
                for w in std::iter::once(name_w).chain(FIXED.iter().copied()) {
                    let last = *xs.last().unwrap();
                    xs.push(last + w);
                }
                ui.set_min_width(full);
                // header
                let (hrect, _) = ui.allocate_exact_size(vec2(full, 28.0), Sense::hover());
                ui.painter().rect_filled(hrect, 9.0, alpha(FIELD(), 240));
                ui.painter().rect_stroke(hrect, 9.0, Stroke::new(1.0, CARD_BORDER()), egui::StrokeKind::Inside);
                for (i, title) in titles.iter().enumerate() {
                    let x = hrect.left() + xs[i] + if i == 0 { 40.0 } else { 10.0 };
                    let g = ui.painter().layout_no_wrap(title.to_string(), egui::FontId::new(11.5, semibold()), DIM());
                    ui.painter().galley(pos2(x, hrect.center().y - g.size().y / 2.0), g, DIM());
                    if i > 0 {
                        ui.painter().vline(hrect.left() + xs[i], hrect.y_range().shrink(8.0), Stroke::new(1.0, CARD_BORDER()));
                    }
                }
                ui.add_space(2.0);
                if total == 0 && torrents {
                    self.no_torrents(ui);
                } else if total == 0 {
                    ui.add_space(24.0);
                    ui.vertical_centered(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                        icon(ui.painter(), Icon::Down, r, ACCENT());
                        ui.label(RichText::new("No downloads yet").family(semibold()).size(17.0).color(TEXT()));
                        ui.label(RichText::new("Copy a download link (or a YouTube link) and paste it here.").color(DIM()));
                        ui.add_space(8.0);
                        if ui.add_sized([250.0, 36.0], button_widget("Paste URL from clipboard", true, 13.5)).on_hover_text("Adds the http(s) link that is on the clipboard").clicked() {
                            actions.push((0, "paste"));
                        }
                        ui.add_space(2.0);
                        if ui.add_sized([250.0, 30.0], button_widget("Type a URL\u{2026}", false, 13.0)).clicked() {
                            ui.memory_mut(|m| m.request_focus(egui::Id::unique("pim_url")));
                        }
                        ui.add_space(12.0);
                        ui.label(
                            RichText::new("Tip: with the browser extension (Firefox, Chrome, Edge, Brave) downloads arrive here automatically.")
                                .size(11.5)
                                .color(DIM()),
                        );
                        if ui.add(egui::Button::new(RichText::new("Set up the browser bridge").size(11.5).color(ACCENT())).frame(false)).clicked() {
                            actions.push((0, "bridge"));
                        }
                    });
                } else if shown == 0 {
                    ui.add_space(24.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new(if self.search.trim().is_empty() { "Nothing in this category." } else { "Nothing matches your search." }).color(DIM()));
                        if !self.search.trim().is_empty() && action_button(ui, "Clear search", false).clicked() {
                            actions.push((0, "clear-search"));
                        }
                    });
                }
                ui.spacing_mut().item_spacing.y = 3.0;
                let mut stripe = false;
                for job in &self.jobs {
                    if !visible.contains(&job.id) {
                        continue;
                    }
                    stripe = !stripe;
                    let status = job.status();
                    let (rect, resp) = ui.allocate_exact_size(vec2(full, 38.0), Sense::click());
                    if !ui.is_rect_visible(rect) {
                        continue;
                    }
                    let selected = self.selection.contains(&job.id);
                    let hovered = ui.rect_contains_pointer(rect);
                    {
                        let p = ui.painter();
                        if selected {
                            p.rect_filled(rect, 10.0, alpha(ACCENT(), 26));
                            p.rect_stroke(rect, 10.0, Stroke::new(1.5, alpha(ACCENT(), 210)), egui::StrokeKind::Inside);
                        } else if hovered {
                            p.rect_filled(rect, 10.0, alpha(BTN_HOVER(), 200));
                        } else if stripe {
                            p.rect_filled(rect, 10.0, STRIPE());
                        }
                    }
                    let col = |i: usize| rect.left() + xs[i];
                    let cy = rect.center().y;
                    let tag = if torrents { Some("TORRENT") } else if job.ytdlp { Some("YT") } else if job.stream { Some("HLS") } else { None };
                    file_icon(ui.painter(), Rect::from_center_size(pos2(col(0) + 20.0, cy), vec2(20.0, 22.0)), &job.name, tag);
                    let (g, _) = middle_ellipsis(ui, &job.name, 13.0, TEXT(), name_w - 52.0, selected);
                    ui.painter().galley(pos2(col(0) + 40.0, cy - g.size().y / 2.0), g, TEXT());
                    let size_text = job.display_size();
                    let g = truncated(ui, &size_text, 12.0, DIM(), FIXED[0] - 16.0, false);
                    ui.painter().galley(pos2(col(1) + 10.0, cy - g.size().y / 2.0), g, DIM());
                    // status column: rounded green bar while downloading, otherwise a chip with a symbol
                    let srect = Rect::from_min_max(pos2(col(2) + 10.0, cy - 9.0), pos2(col(3) - 10.0, cy + 9.0));
                    if status == Status::Downloading {
                        let total_bytes = job.total.load(Ordering::Relaxed);
                        if torrents && !job.phase().is_empty() {
                            // Checking files, looking for peers.
                            paint_progress(ui, srect, None, "");
                            let phase = job.phase();
                            let g = truncated(ui, &phase, 11.5, DIM(), FIXED[2] + FIXED[3] - 14.0, false);
                            ui.painter().galley(pos2(col(3) + 10.0, cy - g.size().y / 2.0), g, DIM());
                        } else if job.ytdlp {
                            // 0.2.2: live yt-dlp progress; merging / starting are shown as text.
                            let phase = job.phase();
                            if job.post_processing() {
                                paint_progress(ui, srect, None, &phase);
                            } else if total_bytes > 0 {
                                let p = job.progress();
                                paint_progress(ui, srect, Some(p), &format!("{:.0}%", p * 100.0));
                            } else {
                                paint_progress(ui, srect, None, if phase.is_empty() { "Starting\u{2026}" } else { phase.as_str() });
                            }
                        } else if job.stream {
                            // 0.5.0: length of the video so far.
                            let phase = job.phase();
                            paint_progress(ui, srect, None, if phase.is_empty() { "live" } else { phase.as_str() });
                        } else if total_bytes == 0 {
                            paint_progress(ui, srect, None, &human_compact(job.done.load(Ordering::Relaxed)));
                        } else {
                            let p = job.progress();
                            paint_progress(ui, srect, Some(p), &format!("{:.0}%", p * 100.0));
                        }
                    } else if job.torrent.as_ref().is_some_and(|t| t.is_sharing()) {
                        let g = ui.painter().layout_no_wrap("Sharing".into(), egui::FontId::proportional(11.5), INFO());
                        let chip_rect = Rect::from_min_size(pos2(srect.left(), cy - 11.0), vec2((g.size().x + 32.0).min(srect.width()), 22.0));
                        paint_status_chip(ui.painter(), chip_rect, INFO(), g, Icon::Up);
                    } else {
                        let c = status_color(status);
                        let text = if status == Status::Paused && job.total.load(Ordering::Relaxed) > 0 {
                            format!("{} \u{00b7} {:.0}%", status.label(), job.progress() * 100.0)
                        } else {
                            status.label().to_string()
                        };
                        let g = ui.painter().layout_no_wrap(text, egui::FontId::proportional(11.5), c);
                        let chip_rect = Rect::from_min_size(pos2(srect.left(), cy - 11.0), vec2((g.size().x + 32.0).min(srect.width()), 22.0));
                        paint_status_chip(ui.painter(), chip_rect, c, g, status_icon(status));
                    }
                    let short_error = if status == Status::Error { job.short_error() } else { None };
                    if status == Status::Error {
                        // 0.2.2: short reason in the row (time left + transfer rate columns); full text in the tooltip and pim.log.
                        let reason = short_error.clone().unwrap_or_else(|| "Download failed".to_string());
                        let g = truncated(ui, &reason, 12.0, ERR(), xs[act] - xs[3] - 20.0, false);
                        ui.painter().galley(pos2(col(3) + 10.0, cy - g.size().y / 2.0), g, ERR());
                    } else {
                        let speed = job.speed();
                        let eta = job.eta();
                        if let Some(t) = &job.torrent {
                            let cell = |i: usize, text: Option<String>, color: Color32| {
                                let (text, color) = text.map(|t| (t, color)).unwrap_or(("\u{2013}".into(), DIM()));
                                let g = ui.painter().layout_no_wrap(text, egui::FontId::new(12.0, semibold()), color);
                                ui.painter().galley(pos2(col(i) + 10.0, cy - g.size().y / 2.0), g, color);
                            };
                            let (peers, up) = (t.peers.load(Ordering::Relaxed), t.up_speed.load(Ordering::Relaxed));
                            if status != Status::Downloading || job.phase().is_empty() {
                                cell(3, (peers > 0).then(|| peers.to_string()), TEXT());
                            }
                            cell(6, (up > 0).then(|| format!("{}/s", human(up))), INFO());
                        }
                        let eta = if torrents { eta.trim_end_matches(" left").to_string() } else { eta };
                        let waiting = torrents && status == Status::Downloading && !job.phase().is_empty();
                        let (t, c) = if waiting { ("", DIM()) } else if status == Status::Downloading && !eta.is_empty() { (eta.as_str(), TEXT()) } else { ("\u{2013}", DIM()) };
                        let g = ui.painter().layout_no_wrap(t.to_string(), egui::FontId::proportional(12.0), c);
                        ui.painter().galley(pos2(col(time) + 10.0, cy - g.size().y / 2.0), g, c);
                        let (t, c) = if status == Status::Downloading && speed > 0.0 { (format!("{}/s", human(speed as u64)), ACCENT()) } else { ("\u{2013}".to_string(), DIM()) };
                        let g = ui.painter().layout_no_wrap(t, egui::FontId::new(12.0, semibold()), c);
                        ui.painter().galley(pos2(col(rate) + 10.0, cy - g.size().y / 2.0), g, c);
                    }
                    // row actions: 0.2.1 only on the hovered or selected row; 0.2.2 failed rows always show Retry + Open log
                    if hovered || selected || status == Status::Error {
                        let id = ui.scope_id().with(("row", job.id));
                        let mut bx = col(act) + 8.0;
                        let mut slot = || {
                            let r = Rect::from_center_size(pos2(bx + 14.0, cy), vec2(28.0, 28.0));
                            bx += 32.0;
                            r
                        };
                        if status == Status::Error {
                            if job.link_expired() && row_icon_button(ui, slot(), id.with("refresh"), Icon::Link, ACCENT(), "Refresh download address (the link has probably expired)") {
                                actions.push((job.id, "refresh"));
                            }
                            if row_icon_button(ui, slot(), id.with("retry"), Icon::Retry, ACCENT(), "Retry") {
                                actions.push((job.id, "retry"));
                            }
                            if !job.link_expired() && row_icon_button(ui, slot(), id.with("log"), Icon::Log, TEXT(), "Open log (pim.log)") {
                                actions.push((job.id, "log"));
                            }
                        } else if matches!(status, Status::Paused | Status::Queued) {
                            if row_icon_button(ui, slot(), id.with("start"), Icon::Resume, ACCENT(), "Start") {
                                actions.push((job.id, "start"));
                            }
                        } else if status == Status::Downloading {
                            if row_icon_button(ui, slot(), id.with("pause"), Icon::Pause, WARN(), "Pause") {
                                actions.push((job.id, "pause"));
                            }
                        } else if let Some(t) = &job.torrent {
                            if t.is_sharing() {
                                if row_icon_button(ui, slot(), id.with("unshare"), Icon::Pause, WARN(), "Stop sharing") {
                                    actions.push((job.id, "unshare"));
                                }
                            } else if row_icon_button(ui, slot(), id.with("share"), Icon::Up, TEXT(), "Share with others") {
                                actions.push((job.id, "share"));
                            }
                        } else if row_icon_button(ui, slot(), id.with("verify"), Icon::Shield, TEXT(), "Check the SHA-256 checksum") {
                            actions.push((job.id, "verify"));
                        }
                        if row_icon_button(ui, slot(), id.with("open"), Icon::Folder, TEXT(), "Open folder") {
                            actions.push((job.id, "open"));
                        }
                        if row_icon_button(ui, slot(), id.with("remove"), Icon::Delete, ERR(), "Remove from list\u{2026}") {
                            actions.push((job.id, "remove"));
                        }
                    }
                    let mut hover = format!("{}\n{}\nSize: {size_text}", job.name, job.url);
                    if status == Status::Downloading && job.ytdlp {
                        let phase = job.phase();
                        if !phase.is_empty() {
                            hover = format!("{hover}\n{phase}");
                        }
                    }
                    if let Some(q) = job.quality {
                        hover = format!("{hover}\nQuality: up to {q}p");
                    }
                    if let Some(error) = job.error() {
                        if !error.is_empty() {
                            hover = format!("{hover}\n\n{error}");
                        }
                    }
                    let resp = resp.on_hover_text(hover);
                    if resp.clicked() {
                        let modifiers = ui.input(|i| i.modifiers);
                        click_row(&mut self.selection, &mut self.anchor, &visible, job.id, modifiers.command, modifiers.shift);
                    }
                    if resp.secondary_clicked() && !selected {
                        click_row(&mut self.selection, &mut self.anchor, &visible, job.id, false, false);
                    }
                    let many = selected && self.selection.len() > 1;
                    resp.context_menu(|ui| row_menu(ui, job, many, actions));
                    // 0.3.0: double-click opens the download's progress window (IDM-style).
                    if resp.double_clicked() {
                        self.progress.show(job.id);
                    }
                }
            });
        });
    }
}

impl App {
    fn search_box(&mut self, ui: &mut egui::Ui) {
        let id = egui::Id::unique("pim_search");
        let resp = ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .id(id)
                .desired_width(230.0)
                .font(egui::FontId::proportional(12.5))
                .hint_text("Search name, site or status")
                .margin(egui::Margin { left: 26, right: 22, top: 5, bottom: 5 }),
        );
        let left = Rect::from_center_size(pos2(resp.rect.left() + 14.0, resp.rect.center().y), vec2(15.0, 15.0));
        icon(ui.painter(), Icon::Search, left, DIM());
        if self.search.is_empty() {
            return;
        }
        if resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.search.clear();
        }
        let right = Rect::from_center_size(pos2(resp.rect.right() - 13.0, resp.rect.center().y), vec2(16.0, 16.0));
        let clear = ui.interact(right, id.with("clear"), Sense::click()).on_hover_text("Clear the search");
        icon(ui.painter(), Icon::Close, right, if clear.hovered() { TEXT() } else { DIM() });
        if clear.clicked() {
            self.search.clear();
        }
    }

    /// Actions for two or more selected downloads.
    fn selection_bar(&mut self, ui: &mut egui::Ui, actions: &mut Vec<(u64, &'static str)>) {
        let count = |want: &[Status]| self.jobs.iter().filter(|j| self.selection.contains(&j.id) && want.contains(&j.status())).count();
        let items = [
            ("Resume", "bulk-start", count(&[Status::Paused, Status::Queued])),
            ("Pause", "bulk-pause", count(&[Status::Downloading])),
            ("Retry", "bulk-retry", count(&[Status::Error])),
        ];
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{} selected", self.selection.len())).family(semibold()).size(12.5).color(ACCENT()));
            for (label, action, n) in items {
                let text = if n > 0 { format!("{label} ({n})") } else { label.to_string() };
                if ui.add_enabled_ui(n > 0, |ui| action_button(ui, &text, false)).inner.clicked() {
                    actions.push((0, action));
                }
            }
            if action_button(ui, "Remove\u{2026}", false).clicked() {
                actions.push((0, "bulk-remove"));
            }
            if action_button(ui, "Clear selection", false).clicked() {
                self.selection.clear();
            }
        });
        ui.add_space(2.0);
    }

    fn selected_with(&self, want: &[Status]) -> Vec<u64> {
        self.jobs.iter().filter(|j| self.selection.contains(&j.id) && want.contains(&j.status())).map(|j| j.id).collect()
    }

    fn run_action(&mut self, id: u64, action: &str) {
        let job = self.jobs.iter().find(|j| j.id == id).cloned();
        match (action, job) {
            ("start", Some(job)) => start(&job),
            ("retry", Some(job)) => {
                crate::pimlog::info(format!("Retry by the user: '{}'", job.name));
                start(&job);
                self.status = format!("Retrying {}\u{2026}", job.name);
            }
            ("pause", Some(job)) => job.pause(),
            ("open", Some(job)) if job.torrent.as_ref().is_some_and(|t| !t.single) => crate::platform::open_path(&job.dest.join(&job.name)),
            ("open", Some(job)) => crate::platform::open_path(&job.dest),
            (action, Some(job)) if self.torrent_action(&job, action) => {}
            ("refresh", Some(_)) => self.begin_refresh(id),
            ("verify", Some(_)) => self.progress.show_verify(id),
            ("remove", Some(_)) => self.confirm_remove = vec![id],
            ("log", _) => open_log_file(),
            ("bulk-resume", _) => self.resume_many(&self.selected_with(&[Status::Paused, Status::Queued, Status::Error])),
            ("bulk-start", _) => self.resume_many(&self.selected_with(&[Status::Paused, Status::Queued])),
            ("bulk-retry", _) => self.resume_many(&self.selected_with(&[Status::Error])),
            ("bulk-pause", _) => {
                let ids = self.selected_with(&[Status::Downloading]);
                self.jobs.iter().filter(|j| ids.contains(&j.id)).for_each(Job::pause);
            }
            ("bulk-remove", _) => self.confirm_remove = self.jobs.iter().filter(|j| self.selection.contains(&j.id)).map(|j| j.id).collect(),
            ("clear-search", _) => self.search.clear(),
            ("paste", _) => self.paste_from_clipboard(),
            ("bridge", _) => {
                self.settings_tab = SettingsTab::Firefox;
                self.settings_open = true;
            }
            _ => {}
        }
    }
}

/// Right-click menu of a row; `many` = the row is part of a larger selection.
fn row_menu(ui: &mut egui::Ui, job: &Job, many: bool, actions: &mut Vec<(u64, &'static str)>) {
    let status = job.status();
    let mut item = |ui: &mut egui::Ui, show: bool, label: &str, action: &'static str| {
        if show && ui.button(label).clicked() {
            actions.push((job.id, action));
            ui.close();
        }
    };
    if many {
        item(ui, true, "Resume or retry selected", "bulk-resume");
        item(ui, true, "Pause selected", "bulk-pause");
        ui.separator();
        item(ui, true, "Remove selected\u{2026}", "bulk-remove");
        return;
    }
    if job.torrent.is_some() {
        crate::torrent_ui::menu(ui, job, actions);
        return;
    }
    item(ui, matches!(status, Status::Paused | Status::Queued), "Resume", "start");
    item(ui, status == Status::Downloading, "Pause", "pause");
    item(ui, status == Status::Error, "Retry", "retry");
    item(ui, job.can_refresh(), "Refresh download address\u{2026}", "refresh");
    item(ui, true, "SHA-256 checksum\u{2026}", "verify");
    item(ui, true, "Show the download window", "details");
    queue_menu(ui, job, actions);
    ui.separator();
    ui.menu_button("Copy", |ui| {
        for (label, text) in [("Name", job.name.clone()), ("Download address", job.url.clone()), ("Folder and name", job.dest.join(&job.name).display().to_string())] {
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
    item(ui, status == Status::Done, "Open file", "open-file");
    item(ui, true, "Open folder", "open");
    item(ui, status == Status::Error, "Open log", "log");
    ui.separator();
    item(ui, true, "Remove\u{2026}", "remove");
}

/// 0.6.0: the place in the queue.
pub(crate) fn queue_menu(ui: &mut egui::Ui, job: &Job, actions: &mut Vec<(u64, &'static str)>) {
    ui.menu_button("Move in the list", |ui| {
        for (label, action) in [("To the top", "move-top"), ("Up", "move-up"), ("Down", "move-down"), ("To the bottom", "move-bottom")] {
            if ui.button(label).clicked() {
                actions.push((job.id, action));
                ui.close();
            }
        }
    });
}

/// Every word must be in the name, in the address (without its query) or in the status.
fn matches_search(search: &str, name: &str, url: &str, status: &str) -> bool {
    let text = format!("{name}\n{}\n{status}", url.split(['?', '#']).next().unwrap_or("")).to_lowercase();
    search.to_lowercase().split_whitespace().all(|word| text.contains(word))
}

/// Click = only this row, Ctrl (Command on a Mac) = add or remove it, Shift = everything between
/// the last clicked row and this one.
fn click_row(selection: &mut std::collections::HashSet<u64>, anchor: &mut Option<u64>, visible: &[u64], id: u64, toggle: bool, range: bool) {
    let at = |id: u64| visible.iter().position(|v| *v == id);
    if range && let (Some(a), Some(b)) = (anchor.and_then(at), at(id)) {
        if !toggle {
            selection.clear();
        }
        selection.extend(&visible[a.min(b)..=a.max(b)]);
        return;
    }
    if toggle {
        if !selection.remove(&id) {
            selection.insert(id);
        }
    } else {
        selection.clear();
        selection.insert(id);
    }
    *anchor = Some(id);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search() {
        let hit = |s: &str| matches_search(s, "Ubuntu-24.04.iso", "https://releases.example.org/a/Ubuntu-24.04.iso?token=secret", "Paused");
        assert!(hit("") && hit("  ") && hit("ubuntu") && hit("EXAMPLE.org iso") && hit("paused ubu"));
        assert!(!hit("ubuntu debian") && !hit("secret") && !hit("done"));
    }

    #[test]
    fn selecting() {
        let (mut sel, mut anchor) = (std::collections::HashSet::new(), None);
        let rows = [10, 20, 30, 40];
        let sorted = |s: &std::collections::HashSet<u64>| { let mut v: Vec<u64> = s.iter().copied().collect(); v.sort(); v };
        click_row(&mut sel, &mut anchor, &rows, 20, false, false);
        assert_eq!(sorted(&sel), [20]);
        click_row(&mut sel, &mut anchor, &rows, 40, false, true);
        assert_eq!(sorted(&sel), [20, 30, 40]);
        click_row(&mut sel, &mut anchor, &rows, 10, false, true);
        assert_eq!(sorted(&sel), [10, 20]);
        click_row(&mut sel, &mut anchor, &rows, 40, true, false);
        assert_eq!(sorted(&sel), [10, 20, 40]);
        click_row(&mut sel, &mut anchor, &rows, 10, true, false);
        assert_eq!(sorted(&sel), [20, 40]);
        // the row the range started at is no longer shown
        anchor = Some(99);
        click_row(&mut sel, &mut anchor, &rows, 30, false, true);
        assert_eq!(sorted(&sel), [30]);
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        clear_color()
    }

    /// Pro Internet Manager: eframe only calls `logic` (not `ui`) while the window is minimized,
    /// e.g. after "Start with Windows". Run the same queue calls as at the top of `ui` then,
    /// so Firefox bridge requests and the scheduler keep working in the background.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Close-to-tray, tray Exit and --minimized (runs while hidden too).
        self.tray_logic(ctx);
        #[cfg(target_os = "macos")]
        for link in crate::tray::take_links() {
            self.add_url(link, Vec::new(), None);
        }
        self.power_step();
        self.save_queue();
        if ctx.input(|i| i.viewport().minimized == Some(true)) || crate::tray::is_hidden() {
            self.receive(ctx);
            self.apply_schedule();
            if self.auto_start {
                self.schedule();
            }
            // 0.3.1: windows can only be created in a full pass (`ui`), never from here.
            self.progress_wake(ctx);
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.progress.wake_sent = None;
        self.ensure_assets(&ctx);
        self.receive(&ctx);
        self.apply_schedule();
        let mut actions: Vec<(u64, &'static str)> = Vec::new();
        if ui.input(|i| i.key_pressed(egui::Key::F12)) {
            self.settings_open = true;
        }
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
            ui.memory_mut(|m| m.request_focus(egui::Id::unique("pim_search")));
        }
        if self.confirm_remove.is_empty() && !self.torrent_ui.is_open() && !self.browser.is_open() && !self.settings_open && self.refresh.is_none() && ui.memory(|m| m.focused().is_none()) {
            if ui.input(|i| i.key_pressed(egui::Key::Delete)) && !self.selection.is_empty() {
                actions.push((0, "bulk-remove"));
            }
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::A)) {
                self.selection = self.jobs.iter().filter(|j| self.visible(j)).map(|j| j.id).collect();
            }
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.selection.clear();
            }
        }

        paint_background(ui, self.bg_tex.as_ref());
        self.menu_bar(ui);
        self.header(ui, &mut actions);
        self.footer(ui);
        self.categories(ui);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::TRANSPARENT).inner_margin(egui::Margin { left: 12, right: 16, top: 12, bottom: 12 }))
            .show(ui, |ui| {
                self.address_card(ui);
                ui.add_space(4.0);
                self.table(ui, &mut actions);
            });

        for (id, action) in actions {
            self.run_action(id, action);
        }
        if self.auto_start {
            self.schedule();
        }
        self.settings_window(&ctx);
        self.updates_window(&ctx);
        self.changelog_window(&ctx);
        self.update_prompts(&ctx);
        self.exit_dialogs(&ctx);
        self.remove_dialog(&ctx);
        self.refresh_window(&ctx);
        self.power_window(&ctx);
        self.import_window(&ctx);
        self.torrent_windows(&ctx);
        self.file_browser(&ctx);
        self.dropped_files(&ctx);
        // 0.3.0: standalone progress window per active download.
        self.progress_windows(&ctx);
        ctx.request_repaint_after(Duration::from_millis(250));
    }

    fn on_exit(&mut self) {
        self.save_queue();
    }
}

/// Screenshot/preview helper: `--demo` fills the list with sample rows (no network, no API, no config writes).
pub(crate) fn demo_jobs(app: &mut App) {
    let rows: [(&str, Status, u64, u64, bool); 8] = [
        ("Ubuntu-24.04-desktop-amd64.iso", Status::Downloading, 6_012_954_624, 2_405_181_849, false),
        ("trailer_1080p.m3u8.mp4", Status::Downloading, 0, 48_000_000, true),
        ("youtube-dQw4w9WgXcQ.mp4", Status::Queued, 0, 0, true),
        ("ComfyUI_portable_v0.4.7z", Status::Paused, 1_932_735_283, 1_101_659_111, false),
        ("project-assets-final.zip", Status::Done, 681_574_400, 681_574_400, false),
        ("lecture-week-07.mp3", Status::Done, 54_525_952, 54_525_952, false),
        ("installer-setup-x64.exe", Status::Error, 0, 0, false),
        ("annual-report-2026.pdf", Status::Done, 4_823_449, 4_823_449, false),
    ];
    for (name, status, total, done, stream) in rows {
        let ytdlp = name.starts_with("youtube-");
        let url = if ytdlp { "https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string() } else { format!("https://example.invalid/{name}") };
        let job = Job::new(url, app.folder.clone(), name.to_string(), app.connections, Vec::new(), stream, ytdlp, if ytdlp { Some(1080) } else { None });
        job.total.store(total, Ordering::Relaxed);
        job.done.store(done, Ordering::Relaxed);
        if !stream && total > 0 && matches!(status, Status::Downloading | Status::Paused) {
            // 0.3.0: sample connections for the progress window preview.
            let count = app.connections.max(1) as u64;
            let chunk = total / count;
            let segs: Vec<Segment> = (0..count)
                .map(|i| {
                    let len = if i + 1 == count { total - chunk * i } else { chunk };
                    let seg = Segment::new(chunk * i, len, (done / count).min(len) * (90 + (i * 7) % 20) / 100);
                    seg.set(if status == Status::Paused { SEG_STOPPED } else { SEG_RECEIVING });
                    seg
                })
                .collect();
            job.resumable.store(1, Ordering::Relaxed);
            job.set_segments(segs);
        }
        job.set_status(status);
        if status == Status::Error {
            job.set_error("demo: connection refused".into());
        }
        app.jobs.push(job);
    }
    let animated: Vec<Job> = app.jobs.iter().filter(|j| j.status() == Status::Downloading).cloned().collect();
    thread::spawn(move || loop {
        for (n, job) in animated.iter().enumerate() {
            job.done.fetch_add(if n == 0 { 1_480_000 } else { 260_000 }, Ordering::Relaxed);
            let segs = job.segments();
            let count = segs.len().max(1) as u64;
            for seg in &segs {
                seg.done.fetch_add(1_480_000 / count, Ordering::Relaxed);
            }
        }
        thread::sleep(Duration::from_millis(100));
    });
    app.selection = app.jobs.first().map(|j| j.id).into_iter().collect();
    app.status = "Added to queue.".into();
}

pub(crate) fn status_color(status: Status) -> Color32 {
    match status {
        Status::Queued => DIM(),
        Status::Downloading => ACCENT(),
        Status::Paused => WARN(),
        Status::Done => OK(),
        Status::Error => ERR(),
    }
}

/// Appearance tab row: swatches of the preset plus its name; returns true when clicked.
fn theme_row(ui: &mut egui::Ui, kind: ThemeKind, selected: bool) -> bool {
    let p = palette_for(kind);
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 42.0), Sense::click());
    let painter = ui.painter();
    if selected {
        painter.rect_filled(rect, 10.0, alpha(ACCENT(), 30));
        painter.rect_stroke(rect, 10.0, Stroke::new(1.2, alpha(ACCENT(), 200)), egui::StrokeKind::Inside);
    } else if resp.hovered() {
        painter.rect_filled(rect, 10.0, BTN_HOVER());
    } else {
        painter.rect_stroke(rect, 10.0, Stroke::new(1.0, CARD_BORDER()), egui::StrokeKind::Inside);
    }
    // swatch strip: background, card, border, accent, text
    let mut x = rect.left() + 12.0;
    for c in [p.bg, p.card, p.card_border, p.accent, p.text] {
        let r = Rect::from_center_size(pos2(x + 9.0, rect.center().y), vec2(18.0, 18.0));
        painter.rect_filled(r, 5.0, c);
        painter.rect_stroke(r, 5.0, Stroke::new(1.0, alpha(DIM(), 120)), egui::StrokeKind::Inside);
        x += 22.0;
    }
    let g = painter.layout_no_wrap(kind.label().to_string(), egui::FontId::new(13.5, semibold()), TEXT());
    painter.galley(pos2(x + 10.0, rect.center().y - g.size().y / 2.0), g, TEXT());
    if selected {
        let r = Rect::from_center_size(pos2(rect.right() - 22.0, rect.center().y), vec2(20.0, 20.0));
        icon(painter, Icon::Check, r, ACCENT());
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

/// "1  text" line for the step-by-step help.
fn numbered(ui: &mut egui::Ui, n: usize, text: &str) {
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
        ui.painter().circle_filled(rect.center(), 9.0, alpha(ACCENT(), 40));
        ui.painter().circle_stroke(rect.center(), 9.0, Stroke::new(1.0, alpha(ACCENT(), 160)));
        let g = ui.painter().layout_no_wrap(n.to_string(), egui::FontId::new(11.0, semibold()), ACCENT());
        ui.painter().galley(rect.center() - g.size() / 2.0, g, ACCENT());
        ui.add(egui::Label::new(RichText::new(text).color(TEXT())).wrap());
    });
}

const FIREFOX_ADDON_URL: &str = "https://addons.mozilla.org/firefox/downloads/latest/pro-internet-manager-bridge/latest.xpi";

/// Opens the signed add-on in Firefox (falls back to the default browser).
#[allow(unreachable_code)]
fn open_firefox_addon() {
    // Linux: the default browser (Firefox, Zen, LibreWolf, Floorp, ... all install the signed add-on).
    #[cfg(not(windows))]
    {
        crate::update::open_url(FIREFOX_ADDON_URL);
        return;
    }
    let candidates = [
        std::env::var("ProgramFiles").ok().map(|p| PathBuf::from(p).join(r"Mozilla Firefox\firefox.exe")),
        std::env::var("ProgramFiles(x86)").ok().map(|p| PathBuf::from(p).join(r"Mozilla Firefox\firefox.exe")),
        std::env::var("LOCALAPPDATA").ok().map(|p| PathBuf::from(p).join(r"Mozilla Firefox\firefox.exe")),
    ];
    if let Some(firefox) = candidates.into_iter().flatten().find(|p| p.is_file()) {
        if std::process::Command::new(firefox).arg(FIREFOX_ADDON_URL).spawn().is_ok() {
            return;
        }
    }
    crate::update::open_url(FIREFOX_ADDON_URL);
}

/// chromium-extension folder next to the exe (installed by the setup), else the exe folder.
fn chromium_extension_folder() -> PathBuf {
    // Screenshots show the folder of a normal Windows installation.
    if crate::autostart::is_demo() {
        return PathBuf::from(r"C:\Program Files\Pro Internet Manager\chromium-extension");
    }
    // macOS: a copy outside the app, because a browser cannot open a folder inside an app.
    #[cfg(target_os = "macos")]
    if let Some(folder) = crate::platform::mac_extension_folder() {
        return folder;
    }
    let dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())).unwrap_or_else(|| PathBuf::from("."));
    let folder = dir.join("chromium-extension");
    if folder.is_dir() { folder } else { dir }
}

/// Opens pim.log in Notepad (falls back to the default app).
pub(crate) fn open_log_file() {
    let path = crate::pimlog::ensure_exists();
    if !crate::platform::open_text_file(&path) {
        crate::platform::open_path(&path);
    }
}

fn status_icon(status: Status) -> Icon {
    match status {
        Status::Queued => Icon::Clock,
        Status::Downloading => Icon::Down,
        Status::Paused => Icon::Pause,
        Status::Done => Icon::Check,
        Status::Error => Icon::Alert,
    }
}
