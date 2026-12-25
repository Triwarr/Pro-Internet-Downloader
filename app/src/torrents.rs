//! 0.6.0: torrents and magnet links, with the engine librqbit.
//!
//! A torrent is a normal download in the list (`Job`) with a `Torrent` attached. The engine never
//! sees a real file name: while downloading, the files are `0`, `1`, ... in the work folder of the
//! download (`.pim/<uuid>/`), and the names from the torrent are made safe first (`safe_name`).
//! When every chosen file is complete and checked, the files get their final names. Files that were
//! not chosen are never left behind.
//!
//! Uploading (sharing) happens while downloading, with a speed limit. It stops when the download is
//! finished, unless the user wants to keep sharing; it can also be switched off.

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::Duration;

use librqbit::storage::{BoxStorageFactory, StorageFactory, StorageFactoryExt, TorrentStorage};
use librqbit::{AddTorrent, AddTorrentOptions, AddTorrentResponse, ManagedTorrent, ManagedTorrentShared, Session, SessionOptions, TorrentMetadata, TorrentStatsState};
use serde::{Deserialize, Serialize};

use super::*;

const TICK: Duration = Duration::from_millis(250);
/// A .torrent file is never larger than this.
const MAX_TORRENT_FILE: u64 = 64 * 1024 * 1024;
/// The engine sends and receives blocks of 16 KB; a limit below this would stop it completely.
const LOWEST_LIMIT: u64 = 32 * 1024;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------------------------------------------------------------------------------------------
// Settings (Options > Torrents)

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Share {
    /// Upload while downloading, stop when the download is finished.
    #[default]
    WhileDownloading,
    /// Go on sharing when it is finished, up to `ratio`.
    KeepSharing,
    Never,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Settings {
    pub share: Share,
    /// Stop sharing when this many times the size was uploaded; 0 = no end.
    pub ratio: f32,
    /// KB per second; 0 = no limit.
    pub upload_limit: u64,
    /// Ask the router to let other people connect (UPnP).
    pub router: bool,
    /// Only use this network connection, for example `tun0` of a VPN; empty = all.
    pub network: String,
    /// The user has read that other people can see the IP address.
    pub notice_read: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { share: Share::default(), ratio: 1.0, upload_limit: 500, router: true, network: String::new(), notice_read: false }
    }
}

static SETTINGS: Mutex<Option<Settings>> = Mutex::new(None);

pub(crate) fn settings() -> Settings {
    lock(&SETTINGS).clone().unwrap_or_default()
}

/// A change that the running engine cannot take over makes a new engine; torrents continue in it.
pub(crate) fn set_settings(new: Settings) {
    let mut now = lock(&SETTINGS);
    let engine = |s: &Settings| (s.share == Share::Never, s.router, s.network.trim().to_string());
    if now.as_ref().is_some_and(|old| engine(old) != engine(&new)) {
        GENERATION.fetch_add(1, Ordering::SeqCst);
    }
    *now = Some(new);
}

// ---------------------------------------------------------------------------------------------
// The engine

struct Engine {
    session: Arc<Session>,
    generation: u64,
}

static ENGINE: Mutex<Option<Arc<Engine>>> = Mutex::new(None);
static GENERATION: AtomicU64 = AtomicU64::new(1);
/// Torrents that are downloading, for sharing the speed limit with the other downloads.
pub(crate) static RUNNING: AtomicUsize = AtomicUsize::new(0);

fn runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread().worker_threads(3).thread_name("pim-torrents").enable_all().build().expect("tokio runtime")
    })
}

fn has_ipv6() -> bool {
    std::net::UdpSocket::bind("[::]:0").is_ok()
}

