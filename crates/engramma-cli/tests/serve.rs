// SPDX-License-Identifier: Apache-2.0

//! v0.7.1-a: `engramma serve` and `engramma app` — the real binary on the
//! loopback, under a fake `HOME`. What `serve` prints and leaves behind
//! (`serve.json`: private, true, gone after a clean stop), what a second
//! `serve` says, how `app` finds the server that runs and gets a fresh
//! way in through `POST /mint` (or starts one of its own), the one key
//! of the mint, and how a stop always ends. No network: every request
//! ends on this computer, and no proxy of the environment is consulted —
//! here or in the binary.
//!
//! v0.7.1: the memory and its decisions over the API — the routes under
//! `/api/v1/cells/{cell}`, through the real server, on a cell the
//! fixtures filled through the bare one (the review page's tests' road).

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::ops::{Deref, DerefMut};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use engramma_core::cell::proposals::{
    DecisionAction, DecisionInput, DecisionsFilter, ProposalInput, ProposalMode, ProposeContext,
};
use engramma_core::format::{At, Lang, Note, NoteType, Validity};
use engramma_core::{Cell, Confidence, NotePatch, Status};
use serde_json::Value;
use ulid::Ulid;

/// How long a child has to say its first line — or to end, when it is
/// meant to end. A server that died says why, and a command that hangs
/// is killed: a test fails, it never waits for good.
const DEADLINE: Duration = Duration::from_secs(30);
/// How long a signalled server has to end.
const STOP: Duration = Duration::from_secs(10);
/// How long the drain must be seen waiting — the file gone, the child
/// still up — before the second signal is sent.
const DRAIN: Duration = Duration::from_millis(500);

/// The servers started so far: each leaves its stderr in a file of its own.
static SERVERS: AtomicUsize = AtomicUsize::new(0);

// ---------------------------------------------------------------------------
// the stage: a root of ours, a HOME of ours, children that end or serve
// ---------------------------------------------------------------------------

/// The stage of a test: a folder of ours with a fake `HOME` and a root
/// that `engramma init` prepared. Every child gets that `HOME`.
struct Stage {
    dir: tempfile::TempDir,
    home: PathBuf,
    root: PathBuf,
}

impl Stage {
    fn new() -> Self {
        let dir = common::test_dir();
        let (home, root) = (dir.path().join("home"), dir.path().join("root"));
        std::fs::create_dir_all(&home).unwrap(/* t */);
        std::fs::create_dir_all(&root).unwrap(/* t */);
        let stage = Self { dir, home, root };
        let init = stage.run(&["init"]);
        assert!(
            init.status.success(),
            "`init` ended with {:?}: {}",
            init.status,
            said(&init)
        );
        stage
    }

    /// The binary on this root, under this `HOME`, with these arguments.
    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_engramma"));
        command
            .arg("--root")
            .arg(&self.root)
            .env("HOME", &self.home)
            .args(args);
        command
    }

    /// A command that is meant to end: its output.
    fn run(&self, args: &[&str]) -> Output {
        finish(self.command(args), args)
    }

    /// `<root>/serve.json`.
    fn file(&self) -> PathBuf {
        self.root.join("serve.json")
    }
}

/// A child that dies with its guard. A plain `Child` does not kill on
/// drop: a test that panics while it reads a banner would leave a server
/// behind.
struct Running(Child);

impl Running {
    /// Start the command: no stdin, its stdout piped, its stderr as given.
    fn spawn(command: &mut Command, stderr: Stdio) -> Self {
        Self(
            command
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(stderr)
                .spawn()
                .unwrap(/* t */),
        )
    }
}

impl Deref for Running {
    type Target = Child;

    fn deref(&self) -> &Child {
        &self.0
    }
}

impl DerefMut for Running {
    fn deref_mut(&mut self) -> &mut Child {
        &mut self.0
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A command meant to end, and its output. Its pipes are read on threads
/// (a full pipe must never hold it back), and past [`DEADLINE`] it is
/// killed: a server that should have refused is a failure, not a hang.
fn finish(mut command: Command, what: &[&str]) -> Output {
    let mut child = Running::spawn(&mut command, Stdio::piped());
    let out = drain(child.stdout.take().unwrap(/* t */));
    let err = drain(child.stderr.take().unwrap(/* t */));
    let Some(status) = ended(&mut child, DEADLINE) else {
        let _ = child.kill();
        let _ = child.wait();
        panic!(
            "`{what:?}` did not end within {DEADLINE:?}: {}",
            String::from_utf8_lossy(&err.join().unwrap_or_default())
        );
    };
    Output {
        status,
        stdout: out.join().unwrap(/* t */),
        stderr: err.join().unwrap(/* t */),
    }
}

/// A pipe read to its end, on a thread of its own.
fn drain<R: Read + Send + 'static>(pipe: R) -> JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut pipe = pipe;
        let mut taken = Vec::new();
        let _ = pipe.read_to_end(&mut taken);
        taken
    })
}

/// How a child ended, waiting no longer than `limit`: `None` while it
/// still runs.
fn ended(child: &mut Child, limit: Duration) -> Option<ExitStatus> {
    let until = Instant::now() + limit;
    loop {
        if let Some(status) = child.try_wait().unwrap(/* t */) {
            return Some(status);
        }
        if Instant::now() >= until {
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// What a command said on stderr.
fn said(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// What a server said on stderr, from its file.
fn stderr_of(file: &Path) -> String {
    std::fs::read_to_string(file).unwrap_or_default()
}

/// What a second `serve` on a root says, whole: where the first is, and
/// the two ways out.
fn refusal(listen: &str, port: u16, pid: u32) -> String {
    let mut address = listen.to_string();
    if listen.contains(':') {
        // the IPv6 loopback, as a url writes it
        address = format!("[{address}]");
    }
    format!(
        "engramma: already serving this root at http://{address}:{port}/ (pid {pid}): \
         stop it first, or reuse it with `engramma app`\n"
    )
}

/// A child of the binary that serves. Its stdout lines arrive on a
/// channel — a reader thread sends them, so nobody blocks on a child that
/// died — and its stderr goes to a file the failures quote. Dropping it
/// kills the child: nothing is left running, however a test ends.
struct Server {
    child: Running,
    pid: u32,
    err: PathBuf,
    /// The first line it printed.
    banner: String,
    /// `http://127.0.0.1:<port>` or `http://[::1]:<port>`: where it answers.
    base: String,
    port: u16,
    token: String,
}

impl Server {
    /// Start `serve` (or `app`, by name) with these arguments after the
    /// subcommand, and take its banner.
    fn start(stage: &Stage, subcommand: &str, more: &[&str]) -> Self {
        let mut args = vec![subcommand];
        args.extend_from_slice(more);
        let nth = SERVERS.fetch_add(1, Ordering::Relaxed);
        let err = stage.dir.path().join(format!("{subcommand}-{nth}.stderr"));
        let said_to = std::fs::File::create(&err).unwrap(/* t */);
        let (tx, lines) = mpsc::channel();
        let mut command = stage.command(&args);
        // under its guard from the first moment: a failure while the
        // banner is read must not leave the server behind
        let mut child = Running::spawn(&mut command, Stdio::from(said_to));
        let stdout = child.stdout.take().unwrap(/* t */);
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let pid = child.id();
        let banner = first_line(&mut child, &lines, &err);
        let (base, port, token) = way_in(&banner);
        Self {
            child,
            pid,
            err,
            banner,
            base,
            port,
            token,
        }
    }

    /// The banner, as this build must print it: `<who>: http://<host>:
    /// <port>/enter?token=<64 hex>`, and the whole line is that.
    fn printed(&self, who: &str, host: &str) {
        assert_eq!(
            self.banner,
            format!(
                "{who}: http://{host}:{}/enter?token={}",
                self.port, self.token
            ),
            "the first line of stdout"
        );
        assert!(is_hex_256(&self.token), "{}", self.token);
    }

    fn stderr(&self) -> String {
        stderr_of(&self.err)
    }

    /// Make sure it serves: a stranger at the API gets the 401 of the
    /// fence and the gate.
    fn serving(&self) {
        let answered = get(&format!("{}/api/v1/capabilities", self.base));
        assert_eq!(
            answered.status, 401,
            "it must be serving: {} {}",
            answered.status, answered.body
        );
    }

    /// Send it a signal.
    fn signal(&self, signal: i32) {
        // SAFETY: the pid is a child of this process, alive a moment ago.
        assert_eq!(unsafe { libc::kill(self.pid as i32, signal) }, 0);
    }

    /// How it ended, waiting no longer than `limit`: `None` while it
    /// still runs.
    fn ended(&mut self, limit: Duration) -> Option<ExitStatus> {
        ended(&mut self.child, limit)
    }

    /// Make sure it serves, signal it, and wait for its clean end (at
    /// most [`STOP`]): how it ended.
    fn stop(mut self, signal: i32) -> ExitStatus {
        self.serving();
        self.signal(signal);
        self.ended(STOP).unwrap_or_else(|| {
            panic!(
                "the server did not end within {STOP:?} after signal {signal}: {}",
                self.stderr()
            )
        })
    }
}

/// The first line of a server's stdout, within [`DEADLINE`] — or the test
/// fails, with the child's stderr when it died first.
fn first_line(child: &mut Child, lines: &Receiver<String>, err: &Path) -> String {
    let until = Instant::now() + DEADLINE;
    loop {
        match lines.recv_timeout(Duration::from_millis(20)) {
            Ok(line) => return line,
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {}
        }
        if let Some(status) = child.try_wait().unwrap(/* t */) {
            panic!(
                "the server ended with {status} before a banner: {}",
                stderr_of(err)
            );
        }
        if Instant::now() >= until {
            panic!("no banner within {DEADLINE:?}: {}", stderr_of(err));
        }
    }
}

/// Where the banner says the way in is: the base (`http://…`, with the
/// port), the port, the token.
fn way_in(banner: &str) -> (String, u16, String) {
    fn unexpected(banner: &str) -> ! {
        panic!("unexpected banner: {banner}")
    }
    let url = banner
        .trim()
        .strip_prefix("serve: ")
        .or_else(|| banner.trim().strip_prefix("app: "))
        .unwrap_or_else(|| unexpected(banner));
    let (authority, rest) = url
        .strip_prefix("http://")
        .and_then(|after| after.split_once('/'))
        .unwrap_or_else(|| unexpected(banner));
    let port = authority
        .rsplit_once(':')
        .and_then(|(_, port)| port.parse::<u16>().ok())
        .unwrap_or_else(|| unexpected(banner));
    let token = rest
        .strip_prefix("enter?token=")
        .unwrap_or_else(|| unexpected(banner))
        .to_string();
    (format!("http://{authority}"), port, token)
}

// ---------------------------------------------------------------------------
// loopback HTTP: every answer read as it comes
// ---------------------------------------------------------------------------

/// What an answer says, read to its end.
struct Answer {
    status: u16,
    headers: ureq::http::HeaderMap,
    body: String,
}

impl Answer {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|value| value.to_str().ok())
    }

    /// The body as JSON.
    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|e| panic!("not JSON ({e}): {}", self.body))
    }

    /// The refusal the body carries — the one shape,
    /// `{"error":{"code":…,"message":…}}` and nothing else — with this
    /// status and this code, as JSON. Back comes the message.
    fn refusal(&self, status: u16, code: &str) -> String {
        assert_eq!(self.status, status, "{}", self.body);
        assert_eq!(
            self.header("content-type"),
            Some("application/json"),
            "{}",
            self.body
        );
        let value = self.json();
        let error = &value["error"];
        assert!(
            value
                .as_object()
                .is_some_and(|o| o.len() == 1 && o.contains_key("error"))
                && error.as_object().is_some_and(|o| o.len() == 2
                    && o.contains_key("code")
                    && o.contains_key("message")),
            "the one shape, {{error:{{code,message}}}}: {value}"
        );
        assert_eq!(error["code"], code, "{}", self.body);
        error["message"]
            .as_str()
            .unwrap(/* t */)
            .to_string()
    }
}

