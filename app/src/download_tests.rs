//! Tests of the download engine against a small local server that can misbehave.
//! Every download must end with a byte-identical file or with an error, never a wrong "Done".

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;

use super::*;

#[derive(Clone)]
struct Site {
    body: Vec<u8>,
    etag: Option<String>,
    modified: Option<String>,
    ranges: bool,
    /// HEAD announces ranges although GET never gives them.
    lie_ranges: bool,
    /// Answers a range with the bytes of another range.
    wrong_range: bool,
    /// Ignores If-Range (always 206).
    ignore_if_range: bool,
    /// Closes the connection after this many bytes of a body.
    cut: Option<usize>,
    /// Pause after every 16 KB.
    delay: Duration,
    status: Option<u16>,
}

impl Site {
    fn new(body: Vec<u8>) -> Self {
        Self { etag: Some(format!("\"{}\"", body.iter().step_by(997).fold(7u64, |h, b| h.wrapping_mul(31).wrapping_add(*b as u64)))), body, modified: None, ranges: true, lie_ranges: false, wrong_range: false, ignore_if_range: false, cut: None, delay: Duration::ZERO, status: None }
    }
}

struct Server {
    port: u16,
    site: Arc<Mutex<Site>>,
    log: Arc<Mutex<Vec<String>>>,
    open: Arc<AtomicU64>,
    most: Arc<AtomicU64>,
}


impl Server {
    fn new(site: Site) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = Self { port: listener.local_addr().unwrap().port(), site: Arc::new(Mutex::new(site)), log: Default::default(), open: Default::default(), most: Default::default() };
        let (site, log, open, most) = (server.site.clone(), server.log.clone(), server.open.clone(), server.most.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (site, log, open, most) = (site.clone(), log.clone(), open.clone(), most.clone());
                std::thread::spawn(move || {
                    let _ = answer(stream, &site, &log, &open, &most);
                });
            }
        });
        server
    }
    fn change(&self, f: impl FnOnce(&mut Site)) {
        f(&mut self.site.lock().unwrap());
    }
    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}/{path}", self.port)
    }
}