fn engine() -> Result<Arc<Engine>, String> {
    let mut slot = lock(&ENGINE);
    let generation = GENERATION.load(Ordering::SeqCst);
    if let Some(engine) = slot.as_ref().filter(|e| e.generation == generation) {
        return Ok(engine.clone());
    }
    if let Some(old) = slot.take() {
        pimlog::info("Torrents: the settings changed, the engine starts again");
        runtime().block_on(old.session.stop());
    }
    let settings = settings();
    let network = Some(settings.network.trim().to_string()).filter(|n| !n.is_empty());
    let test = std::env::var_os("PIM_TORRENT_TEST").is_some();
    let v4 = !has_ipv6();
    let any: std::net::IpAddr = if v4 { std::net::Ipv4Addr::UNSPECIFIED.into() } else { std::net::Ipv6Addr::UNSPECIFIED.into() };
    let options = SessionOptions {
        dht: (!test).then(|| librqbit::DhtSessionConfig {
            persistence: Some(librqbit::dht::DhtPersistenceConfig { config_filename: Some(paths::data_file("torrent-network.json")), ..Default::default() }),
            ..Default::default()
        }),
        bind_device_name: network.clone(),
        listen: Some(librqbit::ListenerOptions { listen_addr: (any, 0).into(), ipv4_only: v4, enable_upnp_port_forwarding: settings.router && !test, ..Default::default() }),
        disable_upload: settings.share == Share::Never,
        disable_local_service_discovery: test,
        ipv4_only: v4,
        client_name_and_version: Some(concat!("Pro Internet Manager ", env!("CARGO_PKG_VERSION")).into()),
        ..Default::default()
    };
    let session = runtime().block_on(Session::new_with_opts(std::env::temp_dir(), options)).map_err(|e| {
        let text = format!("{e:#}");
        match &network {
            Some(name) => format!("network connection \"{name}\" is not available ({text})"),
            None => format!("the torrent engine could not start: {text}"),
        }
    })?;
    pimlog::info(format!(
        "Torrents: engine started, port {}, upload {:?}, router {}, network {}",
        session.announce_port().map(|p| p.to_string()).unwrap_or_else(|| "-".into()),
        settings.share,
        settings.router,
        network.as_deref().unwrap_or("all")
    ));
    let engine = Arc::new(Engine { session, generation });
    apply_limits(&engine);
    *slot = Some(engine.clone());
    Ok(engine)
}

/// Stops everything when the app closes.
pub(crate) fn shutdown() {
    if let Some(engine) = lock(&ENGINE).take() {
        let _ = runtime().block_on(async { tokio::time::timeout(Duration::from_secs(3), engine.session.stop()).await });
    }
}

fn apply_limits(engine: &Engine) {
    let limit = |bytes: u64| NonZeroU32::new(if bytes == 0 { 0 } else { bytes.max(LOWEST_LIMIT).min(u32::MAX as u64) as u32 });
    let total = download::SPEED_LIMIT.load(Ordering::Relaxed);
    let others = ACTIVE_DOWNLOADS.load(Ordering::Relaxed) > RUNNING.load(Ordering::Relaxed);
    let (down, up) = (limit(if others { total / 2 } else { total }), limit(settings().upload_limit * 1024));
    let limits = &engine.session.ratelimits;
    if limits.get_download_bps() != down {
        limits.set_download_bps(down);
    }
    if limits.get_upload_bps() != up {
        limits.set_upload_bps(up);
    }
}

// ---------------------------------------------------------------------------------------------
// The files of one torrent on disk

struct Slot {
    len: u64,
    state: RwLock<SlotState>,
}

struct SlotState {
    path: PathBuf,
    file: Option<Arc<File>>,
    /// Has its final name.
    ready: bool,
}

pub(crate) struct Files(Vec<Slot>);

impl Files {
    fn open(&self, index: usize, write: bool) -> std::io::Result<Arc<File>> {
        let slot = self.0.get(index).ok_or_else(|| std::io::Error::other("no such file"))?;
        {
            let state = slot.state.read().unwrap_or_else(|e| e.into_inner());
            if let Some(file) = &state.file {
                return Ok(file.clone());
            }
        }
        let mut state = slot.state.write().unwrap_or_else(|e| e.into_inner());
        if let Some(file) = &state.file {
            return Ok(file.clone());
        }
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(write && !state.ready).truncate(false);
        // A finished file is only written to when "Check files again" finds a damaged part.
        let file = match options.open(&state.path) {
            Err(_) if state.ready => File::open(&state.path)?,
            other => other?,
        };
        #[cfg(windows)]
        if !state.ready {
            mark_sparse(&file);
        }
        let file = Arc::new(file);
        state.file = Some(file.clone());
        Ok(file)
    }
}

/// Without this, Windows writes zeros up to the place of the first block, which can take minutes.
#[cfg(windows)]
fn mark_sparse(file: &File) {
    use std::os::windows::io::AsRawHandle;
    let mut returned = 0u32;
    // SAFETY: a valid handle, no buffers, synchronous.
    unsafe {
        windows_sys::Win32::System::IO::DeviceIoControl(
            file.as_raw_handle(),
            windows_sys::Win32::System::Ioctl::FSCTL_SET_SPARSE,
            std::ptr::null(),
            0,
            std::ptr::null_mut(),
            0,
            &mut returned,
            std::ptr::null_mut(),
        );
    }
}