/// The agent of every request — a fresh one each time, dropped with the
/// answer: the suites' loopback agent (`common::loopback_agent`: no
/// redirect, no status turned into an error, no proxy of the
/// environment, and no answer waited for longer than 10 s). The
/// connection is closed with the answer too, so no idle keep-alive is
/// left for a server's shutdown to wait on.
fn still() -> ureq::Agent {
    common::loopback_agent()
}

fn get(url: &str) -> Answer {
    get_with(url, &[])
}

/// A GET with headers of its own (a cookie).
fn get_with(url: &str, headers: &[(&str, &str)]) -> Answer {
    let agent = still();
    let mut request = agent.get(url).header("Connection", "close");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    read(request.call().unwrap(/* t */))
}

fn post(url: &str, headers: &[(&str, &str)]) -> Answer {
    let agent = still();
    let mut request = agent.post(url).header("Connection", "close");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    read(request.send_empty().unwrap(/* t */))
}

/// A POST with a body of its own.
fn send(url: &str, headers: &[(&str, &str)], body: &str) -> Answer {
    let agent = still();
    let mut request = agent.post(url).header("Connection", "close");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    read(request.send(body.as_bytes()).unwrap(/* t */))
}

fn read(mut response: ureq::http::Response<ureq::Body>) -> Answer {
    let status = response.status().as_u16();
    let headers = std::mem::take(response.headers_mut());
    let body = response.body_mut().read_to_string().unwrap_or_default();
    Answer {
        status,
        headers,
        body,
    }
}

// ---------------------------------------------------------------------------
// what the root holds
// ---------------------------------------------------------------------------

/// `<root>/serve.json` as it is on disk: its permission bits, and its JSON.
fn discovery(root: &Path) -> (u32, Value) {
    let file = root.join("serve.json");
    let mode = std::fs::metadata(&file)
        .unwrap(/* t */)
        .permissions()
        .mode()
        & 0o777;
    let value = serde_json::from_slice(&std::fs::read(&file).unwrap(/* t */)).unwrap(/* t */);
    (mode, value)
}

/// The keys of a JSON object, sorted.
fn keys(value: &Value) -> Vec<&str> {
    let mut keys: Vec<&str> = value
        .as_object()
        .unwrap(/* t */)
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    keys
}

/// The file says all it has to say, and nothing more: the address, the
/// port, the process, when — and the secret.
const KEYS: [&str; 5] = ["listen", "mint_secret", "pid", "port", "started_at"];

fn is_hex_256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The pid of a process that is gone: a child of ours, started and
/// reaped — never a number made up, which `kill` could read as another
/// process, or as "every process".
fn no_such_process() -> u32 {
    let mut child = Command::new("sh").args(["-c", ":"]).spawn().unwrap(/* t */);
    let pid = child.id();
    child.wait().unwrap(/* t */);
    pid
}

/// A port nobody answers on: bound to 0, read, released.
fn closed_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap(/* t */);
    listener.local_addr().unwrap(/* t */).port()
}

// ---------------------------------------------------------------------------
// serve: the loopback, the file, the second one
// ---------------------------------------------------------------------------

#[test]
fn serve_refuses_a_non_loopback_address() {
    let stage = Stage::new();
    // the last one is a loopback address all the same — but not one the
    // server answers to (its Host is neither 127.0.0.1 nor [::1])
    for address in ["0.0.0.0", "::", "192.0.2.1", "127.0.0.2"] {
        let out = stage.run(&["serve", "--listen", address]);
        assert_eq!(
            out.status.code(),
            Some(2),
            "--listen {address}: {}",
            said(&out)
        );
        assert!(
            said(&out).contains("loopback"),
            "--listen {address}: {}",
            said(&out)
        );
        // it never spoke: nothing was bound
        assert!(
            out.stdout.is_empty(),
            "--listen {address}: nothing on stdout: {:?}",
            String::from_utf8_lossy(&out.stdout)
        );
        assert!(
            !stage.file().exists(),
            "--listen {address}: a file was written"
        );
    }
}

#[test]
fn serve_writes_a_private_discovery_file() {
    let stage = Stage::new();
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");

    let (mode, found) = discovery(&stage.root);
    assert_eq!(mode, 0o600, "private: the owner alone reads it");
    assert_eq!(keys(&found), KEYS);
    assert_eq!(found["listen"], "127.0.0.1");
    assert_eq!(found["port"].as_u64(), Some(u64::from(server.port)));
    assert_eq!(found["pid"].as_u64(), Some(u64::from(server.pid)));
    assert!(is_hex_256(found["mint_secret"].as_str().unwrap(/* t */)));
    // RFC 3339, in UTC
    let at = found["started_at"].as_str().unwrap(/* t */);
    let parsed = time::OffsetDateTime::parse(at, &time::format_description::well_known::Rfc3339)
        .unwrap_or_else(|e| panic!("`started_at` is not RFC 3339 ({e}): {at}"));
    assert_eq!(parsed.offset(), time::UtcOffset::UTC);

    // a clean stop: exit 0, and the file is gone
    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
    assert!(!stage.file().exists(), "the file goes with the server");
}

