//! Pro Internet Manager 0.3.0: a standalone progress window per active download (like IDM's
//! "download status" dialog). It shows the address, status, size, downloaded part, transfer
//! rate, time left and resume capability, an overall progress bar, Pause/Resume and Cancel,
//! and (details) a bar with the start position and progress of every connection plus a table
//! of the connections. When the download finishes the same window turns into a
//! "Download complete" window (Open / Open folder / Close); when it fails it shows the reason
//! (Retry / Open log / Close).
//!
//! A window opens when a download starts or resumes (Options > General can turn this off).
//! Closing it with the window's close button only hides the window: the download continues.
//! "Cancel" stops the download (it stays in the list as paused, resumable) and closes it.

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use egui::{Color32, Rect, RichText, Sense, Stroke, pos2, vec2};

use super::*;
use crate::theme::*;

const WIDTH: f32 = 560.0;
/// Outer margin of the window content (top + bottom).
const MARGIN: f32 = 14.0;

/// State of the progress windows (one per download id).
#[derive(Default)]
pub(crate) struct Windows {
    open: HashMap<u64, WinState>,
    /// Last status seen per download: a window opens on the change to Downloading.
    last: HashMap<u64, Status>,
    /// When a full pass was last asked for while the main window is hidden (see `progress_wake`).
    pub(crate) wake_sent: Option<Instant>,
    /// Preview mode: do not open windows by themselves.
    pub(crate) quiet: bool,
}

struct WinState {
    details: bool,
    /// Height last asked for; the window follows the height of its content.
    height: Option<f32>,
    /// Content height measured in the previous frame.
    measured: f32,
    opened: Instant,
    /// 0.5.0: the checksum section is open.
    verify: bool,
}

impl WinState {
    fn new() -> Self {
        Self { details: true, height: None, measured: 0.0, opened: Instant::now(), verify: false }
    }
}

enum Action {
    Pause,
    Resume,
    Cancel,
    Retry,
    Refresh,
    Close,
    OpenFile,
    OpenFolder,
    Log,
}

impl Windows {
    /// Opens the window of a download (also used by "Show progress window" in the list).
    pub(crate) fn show(&mut self, id: u64) {
        self.open.entry(id).or_insert_with(WinState::new);
    }

    /// Opens the window of a finished download with its checksum.
    pub(crate) fn show_verify(&mut self, id: u64) {
        self.open.entry(id).or_insert_with(WinState::new).verify = true;
    }
}

impl App {
    /// Preview (`--demo-window=`): opens the window of the first sample download with `status`.
    pub(crate) fn demo_window(&mut self, status: Status) {
        let Some(job) = self.jobs.iter().find(|j| j.status() == status) else { return };
        if status == Status::Done {
            // SHA-256 of an empty text: sample data, the sample file does not exist.
            let sample = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
            *job.hash.lock().unwrap_or_else(|e| e.into_inner()) = crate::verify::Hash::Ready(sample.into());
            *job.expected.lock().unwrap_or_else(|e| e.into_inner()) = sample.into();
            self.progress.show_verify(job.id);
        } else {
            self.progress.show(job.id);
            if let Some(window) = self.progress.open.get_mut(&job.id) {
                window.details = true;
            }
        }
    }

