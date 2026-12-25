//! 0.6.0: a file browser inside the app, for choosing folders and files and for looking through
//! the downloads. It needs nothing from the system, so it also works on a Linux without a desktop
//! environment (no file dialog and no file manager).

use std::cmp::Ordering as Order;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use egui::{RichText, Sense, Stroke, pos2, vec2};

use super::*;
use crate::theme::*;

/// More entries than this are not listed.
const MOST: usize = 20_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Purpose {
    /// Only looking: open, rename, delete, new folder.
    Look,
    DownloadFolder,
    TorrentFolder,
    Torrent,
    LinkList,
    /// Folder for the .torrent file of this download.
    SaveTorrent(u64),
}

impl Purpose {
    fn title(self) -> &'static str {
        match self {
            Purpose::Look => "File browser",
            Purpose::DownloadFolder | Purpose::TorrentFolder => "Choose the download folder",
            Purpose::Torrent => "Open torrent file",
            Purpose::LinkList => "Open text file",
            Purpose::SaveTorrent(_) => "Save the torrent file in",
        }
    }
    fn wants_folder(self) -> bool {
        matches!(self, Purpose::DownloadFolder | Purpose::TorrentFolder | Purpose::SaveTorrent(_))
    }
    fn endings(self) -> &'static [&'static str] {
        match self {
            Purpose::Torrent => &["torrent"],
            Purpose::LinkList => &["txt", "csv", "html", "htm", "md"],
            _ => &[],
        }
    }
}

#[derive(Clone)]
struct Entry {
    name: String,
    folder: bool,
    size: u64,
    changed: Option<SystemTime>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sort {
    Name,
    Size,
    Changed,
}

/// A small question under the list.
enum Ask {
    NewFolder(String),
    Rename(String, String),
    Delete(String),
}

struct View {
    purpose: Purpose,
    folder: PathBuf,
    path: String,
    entries: Vec<Entry>,
    selected: Option<String>,
    note: String,
    hidden: bool,
    every_file: bool,
    sort: (Sort, bool),
    ask: Option<Ask>,
    places: Vec<(String, PathBuf)>,
}

pub(crate) struct Browser {
    /// Use this browser; off = the dialogs of the system.
    pub(crate) own: bool,
    view: Option<View>,
    pub(crate) picked_list: Option<PathBuf>,
}

impl Browser {
    pub(crate) fn new(own: bool) -> Self {
        Self { own, view: None, picked_list: None }
    }
    pub(crate) fn is_open(&self) -> bool {
        self.view.is_some()
    }
}

/// Places in the list on the left.
fn places(downloads: &Path) -> Vec<(String, PathBuf)> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
    let mut list = vec![("Downloads".to_string(), downloads.to_path_buf())];
    if let Some(home) = home {
        list.insert(0, ("Home".into(), home));
    }
    #[cfg(windows)]
    {
        // SAFETY: no arguments; one bit for every drive letter.
        let drives = unsafe { windows_sys::Win32::Storage::FileSystem::GetLogicalDrives() };
        for (i, letter) in ('A'..='Z').enumerate() {
            if drives & (1 << i) != 0 {
                list.push((format!("{letter}:"), PathBuf::from(format!("{letter}:\\"))));
            }
        }
    }
    #[cfg(not(windows))]
    {
        list.push(("Computer".into(), "/".into()));
        // Drives and USB sticks.
        let user = std::env::var("USER").unwrap_or_default();
        for base in [format!("/run/media/{user}"), format!("/media/{user}"), "/mnt".into(), "/Volumes".into()] {
            for entry in fs::read_dir(base).into_iter().flatten().flatten().take(12) {
                if entry.path().is_dir() {
                    list.push((entry.file_name().to_string_lossy().into_owned(), entry.path()));
                }
            }
        }
    }
    list
}

