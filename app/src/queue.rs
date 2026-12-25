//! 0.5.0: the list of downloads survives a restart. `queue.json` in the data folder is written
//! completely or not at all, every time a download is added, removed or gets another status.
//! Unfinished downloads come back as "Paused". Cookies and login headers are never written; only
//! the page a download came from and the name of the browser are kept.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use serde::{Deserialize, Serialize};

use super::*;

const FILE: &str = "queue.json";
const KEEP_HEADERS: [&str; 2] = ["referer", "user-agent"];

#[derive(Serialize, Deserialize)]
struct Saved {
    uuid: String,
    url: String,
    name: String,
    folder: PathBuf,
    connections: usize,
    #[serde(default)]
    headers: Vec<(String, String)>,
    #[serde(default)]
    stream: bool,
    #[serde(default)]
    ytdlp: bool,
    #[serde(default)]
    quality: Option<u32>,
    status: String,
    #[serde(default)]
    total: u64,
    #[serde(default)]
    done: u64,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    refused: u16,
    /// Checksum that the finished file must have.
    #[serde(default)]
    sha256: String,
    /// 0.6.0
    #[serde(default, skip_serializing_if = "Option::is_none")]
    torrent: Option<SavedTorrent>,
}

#[derive(Serialize, Deserialize)]
struct SavedTorrent {
    hash: String,
    files: Vec<torrents::TorrentFile>,
    chosen: Vec<usize>,
    single: bool,
    uploaded: u64,
    sharing: bool,
}

fn saved(job: &Job) -> Saved {
    let status = match job.status() {
        Status::Done => "done",
        Status::Error => "error",
        _ => "paused",
    };
    Saved {
        uuid: job.uuid.clone(),
        url: job.url.clone(),
        name: job.name.clone(),
        folder: job.dest.clone(),
        connections: job.connections,
        headers: job.headers.iter().filter(|(n, _)| KEEP_HEADERS.contains(&n.to_ascii_lowercase().as_str())).cloned().collect(),
        stream: job.stream,
        ytdlp: job.ytdlp,
        quality: job.quality,
        status: status.into(),
        total: job.total.load(Ordering::Relaxed),
        done: job.done.load(Ordering::Relaxed),
        error: job.error().filter(|e| !e.is_empty()).map(|e| pimlog::scrub_with(&e, &pimlog::secrets_of(&job.headers))),
        refused: job.refused.load(Ordering::Relaxed),
        sha256: job.expected(),
        torrent: job.torrent.as_ref().map(|t| SavedTorrent {
            hash: t.hash.clone(),
            files: t.files.clone(),
            chosen: t.chosen.clone(),
            single: t.single,
            uploaded: t.uploaded.load(Ordering::Relaxed),
            sharing: t.is_sharing(),
        }),
    }
}

fn restored(saved: Saved) -> Option<Job> {
    // The folder name and the file name are used as they are: accept nothing with a path in it.
    let plain = |text: &str| !text.is_empty() && !text.contains(['/', '\\']) && text != "." && text != "..";
    let link = if saved.torrent.is_some() { saved.url.starts_with("magnet:") } else { saved.url.starts_with("http://") || saved.url.starts_with("https://") };
    if !plain(&saved.uuid) || !plain(&saved.name) || !link {
        return None;
    }
    if let Some(t) = &saved.torrent {
        // The same for every path in a torrent.
        if t.files.iter().any(|f| !f.path.split('/').all(plain)) || t.chosen.iter().any(|i| *i >= t.files.len()) {
            return None;
        }
    }
    let mut job = Job::new(saved.url, saved.folder, saved.name, saved.connections, saved.headers, saved.stream, saved.ytdlp, saved.quality);
    job.uuid = saved.uuid;
    let share = saved.torrent.as_ref().is_some_and(|t| t.sharing);
    job.torrent = saved.torrent.map(|t| {
        let torrent = torrents::Torrent::new(t.hash, t.files, t.chosen, t.single);
        torrent.uploaded.store(t.uploaded, Ordering::Relaxed);
        std::sync::Arc::new(torrent)
    });
    job.total.store(saved.total, Ordering::Relaxed);
    job.done.store(saved.done, Ordering::Relaxed);
    job.refused.store(saved.refused, Ordering::Relaxed);
    *job.expected.lock().unwrap_or_else(|e| e.into_inner()) = saved.sha256;
    let status = match saved.status.as_str() {
        "done" => Status::Done,
        "error" => Status::Error,
        _ => Status::Paused,
    };
    if status != Status::Done && !job.stream && job.torrent.is_none() {
        // What is really on disk, also after a crash.
        let (have, total) = download::on_disk(&job);
        job.done.store(have, Ordering::Relaxed);
        job.total.store(if total > 0 { total } else { saved.total }, Ordering::Relaxed);
    }
    if let Some(error) = saved.error {
        job.set_error(error);
    }
    job.set_status(status);
    if job.torrent.is_some() && status == Status::Done {
        if share && torrents::settings().share == torrents::Share::KeepSharing {
            torrents::share(&job);
        } else {
            download::remove_work_dir(&job);
        }
    }
    Some(job)
}