#[test]
fn serve_takes_the_port_and_the_address_it_is_given() {
    let stage = Stage::new();
    let port = closed_port();
    let server = Server::start(
        &stage,
        "serve",
        &["--port", &port.to_string(), "--listen", "127.0.0.1"],
    );
    server.printed("serve", "127.0.0.1");
    assert_eq!(server.port, port, "the port it was given");
    let (_, found) = discovery(&stage.root);
    assert_eq!(found["listen"], "127.0.0.1", "the address it was given");
    assert_eq!(found["port"], port);

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

#[test]
fn a_second_serve_points_to_the_first() {
    let stage = Stage::new();
    let first = Server::start(&stage, "serve", &[]);
    first.printed("serve", "127.0.0.1");

    let second = stage.run(&["serve"]);
    assert_eq!(second.status.code(), Some(1), "{}", said(&second));
    assert_eq!(said(&second), refusal("127.0.0.1", first.port, first.pid));
    assert!(second.stdout.is_empty(), "the second never spoke");

    // the file still names the first, and the first still serves
    let (_, found) = discovery(&stage.root);
    assert_eq!(found["pid"].as_u64(), Some(u64::from(first.pid)));
    assert_eq!(found["port"].as_u64(), Some(u64::from(first.port)));
    let answered = get(&format!("{}/api/v1/capabilities", first.base));
    assert_eq!(answered.status, 401, "{}", answered.body);

    // SIGTERM is a clean stop too
    assert_eq!(first.stop(libc::SIGTERM).code(), Some(0));
    assert!(!stage.file().exists());
}

#[test]
fn a_stale_discovery_file_does_not_block() {
    let stage = Stage::new();
    let stale = serde_json::json!({
        "listen": "127.0.0.1",
        "port": closed_port(),
        "pid": no_such_process(),
        "started_at": "2026-01-01T00:00:00Z",
        "mint_secret": "0".repeat(64),
    });
    std::fs::write(stage.file(), stale.to_string()).unwrap(/* t */);

    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    assert_ne!(
        Some(u64::from(server.port)),
        stale["port"].as_u64(),
        "another port: the stale one was closed"
    );
    let (mode, found) = discovery(&stage.root);
    assert_eq!(mode, 0o600, "rewritten: private like the first time");
    assert_eq!(found["pid"].as_u64(), Some(u64::from(server.pid)));
    assert_eq!(found["port"].as_u64(), Some(u64::from(server.port)));

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
    assert!(!stage.file().exists());
}

// ---------------------------------------------------------------------------
// a stop that stalls can always be ended
// ---------------------------------------------------------------------------

/// v0.7.1-a: the drain can wait for a request in flight, and a second
/// Ctrl-C ends it — with 130, and with nothing else. Where this machine
/// does not keep the stall (the server ends by itself while the request
/// is still open) the test says so on its stderr and returns: the
/// harness captures that stderr on a pass, so a green CI log will not
/// show the line — `-- --nocapture` will.
#[test]
fn a_second_ctrl_c_ends_a_stalled_stop() {
    let stage = Stage::new();
    let mut server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");

    // a request in flight that never completes: its head, without the
    // empty line that ends it
    let mut stalled = TcpStream::connect((Ipv4Addr::LOCALHOST, server.port)).unwrap(/* t */);
    stalled
        .write_all(
            format!(
                "GET /api/v1/capabilities HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n",
                server.port
            )
            .as_bytes(),
        )
        .unwrap(/* t */);
    // and the server has taken it in
    std::thread::sleep(Duration::from_millis(500));

    // the first signal: the file goes at once, before the drain
    server.signal(libc::SIGINT);
    let gone_by = Instant::now() + Duration::from_secs(5);
    while stage.file().exists() {
        assert!(
            Instant::now() < gone_by,
            "the file stayed after the first signal: {}",
            server.stderr()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    // the stall is what this test is about: where it does not hold, the
    // run says so and proves nothing
    let no_stall = |why: String| {
        eprintln!(
            "the stall did not hold on this machine ({why}): this run proves nothing about a second Ctrl-C"
        );
    };

    // then the drain, still waiting: half a second in which the child must
    // stay up. An exit inside it is a stall that did not hold — and the
    // only one there is
    if let Some(status) = server.ended(DRAIN) {
        no_stall(format!(
            "the server ended with {status}, {DRAIN:?} after the first signal, the request still open"
        ));
        return;
    }

    // still draining: the second signal is the only way out, and the only
    // outcome that passes is the one it must produce
    server.signal(libc::SIGINT);
    let status = server.ended(STOP).unwrap_or_else(|| {
        panic!(
            "a second Ctrl-C did not end the stalled stop within {STOP:?}: {}",
            server.stderr()
        )
    });
    assert_eq!(
        status.code(),
        Some(130),
        "128 + SIGINT, as a shell reports a Ctrl-C — and nothing else"
    );
    assert!(!stage.file().exists(), "nothing is left behind");
}

// ---------------------------------------------------------------------------
// app: one server, reused or started
// ---------------------------------------------------------------------------

#[test]
fn app_reuses_a_running_server() {
    let stage = Stage::new();
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");

    let out = stage.run(&["app", "--no-open"]);
    assert_eq!(out.status.code(), Some(0), "{}", said(&out));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let line = stdout.lines().next().unwrap_or_default().to_string();
    let (base, port, token) = way_in(&line);
    assert_eq!(
        line,
        format!("app: {base}/enter?token={token}"),
        "one line: {stdout}"
    );
    assert_eq!(
        base,
        format!("http://127.0.0.1:{}", server.port),
        "the same server"
    );
    assert_eq!(port, server.port);
    assert!(is_hex_256(&token));
    assert_ne!(token, server.token, "a token of its own, fresh");
    assert_eq!(
        stdout.lines().count(),
        1,
        "the way in, and nothing else: {stdout}"
    );
    assert_eq!(
        said(&out),
        format!(
            "this build has no app interface: the API is at http://127.0.0.1:{}/api/v1\n",
            server.port
        )
    );

    // the way in works once: the cookie, then the refusal
    let let_in = get(&line.strip_prefix("app: ").unwrap(/* t */));
    assert_eq!(let_in.status, 303, "{}", let_in.body);
    let set = let_in.header("set-cookie").unwrap_or_default();
    assert!(
        set.starts_with(&format!("engramma_app_{}=", server.port))
            && set.contains("; HttpOnly; SameSite=Strict; Path=/"),
        "{set}"
    );
    let again = get(&format!("{base}/enter?token={token}"));
    assert_eq!(again.status, 401, "{}", again.body);
    assert!(again.body.contains("engramma app"), "{}", again.body);

    // and the server is the one that was there
    let (_, found) = discovery(&stage.root);
    assert_eq!(found["pid"].as_u64(), Some(u64::from(server.pid)));
    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

#[test]
fn app_starts_a_server_when_none_is_alive() {
    let stage = Stage::new();
    assert!(!stage.file().exists(), "nobody is serving");

    let server = Server::start(&stage, "app", &["--no-open"]);
    server.printed("app", "127.0.0.1");
    let (mode, found) = discovery(&stage.root);
    assert_eq!(mode, 0o600);
    assert_eq!(found["pid"].as_u64(), Some(u64::from(server.pid)));
    assert_eq!(found["port"].as_u64(), Some(u64::from(server.port)));
    assert_eq!(
        server.stderr(),
        format!(
            "this build has no app interface: the API is at http://127.0.0.1:{}/api/v1\n",
            server.port
        )
    );

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
    assert!(!stage.file().exists());
}

// ---------------------------------------------------------------------------
// the mint
// ---------------------------------------------------------------------------

#[test]
fn mint_needs_the_secret() {
    let stage = Stage::new();
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let mint = format!("{}/mint", server.base);
    let one_shape = |answer: &Answer, status: u16, code: &str| {
        assert_eq!(answer.status, status, "{}", answer.body);
        let value: Value = serde_json::from_str(&answer.body)
            .unwrap_or_else(|e| panic!("not JSON ({e}): {}", answer.body));
        assert_eq!(value["error"]["code"], code, "{}", answer.body);
        assert!(
            value.as_object().is_some_and(|o| o.len() == 1)
                && value["error"]["message"]
                    .as_str()
                    .is_some_and(|m| !m.is_empty()),
            "the one shape, {{error:{{code,message}}}}: {value}"
        );
    };

    // without the bearer, and with a wrong one
    one_shape(&post(&mint, &[]), 401, "UNAUTHORIZED");
    one_shape(
        &post(
            &mint,
            &[("Authorization", &format!("Bearer {}", "0".repeat(64)))],
        ),
        401,
        "UNAUTHORIZED",
    );

    // with the secret of serve.json
    let secret = discovery(&stage.root)
        .1
        .get("mint_secret")
        .and_then(Value::as_str)
        .unwrap(/* t */)
        .to_string();
    let minted = post(&mint, &[("Authorization", &format!("Bearer {secret}"))]);
    assert_eq!(minted.status, 200, "{}", minted.body);
    assert_eq!(minted.header("cache-control"), Some("no-store"));
    let value: Value = serde_json::from_str(&minted.body).unwrap(/* t */);
    assert_eq!(value.as_object().map(|o| o.len()), Some(1), "{value}");
    let url = value["url"].as_str().unwrap(/* t */).to_string();
    let prefix = format!("{}/enter?token=", server.base);
    let minted_token = url.strip_prefix(&prefix).unwrap_or_else(|| panic!("{url}"));
    assert!(is_hex_256(minted_token), "{url}");

    // that way in works exactly once
    let let_in = get(&url);
    assert_eq!(let_in.status, 303, "{}", let_in.body);
    assert!(
        let_in
            .header("set-cookie")
            .is_some_and(|set| set.starts_with(&format!("engramma_app_{}=", server.port)))
    );
    let again = get(&url);
    assert_eq!(again.status, 401, "{}", again.body);
    assert!(again.body.contains("engramma app"), "{}", again.body);

    // and the banner's own way in is good once too
    let banner = format!("{}/enter?token={}", server.base, server.token);
    assert_eq!(get(&banner).status, 303);
    assert_eq!(get(&banner).status, 401);

    // asking is a POST: GET is not the way
    one_shape(&get(&mint), 405, "NOT_FOUND");

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

#[test]
fn a_proxy_of_the_environment_never_sees_the_mint() {
    // The bearer is the mint secret. A proxy the environment names is
    // never asked for a loopback address: the bearer goes straight to
    // the server, and nothing leaves this computer.
    let stage = Stage::new();
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");

    // a "proxy" that would take the connection, and say nothing
    let proxy = TcpListener::bind("127.0.0.1:0").unwrap(/* t */);
    proxy.set_nonblocking(true).unwrap(/* t */);
    let at = format!("http://{}", proxy.local_addr().unwrap(/* t */));
    let mut command = stage.command(&["app", "--no-open"]);
    for name in ["ALL_PROXY", "all_proxy", "HTTP_PROXY", "http_proxy"] {
        command.env(name, &at);
    }
    for name in ["NO_PROXY", "no_proxy"] {
        command.env_remove(name);
    }

    let mut child = Running::spawn(&mut command, Stdio::piped());
    let (out, err) = (
        drain(child.stdout.take().unwrap(/* t */)),
        drain(child.stderr.take().unwrap(/* t */)),
    );
    // the first thing to happen says it all: the proxy taking a
    // connection, or `app` ending
    let until = Instant::now() + DEADLINE;
    let status = loop {
        if proxy.accept().is_ok() {
            panic!("the proxy of the environment was asked for the mint");
        }
        if let Some(status) = child.try_wait().unwrap(/* t */) {
            break status;
        }
        if Instant::now() >= until {
            let _ = child.kill();
            let _ = child.wait();
            panic!(
                "`app` did not end within {DEADLINE:?}: {}",
                String::from_utf8_lossy(&err.join().unwrap_or_default())
            );
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let out = Output {
        status,
        stdout: out.join().unwrap(/* t */),
        stderr: err.join().unwrap(/* t */),
    };
    assert_eq!(out.status.code(), Some(0), "{}", said(&out));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout
            .lines()
            .next()
            .is_some_and(|line| line.starts_with(&format!(
                "app: http://127.0.0.1:{}/enter?token=",
                server.port
            ))),
        "the server that runs is reused: {stdout}"
    );
    assert!(
        proxy.accept().is_err(),
        "the proxy of the environment was asked for the mint"
    );

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

// ---------------------------------------------------------------------------
// the other loopback
// ---------------------------------------------------------------------------

#[test]
fn serve_listens_on_ipv6_loopback() {
    // this machine may not have the IPv6 loopback: said on stderr, never
    // a silent green
    if let Err(why) = std::net::TcpListener::bind((std::net::Ipv6Addr::LOCALHOST, 0)) {
        eprintln!("skipped: this machine does not bind [::1] ({why})");
        return;
    }
    let stage = Stage::new();
    let server = Server::start(&stage, "serve", &["--listen", "::1"]);
    server.printed("serve", "[::1]");
    assert_eq!(server.base, format!("http://[::1]:{}", server.port));
    let (_, found) = discovery(&stage.root);
    assert_eq!(found["listen"], "::1", "the address it bound");
    assert_eq!(found["port"].as_u64(), Some(u64::from(server.port)));

    // the entry works there, with the Host the client sends by itself
    let let_in = get(&format!("{}/enter?token={}", server.base, server.token));
    assert_eq!(let_in.status, 303, "{}", let_in.body);
    assert!(
        let_in
            .header("set-cookie")
            .is_some_and(|set| set.starts_with(&format!("engramma_app_{}=", server.port)))
    );

    // and `app` finds it: the mint is asked on [::1], the address of the file
    let out = stage.run(&["app", "--no-open"]);
    assert_eq!(out.status.code(), Some(0), "{}", said(&out));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.lines().next().is_some_and(
            |line| line.starts_with(&format!("app: http://[::1]:{}/enter?token=", server.port))
        ),
        "{stdout}"
    );
    assert_eq!(
        said(&out),
        format!(
            "this build has no app interface: the API is at http://[::1]:{}/api/v1\n",
            server.port
        )
    );

    // a second `serve` says where it is — there, on [::1]
    let second = stage.run(&["serve"]);
    assert_eq!(second.status.code(), Some(1), "{}", said(&second));
    assert_eq!(said(&second), refusal("::1", server.port, server.pid));

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
    assert!(!stage.file().exists());
}

// ---------------------------------------------------------------------------
// v0.7.1: the memory and its decisions — /api/v1/cells/{cell}
// ---------------------------------------------------------------------------

/// Where the routes of the memory live, on the cell the stage has.
const API: &str = "/api/v1/cells/default";

/// The actor the fixtures propose as. `common::link_claude` granted it
/// `propose` on `default`: the server opens the cell under the judge, and
/// a proposal of an actor that holds nothing would be held there.
const PROPOSER: &str = "mcp:claude";

/// A note of the fixtures: a fact, said by `source`, born now.
fn note(body: &str, tags: &[&str], source: &str) -> Note {
    let now = At(time::OffsetDateTime::now_utc());
    Note {
        id: engramma_core::id::new_ulid().unwrap(/* t */),
        note_type: NoteType::Fact,
        title: None,
        body: body.to_string(),
        tags: tags.iter().map(|tag| tag.to_string()).collect(),
        scope: None,
        lang: Some(Lang::En),
        source: source.to_string(),
        confidence: Confidence::Stated,
        status: Status::Active,
        valid_from: None,
        valid_to: None,
        supersedes: vec![],
        created_at: now,
        updated_at: now,
        extensions: vec![],
    }
}

/// A stage whose root lets the fixtures' proposer through the judge.
fn prepared() -> Stage {
    let stage = Stage::new();
    common::link_claude(&stage.root);
    stage
}

/// The cell of the stage, bare: the fixtures write through it, as the
/// review page's tests do — before the server opens the cell.
fn bare(stage: &Stage) -> Cell {
    Cell::open_unjudged(&stage.root.join("cells/default.sqlite")).unwrap(/* t */)
}

/// Queue a proposal, as an assistant does.
fn propose(cell: &Cell, note: Note, mode: ProposalMode) -> Ulid {
    cell.set_policy(serde_json::json!({ "write": "propose" }), "test")
        .unwrap(/* t */);
    cell.propose(
        &ProposalInput {
            note,
            mode,
            client: None,
            reason: None,
        },
        PROPOSER,
        &ProposeContext::default(),
    )
    .unwrap(/* t */)
    .id
    .unwrap(/* t */)
}

/// Every byte but the plain ones of a URL, as `%XX`.
fn percent(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' => char::from(byte).to_string(),
            other => format!("%{other:02X}"),
        })
        .collect()
}

/// The hit on a note, in the answer of a search.
fn hit<'a>(answer: &'a Value, id: &Ulid) -> &'a Value {
    answer["hits"]
        .as_array()
        .unwrap(/* t */)
        .iter()
        .find(|hit| hit["note"]["id"] == id.to_string())
        .unwrap_or_else(|| panic!("no hit on {id}: {answer}"))
}

/// The proposal of an id, in the answer of the listing.
fn proposal<'a>(answer: &'a Value, id: &Ulid) -> &'a Value {
    answer["proposals"]
        .as_array()
        .unwrap(/* t */)
        .iter()
        .find(|proposal| proposal["id"] == id.to_string())
        .unwrap_or_else(|| panic!("no proposal {id}: {answer}"))
}