fn read(folder: &Path) -> std::io::Result<Vec<Entry>> {
    let mut list = Vec::new();
    for entry in fs::read_dir(folder)?.flatten().take(MOST) {
        // Follows links, so a link to a folder can be opened.
        let meta = fs::metadata(entry.path()).or_else(|_| entry.metadata());
        let Ok(name) = entry.file_name().into_string() else { continue };
        let (folder, size, changed) = meta.map(|m| (m.is_dir(), m.len(), m.modified().ok())).unwrap_or((false, 0, None));
        list.push(Entry { name, folder, size, changed });
    }
    Ok(list)
}

/// Compares "file 2" before "file 10".
pub(crate) fn natural(a: &str, b: &str) -> Order {
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return Order::Equal,
            (None, _) => return Order::Less,
            (_, None) => return Order::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let number = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut digits = String::new();
                    while let Some(c) = it.next_if(char::is_ascii_digit) {
                        digits.push(c);
                    }
                    let digits = digits.trim_start_matches('0').to_string();
                    (digits.len(), digits)
                };
                match number(&mut x).cmp(&number(&mut y)) {
                    Order::Equal => {}
                    other => return other,
                }
            }
            (Some(c), Some(d)) => {
                if c != d {
                    return c.cmp(&d);
                }
                x.next();
                y.next();
            }
        }
    }
}

fn sort(list: &mut [Entry], (by, down): (Sort, bool)) {
    list.sort_by(|a, b| {
        let order = match by {
            Sort::Name => natural(&a.name, &b.name),
            Sort::Size => a.size.cmp(&b.size).then_with(|| natural(&a.name, &b.name)),
            Sort::Changed => a.changed.cmp(&b.changed).then_with(|| natural(&a.name, &b.name)),
        };
        b.folder.cmp(&a.folder).then(if down { order.reverse() } else { order })
    });
}

impl View {
    fn go(&mut self, folder: PathBuf) {
        match read(&folder) {
            Ok(list) => {
                self.entries = list;
                sort(&mut self.entries, self.sort);
                self.path = folder.display().to_string();
                self.folder = folder;
                self.selected = None;
                self.ask = None;
                self.note.clear();
            }
            Err(error) => {
                self.note = format!("{} cannot be opened: {}", folder.display(), short_reason(&error.to_string()));
                self.path = self.folder.display().to_string();
            }
        }
    }

    fn shows(&self, entry: &Entry) -> bool {
        let endings = self.purpose.endings();
        let ending = Path::new(&entry.name).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        (self.hidden || !entry.name.starts_with('.')) && (entry.folder || endings.is_empty() || self.every_file || endings.contains(&ending.as_str()))
    }

    /// Carries out the question under the list.
    fn answer(&mut self, ask: Ask) {
        let plain = |name: &str| {
            let name = name.trim();
            (!name.is_empty() && download::safe_name(name) == name).then(|| name.to_string())
        };
        let result = match &ask {
            Ask::NewFolder(name) => match plain(name) {
                Some(name) => fs::create_dir(self.folder.join(name)),
                None => Err(std::io::Error::other("this name cannot be used")),
            },
            Ask::Rename(old, new) => match plain(new) {
                Some(new) if new == *old => Ok(()),
                Some(new) if fs::symlink_metadata(self.folder.join(&new)).is_ok() && !new.eq_ignore_ascii_case(old) => Err(std::io::Error::other("this name is already used")),
                Some(new) => fs::rename(self.folder.join(old), self.folder.join(new)),
                None => Err(std::io::Error::other("this name cannot be used")),
            },
            Ask::Delete(name) => {
                let path = self.folder.join(name);
                match fs::symlink_metadata(&path) {
                    // Never a folder with something in it.
                    Ok(meta) if meta.is_dir() => fs::remove_dir(&path).map_err(|_| std::io::Error::other("only an empty folder can be deleted here")),
                    Ok(_) => fs::remove_file(&path),
                    Err(error) => Err(error),
                }
            }
        };
        match result {
            Ok(()) => {
                if let Ask::Delete(name) = &ask {
                    pimlog::info(format!("File browser: deleted {}", self.folder.join(name).display()));
                }
                self.go(self.folder.clone());
            }
            Err(error) => {
                self.note = format!("That did not work: {error}");
                if !matches!(ask, Ask::Delete(_)) {
                    self.ask = Some(ask);
                }
            }
        }
    }
}

