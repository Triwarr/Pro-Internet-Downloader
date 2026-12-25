//! 0.5.0: the HTTP download engine.
//!
//! Every download has its own folder `<download folder>/.pim/<uuid>/` with one file per
//! connection and a manifest (address, size, ETag, Last-Modified, ranges). The final name is
//! reserved when the download is added. A download is only "Done" when every part has exactly the
//! right size, everything is written to the disk and the file has its final name; in all other
//! cases it ends with an error, or it starts again from byte 0.
//!
//! Resuming is safe because of four checks: the size and validators (ETag, Last-Modified) must be
//! the same, `If-Range` makes the server send the complete file when it changed, `Content-Range`
//! must be exactly what was asked for, and every connection first receives the last bytes that are
//! already on disk once more and compares them.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use reqwest::StatusCode;
use reqwest::blocking::{Client, Response};
use reqwest::header::{self, HeaderMap};
use serde::{Deserialize, Serialize};

use super::*;

const MANIFEST: &str = "manifest.json";
/// Bytes that are received again and compared when a part continues.
const OVERLAP: u64 = 16 * 1024;
/// Smaller files use one connection.
const SPLIT_FROM: u64 = 1_000_000;

// ---------------------------------------------------------------------------------------------
// Names

/// Name for a download address: the last part of the path, safe on every system.
pub(crate) fn filename_from_url(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let path = path.split_once("://").map(|(_, rest)| rest.split_once('/').map(|(_, p)| p).unwrap_or("")).unwrap_or(path);
    let name = path.rsplit('/').find(|s| !s.is_empty()).unwrap_or("download");
    safe_name(&percent_decode(name))
}

/// Decodes `%XX`; anything else stays as it is. Works on bytes, so it never cuts a character.
pub(crate) fn percent_decode(input: &str) -> String {
    let hex = |b: Option<&u8>| b.and_then(|b| (*b as char).to_digit(16)).map(|d| d as u8);
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && let (Some(high), Some(low)) = (hex(bytes.get(i + 1)), hex(bytes.get(i + 2))) {
            out.push(high << 4 | low);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Cuts at a character boundary, at most `max` bytes.
fn cut(text: &str, max: usize) -> &str {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// `stem` + `end`, at most 255 bytes (the limit of all common file systems).
fn fit(stem: &str, end: &str) -> String {
    let end = cut(end, 200);
    format!("{}{end}", cut(stem, 255 - end.len()))
}

fn split_extension(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(dot) if dot > 0 && name.len() - dot <= 32 => name.split_at(dot),
        _ => (name, ""),
    }
}

/// A plain file name: no path, no characters or names that Windows does not allow, at most 255 bytes.
pub(crate) fn safe_name(name: &str) -> String {
    let clean: String = name.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
    let clean = clean.trim_matches(['.', ' ']);
    if clean.is_empty() {
        return "download".into();
    }
    // CON, con.txt and "aux .tar.gz" are devices on Windows, with every extension.
    let device = clean.split('.').next().unwrap_or("").trim_end().to_uppercase();
    let numbered = |prefix: &str| device.strip_prefix(prefix).is_some_and(|n| n.chars().count() == 1 && "123456789\u{b9}\u{b2}\u{b3}".contains(n));
    let reserved = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&device.as_str()) || numbered("COM") || numbered("LPT");
    let clean = if reserved { format!("_{clean}") } else { clean.to_string() };
    let (stem, extension) = split_extension(&clean);
    fit(stem, extension)
}

/// Reserves a free name in `folder` by making the (empty) file: `name.zip`, `name (2).zip`, ...
/// Nobody else can take it any more, also not a second download of the same name.
pub(crate) fn reserve(folder: &Path, name: &str) -> std::io::Result<String> {
    let name = safe_name(name);
    let (stem, extension) = split_extension(&name);
    for n in 1..100_000 {
        let candidate = if n == 1 { name.clone() } else { fit(cut(stem, 200), &format!(" ({n}){extension}")) };
        match OpenOptions::new().write(true).create_new(true).open(folder.join(&candidate)) {
            Ok(_) => return Ok(candidate),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            // Windows answers "access denied" for a folder with this name.
            Err(_) if folder.join(&candidate).exists() => {}
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other("no free file name"))
}

/// Random UUID (version 4).
pub(crate) fn new_uuid() -> String {
    use std::hash::{BuildHasher, Hasher};
    // Every RandomState gets new keys that come from the random generator of the system.
    let word = || std::collections::hash_map::RandomState::new().build_hasher().finish();
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let bits = ((word() as u128) << 64 | word() as u128) ^ stamp;
    let bits = bits & !(0xf << 76) & !(0x3 << 62) | 0x4 << 76 | 0x2 << 62;
    let h = format!("{bits:032x}");
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}

// ---------------------------------------------------------------------------------------------
// Files

/// Writes a small file completely or not at all; only this user can read it.
pub(crate) fn write_atomic(path: &Path, text: &[u8]) -> std::io::Result<()> {
    let mut temp = path.as_os_str().to_owned();
    temp.push(".new");
    let temp = PathBuf::from(temp);
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temp)?;
    file.write_all(text)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&temp, path)?;
    sync_folder(path.parent());
    Ok(())
}

