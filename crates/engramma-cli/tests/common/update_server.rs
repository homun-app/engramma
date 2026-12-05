// SPDX-License-Identifier: Apache-2.0

//! v0.7.0.1: the releases API of GitHub, on the loopback — the answer the
//! update check gets in a proof, and the installer it would run. No proof
//! ever reaches GitHub: the binary is told where to ask
//! (`ENGRAMMA_UPDATE_API_URL`, for the check; axoupdater's own
//! `ENGRAMMA_CLI_INSTALLER_GHE_BASE_URL`, for the updater), and both point
//! here.
//!
//! One thread takes the connections, one answers each — a connection that
//! is never answered (the network that hangs) does not hold the others.
//! Every request is on record: a proof counts them, and reads what was
//! asked and what was not (no token of anybody's).

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// A request the server got, as it came: the method, the path with its
/// query, the headers (names in lower case).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
}

impl Request {
    /// The value of a header (its name in lower case), when it is there.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
}

/// A release as the proofs write it; the server says it as GitHub does.
#[derive(Clone, Debug)]
pub struct Release {
    pub tag: String,
    pub prerelease: bool,
    /// The notes, as Markdown: the `sync-rules: <n>` line lives here.
    pub notes: String,
    /// The names of the assets; the address of each is this server's.
    pub assets: Vec<String>,
}

impl Release {
    /// A prerelease with the shell installer and no notes.
    pub fn new(tag: &str) -> Self {
        Self {
            tag: tag.to_string(),
            prerelease: true,
            notes: String::new(),
            assets: vec!["engramma-cli-installer.sh".to_string()],
        }
    }

    /// With these notes.
    pub fn with_notes(mut self, notes: &str) -> Self {
        self.notes = notes.to_string();
        self
    }

    /// As a stable release.
    pub fn stable(mut self) -> Self {
        self.prerelease = false;
        self
    }

    /// Without the installer.
    pub fn without_installer(mut self) -> Self {
        self.assets.clear();
        self
    }
}

/// What the server answers to the API.
#[derive(Clone, Debug)]
pub enum Mode {
    /// `200` with the list, newest first.
    List(Vec<Release>),
    /// A status, with a body.
    Status(u16, String),
    /// It takes the connection and never answers.
    Hang,
}

/// The releases of a version newer than the binary's — on its own channel.
pub fn newer_than(version: &str) -> String {
    let v = semver::Version::parse(version).expect(/* t */ "the version of the binary");
    if v.pre.is_empty() {
        format!("{}.{}.{}", v.major, v.minor, v.patch + 1)
    } else {
        let (name, n) = v
            .pre
            .as_str()
            .rsplit_once('.')
            .unwrap_or_else(|| (v.pre.as_str(), "0"));
        format!(
            "{}.{}.{}-{}.{}",
            v.major,
            v.minor,
            v.patch,
            name,
            n.parse::<u64>().unwrap_or(0) + 1
        )
    }
}

/// The tag of a version, as the releases are tagged.
pub fn tag_of(version: &str) -> String {
    format!("v{version}")
}

/// A port nothing listens on: bound, read, let go.
pub fn dead_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect(/* t */ "a port on the loopback");
    listener.local_addr().expect(/* t */ "the address").port()
}

struct Shared {
    stop: AtomicBool,
    /// The connections that asked for an answer that never came and then
    /// went away: the checks left behind that ended.
    gone: AtomicUsize,
    requests: Mutex<Vec<Request>>,
    mode: Mutex<Mode>,
    files: Mutex<BTreeMap<String, Vec<u8>>>,
}

/// The server: a port on the loopback, what it answers, what it got.
pub struct Server {
    pub port: u16,
    shared: Arc<Shared>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}