impl App {
    /// Asks for a file or folder, with this browser or with the dialog of the system.
    pub(crate) fn browse(&mut self, purpose: Purpose) {
        if !self.browser.own && purpose != Purpose::Look {
            let dialog = rfd::FileDialog::new().set_title(purpose.title()).set_directory(&self.folder);
            let picked = if purpose.wants_folder() { dialog.pick_folder() } else { dialog.add_filter("Files", purpose.endings()).add_filter("All files", &["*"]).pick_file() };
            if let Some(path) = picked {
                self.picked(purpose, path);
            }
            return;
        }
        let start = [self.folder.clone(), platform::default_download_dir().unwrap_or_default(), PathBuf::from(std::path::MAIN_SEPARATOR_STR)];
        let folder = start.into_iter().find(|p| p.is_dir()).unwrap_or_default();
        self.look_in(purpose, folder);
    }

    fn look_in(&mut self, purpose: Purpose, folder: PathBuf) {
        let mut view = View {
            purpose,
            folder: folder.clone(),
            path: String::new(),
            entries: Vec::new(),
            selected: None,
            note: String::new(),
            hidden: false,
            every_file: false,
            sort: (Sort::Name, false),
            ask: None,
            places: places(&self.folder),
        };
        view.go(folder);
        self.browser.view = Some(view);
    }

    fn picked(&mut self, purpose: Purpose, path: PathBuf) {
        match purpose {
            Purpose::Look => {}
            Purpose::DownloadFolder => {
                self.folder_text = path.display().to_string();
                self.folder = path;
                self.save_config();
            }
            Purpose::TorrentFolder => self.torrent_ui.set_folder(path),
            Purpose::Torrent => self.add_torrent(torrents::Source::File(path)),
            Purpose::LinkList => self.browser.picked_list = Some(path),
            Purpose::SaveTorrent(id) => {
                let Some(job) = self.jobs.iter().find(|j| j.id == id) else { return };
                let result = download::reserve(&path, &format!("{}.torrent", job.name)).and_then(|name| {
                    let target = path.join(name);
                    fs::copy(torrents::torrent_file(job), &target).inspect_err(|_| {
                        let _ = fs::remove_file(&target);
                    })?;
                    Ok(target)
                });
                self.status = match result {
                    Ok(target) => format!("Saved as {}", target.display()),
                    Err(error) => format!("The torrent file could not be saved: {}", short_reason(&error.to_string())),
                };
            }
        }
    }

    pub(crate) fn file_browser(&mut self, ctx: &egui::Context) {
        // A folder that no file manager opened is shown here; a file is shown in its folder.
        #[cfg(not(windows))]
        if let Some(path) = platform::NOT_OPENED.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let folder = if path.is_dir() { path.clone() } else { path.parent().unwrap_or(&path).to_path_buf() };
            self.look_in(Purpose::Look, folder);
            if let Some(view) = self.browser.view.as_mut().filter(|_| !path.is_dir()) {
                view.note = "This system has no app for this file.".into();
                view.selected = path.file_name().map(|n| n.to_string_lossy().into_owned());
            }
        }
        let Some(mut view) = self.browser.view.take() else { return };
        let (mut open, mut done, mut system) = (true, None::<PathBuf>, false);
        egui::Window::new(RichText::new(view.purpose.title()).family(semibold()).size(15.0).color(TEXT()))
            .id(egui::Id::unique("pim_files"))
            .open(&mut open)
            .order(egui::Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .frame(Self::modal_frame())
            .show(ctx, |ui| {
                ui.set_width(780.0);
                (done, system) = browser_ui(ui, &mut view);
            });
        if system {
            let own = std::mem::replace(&mut self.browser.own, false);
            self.browse(view.purpose);
            self.browser.own = own;
            return;
        }
        match done {
            Some(path) if view.purpose == Purpose::Look => {
                if !path.as_os_str().is_empty() {
                    platform::open_path(&path);
                    self.browser.view = Some(view);
                }
            }
            Some(path) => {
                if !path.as_os_str().is_empty() {
                    self.picked(view.purpose, path);
                }
            }
            None if open => self.browser.view = Some(view),
            None => {}
        }
    }
}