fn read_at(file: &File, offset: u64, buf: &mut [u8]) -> std::io::Result<()> {
    #[cfg(unix)]
    return std::os::unix::fs::FileExt::read_exact_at(file, buf, offset);
    #[cfg(windows)]
    {
        let (mut offset, mut buf) = (offset, buf);
        while !buf.is_empty() {
            match std::os::windows::fs::FileExt::seek_read(file, buf, offset)? {
                0 => return Err(std::io::ErrorKind::UnexpectedEof.into()),
                n => {
                    offset += n as u64;
                    buf = &mut buf[n..];
                }
            }
        }
        Ok(())
    }
}

fn write_at(file: &File, offset: u64, buf: &[u8]) -> std::io::Result<()> {
    #[cfg(unix)]
    return std::os::unix::fs::FileExt::write_all_at(file, buf, offset);
    #[cfg(windows)]
    {
        let (mut offset, mut buf) = (offset, buf);
        while !buf.is_empty() {
            match std::os::windows::fs::FileExt::seek_write(file, buf, offset)? {
                0 => return Err(std::io::ErrorKind::WriteZero.into()),
                n => {
                    offset += n as u64;
                    buf = &buf[n..];
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone)]
struct Store(Arc<Files>);

impl StorageFactory for Store {
    type Storage = Store;
    fn create(&self, _: &ManagedTorrentShared, _: &TorrentMetadata) -> anyhow::Result<Store> {
        Ok(self.clone())
    }
    fn clone_box(&self) -> BoxStorageFactory {
        self.clone().boxed()
    }
}

impl TorrentStorage for Store {
    fn init(&mut self, _: &ManagedTorrentShared, _: &TorrentMetadata) -> anyhow::Result<()> {
        Ok(())
    }
    fn pread_exact(&self, index: usize, offset: u64, buf: &mut [u8]) -> anyhow::Result<()> {
        Ok(read_at(&*self.0.open(index, false)?, offset, buf)?)
    }
    fn pwrite_all(&self, index: usize, offset: u64, buf: &[u8]) -> anyhow::Result<()> {
        Ok(write_at(&*self.0.open(index, true)?, offset, buf)?)
    }
    fn remove_file(&self, _: usize, _: &Path) -> anyhow::Result<()> {
        Ok(())
    }
    fn remove_directory_if_empty(&self, _: &Path) -> anyhow::Result<()> {
        Ok(())
    }
    fn ensure_file_length(&self, index: usize, length: u64) -> anyhow::Result<()> {
        let ready = self.0.0.get(index).is_some_and(|s| s.state.read().unwrap_or_else(|e| e.into_inner()).ready);
        if !ready {
            self.0.open(index, true)?.set_len(length)?;
        }
        Ok(())
    }
    fn take(&self) -> anyhow::Result<Box<dyn TorrentStorage>> {
        Ok(Box::new(self.clone()))
    }
}

// ---------------------------------------------------------------------------------------------
// One torrent in the list

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct TorrentFile {
    /// Safe relative path with "/" between the parts.
    pub path: String,
    pub len: u64,
    #[serde(default)]
    pub padding: bool,
}

pub(crate) struct Torrent {
    pub hash: String,
    pub files: Vec<TorrentFile>,
    pub chosen: Vec<usize>,
    /// One file without a folder of its own.
    pub single: bool,
    pub peers: AtomicU32,
    pub up_speed: AtomicU64,
    /// Bytes uploaded in all runs together.
    pub uploaded: AtomicU64,
    pub sharing: AtomicBool,
    stop_sharing: AtomicBool,
    pub progress: Mutex<Vec<u64>>,
    store: Mutex<Option<Arc<Files>>>,
    handle: Mutex<Option<(u64, Arc<ManagedTorrent>)>>,
}

impl Torrent {
    pub(crate) fn new(hash: String, files: Vec<TorrentFile>, chosen: Vec<usize>, single: bool) -> Self {
        Self {
            hash,
            files,
            chosen,
            single,
            peers: AtomicU32::new(0),
            up_speed: AtomicU64::new(0),
            uploaded: AtomicU64::new(0),
            sharing: AtomicBool::new(false),
            stop_sharing: AtomicBool::new(false),
            progress: Mutex::new(Vec::new()),
            store: Mutex::new(None),
            handle: Mutex::new(None),
        }
    }

    pub(crate) fn size(&self) -> u64 {
        self.chosen.iter().filter_map(|i| self.files.get(*i)).map(|f| f.len).sum()
    }

    pub(crate) fn is_sharing(&self) -> bool {
        self.sharing.load(Ordering::Relaxed)
    }

    /// Final place of a file.
    fn target(&self, job: &Job, index: usize) -> PathBuf {
        let base = job.dest.join(&job.name);
        if self.single { base } else { self.files[index].path.split('/').fold(base, |p, part| p.join(part)) }
    }

    fn work_file(job: &Job, index: usize) -> PathBuf {
        job.work_dir().join(index.to_string())
    }

    /// The files as they are on disk now. After a crash in the last step a part of them can
    /// already have the final name; those are used from there.
    fn files(&self, job: &Job) -> Arc<Files> {
        lock(&self.store)
            .get_or_insert_with(|| {
                Arc::new(Files(
                    (0..self.files.len())
                        .map(|i| {
                            let (work, target, len) = (Self::work_file(job, i), self.target(job, i), self.files[i].len);
                            let ready = !work.exists() && self.chosen.contains(&i) && len > 0 && fs::metadata(&target).is_ok_and(|m| m.is_file() && m.len() == len);
                            Slot { len, state: RwLock::new(SlotState { path: if ready { target } else { work }, file: None, ready }) }
                        })
                        .collect(),
                ))
            })
            .clone()
    }

    /// Adds the torrent to the engine, or continues it there. Checks what is already on disk.
    fn open(&self, engine: &Engine, job: &Job) -> Result<Arc<ManagedTorrent>, String> {
        if let Some((generation, handle)) = &*lock(&self.handle) {
            if *generation == engine.generation {
                if handle.is_paused() {
                    runtime().block_on(engine.session.unpause(handle)).map_err(|e| format!("{e:#}"))?;
                }
                return Ok(handle.clone());
            }
        }
        download::make_work_dir(job)?;
        let bytes = fs::read(torrent_file(job)).map_err(|e| format!("the saved torrent file is missing: {e}"))?;
        let options = AddTorrentOptions {
            only_files: Some(self.chosen.clone()),
            overwrite: true,
            output_folder: Some(job.work_dir().display().to_string()),
            storage_factory: Some(Store(self.files(job)).boxed()),
            initial_peers: test_peers(),
            ..Default::default()
        };
        match runtime().block_on(engine.session.add_torrent(AddTorrent::from_bytes(bytes), Some(options))).map_err(|e| format!("{e:#}"))? {
            AddTorrentResponse::Added(_, handle) => {
                *lock(&self.handle) = Some((engine.generation, handle.clone()));
                Ok(handle)
            }
            AddTorrentResponse::AlreadyManaged(..) => Err("this torrent is already in the list".into()),
            AddTorrentResponse::ListOnly(_) => Err("unexpected answer of the torrent engine".into()),
        }
    }

    /// Takes the torrent out of the engine and closes its files.
    pub(crate) fn close(&self) {
        if let Some((generation, handle)) = lock(&self.handle).take() {
            if let Some(engine) = lock(&ENGINE).clone().filter(|e| e.generation == generation) {
                if let Err(e) = runtime().block_on(engine.session.delete(handle.id().into(), false)) {
                    pimlog::warn(format!("Torrents: {e:#}"));
                }
            }
        }
        // The engine may keep its copy for a moment: close the files themselves, or Windows
        // refuses to delete them.
        if let Some(files) = lock(&self.store).take() {
            for slot in &files.0 {
                slot.state.write().unwrap_or_else(|e| e.into_inner()).file = None;
            }
        }
        self.peers.store(0, Ordering::Relaxed);
        self.up_speed.store(0, Ordering::Relaxed);
    }

    /// Every chosen file gets its final name; nothing that is already there is replaced.
    fn finish(&self, job: &Job) -> Result<(), String> {
        let files = self.files(job);
        for &index in &self.chosen {
            let Some(slot) = files.0.get(index).filter(|_| !self.files[index].padding) else { continue };
            let target = self.target(job, index);
            let mut state = slot.state.write().unwrap_or_else(|e| e.into_inner());
            if state.ready {
                continue;
            }
            let file = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&state.path).map_err(|e| e.to_string())?;
            if file.metadata().map_err(|e| e.to_string())?.len() != slot.len {
                return Err(format!("{} does not have the right size", self.files[index].path));
            }
            file.sync_all().map_err(|e| format!("the file could not be written completely: {e}"))?;
            drop(file);
            if let Some(folder) = target.parent() {
                fs::create_dir_all(folder).map_err(|e| e.to_string())?;
            }
            match fs::symlink_metadata(&target) {
                Ok(meta) if meta.is_file() && meta.len() == 0 => {}
                Ok(_) => return Err("destination already exists".into()),
                Err(_) => {}
            }
            state.file = None;
            fs::rename(&state.path, &target).map_err(|e| e.to_string())?;
            state.path = target;
            state.ready = true;
        }
        Ok(())
    }
}

/// Where the .torrent file of a download is kept, so that it can continue after a restart.
pub(crate) fn torrent_file(job: &Job) -> PathBuf {
    paths::data_file("torrents").join(format!("{}.torrent", job.uuid))
}

/// `PIM_TORRENT_TEST=<address>[,<address>]` (tests): no search on the internet, only these peers.
fn test_peers() -> Option<Vec<std::net::SocketAddr>> {
    std::env::var("PIM_TORRENT_TEST").ok().map(|v| v.split(',').filter_map(|a| a.trim().parse().ok()).collect())
}

/// Runs a torrent until it is finished, stopped or failed (called by `start`, on its own thread).
pub(crate) fn run(job: &Job) -> Result<(), String> {
    let torrent = job.torrent.clone().ok_or("not a torrent")?;
    torrent.stop_sharing.store(true, Ordering::SeqCst);
    while torrent.sharing.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(20));
    }
    RUNNING.fetch_add(1, Ordering::SeqCst);
    let result = download_all(job, &torrent);
    RUNNING.fetch_sub(1, Ordering::SeqCst);
    torrent.peers.store(0, Ordering::Relaxed);
    torrent.up_speed.store(0, Ordering::Relaxed);
    job.ext_speed.store(0, Ordering::Relaxed);
    job.set_phase("");
    if !matches!(result, Ok(true)) {
        if result.is_err() {
            torrent.close();
        }
        return result.map(|_| ());
    }
    job.total.store(torrent.size(), Ordering::Relaxed);
    job.done.store(torrent.size(), Ordering::Relaxed);
    job.change_status(|s| s != Status::Done, Status::Done);
    if settings().share == Share::KeepSharing {
        share(job);
    } else {
        torrent.close();
        download::remove_work_dir(job);
    }
    Ok(())
}