impl Server {
    /// A server on the loopback answering `mode`.
    pub fn start(mode: Mode) -> Self {
        let listener =
            TcpListener::bind("127.0.0.1:0").expect(/* t */ "a port on the loopback");
        listener
            .set_nonblocking(true)
            .expect(/* t */ "non-blocking");
        let port = listener.local_addr().expect(/* t */ "the address").port();
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            gone: AtomicUsize::new(0),
            requests: Mutex::new(Vec::new()),
            mode: Mutex::new(mode),
            files: Mutex::new(BTreeMap::new()),
        });
        let mine = Arc::clone(&shared);
        std::thread::spawn(move || {
            while !mine.stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let mine = Arc::clone(&mine);
                        std::thread::spawn(move || answer(stream, &mine));
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(5)),
                }
            }
        });
        Self { port, shared }
    }

    /// Answer `mode` from now on.
    pub fn set(&self, mode: Mode) {
        *self.shared.mode.lock().expect(/* t */ "the mode") = mode;
    }

    /// Serve a file: every `GET` of `path` (a query is ignored) is `200`
    /// with these bytes — the installer the updater downloads.
    pub fn serve(&self, path: &str, body: impl Into<Vec<u8>>) {
        self.shared
            .files
            .lock()
            .expect(/* t */ "the files")
            .insert(path.to_string(), body.into());
    }

    /// The base of the releases API, for `ENGRAMMA_UPDATE_API_URL` — the
    /// same shape axoupdater gives a GitHub Enterprise (`<base>/api/v3`).
    pub fn api(&self) -> String {
        format!("http://127.0.0.1:{}/api/v3", self.port)
    }

    /// The base of the server, for `ENGRAMMA_CLI_INSTALLER_GHE_BASE_URL`.
    pub fn base(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// Where the server serves an asset of a release.
    pub fn download(&self, tag: &str, name: &str) -> String {
        format!("http://127.0.0.1:{}/download/{tag}/{name}", self.port)
    }

    /// Every request the server got, in order.
    pub fn requests(&self) -> Vec<Request> {
        self.shared
            .requests
            .lock()
            .expect(/* t */ "the requests")
            .clone()
    }

    /// The requests to the API (the updater's download is not one).
    pub fn api_requests(&self) -> Vec<Request> {
        self.requests()
            .into_iter()
            .filter(|r| r.path.starts_with("/api/v3/"))
            .collect()
    }

    /// How many of the connections left hanging went away: a check that
    /// waited for an answer that never came, and ended.
    pub fn gone(&self) -> usize {
        self.shared.gone.load(Ordering::Relaxed)
    }
}