    /// 0.3.1: called from `logic` while the main window is hidden or minimized. eframe then runs
    /// no egui pass, and opening a window outside a pass panics. So when a progress window has to
    /// open, ask for one full pass: `RequestPaintWhileHidden` makes eframe run `ui` for a hidden
    /// window too. Once the progress window is visible, eframe keeps running `ui` by itself.
    pub(crate) fn progress_wake(&mut self, ctx: &egui::Context) {
        let starting = self.progress_window
            && self.jobs.iter().any(|j| j.status() == Status::Downloading && self.progress.last.get(&j.id) != Some(&Status::Downloading));
        if !starting && self.progress.open.is_empty() {
            return;
        }
        if self.progress.wake_sent.is_some_and(|at| at.elapsed() < Duration::from_secs(2)) {
            return;
        }
        self.progress.wake_sent = Some(Instant::now());
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::RequestPaintWhileHidden);
    }

    /// Called at the end of every full pass (`ui`), never from `logic`.
    pub(crate) fn progress_windows(&mut self, ctx: &egui::Context) {
        // Open a window when a download starts or resumes.
        let mut alive = Vec::with_capacity(self.jobs.len());
        for job in &self.jobs {
            let status = job.status();
            let before = self.progress.last.insert(job.id, status);
            if self.progress_window && !self.progress.quiet && status == Status::Downloading && before != Some(Status::Downloading) {
                self.progress.show(job.id);
            }
            // A checksum was filled in during the download: compare it now, always visibly.
            if status == Status::Done && before.is_some_and(|b| b != Status::Done) && matches!(crate::verify::parse_expected(&job.expected()), crate::verify::Expected::Hash(_)) {
                self.progress.show_verify(job.id);
            }
            alive.push(job.id);
        }
        self.progress.last.retain(|id, _| alive.contains(id));
        self.progress.open.retain(|id, _| alive.contains(id));

        let ids: Vec<u64> = self.progress.open.keys().copied().collect();
        let mut actions: Vec<(u64, Action)> = Vec::new();
        for id in ids {
            let Some(job) = self.jobs.iter().find(|j| j.id == id).cloned() else { continue };
            let status = job.status();
            if status == Status::Done && !self.complete_window && !self.progress.open.get(&id).is_some_and(|s| s.verify) {
                actions.push((id, Action::Close));
                continue;
            }
            let Some(state) = self.progress.open.get_mut(&id) else { continue };
            let title = window_title(&job);
            let viewport = egui::ViewportId::from_hash_of(("pim-progress", id));
            let first = state.height.is_none();
            let guess = if state.measured > 0.0 { state.measured } else { 420.0 };
            // Follow the content height (details shown / hidden, complete, failed).
            let resize = !first && state.measured > 0.0 && state.height.is_some_and(|h| (h - state.measured).abs() > 2.0);
            let want = vec2(WIDTH, guess);
            if first || resize {
                state.height = Some(guess);
            }
            let builder = egui::ViewportBuilder::default()
                .with_title(title.clone())
                .with_app_id("pro-internet-manager")
                .with_inner_size(want)
                .with_min_inner_size([480.0, 200.0])
                .with_icon(crate::theme::window_icon());
            // 0.3.1: while the main window is hidden, eframe cannot create the native window of an
            // immediate viewport (egui then panics); deferred viewports are created after the pass.
            // So the first pass only creates the window, the next ones draw it.
            if !ctx.embed_viewports() && !ctx.input(|i| i.raw.viewports.contains_key(&viewport)) {
                state.height = None;
                let bg = BG();
                ctx.show_viewport_deferred(viewport, builder, move |ui, _| {
                    ui.painter().rect_filled(ui.max_rect(), 0.0, bg);
                });
                ctx.request_repaint();
                continue;
            }
            let WinState { details, verify, measured, opened, .. } = &mut *state;
            let opened = *opened;
            ctx.show_viewport_immediate(viewport, builder, |ui, class| {
                let vctx = ui.ctx().clone();
                if class != egui::ViewportClass::EmbeddedWindow {
                    vctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
                    if resize {
                        vctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(want));
                    }
                    if first {
                        vctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    }
                    if vctx.input(|i| i.viewport().close_requested()) {
                        actions.push((id, Action::Close));
                    }
                }
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(BG()).inner_margin(egui::Margin::same(14)))
                    .show(ui, |ui| {
                        let top = ui.cursor().top();
                        if let Some(action) = window_ui(ui, &job, details, verify, opened) {
                            actions.push((id, action));
                        }
                        // Content height = where the next widget would go (not the panel's full height).
                        *measured = (ui.cursor().top() - top - ui.spacing().item_spacing.y + 2.0 * MARGIN).ceil();
                    });
            });
        }

        for (id, action) in actions {
            let Some(job) = self.jobs.iter().find(|j| j.id == id).cloned() else { continue };
            match action {
                Action::Pause => {
                    crate::pimlog::info(format!("Progress window: pause '{}'", job.name));
                    job.pause();
                }
                Action::Resume => {
                    crate::pimlog::info(format!("Progress window: resume '{}'", job.name));
                    start(&job);
                }
                Action::Cancel => {
                    crate::pimlog::info(format!("Progress window: cancel '{}' (kept as paused)", job.name));
                    job.pause();
                    self.progress.open.remove(&id);
                }
                Action::Retry => {
                    crate::pimlog::info(format!("Progress window: retry '{}'", job.name));
                    start(&job);
                }
                Action::Refresh => {
                    self.progress.open.remove(&id);
                    self.begin_refresh(id);
                }
                Action::Close => {
                    self.progress.open.remove(&id);
                }
                Action::OpenFile => {
                    crate::platform::open_path(&job.dest.join(&job.name));
                    self.progress.open.remove(&id);
                }
                Action::OpenFolder => {
                    crate::update::open_folder_select(&job.dest.join(&job.name));
                    self.progress.open.remove(&id);
                }
                Action::Log => crate::ui::open_log_file(),
            }
        }
        if !self.progress.open.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }
}