/// Ok(true) = finished, Ok(false) = stopped.
fn download_all(job: &Job, torrent: &Torrent) -> Result<bool, String> {
    let stopped = || job.cancel.load(Ordering::SeqCst);
    let mut counted = 0;
    'engine: loop {
        job.set_phase("Starting\u{2026}");
        let engine = engine()?;
        let handle = torrent.open(&engine, job)?;
        loop {
            if stopped() {
                if let Err(e) = runtime().block_on(engine.session.pause(&handle)) {
                    pimlog::warn(format!("Torrents: pause: {e:#}"));
                    torrent.close();
                }
                return Ok(false);
            }
            if engine.generation != GENERATION.load(Ordering::SeqCst) {
                torrent.close();
                counted = 0;
                continue 'engine;
            }
            apply_limits(&engine);
            let stats = handle.stats();
            if let Some(error) = stats.error {
                return Err(error);
            }
            job.total.store(stats.total_bytes, Ordering::Relaxed);
            job.done.store(stats.progress_bytes, Ordering::Relaxed);
            if let Some(live) = &stats.live {
                let peers = live.snapshot.peer_stats.live as u32;
                torrent.peers.store(peers, Ordering::Relaxed);
                torrent.up_speed.store(live.upload_speed.as_bytes(), Ordering::Relaxed);
                job.ext_speed.store(live.download_speed.as_bytes(), Ordering::Relaxed);
                job.set_phase(if peers == 0 { "Looking for peers\u{2026}" } else { "" });
                torrent.uploaded.fetch_add(stats.uploaded_bytes.saturating_sub(counted), Ordering::Relaxed);
                counted = stats.uploaded_bytes;
            } else if matches!(stats.state, TorrentStatsState::Initializing { .. }) {
                job.set_phase("Checking files\u{2026}");
            }
            *lock(&torrent.progress) = stats.file_progress;
            if stats.finished {
                torrent.finish(job)?;
                return Ok(true);
            }
            std::thread::sleep(TICK);
        }
    }
}