pub(crate) fn save_to(path: &Path, jobs: &[Job]) -> std::io::Result<()> {
    let list: Vec<Saved> = jobs.iter().map(saved).collect();
    download::write_atomic(path, &serde_json::to_vec_pretty(&list)?)
}

pub(crate) fn load_from(path: &Path) -> Vec<Job> {
    let Ok(text) = std::fs::read(path) else { return Vec::new() };
    match serde_json::from_slice::<Vec<Saved>>(&text) {
        Ok(list) => list.into_iter().filter_map(restored).collect(),
        Err(error) => {
            let bad = path.with_extension("damaged.json");
            pimlog::error(format!("The saved list of downloads is damaged ({error}); it was kept as {}", bad.display()));
            let _ = std::fs::rename(path, bad);
            Vec::new()
        }
    }
}

/// Changes when the list or a status changes, not with every received byte.
fn fingerprint(jobs: &[Job]) -> u64 {
    let mut hash = DefaultHasher::new();
    for job in jobs {
        (&job.uuid, &job.url, job.status() as u8, job.total.load(Ordering::Relaxed), job.expected()).hash(&mut hash);
        job.torrent.as_ref().map(|t| (t.is_sharing(), &t.chosen, t.uploaded.load(Ordering::Relaxed) >> 26)).hash(&mut hash);
    }
    hash.finish()
}

impl App {
    pub(crate) fn load_queue(&mut self) {
        self.jobs = load_from(&paths::data_file(FILE));
        self.queue_saved = fingerprint(&self.jobs);
        if !self.jobs.is_empty() {
            let open = self.jobs.iter().filter(|j| j.status() == Status::Paused).count();
            pimlog::info(format!("List restored: {} download(s), {open} paused", self.jobs.len()));
            if open > 0 {
                self.status = format!("{open} unfinished download(s) restored as paused.");
            }
        }
        remove_old_cookie_files();
    }

    /// Runs every frame, also while the window is hidden.
    pub(crate) fn save_queue(&mut self) {
        if autostart::is_demo() {
            return;
        }
        let now = fingerprint(&self.jobs);
        if now == self.queue_saved {
            return;
        }
        self.queue_saved = now;
        if let Err(error) = save_to(&paths::data_file(FILE), &self.jobs) {
            pimlog::error(format!("The list of downloads could not be saved: {error}"));
        }
    }
}

/// Cookie files for yt-dlp that a crash left behind.
fn remove_old_cookie_files() {
    for file in std::fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten() {
        let name = file.file_name().to_string_lossy().into_owned();
        if (name.starts_with("pim-ytdlp-") || name.starts_with("rdm-ytdlp-")) && name.ends_with(".cookies") {
            let _ = std::fs::remove_file(file.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_and_load() {
        let dir = std::env::temp_dir().join(format!("pim-queue-{}", download::new_uuid()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("queue.json");
        let headers = [("Cookie", "sid=topsecret"), ("Authorization", "Bearer topsecret"), ("Referer", "https://example.org/page"), ("X-Token", "topsecret")];
        let job = |name: &str, status| {
            let job = Job::new(format!("https://example.org/{name}"), dir.clone(), name.into(), 4, headers.map(|(a, b)| (a.to_string(), b.to_string())).to_vec(), false, false, None);
            job.set_status(status);
            job.total.store(100, Ordering::Relaxed);
            job
        };
        let jobs = [job("a", Status::Downloading), job("b", Status::Queued), job("c", Status::Done), job("d", Status::Error)];
        jobs[3].set_error("HTTP 403 for topsecret".into());
        save_to(&file, &jobs).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(!text.contains("topsecret") && text.contains("https://example.org/page"), "{text}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        }
        let back = load_from(&file);
        assert_eq!(back.iter().map(Job::status).collect::<Vec<_>>(), [Status::Paused, Status::Paused, Status::Done, Status::Error]);
        assert_eq!(back[0].uuid, jobs[0].uuid);
        assert_eq!((back[0].name.as_str(), back[2].total.load(Ordering::Relaxed)), ("a", 100));

        std::fs::write(&file, text.replace("\"name\": \"a\"", "\"name\": \"../a\"")).unwrap();
        assert_eq!(load_from(&file).len(), 3, "a path in a name is refused");
        std::fs::write(&file, "[{").unwrap();
        assert!(load_from(&file).is_empty() && dir.join("queue.damaged.json").exists() && !file.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