fn window_title(job: &Job) -> String {
    match job.status() {
        Status::Done => format!("Download complete - {}", job.name),
        Status::Error => format!("Download failed - {}", job.name),
        Status::Paused => format!("Paused {} - {}", percent_text(job), job.name),
        _ => {
            if job.total.load(Ordering::Relaxed) > 0 {
                format!("{} {}", percent_text(job), job.name)
            } else {
                job.name.clone()
            }
        }
    }
}

fn percent_text(job: &Job) -> String {
    if job.total.load(Ordering::Relaxed) == 0 {
        String::new()
    } else {
        format!("{:.0}%", job.progress() * 100.0)
    }
}

/// Status line of the window (IDM: "Receiving data...").
fn status_text(job: &Job) -> (String, Color32) {
    match job.status() {
        Status::Queued => ("Waiting in the queue".into(), DIM()),
        Status::Paused => ("Paused".into(), WARN()),
        Status::Done => ("Complete".into(), OK()),
        Status::Error => ("Failed".into(), ERR()),
        Status::Downloading => {
            if job.ytdlp || job.stream || job.torrent.is_some() {
                let phase = job.phase();
                (if phase.is_empty() { "Receiving data\u{2026}".into() } else { phase }, INFO())
            } else if job.segments().iter().any(|s| s.state.load(Ordering::Relaxed) == SEG_RECEIVING) {
                ("Receiving data\u{2026}".into(), INFO())
            } else {
                ("Connecting\u{2026}".into(), INFO())
            }
        }
    }
}

fn info_row(ui: &mut egui::Ui, label: &str, value: RichText) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(130.0, 18.0), Sense::hover());
        ui.painter().text(pos2(rect.left(), rect.center().y), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(12.5), DIM());
        ui.label(value);
    });
}

fn value(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).size(12.5).color(TEXT())
}