/// Makes a rename permanent (Unix; Windows does this itself).
fn sync_folder(folder: Option<&Path>) {
    #[cfg(unix)]
    if let Some(folder) = folder {
        let _ = File::open(folder).and_then(|f| f.sync_all());
    }
    #[cfg(not(unix))]
    let _ = folder;
}

pub(crate) fn make_work_dir(job: &Job) -> Result<PathBuf, String> {
    let dir = job.work_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    if let Some(parent) = dir.parent() {
        use std::os::windows::ffi::OsStrExt;
        let wide: Vec<u16> = parent.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        // SAFETY: a zero-terminated path. 2 = hidden.
        unsafe { windows_sys::Win32::Storage::FileSystem::SetFileAttributesW(wide.as_ptr(), 2) };
    }
    Ok(dir)
}

pub(crate) fn remove_work_dir(job: &Job) {
    let dir = job.work_dir();
    let _ = fs::remove_dir_all(&dir);
    // Only succeeds when no other download uses it.
    if let Some(parent) = dir.parent() {
        let _ = fs::remove_dir(parent);
    }
}

/// Removes everything an unfinished download left behind: its folder and its reserved name.
pub(crate) fn discard(job: &Job) {
    remove_work_dir(job);
    let path = job.dest.join(&job.name);
    if job.status() != Status::Done && fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() == 0) {
        let _ = fs::remove_file(path);
    }
}

/// Gives a finished file its final name: everything on disk first, then one atomic rename over
/// the reserved (empty) name. A file that somebody else put there is never replaced.
pub(crate) fn finish(job: &Job, file: &Path) -> Result<u64, String> {
    let ready = OpenOptions::new().read(true).write(true).open(file).map_err(|e| e.to_string())?;
    ready.sync_all().map_err(|e| format!("the file could not be written completely: {e}"))?;
    let size = ready.metadata().map_err(|e| e.to_string())?.len();
    drop(ready);
    let target = job.dest.join(&job.name);
    match fs::symlink_metadata(&target) {
        Ok(meta) if meta.is_file() && meta.len() == 0 => {}
        Ok(_) => return Err("destination already exists".into()),
        Err(_) => {
            OpenOptions::new().write(true).create_new(true).open(&target).map_err(|e| e.to_string())?;
        }
    }
    fs::rename(file, &target).map_err(|e| e.to_string())?;
    sync_folder(Some(&job.dest));
    remove_work_dir(job);
    Ok(size)
}

// ---------------------------------------------------------------------------------------------
// Limits (Options > Connection)

/// Bytes per second for all downloads together; 0 = no limit.
pub(crate) static SPEED_LIMIT: AtomicU64 = AtomicU64::new(0);
/// Connections to one server for all downloads together; 0 = no limit.
pub(crate) static HOST_LIMIT: AtomicU64 = AtomicU64::new(0);