/// Shares a finished torrent until the ratio is reached or the user stops it.
pub(crate) fn share(job: &Job) {
    let Some(torrent) = job.torrent.clone() else { return };
    if torrent.sharing.swap(true, Ordering::SeqCst) {
        return;
    }
    torrent.stop_sharing.store(false, Ordering::SeqCst);
    let job = job.clone();
    std::thread::spawn(move || {
        pimlog::info(format!("Sharing: '{}'", job.name));
        let result = share_loop(&job, &torrent);
        torrent.close();
        download::remove_work_dir(&job);
        torrent.sharing.store(false, Ordering::SeqCst);
        pimlog::info(format!("Sharing ended: '{}', {} uploaded{}", job.name, human(torrent.uploaded.load(Ordering::Relaxed)), result.err().map(|e| format!(" ({e})")).unwrap_or_default()));
    });
}

fn share_loop(job: &Job, torrent: &Torrent) -> Result<(), String> {
    let missing = torrent.chosen.iter().filter(|i| !torrent.files[**i].padding).any(|i| !fs::metadata(torrent.target(job, *i)).is_ok_and(|m| m.len() == torrent.files[*i].len));
    if missing {
        return Err("the files are not there any more".into());
    }
    'engine: loop {
        let engine = engine()?;
        let handle = torrent.open(&engine, job)?;
        let mut counted = handle.stats().uploaded_bytes;
        loop {
            std::thread::sleep(TICK);
            if torrent.stop_sharing.load(Ordering::SeqCst) {
                return Ok(());
            }
            let settings = settings();
            if settings.share == Share::Never {
                return Ok(());
            }
            if engine.generation != GENERATION.load(Ordering::SeqCst) {
                torrent.close();
                continue 'engine;
            }
            apply_limits(&engine);
            let stats = handle.stats();
            if let Some(error) = stats.error {
                return Err(error);
            }
            if matches!(stats.state, TorrentStatsState::Live) && !stats.finished {
                return Err("the files were changed".into());
            }
            if let Some(live) = &stats.live {
                torrent.peers.store(live.snapshot.peer_stats.live as u32, Ordering::Relaxed);
                torrent.up_speed.store(live.upload_speed.as_bytes(), Ordering::Relaxed);
                torrent.uploaded.fetch_add(stats.uploaded_bytes.saturating_sub(counted), Ordering::Relaxed);
                counted = stats.uploaded_bytes;
            }
            if settings.ratio > 0.0 && torrent.uploaded.load(Ordering::Relaxed) as f64 >= torrent.size() as f64 * settings.ratio as f64 {
                return Ok(());
            }
        }
    }
}