fn answer(mut stream: TcpStream, site: &Mutex<Site>, log: &Mutex<Vec<String>>, open: &AtomicU64, most: &AtomicU64) -> std::io::Result<()> {
    let mut lines = BufReader::new(stream.try_clone()?).lines();
    let first = lines.next().unwrap_or_else(|| Ok(String::new()))?;
    let mut headers = HashMap::new();
    for line in lines {
        let line = line?;
        if line.is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.to_ascii_lowercase(), v.trim().to_string());
        }
    }
    let site = site.lock().unwrap().clone();
    log.lock().unwrap().push(format!("{first} range={} if-range={}", headers.get("range").map(String::as_str).unwrap_or("-"), headers.get("if-range").map(String::as_str).unwrap_or("-")));
    if let Some(status) = site.status {
        return write!(stream, "HTTP/1.1 {status} No\r\nContent-Length: 5\r\nConnection: close\r\n\r\nerror");
    }
    let len = site.body.len();
    let mut validators = String::new();
    if let Some(etag) = &site.etag {
        validators += &format!("ETag: {etag}\r\n");
    }
    if let Some(date) = &site.modified {
        validators += &format!("Last-Modified: {date}\r\n");
    }
    let head = first.starts_with("HEAD");
    if site.ranges || (head && site.lie_ranges) {
        validators += "Accept-Ranges: bytes\r\n";
    }
    let fresh = site.ignore_if_range || headers.get("if-range").is_none_or(|v| Some(v) == site.etag.as_ref() || Some(v) == site.modified.as_ref());
    let range = headers.get("range").filter(|_| site.ranges && fresh && !head).and_then(|r| r.strip_prefix("bytes=")?.split_once('-').map(|(a, b)| (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap_or(len - 1).min(len - 1))));
    let (mut from, to) = range.unwrap_or((0, len.saturating_sub(1)));
    if range.is_some() && from >= len {
        return write!(stream, "HTTP/1.1 416 No\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    }
    if site.wrong_range && from > 0 {
        from -= 1;
    }
    let body = if len == 0 { &[][..] } else { &site.body[from..=to] };
    match range {
        Some(_) => write!(stream, "HTTP/1.1 206 Partial\r\nContent-Range: bytes {from}-{to}/{len}\r\n")?,
        None => write!(stream, "HTTP/1.1 200 OK\r\n")?,
    }
    write!(stream, "Content-Length: {}\r\n{validators}Connection: close\r\n\r\n", body.len())?;
    if head {
        return Ok(());
    }
    // The first small request of the probe does not count as a connection.
    let counted = body.len() > 1;
    if counted {
        most.fetch_max(open.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
    }
    let result = (|| {
        let mut sent = 0;
        for piece in body.chunks(16 * 1024) {
            if site.cut.is_some_and(|cut| sent >= cut) {
                return Ok(());
            }
            stream.write_all(piece)?;
            sent += piece.len();
            std::thread::sleep(site.delay);
        }
        Ok(())
    })();
    if counted {
        open.fetch_sub(1, Ordering::SeqCst);
    }
    result
}

fn bytes(seed: u64, len: usize) -> Vec<u8> {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect()
}

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("pim-test-{}", new_uuid()));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
    fn files(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&self.0).unwrap().flatten().map(|f| f.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn job(folder: &Folder, url: String, connections: usize) -> Job {
    let name = reserve(&folder.0, &filename_from_url(&url)).unwrap();
    Job::new(url, folder.0.clone(), name, connections, Vec::new(), false, false, None)
}

fn wait(job: &Job, what: impl Fn(&Job) -> bool) {
    let start = Instant::now();
    while !what(job) {
        assert!(start.elapsed() < Duration::from_secs(60), "timeout: {:?} {:?}", job.status(), job.error());
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn ended(job: &Job) -> Status {
    wait(job, |j| j.status() != Status::Downloading && j.status() != Status::Queued);
    // the thread has also finished its last writes
    drop(job.run.lock());
    job.status()
}

fn assert_done(job: &Job, want: &[u8]) {
    assert_eq!(ended(job), Status::Done, "{:?}", job.error());
    let got = fs::read(job.dest.join(&job.name)).unwrap();
    assert!(got == want, "{}: {} bytes, wrong content", job.name, got.len());
    assert!(!job.work_dir().exists());
}

/// Downloads part of the file and pauses.
fn part_then_pause(job: &Job, at_least: u64) {
    start(job);
    wait(job, |j| j.done.load(Ordering::Relaxed) >= at_least || j.status() != Status::Downloading);
    assert_eq!(job.status(), Status::Downloading, "{:?}", job.error());
    job.pause();
    ended(job);
    let (have, total) = on_disk(job);
    assert!(have >= at_least.min(1) && have < total.max(1 << 60), "{have} of {total}");
}

const MB: usize = 1024 * 1024;

fn slow(body: Vec<u8>) -> Site {
    Site { delay: Duration::from_millis(4), ..Site::new(body) }
}

#[test]
fn plain_downloads() {
    let _turn = turn();
    let folder = Folder::new();
    for (len, connections, ranges) in [(3 * MB + 17, 8, true), (3 * MB, 8, false), (300_000, 8, true), (2 * MB, 1, true), (0, 4, true), (1, 4, true)] {
        let body = bytes(len as u64 + 1, len);
        let server = Server::new(Site { ranges, ..Site::new(body.clone()) });
        let job = job(&folder, server.url("file.bin"), connections);
        start(&job);
        assert_done(&job, &body);
    }
}

#[test]
fn two_downloads_with_the_same_name() {
    let _turn = turn();
    let folder = Folder::new();
    let (a, b) = (bytes(1, 8 * MB), bytes(2, 8 * MB));
    let (one, two) = (Server::new(slow(a.clone())), Server::new(slow(b.clone())));
    let (first, second) = (job(&folder, one.url("same.zip"), 4), job(&folder, two.url("same.zip"), 4));
    start(&first);
    start(&second);
    assert_done(&first, &a);
    assert_done(&second, &b);
    assert_eq!(folder.files(), ["same (2).zip", "same.zip"]);
}

#[test]
fn file_changes_between_pause_and_resume() {
    let _turn = turn();
    // With an ETag, with only a date, and without any validator at all.
    for (etag, modified) in [(true, false), (false, true), (false, false)] {
        for ignore_if_range in [false, true] {
            let folder = Folder::new();
            let (old, new) = (bytes(3, 6 * MB), bytes(4, 6 * MB));
            let site = |body: Vec<u8>, date: &str| {
                let site = slow(body);
                Site { etag: site.etag.clone().filter(|_| etag), modified: modified.then(|| date.to_string()), ignore_if_range, ..site }
            };
            let server = Server::new(site(old, "Mon, 01 Dec 2025 10:00:00 GMT"));
            let job = job(&folder, server.url("changes.bin"), 4);
            part_then_pause(&job, MB as u64);
            server.change(|s| *s = site(new.clone(), "Tue, 02 Dec 2025 10:00:00 GMT"));
            start(&job);
            assert_done(&job, &new);
        }
    }
}

#[test]
fn file_changes_during_the_download() {
    let _turn = turn();
    let folder = Folder::new();
    let (old, new) = (bytes(5, 6 * MB), bytes(6, 6 * MB));
    let server = Server::new(slow(old));
    let job = job(&folder, server.url("live.bin"), 4);
    HOST_LIMIT.store(1, Ordering::Relaxed);
    start(&job);
    wait(&job, |j| j.done.load(Ordering::Relaxed) > MB as u64 / 2);
    server.change(|s| *s = Site::new(new.clone()));
    let status = ended(&job);
    HOST_LIMIT.store(0, Ordering::Relaxed);
    assert_eq!(status, Status::Done, "{:?}", job.error());
    assert_done(&job, &new);
}

#[test]
fn leftovers_of_another_download() {
    let _turn = turn();
    let folder = Folder::new();
    let body = bytes(7, 4 * MB);
    let server = Server::new(Site::new(body.clone()));
    // What older versions left behind, and a manifest with other bytes in the own folder.
    let old = folder.0.join(".left.bin.rdm");
    fs::create_dir_all(&old).unwrap();
    fs::write(old.join("part0"), bytes(8, MB)).unwrap();
    let first = job(&folder, server.url("left.bin"), 4);
    start(&first);
    assert_done(&first, &body);

    let second = job(&folder, server.url("left.bin"), 4);
    let dir = make_work_dir(&second).unwrap();
    fs::write(dir.join("part0"), bytes(9, MB)).unwrap();
    fs::write(dir.join("part2"), bytes(9, 100)).unwrap();
    start(&second);
    assert_done(&second, &body);

    // Parts with the right manifest but other content (for example after a power cut: zeros).
    let third = job(&folder, server.url("left.bin"), 4);
    let dir = make_work_dir(&third).unwrap();
    let validators = Validators { etag: server.site.lock().unwrap().etag.clone(), last_modified: None };
    Manifest { url: third.url.clone(), total: body.len() as u64, validators, segments: split_ranges(body.len() as u64, 4) }.save(&dir).unwrap();
    fs::write(dir.join("part1"), vec![0u8; 500_000]).unwrap();
    start(&third);
    assert_done(&third, &body);
}

#[test]
fn quick_pause_and_resume() {
    let _turn = turn();
    let folder = Folder::new();
    let body = bytes(10, 6 * MB);
    let server = Server::new(slow(body.clone()));
    let job = job(&folder, server.url("quick.bin"), 8);
    for i in 0..40 {
        start(&job);
        std::thread::sleep(Duration::from_millis(i % 7 * 5));
        job.pause();
        if i % 3 == 0 {
            start(&job);
            start(&job);
            job.pause();
        }
    }
    start(&job);
    assert_done(&job, &body);
    assert_eq!(folder.files(), ["quick.bin"]);
    // Runs that were replaced can still be on their way out.
    wait(&job, |_| ACTIVE_DOWNLOADS.load(Ordering::SeqCst) == 0);
}

#[test]
fn resume_only_fetches_the_rest() {
    let _turn = turn();
    let folder = Folder::new();
    let body = bytes(11, 6 * MB);
    let server = Server::new(slow(body.clone()));
    let job = job(&folder, server.url("resume.bin"), 4);
    part_then_pause(&job, 2 * MB as u64);
    let have = on_disk(&job).0;
    server.log.lock().unwrap().clear();
    start(&job);
    assert_done(&job, &body);
    let log = server.log.lock().unwrap().join("\n");
    assert!(log.contains("if-range=\""), "{log}");
    assert!(!log.contains("GET /resume.bin HTTP/1.1 range=- "), "no complete request: {log}");
    assert!(have > 0);
}

#[test]
fn server_without_ranges_after_an_interruption() {
    let _turn = turn();
    let folder = Folder::new();
    let body = bytes(12, 3 * MB);
    let server = Server::new(Site { ranges: false, cut: Some(MB), ..Site::new(body.clone()) });
    let job = job(&folder, server.url("norange.bin"), 4);
    start(&job);
    assert_eq!(ended(&job), Status::Error);
    assert_eq!(fs::metadata(folder.0.join("norange.bin")).unwrap().len(), 0, "only the reserved name");
    server.change(|s| s.cut = None);
    start(&job);
    assert_done(&job, &body);
}

#[test]
fn a_cut_connection_is_an_error_and_continues() {
    let _turn = turn();
    let folder = Folder::new();
    let body = bytes(13, 4 * MB);
    let server = Server::new(Site { cut: Some(300_000), ..Site::new(body.clone()) });
    let job = job(&folder, server.url("cut.bin"), 4);
    start(&job);
    assert_eq!(ended(&job), Status::Error);
    let before = on_disk(&job).0;
    assert!(before > 0);
    // Still cut, but every try gets a little further.
    start(&job);
    assert_eq!(ended(&job), Status::Error);
    assert!(on_disk(&job).0 > before);
    server.change(|s| s.cut = None);
    start(&job);
    assert_done(&job, &body);
}

#[test]
fn servers_that_lie() {
    let _turn = turn();
    let folder = Folder::new();
    let body = bytes(14, 3 * MB);
    let lies: [fn(&mut Site); 3] = [|s| (s.ranges, s.lie_ranges) = (false, true), |s| s.wrong_range = true, |s| (s.etag, s.wrong_range) = (None, true)];
    for lie in lies {
        let mut site = Site::new(body.clone());
        lie(&mut site);
        let server = Server::new(site);
        let job = job(&folder, server.url("lie.bin"), 4);
        start(&job);
        assert_done(&job, &body);
    }
}

#[test]
fn an_error_never_harms_the_parts() {
    let _turn = turn();
    let folder = Folder::new();
    let body = bytes(15, 6 * MB);
    let server = Server::new(slow(body.clone()));
    let job = job(&folder, server.url("expired.bin?sig=1"), 4);
    part_then_pause(&job, MB as u64);
    let have = on_disk(&job).0;
    for status in [403, 410, 503] {
        server.change(|s| s.status = Some(status));
        start(&job);
        assert_eq!(ended(&job), Status::Error);
        assert_eq!(job.link_expired(), status != 503);
        assert_eq!((on_disk(&job).0, job.done.load(Ordering::Relaxed)), (have, have));
    }
    // Refresh: another file is refused, the same file on another address is accepted.
    let other = Server::new(Site::new(bytes(16, 6 * MB)));
    assert!(matches!(check_link(&job, &other.url("expired.bin"), &[]), Link::Other(_)));
    let shorter = Server::new(Site::new(body[..5 * MB].to_vec()));
    assert!(matches!(check_link(&job, &shorter.url("expired.bin"), &[]), Link::Other(_)));
    assert!(matches!(check_link(&job, &server.url("expired.bin?sig=2"), &[]), Link::Refused(_)));
    let mirror = Server::new(Site { etag: Some("\"mirror\"".into()), ..slow(body.clone()) });
    assert!(matches!(check_link(&job, &mirror.url("new?sig=2"), &[]), Link::Same));
    let mut job = job;
    job.url = mirror.url("new?sig=2");
    start(&job);
    assert_done(&job, &body);
    let log = mirror.log.lock().unwrap().join("\n");
    assert!(log.contains("if-range=\"mirror\"") && !log.lines().any(|l| l.starts_with("GET") && l.contains(" range=- ")), "{log}");
}

#[test]
fn never_replaces_a_file_of_somebody_else() {
    let _turn = turn();
    let folder = Folder::new();
    let body = bytes(17, 2 * MB);
    let server = Server::new(slow(body.clone()));
    let job = job(&folder, server.url("mine.bin"), 4);
    start(&job);
    fs::write(folder.0.join("mine.bin"), "important").unwrap();
    assert_eq!(ended(&job), Status::Error);
    assert_eq!(fs::read_to_string(folder.0.join("mine.bin")).unwrap(), "important");
    fs::remove_file(folder.0.join("mine.bin")).unwrap();
    start(&job);
    assert_done(&job, &body);
}

#[test]
fn removing_leaves_nothing_behind() {
    let _turn = turn();
    let folder = Folder::new();
    let server = Server::new(slow(bytes(18, 6 * MB)));
    let job = job(&folder, server.url("gone.bin"), 4);
    part_then_pause(&job, 100_000);
    discard(&job);
    assert!(folder.files().is_empty(), "{:?}", folder.files());
}

#[test]
fn limits() {
    let _turn = turn();
    let folder = Folder::new();
    let body = bytes(19, 2 * MB);
    let server = Server::new(slow(body.clone()));
    HOST_LIMIT.store(3, Ordering::Relaxed);
    let jobs = [job(&folder, server.url("h1.bin"), 8), job(&folder, server.url("h2.bin"), 8)];
    jobs.iter().for_each(start);
    jobs.iter().for_each(|j| assert_done(j, &body));
    HOST_LIMIT.store(0, Ordering::Relaxed);
    // Without the limit it would be 16. The server notices a closed connection a moment later.
    let most = server.most.load(Ordering::SeqCst);
    assert!((2..=5).contains(&most), "{most} connections at once");

    let server = Server::new(Site::new(body.clone()));
    let job = job(&folder, server.url("speed.bin"), 8);
    SPEED_LIMIT.store(1024 * 1024, Ordering::Relaxed);
    let begin = Instant::now();
    start(&job);
    let status = ended(&job);
    let took = begin.elapsed().as_secs_f64();
    SPEED_LIMIT.store(0, Ordering::Relaxed);
    assert_eq!(status, Status::Done);
    assert_done(&job, &body);
    assert!((1.6..4.0).contains(&took), "2 MB at 1 MB/s took {took:.1} s");
}

/// The limits and counters are shared by the whole app: these tests run one after another.
fn turn() -> std::sync::MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(|e| e.into_inner())
}

#[test]
fn names() {
    for (url, want) in [
        ("https://x.nl/100%€.pdf", "100%€.pdf"),
        ("https://x.nl/100%25.pdf", "100%.pdf"),
        ("https://x.nl/%E2%82%AC%20uro.pdf?x=/y", "€ uro.pdf"),
        ("https://x.nl/%", "%"),
        ("https://x.nl/a%4", "a%4"),
        ("https://x.nl/a%é1", "a%é1"),
        ("https://x.nl/%FF%FE.bin", "\u{fffd}\u{fffd}.bin"),
        ("https://x.nl/con.txt", "_con.txt"),
        ("https://x.nl/Aux", "_Aux"),
        ("https://x.nl/lpt9.tar.gz", "_lpt9.tar.gz"),
        ("https://x.nl/COM1%20.txt", "_COM1 .txt"),
        ("https://x.nl/com10.txt", "com10.txt"),
        ("https://x.nl/console.txt", "console.txt"),
        ("https://x.nl/a/..%2f..%2Fetc%2Fpasswd", "_.._etc_passwd"),
        ("https://x.nl/..%5C..%5Cx.exe", "_.._x.exe"),
        ("https://x.nl/%2e%2e", "download"),
        ("https://x.nl/a%00b%0a.txt", "a_b_.txt"),
        ("https://x.nl/", "download"),
        ("https://x.nl", "download"),
    ] {
        assert_eq!(filename_from_url(url), want, "{url}");
    }
    let long = format!("https://x.nl/{}.tar", "€".repeat(300));
    let name = filename_from_url(&long);
    assert!(name.len() <= 255 && name.len() > 250 && name.ends_with("€.tar"), "{name}");
    assert!(filename_from_url(&format!("https://x.nl/a.{}", "é".repeat(400))).len() <= 255);
    let folder = Folder::new();
    let second = [reserve(&folder.0, &name).unwrap(), reserve(&folder.0, &name).unwrap()][1].clone();
    assert!(second.len() <= 255 && second.ends_with(" (2).tar"), "{second}");
    assert_eq!([(); 3].map(|_| reserve(&folder.0, "a.b").unwrap()), ["a.b", "a (2).b", "a (3).b"]);
    let ids: std::collections::HashSet<String> = (0..1000).map(|_| new_uuid()).collect();
    assert!(ids.len() == 1000 && ids.iter().all(|id| id.len() == 36 && &id[14..15] == "4" && "89ab".contains(&id[19..20])));
}