/// The ids of the notes of a listing, in their order.
fn listed(answer: &Value) -> Vec<String> {
    answer["notes"]
        .as_array()
        .unwrap(/* t */)
        .iter()
        .map(|note| note["id"].as_str().unwrap(/* t */).to_string())
        .collect()
}

/// Someone who came in through the banner's token: the cookie of their
/// session, and the CSRF token every write of theirs repeats.
struct App {
    base: String,
    cookie: String,
    csrf: String,
}

impl App {
    /// Come in through the banner's token, then read the session.
    fn enter(server: &Server) -> Self {
        let let_in = get(&format!("{}/enter?token={}", server.base, server.token));
        assert_eq!(let_in.status, 303, "{}", let_in.body);
        let name = format!("engramma_app_{}=", server.port);
        let secret = let_in
            .header("set-cookie")
            .unwrap(/* t */)
            .strip_prefix(&name)
            .and_then(|rest| rest.split(';').next())
            .unwrap(/* t */)
            .to_string();
        let app = Self {
            base: server.base.clone(),
            cookie: format!("{name}{secret}"),
            csrf: String::new(),
        };
        let session = app.get("/api/v1/session");
        assert_eq!(session.status, 200, "{}", session.body);
        Self {
            csrf: session.json()["csrf"]
                .as_str()
                .unwrap(/* t */)
                .to_string(),
            ..app
        }
    }

    /// A read by this person.
    fn get(&self, path: &str) -> Answer {
        get_with(
            &format!("{}{path}", self.base),
            &[("Cookie", self.cookie.as_str())],
        )
    }

    /// A write by this person, with every guard a write needs.
    fn write(&self, path: &str, body: &str) -> Answer {
        send(
            &format!("{}{path}", self.base),
            &[
                ("Cookie", self.cookie.as_str()),
                ("Origin", self.base.as_str()),
                ("X-Engramma-CSRF", self.csrf.as_str()),
                ("Content-Type", "application/json"),
            ],
            body,
        )
    }
}

#[test]
fn accept_from_the_app_signs_user_at_app() {
    let stage = prepared();
    let id = propose(
        &bare(&stage),
        note("Claudio skis in the Dolomites.", &[], PROPOSER),
        ProposalMode::New,
    );
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);

    let taken = app.write(
        &format!("{API}/proposals/{id}/decision"),
        r#"{"decision":"accept","reason":"the person said so"}"#,
    );
    assert_eq!(taken.status, 200, "{}", taken.body);
    assert_eq!(taken.header("content-type"), Some("application/json"));
    let value = taken.json();
    assert_eq!(value["decision"], "accepted", "{value}");
    let op = Ulid::from_string(value["op"].as_str().unwrap(/* t */)).unwrap(/* t */);

    // the registry, through the API: the actor is the app's
    let listed = app.get(&format!("{API}/decisions")).json();
    let rows = listed["decisions"].as_array().unwrap(/* t */);
    assert_eq!(rows.len(), 1, "{listed}");
    assert_eq!(rows[0]["op_id"], op.to_string(), "{listed}");
    assert_eq!(rows[0]["proposal"], id.to_string(), "{listed}");
    assert_eq!(rows[0]["actor"], "user@app", "{listed}");
    assert_eq!(rows[0]["decision"], "accept", "{listed}");
    assert_eq!(rows[0]["state"], "active", "{listed}");
    assert_eq!(rows[0]["reason"], "the person said so", "{listed}");

    // and the cell itself says the same
    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
    let cell = bare(&stage);
    let rows = cell.decisions(&DecisionsFilter::default()).unwrap(/* t */);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].op_id, op);
    assert_eq!(rows[0].actor, "user@app");
    assert_eq!(cell.get(&id).unwrap(/* t */).status, Status::Active);
}