fn window_ui(ui: &mut egui::Ui, job: &Job, details: &mut bool, verify: &mut bool, opened: Instant) -> Option<Action> {
    let mut action = None;
    let status = job.status();
    let total = job.total.load(Ordering::Relaxed);
    let done = job.done.load(Ordering::Relaxed);

    // Header: file icon + name
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(30.0, 34.0), Sense::hover());
        file_icon(ui.painter(), rect, &job.name, if job.torrent.is_some() { Some("TORRENT") } else if job.ytdlp { Some("YT") } else if job.stream { Some("HLS") } else { None });
        ui.add_space(6.0);
        let width = ui.available_width();
        let (galley, cut) = middle_ellipsis(ui, &job.name, 15.0, TEXT(), width, true);
        let resp = ui.add(egui::Label::new(galley).sense(Sense::hover()));
        if cut {
            resp.on_hover_text(&job.name);
        }
    });
    ui.add_space(6.0);

    card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 3.0;
        let url = crate::pimlog::short_url(&job.url);
        let width = ui.available_width() - 136.0;
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(130.0, 18.0), Sense::hover());
            ui.painter().text(pos2(rect.left(), rect.center().y), egui::Align2::LEFT_CENTER, "Address", egui::FontId::proportional(12.5), DIM());
            let galley = truncated(ui, &url, 12.5, TEXT(), width, false);
            ui.add(egui::Label::new(galley).sense(Sense::hover())).on_hover_text(&url);
        });
        let (text, color) = status_text(job);
        info_row(ui, "Status", RichText::new(text).size(12.5).color(color).family(semibold()));
        match status {
            Status::Done => {
                info_row(ui, "File size", value(human(if total > 0 { total } else { done })));
                let path = job.dest.join(&job.name).display().to_string();
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(130.0, 18.0), Sense::hover());
                    ui.painter().text(pos2(rect.left(), rect.center().y), egui::Align2::LEFT_CENTER, "Saved as", egui::FontId::proportional(12.5), DIM());
                    let galley = truncated(ui, &path, 12.5, TEXT(), width, false);
                    ui.add(egui::Label::new(galley).sense(Sense::hover())).on_hover_text(&path);
                });
            }
            Status::Error => {
                info_row(ui, "Downloaded", value(if total > 0 { format!("{} of {}", human(done), human(total)) } else { human(done) }));
                let reason = job.short_error().unwrap_or_else(|| "Unknown error (see the log)".into());
                ui.horizontal_top(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(130.0, 18.0), Sense::hover());
                    ui.painter().text(pos2(rect.left(), rect.center().y), egui::Align2::LEFT_CENTER, "Reason", egui::FontId::proportional(12.5), DIM());
                    // 0.4.0: a long reason wraps, it used to push the buttons out of the window.
                    ui.add(egui::Label::new(RichText::new(reason).size(12.5).color(ERR())).wrap());
                });
                if job.link_expired() {
                    ui.add_space(2.0);
                    let text = if done > 0 { "The link has probably expired. With a new link the download continues where it stopped." } else { "The link has probably expired. Get a new one from the page it came from." };
                    ui.add(egui::Label::new(RichText::new(text).size(12.5).color(TEXT())).wrap());
                }
            }
            _ => {
                info_row(ui, "File size", value(if total > 0 { human(total) } else { "Unknown".into() }));
                let downloaded = if total > 0 { format!("{} ({:.2} %)", human(done), job.progress() as f64 * 100.0) } else { human(done) };
                info_row(ui, "Downloaded", value(downloaded));
                let speed = if status == Status::Downloading { job.speed() } else { 0.0 };
                info_row(ui, "Transfer rate", value(if speed > 1.0 { format!("{}/sec", human(speed as u64)) } else { "\u{2013}".into() }));
                let eta = if status == Status::Downloading { job.eta() } else { String::new() };
                info_row(ui, "Time left", value(if eta.is_empty() { "\u{2013}".to_string() } else { eta.trim_end_matches(" left").to_string() }));
                if let Some(t) = &job.torrent {
                    info_row(ui, "Peers", value(t.peers.load(Ordering::Relaxed).to_string()));
                    info_row(ui, "Uploaded", value(format!("{}  ({}/sec)", human(t.uploaded.load(Ordering::Relaxed)), human(t.up_speed.load(Ordering::Relaxed)))));
                    return;
                }
                let resume = match job.resumable.load(Ordering::Relaxed) {
                    1 => RichText::new("Yes").size(12.5).color(OK()),
                    2 => RichText::new("No").size(12.5).color(WARN()),
                    _ if job.ytdlp => value("Yes (yt-dlp)"),
                    _ if job.stream => value("No (stream)"),
                    _ => value("\u{2013}"),
                };
                info_row(ui, "Resume capability", resume);
            }
        }
    });
    ui.add_space(10.0);

    // Overall progress
    if status != Status::Error {
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 16.0), Sense::hover());
        let progress = if status == Status::Done { Some(1.0) } else if total > 0 { Some(job.progress()) } else if status == Status::Downloading { None } else { Some(0.0) };
        let label = if status == Status::Done { "100%".to_string() } else if total > 0 { format!("{:.0}%", job.progress() * 100.0) } else { String::new() };
        paint_progress(ui, area, progress, &label);
        ui.add_space(10.0);
    }

    // Buttons
    let segments = job.segments();
    ui.horizontal(|ui| {
        match status {
            Status::Done => {
                if action_button(ui, "Open", true).clicked() {
                    action = Some(Action::OpenFile);
                }
                if action_button(ui, "Open folder", false).clicked() {
                    action = Some(Action::OpenFolder);
                }
                if job.torrent.is_none() && action_button(ui, "Checksum", false).on_hover_text("Calculate the SHA-256 and compare it with the one on the website").clicked() {
                    *verify = !*verify;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if action_button(ui, "Close", false).clicked() {
                        action = Some(Action::Close);
                    }
                });
            }
            Status::Error => {
                let expired = job.link_expired();
                if expired && action_button(ui, "Refresh address", true).on_hover_text("Get a new link from the browser and continue").clicked() {
                    action = Some(Action::Refresh);
                }
                if action_button(ui, "Retry", !expired).clicked() {
                    action = Some(Action::Retry);
                }
                if action_button(ui, "Open log", false).clicked() {
                    action = Some(Action::Log);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if action_button(ui, "Close", false).clicked() {
                        action = Some(Action::Close);
                    }
                });
            }
            _ => {
                if !segments.is_empty() || job.torrent.is_some() {
                    let label = if *details { "<< Hide details" } else { "Show details >>" };
                    if action_button(ui, label, false).clicked() {
                        *details = !*details;
                    }
                }
                if job.torrent.is_none() && action_button(ui, "Checksum", false).on_hover_text("Paste the SHA-256 from the website; it is compared when the download is finished").clicked() {
                    *verify = !*verify;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if action_button(ui, "Cancel", false).on_hover_text("Stop this download (it stays in the list and can be resumed) and close this window").clicked() {
                        action = Some(Action::Cancel);
                    }
                    let paused = matches!(status, Status::Paused | Status::Queued);
                    if action_button(ui, if paused { "Resume" } else { "Pause" }, paused).clicked() {
                        action = Some(if paused { Action::Resume } else { Action::Pause });
                    }
                });
            }
        }
    });

    if *verify {
        ui.add_space(10.0);
        crate::verify::section(ui, job);
    }

    if *details && let Some(torrent) = &job.torrent {
        ui.add_space(10.0);
        crate::torrent_ui::file_table(ui, job, torrent);
    }

    // Details: connections
    if *details && !segments.is_empty() && matches!(status, Status::Downloading | Status::Paused | Status::Queued) {
        ui.add_space(10.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("Start positions and download progress by connections").size(11.5).color(DIM()));
        });
        ui.add_space(3.0);
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 16.0), Sense::hover());
        paint_connections(ui, bar, &segments, total);
        ui.add_space(8.0);
        connections_table(ui, &segments, status);
    }
    // Keep the window alive-looking while it is new and nothing arrived yet.
    if status == Status::Downloading && opened.elapsed() < Duration::from_secs(5) {
        ui.ctx().request_repaint_after(Duration::from_millis(100));
    }
    action
}

