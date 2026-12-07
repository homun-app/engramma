// SPDX-License-Identifier: Apache-2.0

//! v0.7.1-a: `engramma serve` and `engramma app` — the real binary on the
//! loopback, under a fake `HOME`. What `serve` prints and leaves behind
//! (`serve.json`: private, true, gone after a clean stop), what a second
//! `serve` says, how `app` finds the server that runs and gets a fresh
//! way in through `POST /mint` (or starts one of its own), the one key
//! of the mint, and how a stop always ends. No network: every request
//! ends on this computer, and no proxy of the environment is consulted —
//! here or in the binary.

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

use serde_json::Value;

/// How long a child has to say its first line — or to end, when it is
/// meant to end. A server that died says why, and a command that hangs
/// is killed: a test fails, it never waits for good.
const DEADLINE: Duration = Duration::from_secs(30);
/// How long a signalled server has to end.
const STOP: Duration = Duration::from_secs(10);
/// How long the drain must be seen waiting — the file gone, the child
/// still up — before the second signal is sent.
const DRAIN: Duration = Duration::from_millis(500);
/// How long one request has, all the way: the client's defaults are all
/// "no limit", and a server that takes a request and never answers it
/// would hold the suite for good.
const ASK: Duration = Duration::from_secs(10);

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
}

/// The agent of every request — a fresh one each time, dropped with the
/// answer: no redirect followed, no status turned into an error, and no
/// proxy of the environment. The connection is closed with the answer
/// too, so no idle keep-alive is left for a server's shutdown to wait on,
/// and nothing waits longer than [`ASK`].
fn still() -> ureq::Agent {
    ureq::Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .proxy(None)
        .timeout_global(Some(ASK))
        .build()
        .new_agent()
}

fn get(url: &str) -> Answer {
    let agent = still();
    read(agent.get(url).header("Connection", "close").call().unwrap(/* t */))
}

fn post(url: &str, headers: &[(&str, &str)]) -> Answer {
    let agent = still();
    let mut request = agent.post(url).header("Connection", "close");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    read(request.send_empty().unwrap(/* t */))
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