/// "Ask for peers again": leaves the network and joins it once more.
pub(crate) fn ask_again(job: &Job) {
    let Some((generation, handle)) = job.torrent.as_ref().and_then(|t| lock(&t.handle).clone()) else { return };
    let Some(engine) = lock(&ENGINE).clone().filter(|e| e.generation == generation) else { return };
    std::thread::spawn(move || {
        let _ = runtime().block_on(async {
            engine.session.pause(&handle).await?;
            engine.session.unpause(&handle).await
        });
    });
}

/// "Check files again": reads everything from the disk; damaged or missing parts are downloaded.
pub(crate) fn check_again(job: &Job) {
    let job = job.clone();
    std::thread::spawn(move || {
        job.pause();
        stop_sharing(&job);
        drop(job.run.lock().unwrap_or_else(|e| e.into_inner()));
        if let Some(torrent) = &job.torrent {
            while torrent.sharing.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(20));
            }
            torrent.close();
        }
        job.set_status(Status::Paused);
        start(&job);
    });
}

/// Other files of the same torrent: the parts that are already there are used.
pub(crate) fn choose_again(job: &mut Job, chosen: Vec<usize>) {
    let Some(old) = job.torrent.clone() else { return };
    job.pause();
    stop_sharing(job);
    drop(job.run.lock().unwrap_or_else(|e| e.into_inner()));
    while old.sharing.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(20));
    }
    old.close();
    let new = Torrent::new(old.hash.clone(), old.files.clone(), chosen, old.single);
    new.uploaded.store(old.uploaded.load(Ordering::Relaxed), Ordering::Relaxed);
    job.total.store(new.size(), Ordering::Relaxed);
    job.torrent = Some(Arc::new(new));
    job.set_status(Status::Paused);
}

/// Deletes the downloaded files from the disk (only after the user asked for it).
pub(crate) fn delete_files(job: &Job) {
    match &job.torrent {
        Some(torrent) => {
            for &index in &torrent.chosen {
                let _ = fs::remove_file(torrent.target(job, index));
            }
            if !torrent.single {
                remove_empty(&job.dest.join(&job.name));
            }
        }
        None => {
            let _ = fs::remove_file(job.dest.join(&job.name));
        }
    }
}

/// Removes a folder and the folders in it that are empty.
fn remove_empty(folder: &Path) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            remove_empty(&entry.path());
        }
    }
    let _ = fs::remove_dir(folder);
}

pub(crate) fn stop_sharing(job: &Job) {
    if let Some(torrent) = &job.torrent {
        torrent.stop_sharing.store(true, Ordering::SeqCst);
    }
}

/// Removed from the list: out of the engine, and the saved .torrent file goes too.
pub(crate) fn forget(job: &Job) {
    let Some(torrent) = &job.torrent else { return };
    stop_sharing(job);
    while torrent.sharing.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(20));
    }
    torrent.close();
    let _ = fs::remove_file(torrent_file(job));
    if job.status() != Status::Done && !torrent.single {
        remove_empty(&job.dest.join(&job.name));
    }
}

// ---------------------------------------------------------------------------------------------
// Adding: what is in a torrent?