/// IDM-style bar: every connection owns a slice of the file (marked by a line at its start);
/// the coloured part of each slice is what that connection has received.
fn paint_connections(ui: &egui::Ui, rect: Rect, segments: &[Segment], total: u64) {
    let p = ui.painter();
    p.rect_filled(rect, 4.0, FIELD());
    let total = if total > 0 { total } else { segments.iter().map(|s| s.len).sum::<u64>() };
    if total == 0 {
        // Size unknown (single connection): indeterminate.
        paint_progress(ui, rect, None, "");
        return;
    }
    let x_of = |pos: u64| rect.left() + rect.width() * (pos as f64 / total as f64) as f32;
    for seg in segments {
        let len = if seg.len > 0 { seg.len } else { total };
        let have = seg.done.load(Ordering::Relaxed).min(len);
        let a = x_of(seg.start);
        let b = x_of(seg.start + have);
        if b > a {
            let color = match seg.state.load(Ordering::Relaxed) {
                SEG_FAILED => ERR(),
                SEG_STOPPED => WARN(),
                _ => ACCENT(),
            };
            let r = Rect::from_min_max(pos2(a, rect.top() + 1.0), pos2(b, rect.bottom() - 1.0));
            p.rect_filled(r, 2.0, color);
            p.rect_filled(Rect::from_min_size(r.min + vec2(0.0, 1.5), vec2(r.width(), r.height() * 0.3)), 1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 34));
        }
    }
    for seg in segments.iter().skip(1) {
        let x = x_of(seg.start);
        p.line_segment([pos2(x, rect.top()), pos2(x, rect.bottom())], Stroke::new(1.2, ERR()));
    }
    p.rect_stroke(rect, 4.0, Stroke::new(1.0, CARD_BORDER()), egui::StrokeKind::Inside);
}