#[test]
fn edit_needs_text() {
    let stage = prepared();
    let cell = bare(&stage);
    let fixed = propose(
        &cell,
        note("Claudio skis in the Dolomites.", &[], PROPOSER),
        ProposalMode::New,
    );
    let kept = propose(
        &cell,
        note("Gaia rows on the lake.", &[], PROPOSER),
        ProposalMode::New,
    );
    let denied = propose(
        &cell,
        note("Claudio runs at dawn.", &[], PROPOSER),
        ProposalMode::New,
    );
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);
    let decision = |id: Ulid| format!("{API}/proposals/{id}/decision");

    // `edit` without a text is no decision: 400, and nothing moves
    for body in [
        r#"{"decision":"edit"}"#,
        r#"{"decision":"edit","text":"  "}"#,
        r#"{"decision":"edit","text":null}"#,
    ] {
        let message = app
            .write(&decision(fixed), body)
            .refusal(400, "BAD_REQUEST");
        assert!(message.contains("text"), "{message}");
    }
    // nor is a word that is not one of the three
    for body in [r#"{"decision":"maybe"}"#, r#"{}"#] {
        app.write(&decision(fixed), body)
            .refusal(400, "BAD_REQUEST");
    }
    let waiting = app.get(&format!("{API}/proposals")).json();
    assert_eq!(
        waiting["proposals"].as_array().unwrap(/* t */).len(),
        3,
        "{waiting}"
    );

    // with a text: accepted, and the note carries it
    let taken = app.write(
        &decision(fixed),
        r#"{"decision":"edit","text":"Claudio skis in the Alps."}"#,
    );
    assert_eq!(taken.status, 200, "{}", taken.body);
    assert_eq!(taken.json()["decision"], "accepted");
    // the same text is a plain accept
    let same = app.write(
        &decision(kept),
        r#"{"decision":"edit","text":"Gaia rows on the lake."}"#,
    );
    assert_eq!(same.status, 200, "{}", same.body);
    // and a rejection is one too
    let no = app.write(
        &decision(denied),
        r#"{"decision":"reject","reason":"not true"}"#,
    );
    assert_eq!(no.status, 200, "{}", no.body);
    assert_eq!(no.json()["decision"], "rejected");

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
    let cell = bare(&stage);
    assert_eq!(
        cell.get(&fixed).unwrap(/* t */).body,
        "Claudio skis in the Alps."
    );
    assert_eq!(
        cell.get(&kept).unwrap(/* t */).body,
        "Gaia rows on the lake."
    );
    assert_eq!(cell.get(&denied).unwrap(/* t */).status, Status::Deleted);
}

#[test]
fn hostile_text_stays_json() {
    let hostile = "</script><img src=x onerror=alert(1)>\"}\u{7}";
    let long = "Claudio skis in the Dolomites. ".repeat(40_000);
    let long = &long[..1_000_000];
    assert_eq!(long.len(), 1_000_000, "a note of 1 MB");
    let stage = prepared();
    let cell = bare(&stage);
    let armed = propose(&cell, note(hostile, &[], PROPOSER), ProposalMode::New);
    let heavy = propose(&cell, note(long, &[], PROPOSER), ProposalMode::New);
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);
    // no header of an answer carries the text, under any name
    let carries_no = |answer: &Answer, text: &str| {
        for (name, value) in &answer.headers {
            let value = value.to_str().unwrap_or_default();
            assert!(!value.contains(text), "{name}: a header carries the text");
        }
    };

    // the listing: JSON, whatever the text is, and the text is the text
    let listing = app.get(&format!("{API}/proposals"));
    assert_eq!(listing.status, 200, "{}", listing.body);
    assert_eq!(listing.header("content-type"), Some("application/json"));
    carries_no(&listing, hostile);
    let value = listing.json();
    assert_eq!(
        proposal(&value, &armed)["note"]["body"].as_str(),
        Some(hostile)
    );
    assert_eq!(
        proposal(&value, &heavy)["note"]["body"].as_str(),
        Some(long)
    );

    // accepted, then read back: by id, and from the search
    for id in [&armed, &heavy] {
        let taken = app.write(
            &format!("{API}/proposals/{id}/decision"),
            r#"{"decision":"accept"}"#,
        );
        assert_eq!(taken.status, 200, "{}", taken.body);
        carries_no(&taken, hostile);
    }
    let read = app.get(&format!("{API}/notes/{armed}"));
    assert_eq!(read.status, 200, "{}", read.body);
    assert_eq!(read.header("content-type"), Some("application/json"));
    carries_no(&read, hostile);
    assert_eq!(read.json()["note"]["body"].as_str(), Some(hostile));
    let heavy_read = app.get(&format!("{API}/notes/{heavy}"));
    assert_eq!(
        heavy_read.json()["note"]["body"].as_str().map(str::len),
        Some(1_000_000)
    );
    let found = app.get(&format!("{API}/search?q=onerror"));
    assert_eq!(found.status, 200, "{}", found.body);
    assert_eq!(found.header("content-type"), Some("application/json"));
    carries_no(&found, hostile);
    assert_eq!(
        hit(&found.json(), &armed)["note"]["body"].as_str(),
        Some(hostile)
    );

    // and in a place it was never meant for — the path — it reaches no
    // header either: the answer is a 404 in the one shape
    let stray = app.get(&format!("{API}/notes/{}", percent(hostile)));
    carries_no(&stray, hostile);
    carries_no(&stray, &percent(hostile));
    stray.refusal(404, "NOT_FOUND");

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