/// Read the head of a request, answer it, and let the connection go.
fn answer(mut stream: TcpStream, shared: &Shared) {
    stream.set_nonblocking(false).expect(/* t */ "blocking");
    stream.set_read_timeout(Some(Duration::from_secs(10))).ok();
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(clone) => clone,
        Err(_) => return,
    });
    let mut head = String::new();
    let mut lines = Vec::new();
    loop {
        head.clear();
        match reader.read_line(&mut head) {
            Ok(0) | Err(_) => return,
            Ok(_) => {
                let line = head.trim_end().to_string();
                if line.is_empty() {
                    break;
                }
                lines.push(line);
            }
        }
    }
    let mut lines = lines.into_iter();
    let Some(first) = lines.next() else {
        return;
    };
    let mut words = first.split(' ');
    let (method, path) = (
        words.next().unwrap_or_default(),
        words.next().unwrap_or_default(),
    );
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| {
            let (name, value) = l.split_once(':')?;
            Some((name.trim().to_ascii_lowercase(), value.trim().to_string()))
        })
        .collect();
    let request = Request {
        method: method.to_string(),
        path: path.to_string(),
        headers,
    };
    let (code, content_type, body, etag) = {
        shared
            .requests
            .lock()
            .expect(/* t */ "the requests")
            .push(request.clone());
        let plain = request
            .path
            .split('?')
            .next()
            .unwrap_or_default()
            .to_string();
        if let Some(bytes) = shared
            .files
            .lock()
            .expect(/* t */ "the files")
            .get(&plain)
            .cloned()
        {
            (200, "application/octet-stream", bytes, None)
        } else {
            let mode = shared.mode.lock().expect(/* t */ "the mode").clone();
            match mode {
                Mode::List(releases) => {
                    if let Some(tag) = tag_asked(&request.path) {
                        // what the updater asks: one release, by its tag
                        match releases.iter().find(|r| r.tag == tag) {
                            Some(release) => (
                                200,
                                "application/json",
                                serde_json::to_vec(&one_as_github(release, port_of(&stream)))
                                    .unwrap_or_default(),
                                None,
                            ),
                            None => (
                                404,
                                "application/json",
                                b"{\"message\": \"Not Found\"}".to_vec(),
                                None,
                            ),
                        }
                    } else {
                        let list = serde_json::to_vec(&list_as_github(&releases, port_of(&stream)))
                            .unwrap_or_default();
                        // as GitHub's: a tag of the content, so a list that
                        // changed is never answered «not modified»
                        let mut hasher = std::collections::hash_map::DefaultHasher::new();
                        std::hash::Hash::hash(&list, &mut hasher);
                        let etag = format!("W/\"list-{:x}\"", std::hash::Hasher::finish(&hasher));
                        if request.header("if-none-match") == Some(etag.as_str()) {
                            (304, "application/json", Vec::new(), Some(etag))
                        } else {
                            (200, "application/json", list, Some(etag))
                        }
                    }
                }
                Mode::Status(code, body) => (code, "application/json", body.into_bytes(), None),
                Mode::Hang => {
                    // never an answer. The connection stays until the one
                    // that asked lets it go — it ended — or the server goes.
                    stream.set_nonblocking(true).ok();
                    let until = std::time::Instant::now() + Duration::from_secs(60);
                    while !shared.stop.load(Ordering::Relaxed) && std::time::Instant::now() < until
                    {
                        let mut byte = [0_u8; 1];
                        match stream.read(&mut byte) {
                            Ok(0) => break,
                            Ok(_) => {}
                            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                            Err(_) => break,
                        }
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    shared.gone.fetch_add(1, Ordering::Relaxed);
                    return;
                }
            }
        }
    };
    let mut response = format!(
        "HTTP/1.1 {code} {}\r\nContent-Type: {content_type}\r\n",
        reason(code)
    );
    if let Some(etag) = etag {
        response.push_str(&format!("ETag: {etag}\r\n"));
    }
    response.push_str(&format!(
        "Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    ));
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.write_all(&body);
    let _ = stream.flush();
}

/// The port the server speaks on: read from the server's own side of the
/// connection (the answer carries the asset addresses).
fn port_of(stream: &TcpStream) -> u16 {
    stream.local_addr().map(|a| a.port()).unwrap_or_default()
}

/// The list as GitHub writes it.
fn list_as_github(releases: &[Release], port: u16) -> serde_json::Value {
    serde_json::json!(
        releases
            .iter()
            .map(|r| one_as_github(r, port))
            .collect::<Vec<_>>()
    )
}

/// One release as GitHub writes it — the list is many of these, and the
/// address of a tag (`/releases/tags/<tag>`, what axoupdater asks) is one.
fn one_as_github(r: &Release, port: u16) -> serde_json::Value {
    serde_json::json!({
        "tag_name": r.tag,
        "name": r.tag,
        "url": format!("http://127.0.0.1:{port}/api/v3/repos/homun-app/engramma/releases/0"),
        "body": r.notes,
        "draft": false,
        "prerelease": r.prerelease,
        "html_url": format!("https://github.com/homun-app/engramma/releases/tag/{}", r.tag),
        "assets": r.assets.iter().map(|a| serde_json::json!({
            "name": a,
            "url": format!("http://127.0.0.1:{port}/api/v3/assets/0"),
            "browser_download_url": format!("http://127.0.0.1:{port}/download/{}/{}", r.tag, a),
        })).collect::<Vec<_>>(),
    })
}

/// The path of a release by its tag, when the request asks for one.
fn tag_asked(path: &str) -> Option<&str> {
    const BY_TAG: &str = "/api/v3/repos/homun-app/engramma/releases/tags/";
    let plain = path.split('?').next()?;
    plain.strip_prefix(BY_TAG)
}

fn reason(code: u16) -> &'static str {
    match code {
        200 => "OK",
        304 => "Not Modified",
        403 => "Forbidden",
        404 => "Not Found",
        429 => "Too Many Requests",
        _ => "Something",
    }
}