/// Waits until `bytes` more fit in the speed limit. Returns false when the download was stopped.
fn throttle(bytes: usize, stopped: &dyn Fn() -> bool) -> bool {
    static NEXT: Mutex<Option<Instant>> = Mutex::new(None);
    let mut limit = SPEED_LIMIT.load(Ordering::Relaxed);
    if limit == 0 {
        return true;
    }
    // 0.6.0: running torrents get the other half.
    if torrents::RUNNING.load(Ordering::Relaxed) > 0 {
        limit = (limit / 2).max(1);
    }
    let until = {
        let mut next = NEXT.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        let start = next.filter(|n| *n > now && *n < now + Duration::from_secs(30)).unwrap_or(now);
        *next = Some(start + Duration::from_secs_f64(bytes as f64 / limit as f64));
        start
    };
    while Instant::now() < until {
        if stopped() {
            return false;
        }
        if SPEED_LIMIT.load(Ordering::Relaxed) == 0 {
            break;
        }
        std::thread::sleep((until - Instant::now().min(until)).min(Duration::from_millis(100)));
    }
    true
}

static HOSTS: Mutex<Option<HashMap<String, u64>>> = Mutex::new(None);

/// One connection to a server, counted until it is dropped.
struct HostSlot(String);

impl HostSlot {
    fn wait(url: &str, stopped: &dyn Fn() -> bool) -> Option<Self> {
        let host = reqwest::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_ascii_lowercase)).unwrap_or_default();
        loop {
            {
                let mut hosts = HOSTS.lock().unwrap_or_else(|e| e.into_inner());
                let count = hosts.get_or_insert_default().entry(host.clone()).or_default();
                let limit = HOST_LIMIT.load(Ordering::Relaxed);
                if limit == 0 || *count < limit {
                    *count += 1;
                    return Some(Self(host));
                }
            }
            if stopped() {
                return None;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for HostSlot {
    fn drop(&mut self) {
        let mut hosts = HOSTS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(count) = hosts.get_or_insert_default().get_mut(&self.0) {
            *count = count.saturating_sub(1);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// What the server says about a file

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Validators {
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

impl Validators {
    pub(crate) fn of(headers: &HeaderMap) -> Self {
        let text = |name| headers.get(name).and_then(|v: &header::HeaderValue| v.to_str().ok()).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
        Self { etag: text(header::ETAG), last_modified: text(header::LAST_MODIFIED) }
    }

    /// Value for `If-Range`: a strong ETag, otherwise the date.
    fn if_range(&self) -> Option<&str> {
        self.etag.as_deref().filter(|e| !e.starts_with("W/")).or(self.last_modified.as_deref())
    }

    /// Some(true) = the same file, Some(false) = another one, None = the server does not say.
    pub(crate) fn same(&self, other: &Self) -> Option<bool> {
        let plain = |tag: &str| tag.trim_start_matches("W/").to_string();
        if let (Some(a), Some(b)) = (&self.etag, &other.etag) {
            return Some(plain(a) == plain(b));
        }
        if let (Some(a), Some(b)) = (&self.last_modified, &other.last_modified) {
            return Some(a == b);
        }
        None
    }
}

pub(crate) struct Probe {
    pub len: Option<u64>,
    pub ranges: bool,
    /// The server answered with an error.
    pub failed: Option<u16>,
    pub validators: Validators,
}

/// "bytes 100-199/1000" -> (100, 199, Some(1000)).
fn content_range(headers: &HeaderMap) -> Option<(u64, u64, Option<u64>)> {
    let value = headers.get(header::CONTENT_RANGE)?.to_str().ok()?.trim().strip_prefix("bytes")?.trim();
    let (range, total) = value.split_once('/')?;
    let (first, last) = range.split_once('-')?;
    let total = match total.trim() {
        "*" => None,
        n => Some(n.parse().ok()?),
    };
    Some((first.trim().parse().ok()?, last.trim().parse().ok()?, total))
}

/// Size, range support and validators. An error means that the server could not be reached.
pub(crate) fn probe(client: &Client, url: &str, headers: &[(String, String)]) -> Result<Probe, String> {
    let mut found = Probe { len: None, ranges: false, failed: None, validators: Validators::default() };
    let head = with_headers(client.head(url), headers).send();
    if let Ok(response) = &head && response.status().is_success() {
        // For HEAD, `content_length()` is the (empty) body: read the header.
        let text = |name| response.headers().get(name).and_then(|v: &header::HeaderValue| v.to_str().ok()).unwrap_or("").trim().to_ascii_lowercase();
        found.len = text(header::CONTENT_LENGTH).parse().ok().filter(|l| *l > 0);
        found.ranges = text(header::ACCEPT_RANGES).contains("bytes");
        found.validators = Validators::of(response.headers());
        if found.len.is_some() && found.ranges {
            return Ok(found);
        }
    }
    let response = match with_headers(client.get(url), headers).header(header::RANGE, "bytes=0-0").send() {
        Ok(response) => response,
        Err(_) if head.as_ref().is_ok_and(|r| r.status().is_success()) => return Ok(found),
        Err(error) => return Err(format!("request failed: {error}")),
    };
    let status = response.status();
    if status == StatusCode::PARTIAL_CONTENT {
        if let Some((0, 0, total)) = content_range(response.headers()) {
            found.ranges = true;
            found.len = total.or(found.len);
            found.validators = Validators::of(response.headers());
        }
    } else if status.is_success() {
        found.ranges = false;
        found.len = response.content_length().or(found.len);
        found.validators = Validators::of(response.headers());
    } else {
        found.failed = Some(status.as_u16());
    }
    Ok(found)
}

// ---------------------------------------------------------------------------------------------
// Manifest

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Manifest {
    pub url: String,
    /// 0 = unknown.
    pub total: u64,
    #[serde(flatten)]
    pub validators: Validators,
    /// Start and end (exclusive) of every part; an end of 0 = unknown.
    pub segments: Vec<(u64, u64)>,
}

impl Manifest {
    pub(crate) fn load(dir: &Path) -> Option<Self> {
        let manifest: Self = serde_json::from_slice(&fs::read(dir.join(MANIFEST)).ok()?).ok()?;
        // The parts must follow each other without gaps.
        let mut at = 0;
        for (start, end) in &manifest.segments {
            let open = *end == 0 && manifest.segments.len() == 1;
            if *start != at || (!open && end <= start) {
                return None;
            }
            at = *end;
        }
        (!manifest.segments.is_empty() && at == manifest.total).then_some(manifest)
    }

    pub(crate) fn save(&self, dir: &Path) -> Result<(), String> {
        let text = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        write_atomic(&dir.join(MANIFEST), &text).map_err(|e| e.to_string())
    }
}

fn part_path(dir: &Path, index: usize) -> PathBuf {
    dir.join(format!("part{index}"))
}

fn size_of(path: &Path) -> u64 {
    fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

/// (bytes on disk, total) of an unfinished download.
pub(crate) fn on_disk(job: &Job) -> (u64, u64) {
    let dir = job.work_dir();
    match Manifest::load(&dir) {
        Some(m) => ((0..m.segments.len()).map(|i| size_of(&part_path(&dir, i))).sum(), m.total),
        None => (0, 0),
    }
}

fn split_ranges(total: u64, count: usize) -> Vec<(u64, u64)> {
    let count = count.max(1) as u64;
    let chunk = total / count;
    (0..count).map(|i| (i * chunk, if i + 1 == count { total } else { (i + 1) * chunk })).filter(|(a, b)| b > a).collect()
}

// ---------------------------------------------------------------------------------------------
// The download

/// Why a connection stopped before its part was complete.
#[derive(Debug, PartialEq)]
enum Stop {
    /// Paused, removed, or another connection failed.
    Cancelled,
    /// The file on the server is not the one that is on disk.
    Changed(&'static str),
    /// The server does not do ranges after all.
    NoRanges,
    Failed(String),
}

enum Run {
    Done,
    Paused,
    /// Start again from byte 0; `single` = with one plain connection.
    Again { reason: String, single: bool },
}

/// Downloads `job` until it is done (`Status::Done`) or stopped.
pub(crate) fn http_download(job: &Job) -> Result<(), String> {
    let client = client()?;
    let dir = make_work_dir(job)?;
    let mut single = false;
    for attempt in 0..3 {
        match run(job, &client, &dir, single || attempt == 2)? {
            Run::Done => {
                job.set_status(Status::Done);
                return Ok(());
            }
            // `pause` has set the status. A run that was replaced by a new one must not change it.
            Run::Paused => return Ok(()),
            Run::Again { reason, single: one } => {
                pimlog::warn(format!("'{}' starts again from the beginning: {reason}", job.name));
                single |= one;
                wipe(job, &dir)?;
            }
        }
    }
    Err("the file on the server keeps changing, try again later".into())
}

fn wipe(job: &Job, dir: &Path) -> Result<(), String> {
    fs::remove_dir_all(dir).map_err(|e| format!("the old parts could not be removed: {e}"))?;
    make_work_dir(job)?;
    job.done.store(0, Ordering::Relaxed);
    job.set_segments(Vec::new());
    Ok(())
}

fn run(job: &Job, client: &Client, dir: &Path, single: bool) -> Result<Run, String> {
    let probe = probe(client, &job.url, &job.headers)?;
    pimlog::info(format!(
        "Probe '{}': size={} range-support={} validator={}",
        job.name,
        probe.len.map(|l| format!("{l} bytes")).unwrap_or_else(|| "unknown".into()),
        probe.ranges,
        if probe.validators.etag.is_some() { "ETag" } else if probe.validators.last_modified.is_some() { "Last-Modified" } else { "none" },
    ));
    let have = fs::read_dir(dir).is_ok_and(|d| d.flatten().any(|f| f.file_name().to_string_lossy().starts_with("part") && f.metadata().is_ok_and(|m| m.len() > 0)));
    if let (Some(code), true) = (probe.failed, have) {
        // An expired link or a server problem: keep what is on disk.
        return Err(job.refuse(code));
    }
    if job.cancel.load(Ordering::SeqCst) {
        return Ok(Run::Paused);
    }
    job.resumable.store(if probe.ranges { 1 } else { 2 }, Ordering::Relaxed);

    let mut manifest = None;
    if have {
        let reason = match Manifest::load(dir) {
            None => "the parts on disk are not complete",
            Some(m) if m.total != probe.len.unwrap_or(m.total) => "the file on the server has another size now",
            Some(m) if m.validators.same(&probe.validators) == Some(false) => "the file on the server has changed",
            Some(_) if !probe.ranges => "this server cannot continue a download",
            Some(m) => {
                manifest = Some(m);
                ""
            }
        };
        if !reason.is_empty() {
            return Ok(Run::Again { reason: reason.into(), single });
        }
    }
    let resume = manifest.is_some();
    let manifest = match manifest {
        Some(manifest) => manifest,
        None => {
            let total = probe.len.unwrap_or(0);
            let several = !single && probe.ranges && total > SPLIT_FROM && job.connections > 1;
            let segments = if several { split_ranges(total, job.connections) } else { vec![(0, total)] };
            let manifest = Manifest { url: job.url.clone(), total, validators: probe.validators, segments };
            manifest.save(dir)?;
            manifest
        }
    };
    job.total.store(manifest.total, Ordering::Relaxed);
    let segments: Vec<Segment> = manifest
        .segments
        .iter()
        .enumerate()
        .map(|(i, (start, end))| Segment::new(*start, end.saturating_sub(*start), size_of(&part_path(dir, i))))
        .collect();
    job.done.store(segments.iter().map(|s| s.done.load(Ordering::Relaxed)).sum(), Ordering::Relaxed);
    job.set_segments(segments.clone());

    let abort = AtomicBool::new(false);
    let shared = Shared { job, client, dir, manifest: &manifest, abort: &abort };
    let results: Vec<Result<(), Stop>> = if !resume && segments.len() == 1 {
        vec![shared.whole(&segments[0])]
    } else {
        // All connections end before anything else happens with the parts.
        std::thread::scope(|scope| {
            let threads: Vec<_> = (0..segments.len()).map(|i| {
                let (shared, seg) = (&shared, &segments[i]);
                scope.spawn(move || shared.part(i, seg))
            }).collect();
            threads.into_iter().map(|t| t.join().unwrap_or_else(|_| Err(Stop::Failed("a connection stopped unexpectedly".into())))).collect()
        })
    };
    let mut failed = None;
    for result in &results {
        match result {
            Err(Stop::Changed(reason)) => return Ok(Run::Again { reason: reason.to_string(), single: false }),
            Err(Stop::NoRanges) => return Ok(Run::Again { reason: "the server does not send parts of this file".into(), single: true }),
            Err(Stop::Failed(error)) if failed.is_none() => failed = Some(error.clone()),
            _ => {}
        }
    }
    if job.cancel.load(Ordering::SeqCst) {
        return Ok(Run::Paused);
    }
    if let Some(error) = failed {
        return Err(error);
    }
    if results.iter().any(Result::is_err) {
        return Err("the download stopped before it was complete".into());
    }
    assemble(job, dir)?;
    Ok(Run::Done)
}

/// Checks the size of every part, joins them and gives the file its name.
fn assemble(job: &Job, dir: &Path) -> Result<(), String> {
    // Read again: the size can have become known during the download.
    let manifest = Manifest::load(dir).ok_or("the parts on disk are not complete")?;
    let mut sum = 0;
    for (index, (start, end)) in manifest.segments.iter().enumerate() {
        let size = size_of(&part_path(dir, index));
        if *end > 0 && size != end - start {
            return Err(format!("part {} has {size} bytes instead of {}", index + 1, end - start));
        }
        sum += size;
    }
    if manifest.total > 0 && sum != manifest.total {
        return Err(format!("{sum} bytes instead of {}", manifest.total));
    }
    let file = if manifest.segments.len() == 1 {
        part_path(dir, 0)
    } else {
        let path = dir.join("complete");
        let mut out = File::create(&path).map_err(|e| e.to_string())?;
        for index in 0..manifest.segments.len() {
            let mut part = File::open(part_path(dir, index)).map_err(|e| e.to_string())?;
            std::io::copy(&mut part, &mut out).map_err(|e| e.to_string())?;
        }
        out.sync_all().map_err(|e| e.to_string())?;
        if out.metadata().map_err(|e| e.to_string())?.len() != sum {
            return Err("the joined file is not complete".into());
        }
        path
    };
    let size = finish(job, &file)?;
    job.total.store(size, Ordering::Relaxed);
    job.done.store(size, Ordering::Relaxed);
    Ok(())
}

struct Shared<'a> {
    job: &'a Job,
    client: &'a Client,
    dir: &'a Path,
    manifest: &'a Manifest,
    abort: &'a AtomicBool,
}

impl Shared<'_> {
    fn stopped(&self) -> bool {
        self.job.cancel.load(Ordering::SeqCst) || self.abort.load(Ordering::SeqCst)
    }

    fn error_for(&self, status: StatusCode) -> Stop {
        Stop::Failed(self.job.refuse(status.as_u16()))
    }

    /// Runs one connection and records how it ended.
    fn part(&self, index: usize, seg: &Segment) -> Result<(), Stop> {
        let result = self.receive_part(index, seg);
        self.ended(seg, &result);
        result
    }

    fn whole(&self, seg: &Segment) -> Result<(), Stop> {
        let result = self.receive_whole(seg);
        self.ended(seg, &result);
        result
    }

    fn ended(&self, seg: &Segment, result: &Result<(), Stop>) {
        seg.set(match result {
            Ok(()) => SEG_FINISHED,
            Err(Stop::Cancelled) => SEG_STOPPED,
            Err(_) => SEG_FAILED,
        });
        if result.is_err() {
            self.abort.store(true, Ordering::SeqCst);
        }
    }

    /// The complete file with one plain request, from byte 0.
    fn receive_whole(&self, seg: &Segment) -> Result<(), Stop> {
        let _slot = HostSlot::wait(&self.job.url, &|| self.stopped()).ok_or(Stop::Cancelled)?;
        let response = with_headers(self.client.get(&self.job.url), &self.job.headers).send().map_err(|e| Stop::Failed(format!("request failed: {e}")))?;
        let status = response.status();
        if !status.is_success() || status == StatusCode::PARTIAL_CONTENT {
            // Never save the server's error page as the downloaded file.
            return Err(self.error_for(status));
        }
        // This answer decides: a HEAD can be wrong.
        let total = response.content_length().unwrap_or(0);
        let manifest = Manifest { url: self.job.url.clone(), total, validators: Validators::of(response.headers()), segments: vec![(0, total)] };
        manifest.save(self.dir).map_err(Stop::Failed)?;
        self.job.total.store(total, Ordering::Relaxed);
        pimlog::info(format!("HTTP {status} for '{}' (content-length {total})", self.job.name));
        let file = File::create(part_path(self.dir, 0)).map_err(|e| Stop::Failed(e.to_string()))?;
        self.receive(response, file, (total > 0).then_some(total), seg)
    }

    /// One range, continued after the bytes that are already there.
    fn receive_part(&self, index: usize, seg: &Segment) -> Result<(), Stop> {
        let failed = |e: std::io::Error| Stop::Failed(e.to_string());
        let (start, end) = self.manifest.segments[index];
        let path = part_path(self.dir, index);
        let have = size_of(&path);
        let size = (end > 0).then(|| end - start);
        if size.is_some_and(|size| have > size) {
            return Err(Stop::Changed("a part on disk is too large"));
        }
        let complete = size == Some(have);
        if complete && self.manifest.validators.if_range().is_some() {
            return Ok(());
        }
        let _slot = HostSlot::wait(&self.job.url, &|| self.stopped()).ok_or(Stop::Cancelled)?;
        if self.stopped() {
            return Err(Stop::Cancelled);
        }
        let overlap = have.min(OVERLAP);
        let from = start + have - overlap;
        let last = if end > 0 { (end - 1).to_string() } else { String::new() };
        let mut request = with_headers(self.client.get(&self.job.url), &self.job.headers).header(header::RANGE, format!("bytes={from}-{last}"));
        if let (true, Some(value)) = (have > 0, self.manifest.validators.if_range()) {
            request = request.header(header::IF_RANGE, value);
        }
        let mut response = request.send().map_err(|e| Stop::Failed(e.to_string()))?;
        let status = response.status();
        let same = self.manifest.validators.same(&Validators::of(response.headers()));
        match status {
            StatusCode::PARTIAL_CONTENT => {}
            StatusCode::OK if have > 0 && same != Some(true) => return Err(Stop::Changed("the server sent the complete file, it has changed")),
            StatusCode::OK => return Err(Stop::NoRanges),
            StatusCode::RANGE_NOT_SATISFIABLE => return Err(Stop::Changed("the file on the server has another size now")),
            _ => return Err(self.error_for(status)),
        }
        if same == Some(false) {
            return Err(Stop::Changed("the file on the server has changed"));
        }
        let Some((first, to, total)) = content_range(response.headers()) else { return Err(Stop::NoRanges) };
        if self.manifest.total > 0 && total.is_some_and(|t| t != self.manifest.total) {
            return Err(Stop::Changed("the file on the server has another size now"));
        }
        if first != from || (end > 0 && to != end - 1) || (end == 0 && total.is_some_and(|t| to + 1 != t)) {
            return Err(Stop::NoRanges);
        }
        seg.set(SEG_RECEIVING);
        let mut file = OpenOptions::new().create(true).read(true).append(true).open(&path).map_err(failed)?;
        if overlap > 0 {
            let (mut local, mut remote) = (vec![0u8; overlap as usize], vec![0u8; overlap as usize]);
            file.seek(SeekFrom::Start(have - overlap)).map_err(failed)?;
            file.read_exact(&mut local).map_err(failed)?;
            response.read_exact(&mut remote).map_err(|e| Stop::Failed(format!("connection lost: {e}")))?;
            if local != remote {
                return Err(Stop::Changed("the file on the server has other content now"));
            }
        }
        // With an unknown size, this answer tells where the file ends.
        let rest = to + 1 - from - overlap;
        self.receive(response, file, Some(rest), seg)?;
        if end == 0 {
            let manifest = Manifest { total: to + 1, segments: vec![(0, to + 1)], ..self.manifest.clone() };
            manifest.save(self.dir).map_err(Stop::Failed)?;
            self.job.total.store(to + 1, Ordering::Relaxed);
        }
        Ok(())
    }

    /// Writes the answer to the part; `want` = exactly this many bytes must come.
    fn receive(&self, mut response: Response, mut file: File, want: Option<u64>, seg: &Segment) -> Result<(), Stop> {
        seg.set(SEG_RECEIVING);
        let mut buffer = vec![0u8; CHUNK];
        let mut got = 0u64;
        let result = loop {
            if self.stopped() {
                break Err(Stop::Cancelled);
            }
            // Small steps keep a speed limit smooth.
            let step = match SPEED_LIMIT.load(Ordering::Relaxed) {
                0 => CHUNK,
                limit => (limit as usize / 20).clamp(1024, CHUNK),
            };
            let count = match response.read(&mut buffer[..step]) {
                Ok(count) => count,
                Err(error) => break Err(Stop::Failed(format!("connection lost: {error}"))),
            };
            if count == 0 {
                break match want {
                    Some(want) if got < want => Err(Stop::Failed(format!("the connection ended after {got} of {want} bytes"))),
                    _ => Ok(()),
                };
            }
            if want.is_some_and(|want| got + count as u64 > want) {
                break Err(Stop::Failed("the server sent more bytes than it announced".into()));
            }
            if let Err(error) = file.write_all(&buffer[..count]) {
                break Err(Stop::Failed(error.to_string()));
            }
            got += count as u64;
            self.job.done.fetch_add(count as u64, Ordering::Relaxed);
            seg.done.fetch_add(count as u64, Ordering::Relaxed);
            if !throttle(count, &|| self.stopped()) {
                break Err(Stop::Cancelled);
            }
        };
        // Also after an error or a pause: what counts as "on disk" later must really be there.
        file.sync_all().map_err(|e| Stop::Failed(e.to_string()))?;
        result
    }
}

// ---------------------------------------------------------------------------------------------
// "Refresh download address": does a new link give the same file?

pub(crate) enum Link {
    /// The parts on disk fit; they belong to the new link from now on.
    Same,
    Other(String),
    Refused(String),
}

pub(crate) fn check_link(job: &Job, url: &str, headers: &[(String, String)]) -> Link {
    // Wait until the stopped download has written its last bytes.
    let _run = job.run.lock().unwrap_or_else(|e| e.into_inner());
    let client = match client() {
        Ok(client) => client,
        Err(error) => return Link::Refused(error),
    };
    let probe = match probe(&client, url, headers) {
        Ok(probe) => probe,
        Err(error) => return Link::Refused(short_reason(&error)),
    };
    if let Some(code) = probe.failed {
        return Link::Refused(format!("The new link was refused as well (HTTP {code})."));
    }
    let dir = job.work_dir();
    let manifest = Manifest::load(&dir).filter(|m| (0..m.segments.len()).any(|i| size_of(&part_path(&dir, i)) > 0));
    let Some(mut manifest) = manifest else {
        // Nothing on disk yet: an equal size or a matching name is enough.
        let (old, new) = (filename_from_url(&job.url), filename_from_url(url));
        let total = job.total.load(Ordering::Relaxed);
        let kind = |name: &str| split_extension(name).1.to_ascii_lowercase();
        let same = (total > 0 && probe.len == Some(total)) || old == new || (!kind(&old).is_empty() && kind(&old) == kind(&new));
        return if same { Link::Same } else { Link::Other(format!("That is another file: {new}.")) };
    };
    if let (Some(len), true) = (probe.len, manifest.total > 0) && len != manifest.total {
        return Link::Other(format!("That is another file: {} instead of {}.", human(len), human(manifest.total)));
    }
    if !probe.ranges {
        return Link::Refused("The new link cannot continue a download.".into());
    }
    // Compare the end of every part; the validators of another server or link may differ.
    for (index, (start, _)) in manifest.segments.iter().enumerate() {
        let path = part_path(&dir, index);
        let have = size_of(&path);
        let count = have.min(4 * OVERLAP);
        if count == 0 {
            continue;
        }
        let mut local = vec![0u8; count as usize];
        let read = File::open(&path).and_then(|mut f| {
            f.seek(SeekFrom::Start(have - count))?;
            f.read_exact(&mut local)
        });
        if let Err(error) = read {
            return Link::Refused(format!("The part on disk could not be read: {error}"));
        }
        let from = start + have - count;
        let answer = with_headers(client.get(url), headers).header(header::RANGE, format!("bytes={from}-{}", from + count - 1)).send();
        let answer = match answer {
            Ok(r) if r.status() == StatusCode::PARTIAL_CONTENT && content_range(r.headers()).is_some_and(|(a, _, _)| a == from) => r,
            Ok(r) => return Link::Refused(format!("The new link was refused (HTTP {}).", r.status().as_u16())),
            Err(error) => return Link::Refused(short_reason(&error.to_string())),
        };
        let mut remote = Vec::with_capacity(local.len());
        if let Err(error) = answer.take(count).read_to_end(&mut remote) {
            return Link::Refused(short_reason(&error.to_string()));
        }
        if remote != local {
            return Link::Other("That file has the same size but other content.".into());
        }
    }
    manifest.url = url.to_string();
    manifest.validators = probe.validators;
    match manifest.save(&dir) {
        Ok(()) => Link::Same,
        Err(error) => Link::Refused(error),
    }
}

#[cfg(test)]
#[path = "download_tests.rs"]
mod tests;