#[derive(Clone, Debug)]
pub(crate) enum Source {
    /// Magnet link.
    Magnet(String),
    /// Link to a .torrent file, with the headers of the browser.
    Link(String, Vec<(String, String)>),
    File(PathBuf),
}

impl Source {
    /// None: not a torrent.
    pub(crate) fn of(text: &str, headers: Vec<(String, String)>) -> Option<Self> {
        let text = text.trim();
        let lower = text.to_ascii_lowercase();
        if lower.starts_with("magnet:?") {
            Some(Source::Magnet(format!("magnet:{}", &text[7..])))
        } else if lower.starts_with("http://") || lower.starts_with("https://") {
            lower.split(['?', '#']).next().is_some_and(|p| p.ends_with(".torrent")).then(|| Source::Link(text.into(), headers))
        } else {
            let path = PathBuf::from(text.strip_prefix("file://").map(download::percent_decode).unwrap_or_else(|| text.into()));
            (lower.ends_with(".torrent") && path.is_file()).then_some(Source::File(path))
        }
    }

    /// Short text for the window: the name in the magnet link, or the file name.
    pub(crate) fn label(&self) -> String {
        match self {
            Source::Magnet(link) => {
                let name = link.split(['?', '&']).find_map(|p| p.strip_prefix("dn=")).map(|n| download::percent_decode(&n.replace('+', " ")));
                name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "Magnet link".into())
            }
            Source::Link(link, _) => download::filename_from_url(link),
            Source::File(path) => path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Found {
    pub name: String,
    pub hash: String,
    pub files: Vec<TorrentFile>,
    pub single: bool,
    pub bytes: Vec<u8>,
    pub magnet: String,
}

fn fetch(link: &str, headers: &[(String, String)]) -> Result<Vec<u8>, String> {
    let response = with_headers(client()?.get(link), headers).send().map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status()));
    }
    let mut bytes = Vec::new();
    response.take(MAX_TORRENT_FILE).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

/// Reads the list of files. For a magnet link it has to come from other people, which can take a
/// while; `cancel` ends it.
pub(crate) fn inspect(source: &Source, cancel: &AtomicBool) -> Result<Found, String> {
    let add = match source {
        Source::Magnet(link) => AddTorrent::from_url(link.clone()),
        Source::Link(link, headers) => AddTorrent::from_bytes(fetch(link, headers)?),
        Source::File(path) => {
            if fs::metadata(path).map_err(|e| e.to_string())?.len() > MAX_TORRENT_FILE {
                return Err("this is not a torrent file".into());
            }
            AddTorrent::from_bytes(fs::read(path).map_err(|e| e.to_string())?)
        }
    };
    let engine = engine()?;
    let options = AddTorrentOptions { list_only: true, initial_peers: test_peers(), ..Default::default() };
    let answer = runtime().block_on(async {
        let mut job = std::pin::pin!(engine.session.add_torrent(add, Some(options)));
        loop {
            match tokio::time::timeout(TICK, &mut job).await {
                Ok(result) => return result.map_err(|e| explain(&format!("{e:#}"))),
                Err(_) if cancel.load(Ordering::SeqCst) => return Err("cancelled".into()),
                Err(_) => {}
            }
        }
    })?;
    let AddTorrentResponse::ListOnly(list) = answer else { return Err("this torrent is already in the list".into()) };
    let raw: Vec<(Vec<String>, u64, bool)> = list.info.iter_file_details().map(|f| (f.filename.to_vec(), f.len, f.attrs().padding)).collect();
    let single = list.info.info().files.is_none();
    let name = list.info.name().map(|n| n.to_string()).filter(|n| !n.trim().is_empty()).unwrap_or_else(|| source.label());
    let hash = list.info_hash.as_string();
    let magnet = match source {
        Source::Magnet(link) => link.clone(),
        _ => format!("magnet:?xt=urn:btih:{hash}"),
    };
    Ok(Found { name: download::safe_name(&name), hash, files: safe_files(raw), single, bytes: list.torrent_bytes.to_vec(), magnet })
}

fn explain(error: &str) -> String {
    let lower = error.to_lowercase();
    if lower.contains("btv1 infohash") {
        "This magnet link is only for BitTorrent v2, which is not supported yet.".into()
    } else if lower.contains("exhausted") || lower.contains("no known way") {
        "Nobody who shares this torrent could be found.".into()
    } else if lower.contains("not a valid magnet") {
        "This is not a valid magnet link.".into()
    } else if lower.contains("error decoding torrent") || lower.contains("deserializ") {
        "This is not a torrent file.".into()
    } else {
        error.into()
    }
}