#[test]
fn deciding_twice_is_a_conflict() {
    let stage = prepared();
    let id = propose(
        &bare(&stage),
        note("Claudio skis in the Dolomites.", &[], PROPOSER),
        ProposalMode::New,
    );
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);
    let path = format!("{API}/proposals/{id}/decision");
    assert_eq!(app.write(&path, r#"{"decision":"accept"}"#).status, 200);

    // the second decision on the same proposal: a conflict, in the one
    // shape — never a 200
    for body in [r#"{"decision":"accept"}"#, r#"{"decision":"reject"}"#] {
        let message = app.write(&path, body).refusal(409, "CONFLICT");
        assert!(message.contains("revert"), "{message}");
    }
    // an id that is a ULID and no proposal is not there — like an id that
    // is not a ULID at all (`a_proposal_that_never_existed_is_not_there`)
    app.write(
        &format!("{API}/proposals/nope/decision"),
        r#"{"decision":"accept"}"#,
    )
    .refusal(404, "NOT_FOUND");

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

#[test]
fn a_proposal_that_never_existed_is_not_there() {
    let stage = prepared();
    let cell = bare(&stage);
    let never = Ulid::from_string("01AAAAAAAAAAAAAAAAAAAAAAAA").unwrap(/* t */);
    // a proposal of the queue, to tell the two apart
    let queued = propose(
        &cell,
        note("Claudio skis in the Dolomites.", &[], PROPOSER),
        ProposalMode::New,
    );
    let before = cell.ops().map(|ops| ops.len()).unwrap(/* t */);
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);
    let decision = |id: &Ulid| format!("{API}/proposals/{id}/decision");
    let not_there = serde_json::json!({
        "error": { "code": "NOT_FOUND", "message": "no such proposal" },
    });

    // a well-formed id that was never proposed: there is no such proposal
    // — whoever asks, however they decide
    for body in [r#"{"decision":"accept"}"#, r#"{"decision":"reject"}"#] {
        let answer = app.write(&decision(&never), body);
        assert_eq!(answer.status, 404, "{}", answer.body);
        assert_eq!(answer.header("content-type"), Some("application/json"));
        assert_eq!(answer.json(), not_there, "{}", answer.body);
    }
    // the queue's own proposal is there, and waiting
    let answer = app.get(&format!("{API}/proposals")).json();
    assert_eq!(proposal(&answer, &queued)["state"], "pending", "{answer}");

    // a proposal that IS there, no longer in the queue: the engine's word
    // stays the engine's
    let taken = app.write(&decision(&queued), r#"{"decision":"accept"}"#);
    assert_eq!(taken.status, 200, "{}", taken.body);
    app.write(&decision(&queued), r#"{"decision":"reject"}"#)
        .refusal(409, "CONFLICT");

    // and nothing was written on the id that never existed: the one
    // decision taken, and not an operation more
    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
    let cell = bare(&stage);
    assert_eq!(cell.ops().map(|ops| ops.len()).unwrap(/* t */), before + 1);
    assert!(matches!(
        cell.get(&never),
        Err(engramma_core::CellError::NoteNotFound(_))
    ));
    let rows = cell.decisions(&DecisionsFilter::default()).unwrap(/* t */);
    assert_eq!(rows.len(), 1, "the decision on the proposal that was there");
    assert_eq!(rows[0].proposal, queued);
}

#[test]
fn a_purged_decision_still_answers_purged_by_its_whole_id() {
    let stage = prepared();
    let cell = bare(&stage);
    let id = propose(
        &cell,
        note("Claudio skis in the Dolomites.", &[], PROPOSER),
        ProposalMode::New,
    );
    // accepted, then forgotten for good: the purge takes the content and
    // the registry's row with it
    let op = cell
        .decide(
            &id,
            &DecisionInput {
                action: DecisionAction::Accept { edited: None },
                reason: None,
                review: None,
            },
            "test",
        )
        .unwrap(/* t */);
    cell.purge(&id, "a test", "test").unwrap(/* t */);
    assert!(
        cell.decisions(&DecisionsFilter::default())
            .unwrap(/* t */)
            .is_empty(),
        "the registry forgot the decision with the note"
    );

    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);
    let body = r#"{"reason":"a change of mind"}"#;

    // by its whole id the engine judges it, and the engine remembers: the
    // decision is cancelled in the registry, and nothing comes back
    let answer = app.write(&format!("{API}/decisions/{op}/revert"), body);
    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!(
        answer.json(),
        serde_json::json!({ "outcome": "purged", "decision": op.to_string() }),
        "{}",
        answer.body
    );
    // by its last characters it cannot be found: the listing is the
    // registry's, and the registry forgot it
    let short = app.write(
        &format!("{API}/decisions/{}/revert", &op.to_string()[18..]),
        body,
    );
    assert_eq!(short.refusal(404, "NOT_FOUND"), "no such decision");

    // the audit stands, and nothing else moved: the one revert is in the
    // log, the note is still gone, the registry still forgot the decision
    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
    let cell = bare(&stage);
    let reverts: Vec<_> = cell
        .ops()
        .unwrap(/* t */)
        .into_iter()
        .filter(|operation| operation.kind.as_str() == "revert_decision")
        .collect();
    assert_eq!(reverts.len(), 1, "the one revert, by its whole id");
    assert_eq!(reverts[0].actor, "user@app");
    assert_eq!(
        reverts[0].body.as_ref().unwrap(/* t */)["purged"],
        true,
        "an audit op: nothing came back"
    );
    assert!(matches!(
        cell.get(&id),
        Err(engramma_core::CellError::NoteNotFound(_))
    ));
    assert!(
        cell.decisions(&DecisionsFilter::default())
            .unwrap(/* t */)
            .is_empty()
    );
}

#[test]
fn purged_note_answers_with_its_code() {
    let stage = prepared();
    let cell = bare(&stage);
    let mut gone = note("Claudio lived in Naples.", &[], "cli");
    cell.put_note(&gone, "test").unwrap(/* t */);
    gone.body = "Claudio lived in Salerno.".into();
    cell.put_note(&gone, "test").unwrap(/* t */);
    cell.purge(&gone.id, "a test", "test").unwrap(/* t */);

    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);

    // a write on an id the set forgot: the engine's own code travels
    let answer = app.write(
        &format!("{API}/notes/{}/restore", gone.id),
        r#"{"version":1}"#,
    );
    let message = answer.refusal(409, "NOTE_PURGED");
    assert!(message.contains(&gone.id.to_string()), "{message}");
    // and the note itself is not there any more
    app.get(&format!("{API}/notes/{}", gone.id))
        .refusal(404, "NOT_FOUND");

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

#[test]
fn review_error_reaches_the_api() {
    let stage = prepared();
    let cell = bare(&stage);
    // an automatic review with no reviewer to run it: the proposal waits, marked
    cell.set_policy(
        serde_json::json!({ "write": "auto", "reviewer": "bravo" }),
        "test",
    )
    .unwrap(/* t */);
    let failed = cell
        .propose(
            &ProposalInput {
                note: note("Claudio runs at dawn.", &[], PROPOSER),
                mode: ProposalMode::New,
                client: None,
                reason: None,
            },
            PROPOSER,
            &ProposeContext::default(),
        )
        .unwrap(/* t */)
        .id
        .unwrap(/* t */);
    assert!(
        cell.review_error(&failed).unwrap(/* t */).is_some(),
        "the engine kept the error of the review"
    );
    // and a plain one next to it
    let plain = propose(
        &cell,
        note("Gaia rows at dusk.", &[], PROPOSER),
        ProposalMode::New,
    );

    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);
    let value = app.get(&format!("{API}/proposals")).json();

    let failed = proposal(&value, &failed);
    assert_eq!(failed["auto_failed"], true, "{failed}");
    let error = failed["review_error"].as_str().unwrap_or_default();
    assert!(!error.is_empty(), "{failed}");
    let plain = proposal(&value, &plain);
    assert_eq!(plain["auto_failed"], false, "{plain}");
    assert_eq!(plain["review_error"], Value::Null, "{plain}");

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

#[test]
fn search_at_shows_the_past() {
    let stage = prepared();
    let cell = bare(&stage);
    let old = note("Claudio lives in Rome.", &[], "cli");
    cell.put_note(&old, "test").unwrap(/* t */);
    let mut new = note("Claudio lives in Milan.", &[], "cli");
    new.supersedes = vec![old.id];
    new.valid_from = Some(Validity::parse("2026-06-01").unwrap(/* t */));
    cell.supersede(&old.id, &new, None, "test").unwrap(/* t */);
    let before = "2026-01-01T00:00:00Z";

    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);

    // as the memory is: the correction is the truth, and the old note is
    // out of the present — the engine's present view hides a note whose
    // validity ended, whatever `include_superseded` says. The note itself
    // still reads, marked: a faded fact is read by id, and found again by
    // `at`; it is not an answer of the present (the gap the plan's
    // reviewer is told of)
    let now = app.get(&format!("{API}/search?q=Rome")).json();
    assert_eq!(now["query"], "Rome", "{now}");
    assert_eq!(now["at"], Value::Null, "{now}");
    assert!(
        now["hits"]
            .as_array()
            .unwrap(/* t */)
            .iter()
            .all(|hit| hit["note"]["id"] != old.id.to_string()),
        "a faded fact is not an answer of the present: {now}"
    );
    let faded = app.get(&format!("{API}/notes/{}", old.id)).json()["note"].clone();
    assert_eq!(faded["status"], "superseded", "{faded}");
    assert_eq!(faded["valid_to"], "2026-06-01", "{faded}");
    let today = app.get(&format!("{API}/search?q=Milan")).json();
    assert_eq!(hit(&today, &new.id)["note"]["status"], "active", "{today}");

    // as the memory was, before the correction: the old note was the
    // truth then, and the search of that time answers it
    let past = app.get(&format!("{API}/search?q=Rome&at={before}")).json();
    assert_eq!(past["at"], before, "{past}");
    let was = hit(&past, &old.id);
    assert_eq!(
        was["note"]["status"], "superseded",
        "the note as it stands, read in the light of that time: {past}"
    );
    // and the correction, born in June, is not of that time
    let june = app.get(&format!("{API}/search?q=Milan&at={before}")).json();
    assert!(
        june["hits"]
            .as_array()
            .unwrap(/* t */)
            .iter()
            .all(|hit| hit["note"]["id"] != new.id.to_string()),
        "the correction is not in the memory of that time: {june}"
    );
    // a date is no instant: RFC 3339, or nothing
    app.get(&format!("{API}/search?q=Rome&at=2026-01-01"))
        .refusal(400, "BAD_REQUEST");
    // and a text the engine cannot use is the client's fault, not the
    // server's: 400, with the engine's words
    let answer = app.get(&format!("{API}/search?q=%21%21%21"));
    let message = answer.refusal(400, "BAD_REQUEST");
    assert!(message.contains("query"), "the engine's words: {message}");

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

#[test]
fn neighbors_depth_is_capped() {
    let stage = Stage::new();
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);

    for query in ["depth=9", "depth=0", "depth=4", "depth=abc", "depth=-1"] {
        let answer = app.get(&format!("{API}/neighbors?entity=Claudio&{query}"));
        let message = answer.refusal(400, "BAD_REQUEST");
        assert!(message.starts_with("depth"), "{query}: {message}");
    }
    let answer = app.get(&format!("{API}/neighbors"));
    assert!(
        answer.refusal(400, "BAD_REQUEST").contains("entity"),
        "the entity is required"
    );

    // one to three answer, in the one shape of the route
    for (query, depth) in [("", 1), ("&depth=1", 1), ("&depth=3", 3)] {
        let answer = app.get(&format!("{API}/neighbors?entity=Claudio{query}"));
        assert_eq!(answer.status, 200, "{query}: {}", answer.body);
        let value = answer.json();
        assert_eq!(value["entity"], "Claudio", "{value}");
        assert_eq!(value["depth"], depth, "{value}");
        assert!(value["steps"].is_array(), "{value}");
        assert!(value.get("more").is_none(), "nothing was cut: {value}");
    }

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

#[test]
fn other_cells_are_not_found() {
    let stage = prepared();
    propose(
        &bare(&stage),
        note("Claudio skis in the Dolomites.", &[], PROPOSER),
        ProposalMode::New,
    );
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);

    // the server serves one cell: any other name is not there — on every
    // route, reads and writes alike
    assert_eq!(
        app.get("/api/v1/cells/ricette/proposals")
            .refusal(404, "NOT_FOUND"),
        "no such cell"
    );
    for path in [
        "/api/v1/cells/ricette/overview",
        "/api/v1/cells/ricette/islands",
        "/api/v1/cells/ricette/notes",
        "/api/v1/cells/ricette/search?q=x",
        "/api/v1/cells/ricette/tags",
    ] {
        assert_eq!(
            app.get(path).refusal(404, "NOT_FOUND"),
            "no such cell",
            "{path}"
        );
    }
    for (path, body) in [
        (
            "/api/v1/cells/ricette/proposals/01AAAAAAAAAAAAAAAAAAAAAAAA/decision",
            r#"{"decision":"accept"}"#,
        ),
        (
            "/api/v1/cells/ricette/decisions/revert",
            r#"{"dry_run":true}"#,
        ),
    ] {
        assert_eq!(
            app.write(path, body).refusal(404, "NOT_FOUND"),
            "no such cell",
            "{path}"
        );
    }
    // the cell the server serves is there all the same
    assert_eq!(app.get(&format!("{API}/proposals")).status, 200);
    // and a stranger is told nothing of any cell: not that one is missing
    let stranger = get(&format!("{}/api/v1/cells/ricette/proposals", server.base));
    stranger.refusal(401, "UNAUTHORIZED");

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

#[test]
fn overview_refuses_a_since_too_far_back() {
    let stage = prepared();
    let cell = bare(&stage);
    cell.put_note(&note("Claudio lives in Milan.", &[], "cli"), "test")
        .unwrap(/* t */);
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);

    let today = time::OffsetDateTime::now_utc().date();
    let day = |back: i64| (today - time::Duration::days(back)).to_string();
    // absent: thirty days
    let answer = app.get(&format!("{API}/overview"));
    assert_eq!(answer.status, 200, "{}", answer.body);
    let value = answer.json();
    assert_eq!(value["notes_total"], 1, "{value}");
    assert!(value["proposals_per_day"].as_array().unwrap(/* t */).len() >= 31);
    assert_eq!(
        value["proposals_per_day"].as_array().unwrap(/* t */).last()
            .unwrap(/* t */)["date"],
        today.to_string(),
        "{value}"
    );
    // a year back is the most the route takes: 366 days answer
    for since in [day(366), format!("{}T00:00:00Z", day(366))] {
        let answer = app.get(&format!("{API}/overview?since={since}"));
        assert_eq!(answer.status, 200, "{since}: {}", answer.body);
        let days = answer.json()["proposals_per_day"]
            .as_array()
            .unwrap(/* t */)
            .len();
        assert!(days >= 367, "{since}: {days} days");
    }
    // one day more, or a word: 400
    for since in [
        day(367),
        format!("{}T12:00:00Z", day(367)),
        "soon".to_string(),
    ] {
        let answer = app.get(&format!("{API}/overview?since={since}"));
        let message = answer.refusal(400, "BAD_REQUEST");
        assert!(message.starts_with("since"), "{since}: {message}");
    }

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

#[test]
fn islands_refuse_a_limit_out_of_range() {
    let stage = prepared();
    let cell = bare(&stage);
    cell.put_note(&note("Claudio lives in Milan.", &["places", "cities"], "cli"), "test")
        .unwrap(/* t */);
    cell.put_note(&note("Gaia lives in Turin.", &["places", "cities"], "cli"), "test")
        .unwrap(/* t */);
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);

    for query in ["", "?limit=30", "?limit=200"] {
        let answer = app.get(&format!("{API}/islands{query}"));
        assert_eq!(answer.status, 200, "{query}: {}", answer.body);
        let value = answer.json();
        assert_eq!(value.as_object().map(|o| o.len()), Some(3), "{value}");
        assert_eq!(
            value["by_tag"],
            serde_json::json!([{ "key": "cities", "count": 2 }, { "key": "places", "count": 2 }]),
            "{value}"
        );
        assert_eq!(
            value["bridges"],
            serde_json::json!([{ "a": "cities", "b": "places", "shared": 2 }]),
            "{value}"
        );
    }
    // zero lists no tag — the types stay
    let value = app.get(&format!("{API}/islands?limit=0")).json();
    assert_eq!(
        value["by_type"],
        serde_json::json!([{ "key": "fact", "count": 2 }])
    );
    assert_eq!(value["by_tag"], serde_json::json!([]), "{value}");
    assert_eq!(value["bridges"], serde_json::json!([]), "{value}");
    // out of the range, or not a number: 400
    for query in ["?limit=201", "?limit=-1", "?limit=abc"] {
        let answer = app.get(&format!("{API}/islands{query}"));
        let message = answer.refusal(400, "BAD_REQUEST");
        assert!(message.starts_with("limit"), "{query}: {message}");
    }

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

#[test]
fn the_memory_routes_answer() {
    let stage = prepared();
    let cell = bare(&stage);
    // two people, each declaring relations; a fact, corrected
    let mut claudio = note(
        "Skis in the Dolomites.\n\n## Relations\n- lives_in:: [[Milan]]\n- knows:: [[Gaia]]",
        &["people"],
        "cli",
    );
    claudio.note_type = NoteType::Person;
    claudio.title = Some("Claudio".into());
    let mut gaia = note(
        "Rows on the lake.\n\n## Relations\n- knows:: [[Claudio]]",
        &["people", "sport"],
        "cli",
    );
    gaia.note_type = NoteType::Person;
    gaia.title = Some("Gaia".into());
    let rome = note("Claudio lived in Rome until May.", &["places"], "cli");
    for n in [&claudio, &gaia, &rome] {
        cell.put_note(n, "test").unwrap(/* t */);
    }
    let mut milan = note(
        "[[Claudio]] lives in Milan now.",
        &["places", "cities"],
        "cli",
    );
    milan.supersedes = vec![rome.id];
    milan.valid_from = Some(Validity::parse("2026-06-01").unwrap(/* t */));
    cell.supersede(&rome.id, &milan, None, "test").unwrap(/* t */);
    // Gaia's text changed once: her story has two versions
    let was = gaia.body.clone();
    cell.patch_note(
        &gaia.id,
        &NotePatch {
            body: Some("Rows on the lake every day.\n\n## Relations\n- knows:: [[Claudio]]".into()),
            ..Default::default()
        },
        "test",
    )
    .unwrap(/* t */);
    // and three proposals: a new fact, a correction of Gaia, one whose
    // automatic review failed
    let book = propose(
        &cell,
        note("Gaia reads at night.", &["books"], PROPOSER),
        ProposalMode::New,
    );
    let born = propose(
        &cell,
        note("Gaia was born in Turin.", &[], PROPOSER),
        ProposalMode::Supersede(gaia.id),
    );
    cell.set_policy(
        serde_json::json!({ "write": "auto", "reviewer": "bravo" }),
        "test",
    )
    .unwrap(/* t */);
    let dawn = cell
        .propose(
            &ProposalInput {
                note: note("Claudio runs at dawn.", &[], PROPOSER),
                mode: ProposalMode::New,
                client: None,
                reason: None,
            },
            PROPOSER,
            &ProposeContext::default(),
        )
        .unwrap(/* t */)
        .id
        .unwrap(/* t */);

    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);
    let ids = |value: &Value| listed(value);

    // the home: the numbers of the living notes and of the queue
    let value = app.get(&format!("{API}/overview")).json();
    assert_eq!(
        value["notes_by_type"],
        serde_json::json!({ "fact": 2, "person": 2 }),
        "{value}"
    );
    assert_eq!(value["notes_total"], 4, "{value}");
    assert_eq!(value["notes_since"], 4, "{value}");
    assert_eq!(value["proposals_pending"], 3, "{value}");
    assert_eq!(
        value["proposals_by_actor"],
        serde_json::json!({ "mcp:claude": 3 }),
        "{value}"
    );
    let days = value["proposals_per_day"].as_array().unwrap(/* t */);
    assert_eq!(
        days.last().unwrap(/* t */)["date"],
        time::OffsetDateTime::now_utc().date().to_string()
    );
    assert!(value["proposals_per_day"][0]["date"].is_string());

    // the islands: the groups of the living notes, and what they share
    let value = app.get(&format!("{API}/islands")).json();
    assert_eq!(
        value["by_type"],
        serde_json::json!([{ "key": "fact", "count": 2 }, { "key": "person", "count": 2 }]),
        "{value}"
    );
    assert_eq!(
        value["by_tag"],
        serde_json::json!([
            { "key": "people", "count": 2 },
            { "key": "places", "count": 2 },
            { "key": "cities", "count": 1 },
            { "key": "sport", "count": 1 },
        ]),
        "{value}"
    );
    // a pair is listed once, `a` before `b` bytewise
    assert_eq!(
        value["bridges"],
        serde_json::json!([
            { "a": "cities", "b": "places", "shared": 1 },
            { "a": "people", "b": "sport", "shared": 1 },
        ]),
        "{value}"
    );

    // the queue: each proposal with the reason its review failed, and
    // the text of what a correction would replace
    let value = app.get(&format!("{API}/proposals")).json();
    let queue = value["proposals"].as_array().unwrap(/* t */);
    assert_eq!(queue.len(), 3, "{value}");
    let book_row = proposal(&value, &book);
    assert_eq!(book_row["mode"], "new", "{book_row}");
    assert_eq!(book_row["target"], Value::Null);
    assert_eq!(book_row["target_text"], Value::Null);
    assert_eq!(book_row["state"], "pending");
    assert_eq!(book_row["proposer"], PROPOSER);
    assert_eq!(book_row["review_error"], Value::Null);
    assert_eq!(book_row["note"]["tags"], serde_json::json!(["books"]));
    let born_row = proposal(&value, &born);
    assert_eq!(born_row["mode"], "supersede", "{born_row}");
    assert_eq!(born_row["target"], gaia.id.to_string());
    assert_eq!(
        born_row["target_text"].as_str().unwrap(/* t */),
        "Rows on the lake every day.\n\n## Relations\n- knows:: [[Claudio]]"
    );
    assert!(
        proposal(&value, &dawn)["review_error"]
            .as_str()
            .is_some_and(|e| !e.is_empty()),
        "{value}"
    );

    // the notes: pages of three, in the order of the ids — the cursor is
    // the last id of a page, and the next page starts after it. The list
    // is the home's: the four notes the overview counts, the proposals
    // no more than the tombstones (they are the queue's)
    let page = |query: &str| app.get(&format!("{API}/notes{query}")).json();
    let first = page("?limit=3");
    assert_eq!(
        ids(&first),
        [claudio.id, gaia.id, rome.id].map(|id| id.to_string())
    );
    assert_eq!(first["next_cursor"], rome.id.to_string(), "{first}");
    let last = page(&format!("?limit=3&cursor={}", rome.id));
    assert_eq!(ids(&last), [milan.id.to_string()], "{last}");
    assert_eq!(last["next_cursor"], Value::Null, "{last}");
    // the filters: a text, a tag, a type, who wrote it, when
    assert_eq!(ids(&page("?q=LAKE")), [gaia.id.to_string()]);
    assert_eq!(
        ids(&page("?tag=places")),
        [rome.id, milan.id].map(|id| id.to_string())
    );
    assert!(ids(&page("?type=note")).is_empty());
    // who wrote it: the person's notes are the list's; the assistant's
    // three wait in the queue, each with its own page by id
    assert_eq!(ids(&page("?actor=cli")).len(), 4);
    assert!(ids(&page("?actor=mcp:claude")).is_empty());
    assert_eq!(
        app.get(&format!("{API}/notes/{book}")).json()["note"]["status"],
        "quarantined"
    );
    let today = time::OffsetDateTime::now_utc().date();
    let yesterday = (today - time::Duration::days(1)).to_string();
    assert_eq!(ids(&page(&format!("?since={today}&limit=200"))).len(), 4);
    assert!(ids(&page(&format!("?until={yesterday}"))).is_empty());

    // a note: by its whole id, or by the characters the app shows; with
    // its story; the validity, the source and the confidence are its own
    let value = app.get(&format!("{API}/notes/{}", rome.id)).json();
    assert_eq!(value["note"]["status"], "superseded", "{value}");
    assert_eq!(value["note"]["valid_to"], "2026-06-01", "{value}");
    assert_eq!(value["note"]["source"], "cli");
    assert_eq!(value["note"]["confidence"], "stated");
    assert_eq!(
        value["history"].as_array().unwrap(/* t */).len(),
        1,
        "{value}"
    );
    let value = app
        .get(&format!("{API}/notes/{}", &gaia.id.to_string()[18..]))
        .json();
    assert_eq!(value["note"]["id"], gaia.id.to_string(), "{value}");
    assert_eq!(value["note"]["type"], "person");
    assert_eq!(value["note"]["title"], "Gaia");
    // the story: the versions before the one the note has now — what a
    // restore can bring back — the oldest first
    let history = value["history"].as_array().unwrap(/* t */);
    assert_eq!(history.len(), 1, "{value}");
    assert_eq!(history[0]["version"], 1);
    assert_eq!(history[0]["note"]["body"].as_str().unwrap(/* t */), was);
    assert!(
        history[0]["op_id"]
            .as_str()
            .is_some_and(|op| Ulid::from_string(op).is_ok())
    );
    // a note that is not there, or an id that is not one
    app.get(&format!("{API}/notes/01AAAAAAAAAAAAAAAAAAAAAAAA"))
        .refusal(404, "NOT_FOUND");
    app.get(&format!("{API}/notes/zz"))
        .refusal(404, "NOT_FOUND");

    // the search
    let value = app.get(&format!("{API}/search?q=Milan")).json();
    assert_eq!(value["query"], "Milan");
    assert_eq!(
        hit(&value, &milan.id)["note"]["status"],
        "active",
        "{value}"
    );
    assert_eq!(
        hit(&value, &claudio.id)["note"]["id"],
        claudio.id.to_string()
    );
    // a faded fact is out of the present; at that time it was the truth,
    // and `limit` holds
    let value = app.get(&format!("{API}/search?q=Rome")).json();
    assert_eq!(value["hits"], serde_json::json!([]), "{value}");
    let value = app
        .get(&format!(
            "{API}/search?q=Rome&at=2026-01-01T00:00:00Z&limit=1"
        ))
        .json();
    assert_eq!(value["hits"].as_array().unwrap(/* t */).len(), 1, "{value}");
    assert_eq!(
        hit(&value, &rome.id)["note"]["status"],
        "superseded",
        "{value}"
    );
    app.get(&format!("{API}/search"))
        .refusal(400, "BAD_REQUEST");

    // the graph, the timeline, the tags
    let value = app.get(&format!("{API}/neighbors?entity=Claudio")).json();
    assert_eq!(value["entity"], "Claudio");
    assert_eq!(value["depth"], 1);
    let steps = value["steps"].as_array().unwrap(/* t */);
    assert!(
        steps.iter().any(|step| step["entity"] == "Milan"
            && step["rel"] == "lives_in"
            && step["direction"] == "->"
            && step["depth"] == 1),
        "{value}"
    );
    assert!(
        steps
            .iter()
            .any(|step| step["entity"] == "Gaia" && step["rel"] == "knows")
    );
    let value = app
        .get(&format!("{API}/neighbors?entity=Claudio&depth=2"))
        .json();
    assert_eq!(value["depth"], 2);
    let value = app.get(&format!("{API}/timeline?entity=Claudio")).json();
    assert_eq!(value["entity"], "Claudio");
    let timeline = ids(&value);
    for id in [&claudio.id, &gaia.id] {
        assert!(timeline.contains(&id.to_string()), "{id}: {value}");
    }
    assert!(!timeline.contains(&rome.id.to_string()), "{value}");
    let value = app.get(&format!("{API}/tags")).json();
    let count = |name: &str| {
        value["tags"]
            .as_array()
            .unwrap(/* t */)
            .iter()
            .find(|tag| tag["name"] == name)
            .unwrap_or_else(|| panic!("no tag {name}: {value}"))["note_count"]
            .clone()
    };
    assert_eq!(count("people"), 2, "{value}");
    assert_eq!(count("places"), 2);
    assert_eq!(count("cities"), 1);
    let value = app.get(&format!("{API}/tags?prefix=pl")).json();
    assert_eq!(
        value["tags"],
        serde_json::json!([{ "name": "places", "parent": Value::Null, "note_count": 2 }]),
        "{value}"
    );

    // a restore: the first version of Gaia comes back
    let answer = app.write(
        &format!("{API}/notes/{}/restore", gaia.id),
        r#"{"version":1}"#,
    );
    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!(answer.json()["ok"], gaia.id.to_string());
    app.write(
        &format!("{API}/notes/{}/restore", gaia.id),
        r#"{"version":99}"#,
    )
    .refusal(404, "NOT_FOUND");

    // the registry: empty, then the decision the person takes
    let empty = app.get(&format!("{API}/decisions")).json();
    assert!(
        empty["decisions"].as_array().unwrap(/* t */).is_empty(),
        "{empty}"
    );
    let taken = app.write(
        &format!("{API}/proposals/{book}/decision"),
        r#"{"decision":"accept"}"#,
    );
    assert_eq!(taken.status, 200, "{}", taken.body);
    let op = Ulid::from_string(taken.json()["op"].as_str().unwrap(/* t */)).unwrap(/* t */);
    let value = app.get(&format!("{API}/decisions")).json();
    let rows = value["decisions"].as_array().unwrap(/* t */);
    assert_eq!(rows.len(), 1, "{value}");
    assert_eq!(rows[0]["op_id"], op.to_string());
    assert_eq!(rows[0]["actor"], "user@app");
    assert_eq!(rows[0]["state"], "active");
    assert_eq!(
        app.get(&format!("{API}/decisions?actor=reviewer:")).json()["decisions"],
        serde_json::json!([])
    );

    // a revert: by the last eight characters of the decision, as the app
    // shows them — and refused a second time
    let answer = app.write(
        &format!("{API}/decisions/{}/revert", &op.to_string()[18..]),
        r#"{"reason":"a change of mind"}"#,
    );
    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!(
        answer.json(),
        serde_json::json!({ "outcome": "reverted", "decision": op.to_string(), "proposal": book.to_string() })
    );
    app.write(
        &format!("{API}/decisions/{op}/revert"),
        r#"{"reason":"again"}"#,
    )
    .refusal(409, "CONFLICT");
    // a well-formed id that was never a decision is not there either —
    // the registry's listing says so, by the whole id as by the last
    // characters; and a decision that IS there, already reverted, keeps
    // the engine's word (the 409 above)
    assert_eq!(
        app.write(
            &format!("{API}/decisions/01AAAAAAAAAAAAAAAAAAAAAAAA/revert"),
            r#"{"reason":"x"}"#,
        )
        .refusal(404, "NOT_FOUND"),
        "no such decision"
    );
    assert_eq!(
        app.write(&format!("{API}/decisions/zzzz/revert"), r#"{"reason":"x"}"#)
            .refusal(404, "NOT_FOUND"),
        "no such decision"
    );
    let value = app.get(&format!("{API}/decisions")).json();
    assert_eq!(value["decisions"][0]["state"], "reverted", "{value}");
    assert_eq!(
        proposal(&app.get(&format!("{API}/proposals")).json(), &book)["state"],
        "reverted"
    );

    // the bulk: a preview is the preview — nothing moves
    app.write(&format!("{API}/decisions/revert"), r#"{"dry_run":true}"#)
        .refusal(400, "BAD_REQUEST");
    let answer = app.write(
        &format!("{API}/decisions/revert"),
        r#"{"dry_run":true,"by":"user@app"}"#,
    );
    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!(
        answer.json(),
        serde_json::json!({ "reverted": 0, "conflicts": [], "purged": 0, "dry_run": true })
    );
    // one more decision, then the preview sees it, and the real one undoes it
    assert_eq!(
        app.write(
            &format!("{API}/proposals/{dawn}/decision"),
            r#"{"decision":"reject"}"#
        )
        .status,
        200
    );
    let preview = app
        .write(
            &format!("{API}/decisions/revert"),
            r#"{"dry_run":true,"proposed_by":"mcp:"}"#,
        )
        .json();
    assert_eq!(preview["reverted"], 1, "{preview}");
    assert_eq!(preview["dry_run"], true);
    let done = app
        .write(
            &format!("{API}/decisions/revert"),
            r#"{"dry_run":false,"proposed_by":"mcp:"}"#,
        )
        .json();
    assert_eq!(
        done,
        serde_json::json!({ "reverted": 1, "conflicts": [], "purged": 0, "dry_run": false })
    );
    let value = app.get(&format!("{API}/decisions")).json();
    assert!(
        value["decisions"]
            .as_array()
            .unwrap(/* t */)
            .iter()
            .all(|row| row["state"] == "reverted"),
        "{value}"
    );

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
    // and the cell agrees with what the API said
    let cell = bare(&stage);
    assert_eq!(cell.get(&gaia.id).unwrap(/* t */).body, was);
    assert_eq!(cell.get(&book).unwrap(/* t */).status, Status::Quarantined);
}