/// Returns the picked path (empty = close), and true for "System dialog".
fn browser_ui(ui: &mut egui::Ui, view: &mut View) -> (Option<PathBuf>, bool) {
    let (mut done, mut system) = (None, false);
    let mut go = None;
    ui.horizontal(|ui| {
        let parent = view.folder.parent().map(Path::to_path_buf);
        if ui.add_enabled_ui(parent.is_some(), |ui| action_button(ui, "Up", false)).inner.clicked() {
            go = parent;
        }
        let edit = ui.add_sized([ui.available_width() - 108.0, 30.0], egui::TextEdit::singleline(&mut view.path).margin(vec2(10.0, 6.0)));
        if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            go = Some(PathBuf::from(view.path.trim()));
        }
        if action_button(ui, "New folder", false).clicked() {
            view.ask = Some(Ask::NewFolder(String::new()));
        }
    });
    ui.add_space(6.0);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(150.0);
            ui.set_min_height(330.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            egui::ScrollArea::vertical().id_salt("pim_places").max_height(330.0).show(ui, |ui| {
                for (name, path) in &view.places {
                    if nav_row(ui, if name == "Downloads" { Icon::Down } else { Icon::Folder }, name, view.folder == *path) {
                        go = Some(path.clone());
                    }
                }
            });
        });
        ui.vertical(|ui| {
            let width = ui.available_width();
            let (head, resp) = ui.allocate_exact_size(vec2(width, 24.0), Sense::click());
            let (size_x, date_x) = (head.right() - 230.0, head.right() - 140.0);
            for (by, text, x) in [(Sort::Name, "Name", head.left() + 34.0), (Sort::Size, "Size", size_x), (Sort::Changed, "Changed", date_x)] {
                let mark = if view.sort.0 != by { "" } else if view.sort.1 { "  \u{2193}" } else { "  \u{2191}" };
                ui.painter().text(pos2(x, head.center().y), egui::Align2::LEFT_CENTER, format!("{text}{mark}"), egui::FontId::new(11.5, semibold()), DIM());
            }
            if let Some(at) = resp.interact_pointer_pos().filter(|_| resp.clicked()) {
                let by = if at.x >= date_x { Sort::Changed } else if at.x >= size_x { Sort::Size } else { Sort::Name };
                view.sort = (by, view.sort.0 == by && !view.sort.1);
                sort(&mut view.entries, view.sort);
            }
            let shown: Vec<Entry> = view.entries.iter().filter(|e| view.shows(e)).cloned().collect();
            egui::Frame::new().fill(FIELD()).stroke(Stroke::new(1.0, CARD_BORDER())).corner_radius(9.0).inner_margin(egui::Margin::same(4)).show(ui, |ui| {
                ui.set_width(width - 10.0);
                ui.spacing_mut().item_spacing.y = 1.0;
                if shown.is_empty() {
                    ui.allocate_ui(vec2(width - 10.0, 290.0), |ui| {
                        ui.set_min_height(290.0);
                        ui.label(RichText::new(if view.entries.is_empty() { "This folder is empty." } else { "No matching files in this folder." }).color(DIM()));
                    });
                    return;
                }
                egui::ScrollArea::vertical().id_salt(("pim_list", &view.path)).max_height(290.0).min_scrolled_height(290.0).auto_shrink([false, false]).show_rows(ui, 26.0, shown.len(), |ui, range| {
                    for entry in &shown[range] {
                        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click());
                        let selected = view.selected.as_deref() == Some(entry.name.as_str());
                        let usable = entry.folder || !view.purpose.wants_folder();
                        if selected {
                            ui.painter().rect_filled(rect, 7.0, alpha(ACCENT(), 40));
                        } else if resp.hovered() {
                            ui.painter().rect_filled(rect, 7.0, BTN_HOVER());
                        }
                        let cy = rect.center().y;
                        let mark = egui::Rect::from_center_size(pos2(rect.left() + 16.0, cy), vec2(18.0, 18.0));
                        if entry.folder {
                            icon(ui.painter(), Icon::Folder, mark, ACCENT());
                        } else {
                            file_icon(ui.painter(), mark, &entry.name, None);
                        }
                        let (name, cut) = middle_ellipsis(ui, &entry.name, 12.5, if usable { TEXT() } else { DIM() }, size_x - rect.left() - 44.0, false);
                        ui.painter().galley(pos2(rect.left() + 32.0, cy - name.size().y / 2.0), name, TEXT());
                        let cell = |x: f32, text: String| ui.painter().text(pos2(x, cy), egui::Align2::LEFT_CENTER, text, egui::FontId::proportional(11.5), DIM());
                        if !entry.folder {
                            cell(size_x, human_compact(entry.size));
                        }
                        if let Some(time) = entry.changed {
                            cell(date_x, chrono::DateTime::<Local>::from(time).format("%Y-%m-%d %H:%M").to_string());
                        }
                        if resp.clicked() || resp.secondary_clicked() {
                            view.selected = Some(entry.name.clone());
                        }
                        if resp.double_clicked() {
                            let path = view.folder.join(&entry.name);
                            if entry.folder {
                                go = Some(path);
                            } else if usable {
                                done = Some(path);
                            }
                        }
                        let resp = if cut { resp.on_hover_text(&entry.name) } else { resp };
                        resp.context_menu(|ui| {
                            for (label, ask) in [("Rename\u{2026}", Ask::Rename(entry.name.clone(), entry.name.clone())), ("Delete\u{2026}", Ask::Delete(entry.name.clone()))] {
                                if ui.button(label).clicked() {
                                    view.ask = Some(ask);
                                    ui.close();
                                }
                            }
                            if ui.button("Copy path").clicked() {
                                ui.ctx().copy_text(view.folder.join(&entry.name).display().to_string());
                                ui.close();
                            }
                        });
                    }
                });
            });
        });
    });
    ui.add_space(6.0);
    if let Some(mut ask) = view.ask.take() {
        let (mut yes, mut no) = (false, false);
        ui.horizontal(|ui| {
            let enter = |ui: &egui::Ui, resp: egui::Response| {
                if !resp.has_focus() && !resp.lost_focus() {
                    resp.request_focus();
                }
                resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
            };
            match &mut ask {
                Ask::NewFolder(name) => {
                    field_label(ui, "Name of the new folder");
                    let resp = ui.add(egui::TextEdit::singleline(name).desired_width(300.0).margin(vec2(8.0, 6.0)));
                    yes = enter(ui, resp);
                    yes |= action_button(ui, "Make folder", true).clicked();
                }
                Ask::Rename(_, name) => {
                    field_label(ui, "New name");
                    let resp = ui.add(egui::TextEdit::singleline(name).desired_width(380.0).margin(vec2(8.0, 6.0)));
                    yes = enter(ui, resp);
                    yes |= action_button(ui, "Rename", true).clicked();
                }
                Ask::Delete(name) => {
                    let text = truncated(ui, &format!("Delete \"{name}\"? This cannot be undone."), 13.0, WARN(), 520.0, true);
                    ui.label(text);
                    yes = action_button(ui, "Delete", true).clicked();
                }
            }
            no = action_button(ui, "Cancel", false).clicked();
        });
        if yes {
            view.answer(ask);
        } else if !no {
            view.ask = Some(ask);
        }
    } else if !view.note.is_empty() {
        ui.label(RichText::new(&view.note).size(12.0).color(WARN()));
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let chosen = view.selected.as_ref().and_then(|name| view.entries.iter().find(|e| e.name == *name)).cloned();
        if view.purpose == Purpose::Look {
            if ui.add_enabled_ui(chosen.is_some(), |ui| action_button(ui, "Open", true)).inner.clicked() {
                if let Some(entry) = &chosen {
                    let path = view.folder.join(&entry.name);
                    if entry.folder { go = Some(path) } else { done = Some(path) }
                }
            }
        } else if view.purpose.wants_folder() {
            let name = chosen.filter(|e| e.folder).map(|e| e.name);
            let label = name.as_ref().map(|n| format!("Use \"{}\"", n.chars().take(30).collect::<String>())).unwrap_or_else(|| "Use this folder".into());
            if action_button(ui, &label, true).clicked() {
                done = Some(name.map(|n| view.folder.join(n)).unwrap_or_else(|| view.folder.clone()));
            }
        } else {
            let file = chosen.filter(|e| !e.folder);
            if ui.add_enabled_ui(file.is_some(), |ui| action_button(ui, "Open", true)).inner.clicked() {
                done = file.map(|e| view.folder.join(e.name));
            }
        }
        if action_button(ui, if view.purpose == Purpose::Look { "Close" } else { "Cancel" }, false).clicked() {
            done = Some(PathBuf::new());
        }
        ui.add_space(8.0);
        check_box(ui, &mut view.hidden, "Hidden files");
        if !view.purpose.endings().is_empty() {
            check_box(ui, &mut view.every_file, "All files");
        }
        if view.purpose != Purpose::Look {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                system = action_button(ui, "System dialog", false).on_hover_text("Use the window of the system instead").clicked();
            });
        }
    });
    if let Some(folder) = go {
        view.go(folder);
        done = None;
    }
    (done, system)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order_and_actions() {
        let mut names = ["b10", "b2", "A", "b02x", "a1"];
        names.sort_by(|a, b| natural(a, b));
        assert_eq!(names, ["A", "a1", "b2", "b02x", "b10"]);

        let dir = std::env::temp_dir().join(format!("pim-files-{}", download::new_uuid()));
        fs::create_dir_all(dir.join("folder/inner")).unwrap();
        fs::write(dir.join("one.torrent"), "x").unwrap();
        fs::write(dir.join("two.txt"), "xyz").unwrap();
        fs::write(dir.join(".hidden"), "").unwrap();
        let mut view = View { purpose: Purpose::Torrent, folder: dir.clone(), path: String::new(), entries: vec![], selected: None, note: String::new(), hidden: false, every_file: false, sort: (Sort::Name, false), ask: None, places: vec![] };
        view.go(dir.clone());
        let shown = |v: &View| v.entries.iter().filter(|e| v.shows(e)).map(|e| e.name.clone()).collect::<Vec<_>>();
        assert_eq!(shown(&view), ["folder", "one.torrent"]);
        view.every_file = true;
        assert_eq!(shown(&view), ["folder", "one.torrent", "two.txt"]);
        view.answer(Ask::Rename("two.txt".into(), "one.torrent".into()));
        assert!(!view.note.is_empty() && fs::read(dir.join("one.torrent")).unwrap() == b"x", "never replaces a file");
        view.answer(Ask::Rename("two.txt".into(), "../two.txt".into()));
        assert!(dir.join("two.txt").exists());
        view.answer(Ask::Rename("two.txt".into(), "three.txt".into()));
        assert!(dir.join("three.txt").exists() && view.note.is_empty());
        view.answer(Ask::Delete("folder".into()));
        assert!(dir.join("folder/inner").exists() && !view.note.is_empty(), "a folder with content stays");
        view.answer(Ask::NewFolder("new".into()));
        assert!(dir.join("new").is_dir());
        view.answer(Ask::Delete("new".into()));
        assert!(!dir.join("new").exists());
        view.go(dir.join("missing"));
        assert_eq!(view.folder, dir);
        fs::remove_dir_all(dir).unwrap();
    }
}