/// Names that every system accepts, and no two the same (also not "a" and "A").
fn safe_files(raw: Vec<(Vec<String>, u64, bool)>) -> Vec<TorrentFile> {
    let mut used = HashSet::new();
    raw.into_iter()
        .map(|(parts, len, padding)| {
            let parts: Vec<String> = parts.iter().map(|p| download::safe_name(p)).collect();
            let path = parts.join("/");
            let mut free = path.clone();
            let mut n = 2;
            while !padding && !used.insert(free.to_lowercase()) {
                let (folder, file) = path.rsplit_once('/').map(|(a, b)| (format!("{a}/"), b)).unwrap_or((String::new(), &path));
                free = match file.rsplit_once('.').filter(|(stem, _)| !stem.is_empty()) {
                    Some((stem, end)) => format!("{folder}{stem} ({n}).{end}"),
                    None => format!("{folder}{file} ({n})"),
                };
                n += 1;
            }
            TorrentFile { path: free, len, padding }
        })
        .collect()
}

/// Makes the download for a torrent: reserves its name and saves the .torrent file.
pub(crate) fn new_job(found: &Found, chosen: Vec<usize>, folder: &Path) -> std::io::Result<Job> {
    let name = if found.single { download::reserve(folder, &found.name)? } else { reserve_folder(folder, &found.name)? };
    let mut job = Job::new(found.magnet.clone(), folder.to_path_buf(), name, 1, Vec::new(), false, false, None);
    let torrent = Torrent::new(found.hash.clone(), found.files.clone(), chosen, found.single);
    job.total.store(torrent.size(), Ordering::Relaxed);
    job.torrent = Some(Arc::new(torrent));
    let file = torrent_file(&job);
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)?;
    }
    download::write_atomic(&file, &found.bytes)?;
    Ok(job)
}

fn reserve_folder(folder: &Path, name: &str) -> std::io::Result<String> {
    for n in 1..100_000 {
        let candidate = if n == 1 { name.to_string() } else { format!("{name} ({n})") };
        match fs::create_dir(folder.join(&candidate)) {
            Ok(()) => return Ok(candidate),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other("no free folder name"))
}

pub(crate) fn selftest(link: &str) -> Result<(), String> {
    set_settings(Settings::default());
    let source = Source::of(link, Vec::new()).ok_or("not a torrent")?;
    let start = std::time::Instant::now();
    let give_up = Arc::new(AtomicBool::new(false));
    let timer = give_up.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(180));
        timer.store(true, Ordering::SeqCst);
    });
    let found = inspect(&source, &give_up)?;
    println!("FILES after {:.1}s: {} ({}), {} files", start.elapsed().as_secs_f32(), found.name, found.hash, found.files.len());
    let folder = std::env::temp_dir().join(format!("pim-torrent-test-{}", download::new_uuid()));
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let all = (0..found.files.len()).filter(|i| !found.files[*i].padding).collect();
    let job = new_job(&found, all, &folder).map_err(|e| e.to_string())?;
    super::start(&job);
    let (mut most, begin) = (0, std::time::Instant::now());
    while job.status() == Status::Downloading && job.done.load(Ordering::Relaxed) < 25_000_000 && !give_up.load(Ordering::SeqCst) {
        std::thread::sleep(TICK);
        most = most.max(job.torrent.as_ref().map_or(0, |t| t.peers.load(Ordering::Relaxed)));
    }
    let done = job.done.load(Ordering::Relaxed);
    println!("RESULT: {done} checked bytes in {:.1}s from at most {most} peers, {}", begin.elapsed().as_secs_f32(), job.status().label());
    job.pause();
    drop(job.run.lock().unwrap_or_else(|e| e.into_inner()));
    forget(&job);
    download::discard(&job);
    let _ = fs::remove_dir_all(&folder);
    shutdown();
    if done > 0 { Ok(()) } else { Err(job.error().unwrap_or_default()) }
}

/// Names of the network connections of this computer, for the choice in Options.
pub(crate) fn networks() -> Vec<String> {
    #[cfg(target_os = "linux")]
    let mut list: Vec<String> = fs::read_dir("/sys/class/net").into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    #[cfg(target_os = "macos")]
    let mut list: Vec<String> = std::process::Command::new("/sbin/ifconfig").arg("-l").output().map(|o| String::from_utf8_lossy(&o.stdout).split_whitespace().map(str::to_string).collect()).unwrap_or_default();
    #[cfg(windows)]
    let mut list: Vec<String> = Vec::new();
    list.retain(|n| n != "lo" && n != "lo0");
    list.sort();
    list
}

#[cfg(test)]
#[path = "torrents_tests.rs"]
mod tests;
