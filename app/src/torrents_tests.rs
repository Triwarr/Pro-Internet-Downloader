//! Real transfers between two engines on this computer, without the internet.
use super::*;
use librqbit::{CreateTorrentOptions, ListenerOptions};
use std::net::Ipv4Addr;
use std::time::Instant;

fn noise(seed: u64, len: usize) -> Vec<u8> {
    let mut x = 88172645463325252u64 ^ seed.wrapping_mul(0x9E3779B97F4A7C15);
    std::iter::repeat_with(|| { x ^= x << 13; x ^= x >> 7; x ^= x << 17; x.to_le_bytes() }).flatten().take(len).collect()
}

fn wait(what: &str, seconds: u64, mut ready: impl FnMut() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(start.elapsed() < Duration::from_secs(seconds), "too slow: {what}");
        std::thread::sleep(Duration::from_millis(30));
    }
}

fn no_parts(dir: &Path) -> bool {
    !dir.join(".pim").exists()
}

/// One test, because the engine and the settings are shared by the whole process.
#[test]
fn torrents() {
    // SAFETY: set before the engine starts; no other test reads or writes these variables.
    unsafe {
        std::env::set_var("PIM_TORRENT_TEST", "127.0.0.1:45871");
    }
    let dir = std::env::temp_dir().join(format!("pim-torrent-{}", download::new_uuid()));
    let (src, dl) = (dir.join("src"), dir.join("dl"));
    fs::create_dir_all(src.join("Pack/sub")).unwrap();
    fs::create_dir_all(&dl).unwrap();
    let files = [("a.bin", noise(1, 9_000_001)), ("b.bin", noise(2, 5_000_000)), ("empty.txt", vec![]), ("sub/c.txt", noise(3, 1_234))];
    for (name, data) in &files {
        fs::write(src.join("Pack").join(name), data).unwrap();
    }
    fs::write(src.join("film.mkv"), noise(4, 6_000_000)).unwrap();

    let seeder = runtime().block_on(Session::new_with_opts(src.clone(), SessionOptions {
        dht: None,
        disable_local_service_discovery: true,
        ipv4_only: true,
        listen: Some(ListenerOptions { listen_addr: (Ipv4Addr::LOCALHOST, 45871).into(), ipv4_only: true, ..Default::default() }),
        ratelimits: librqbit::limits::LimitsConfig { upload_bps: NonZeroU32::new(6_000_000), download_bps: None },
        ..Default::default()
    })).unwrap();
    let serve = |name: &str| runtime().block_on(seeder.create_and_serve_torrent(&src.join(name), CreateTorrentOptions { name: Some(name), piece_length: Some(262_144), ..Default::default() })).map_err(|e| format!("{e:?}")).unwrap().0;
    let (pack, film) = (serve("Pack"), serve("film.mkv"));
    let go = AtomicBool::new(false);
    let magnet = |t: &librqbit::CreateTorrentResult| Source::of(&t.as_magnet().to_string(), vec![]).unwrap();

    // The list of files comes from the other side; a cancelled search ends quickly.
    let found = inspect(&magnet(&pack), &go).unwrap();
    assert_eq!((found.name.as_str(), found.single, found.files.len()), ("Pack", false, 4));
    let nobody = Source::Magnet("magnet:?xt=urn:btih:00000000000000000000000000000000000000ff".into());
    assert_eq!(inspect(&nobody, &go).unwrap_err(), "Nobody who shares this torrent could be found.");
    let index = |name: &str| found.files.iter().position(|f| f.path == name).unwrap();
    let is = |path: PathBuf, n: usize| fs::read(&path).unwrap_or_else(|e| panic!("{path:?}: {e}")) == files[n].1;

    // A folder with this name that is already there is never touched.
    fs::create_dir(dl.join("Pack")).unwrap();
    fs::write(dl.join("Pack/a.bin"), "mine").unwrap();
    let mut job = new_job(&found, vec![index("a.bin"), index("empty.txt"), index("sub/c.txt")], &dl).unwrap();
    assert_eq!(job.name, "Pack (2)");
    start(&job);
    wait("first data", 20, || job.done.load(Ordering::Relaxed) > 1_000_000);
    job.pause();
    drop(job.run.lock().unwrap());
    let paused = job.done.load(Ordering::Relaxed);
    std::thread::sleep(Duration::from_millis(600));
    assert!(job.status() == Status::Paused && paused < job.torrent.as_ref().unwrap().size());
    assert_eq!(fs::read_dir(dl.join("Pack (2)")).unwrap().count(), 0, "nothing has its final name yet");

    // The app was closed: the list from the disk continues where it was.
    let list = dir.join("queue.json");
    queue::save_to(&list, std::slice::from_ref(&job)).unwrap();
    job.torrent.as_ref().unwrap().close();
    job = queue::load_from(&list).remove(0);
    assert_eq!(job.status(), Status::Paused);
    seeder.ratelimits.set_upload_bps(None);
    let began = Instant::now();
    start(&job);
    wait("finished", 30, || job.status() == Status::Done);
    assert!(began.elapsed() < Duration::from_secs(20));
    wait("cleaned up", 5, || no_parts(&dl));
    assert!(is(dl.join("Pack (2)/a.bin"), 0) && is(dl.join("Pack (2)/empty.txt"), 2) && is(dl.join("Pack (2)/sub/c.txt"), 3));
    assert!(!dl.join("Pack (2)/b.bin").exists(), "a file that was not chosen is not left behind");
    assert_eq!(fs::read(dl.join("Pack/a.bin")).unwrap(), b"mine");
    assert_eq!(job.done.load(Ordering::Relaxed), job.torrent.as_ref().unwrap().size());

    // Another file later on; the finished ones stay.
    let all: Vec<usize> = (0..4).collect();
    choose_again(&mut job, all);
    start(&job);
    wait("one more file", 30, || job.status() == Status::Done);
    wait("cleaned up", 5, || no_parts(&dl));
    assert!(is(dl.join("Pack (2)/b.bin"), 1) && is(dl.join("Pack (2)/a.bin"), 0));

    // "Check files again" repairs a damaged file and brings back a missing one.
    let mut broken = files[0].1.clone();
    broken[4_000_000..4_000_100].fill(0);
    fs::write(dl.join("Pack (2)/a.bin"), broken).unwrap();
    fs::remove_file(dl.join("Pack (2)/b.bin")).unwrap();
    check_again(&job);
    wait("check starts", 5, || job.status() != Status::Done);
    wait("repaired", 30, || job.status() == Status::Done);
    wait("cleaned up", 5, || no_parts(&dl));
    assert!(is(dl.join("Pack (2)/a.bin"), 0) && is(dl.join("Pack (2)/b.bin"), 1));

    // One file: "(2)" when the name is taken. Then share it with the original gone.
    fs::write(dl.join("film.mkv"), "mine").unwrap();
    let found = inspect(&magnet(&film), &go).unwrap();
    assert!(found.single);
    set_settings(Settings { share: Share::KeepSharing, ratio: 0.5, upload_limit: 0, ..Default::default() });
    let one = new_job(&found, vec![0], &dl).unwrap();
    start(&one);
    wait("film", 30, || one.status() == Status::Done);
    assert_eq!(one.name, "film (2).mkv");
    let original = fs::read(src.join("film.mkv")).unwrap();
    assert!(fs::read(dl.join("film (2).mkv")).unwrap() == original);
    let torrent = one.torrent.clone().unwrap();
    wait("sharing", 5, || torrent.is_sharing());
    runtime().block_on(seeder.stop());
    let port = lock(&ENGINE).as_ref().unwrap().session.listen_addr().unwrap().port();
    let third = dir.join("third");
    let other = runtime().block_on(Session::new_with_opts(third.clone(), SessionOptions { dht: None, disable_local_service_discovery: true, ipv4_only: true, ..Default::default() })).unwrap();
    let handle = runtime().block_on(other.add_torrent(AddTorrent::from_bytes(film.as_bytes().unwrap()), Some(AddTorrentOptions { initial_peers: Some(vec![(Ipv4Addr::LOCALHOST, port).into()]), ..Default::default() }))).unwrap().into_handle().unwrap();
    runtime().block_on(async { tokio::time::timeout(Duration::from_secs(30), handle.wait_until_completed()).await }).expect("too slow: third").unwrap();
    assert!(fs::read(third.join("film.mkv")).unwrap() == original);
    wait("the ratio ends sharing", 10, || !torrent.is_sharing());
    assert!(torrent.uploaded.load(Ordering::Relaxed) >= 3_000_000);

    // Removing: the finished file stays, the saved torrent file goes. Deleting only when asked.
    let saved = torrent_file(&one);
    assert!(saved.exists());
    forget(&one);
    download::discard(&one);
    assert!(!saved.exists() && dl.join("film (2).mkv").exists());
    delete_files(&one);
    assert!(!dl.join("film (2).mkv").exists() && dl.join("film.mkv").exists());
    // An unfinished one leaves nothing.
    let found = inspect(&Source::File({ let f = dir.join("p.torrent"); fs::write(&f, pack.as_bytes().unwrap()).unwrap(); f }), &go).unwrap();
    let gone = new_job(&found, vec![0], &dl).unwrap();
    forget(&gone);
    download::discard(&gone);
    assert!(!dl.join(&gone.name).exists());

    // Not a torrent.
    let fake = dir.join("fake.torrent");
    fs::write(&fake, "<html>").unwrap();
    assert_eq!(inspect(&Source::File(fake), &go).unwrap_err(), "This is not a torrent file.");
    // A network connection (VPN) that is off: an error, and nothing goes out another way.
    #[cfg(not(windows))]
    {
        set_settings(Settings { network: "pimvpn9".into(), ..Default::default() });
        assert!(inspect(&nobody, &go).unwrap_err().contains("network connection \"pimvpn9\" is not available"));
    }
    shutdown();
    forget(&job);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn names() {
    let raw = |p: &[&str]| (p.iter().map(|s| s.to_string()).collect::<Vec<_>>(), 1, false);
    let safe = safe_files(vec![raw(&["a:b", "CON"]), raw(&["A_b", "_con"]), raw(&["..", "x"]), raw(&["x/../../y"]), raw(&["name.tar"]), raw(&["NAME.tar"])]);
    let safe: Vec<&str> = safe.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(safe, ["a_b/_CON", "A_b/_con (2)", "download/x", "x_.._.._y", "name.tar", "NAME (2).tar"]);
}

#[test]
fn sources() {
    let of = |t: &str| Source::of(t, vec![]);
    assert!(matches!(of(" MAGNET:?xt=urn:btih:abc "), Some(Source::Magnet(m)) if m == "magnet:?xt=urn:btih:abc"));
    assert!(matches!(of("https://a.example/x.TORRENT?k=1"), Some(Source::Link(..))));
    assert!(of("https://a.example/x.zip").is_none() && of("/no/such/file.torrent").is_none());
    assert_eq!(of("magnet:?xt=urn:btih:abc&dn=My+file%20%282%29").unwrap().label(), "My file (2)");
}