fn connections_table(ui: &mut egui::Ui, segments: &[Segment], status: Status) {
    card().inner_margin(egui::Margin::same(6)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let widths = [44.0, 130.0];
        let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
        for (text, x) in [("N.", 4.0), ("Downloaded", widths[0] + 4.0), ("Info", widths[0] + widths[1] + 30.0)] {
            ui.painter().text(pos2(head.left() + x, head.center().y), egui::Align2::LEFT_CENTER, text, egui::FontId::new(11.5, semibold()), DIM());
        }
        ui.separator();
        let rows_h = segments.len().min(8) as f32 * (20.0 + ui.spacing().item_spacing.y) + 4.0;
        egui::ScrollArea::vertical().max_height(rows_h).min_scrolled_height(rows_h).auto_shrink([false, true]).show(ui, |ui| {
            for (index, seg) in segments.iter().enumerate() {
                let have = seg.done.load(Ordering::Relaxed);
                let state = seg.state.load(Ordering::Relaxed);
                let (info, color) = match state {
                    SEG_FINISHED => ("Finished", OK()),
                    SEG_FAILED => ("Connection failed", ERR()),
                    SEG_STOPPED => ("Paused", WARN()),
                    SEG_RECEIVING if status == Status::Paused => ("Paused", WARN()),
                    SEG_RECEIVING => ("Receiving data\u{2026}", TEXT()),
                    _ if status == Status::Paused => ("Paused", WARN()),
                    _ => ("Send GET\u{2026}", DIM()),
                };
                let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
                if index % 2 == 1 {
                    ui.painter().rect_filled(row, 4.0, STRIPE());
                }
                let p = ui.painter();
                p.text(pos2(row.left() + 4.0, row.center().y), egui::Align2::LEFT_CENTER, format!("{}", index + 1), egui::FontId::proportional(12.0), TEXT());
                let downloaded = if seg.len > 0 { format!("{} / {}", human(have.min(seg.len)), human(seg.len)) } else { human(have) };
                p.text(pos2(row.left() + widths[0] + 4.0, row.center().y), egui::Align2::LEFT_CENTER, downloaded, egui::FontId::proportional(12.0), TEXT());
                p.text(pos2(row.left() + widths[0] + widths[1] + 30.0, row.center().y), egui::Align2::LEFT_CENTER, info, egui::FontId::proportional(12.0), color);
            }
        });
    });
}
