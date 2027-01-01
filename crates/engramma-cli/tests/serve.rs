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
//!
//! v0.7.1: the other sections of the app — grants, devices, assistants,
//! settings (the policy, the reviewers), models and updates — with the
//! fixtures made through the CLI on the stage's root. The updates speak
//! with the fake releases API of the loopback (`common/update_server.rs`);
//! the assistants are read under the fake `HOME` of the `connect` suite
//! (`common/connect_machine.rs`). No network: every request ends on this
//! computer.
//!
//! v0.7.1: the OpenAPI document — every route under `/api/v1` is in it
//! with the class it is for, each documented route is live on the router,
//! and the document itself is behind the session like the rest.

mod common;
#[path = "common/connect_machine.rs"]
mod machine;
#[path = "common/pty.rs"]
mod pty;
#[path = "common/update_server.rs"]
mod update_server;
// the table of the classes, from the file the binary compiles it from —
// a binary exports nothing, so this reads the same file by path; it
// depends on nothing but axum's `Method`, and it is written once
#[path = "../src/serve/openapi/classes.rs"]
mod classes;

use classes::{CLASSES, Class};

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
    service_dir: PathBuf,
}

impl Stage {
    fn new() -> Self {
        let dir = common::test_dir();
        let (home, root) = (dir.path().join("home"), dir.path().join("root"));
        std::fs::create_dir_all(&home).unwrap(/* t */);
        std::fs::create_dir_all(&root).unwrap(/* t */);
        let stage = Self::at(dir, home, root);
        let init = stage.run(&["init"]);
        assert!(
            init.status.success(),
            "`init` ended with {:?}: {}",
            init.status,
            said(&init)
        );
        stage
    }

    /// The same parts, under a `HOME` of the caller's (v0.7.1: the fake
    /// computer of the `connect` suite) — nothing is run.
    fn at(dir: tempfile::TempDir, home: PathBuf, root: PathBuf) -> Self {
        let service_dir = dir.path().join("service-dir");
        std::fs::create_dir_all(&service_dir).unwrap(/* t */);
        Self {
            dir,
            home,
            root,
            service_dir,
        }
    }

    /// The binary on this root, under this `HOME`, with these arguments —
    /// and no other computer beside it ([`on_an_empty_computer`]).
    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_engramma"));
        command
            .arg("--root")
            .arg(&self.root)
            .env("HOME", &self.home)
            .env("ENGRAMMA_SERVICE_DIR", &self.service_dir)
            .args(args);
        on_an_empty_computer(&mut command);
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

/// A command that sees no computer but the `HOME` it is given. Where a
/// client keeps its configuration can be moved out of `HOME` by the
/// environment — `Machine::from_env` reads `XDG_CONFIG_HOME` and
/// `COPILOT_HOME` before it — so a proof that holds that nobody is
/// connected takes those away, whoever runs the suite and whatever their
/// shell sets. The same three the `connect` suite's `Machine::cmd` does.
/// v0.7.1: `ENGRAMMA_MODEL_DIR` goes too — it moves the models' root,
/// and a walk that expects no broken folder must not find the runner's
/// (the one test that needs a folder of its own sets it back).
fn on_an_empty_computer(command: &mut Command) {
    command
        .env_remove("CI")
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("COPILOT_HOME")
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CODEX_HOME")
        .env_remove("ENGRAMMA_MODEL_DIR");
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

/// v0.7.1: what `app --no-open` says on stderr. A binary built WITHOUT
/// the interface says where the API is; one built with it (after
/// `npm run build` in `app/`) says nothing — the browser would open, and
/// `--no-open` keeps it closed. The truth is the one `app` itself
/// branches on.
fn app_said(base: &str) -> String {
    if common::carries_the_interface() {
        String::new()
    } else {
        format!("this build has no app interface: the API is at {base}/api/v1\n")
    }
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
        let mut command = stage.command(&args);
        Self::start_with(stage, subcommand, &mut command)
    }

    /// v0.7.1: the same, of a command of the caller's — one that carries
    /// an environment of its own (the fake releases API, a fake `PATH`).
    /// `subcommand` is still the name the banner begins with, and names
    /// the file of its stderr.
    fn start_with(stage: &Stage, subcommand: &str, command: &mut Command) -> Self {
        let nth = SERVERS.fetch_add(1, Ordering::Relaxed);
        let err = stage.dir.path().join(format!("{subcommand}-{nth}.stderr"));
        let said_to = std::fs::File::create(&err).unwrap(/* t */);
        let (tx, lines) = mpsc::channel();
        // under its guard from the first moment: a failure while the
        // banner is read must not leave the server behind
        let mut child = Running::spawn(command, Stdio::from(said_to));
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

    /// Its stderr once `done` holds, within [`DEADLINE`] — or what it said
    /// by then, for the failure to quote. A server still running may be
    /// mid-line: its banner on stdout does not wait for stderr, and one
    /// `eprintln!` can reach the file in more than one write.
    fn stderr_until(&self, done: impl Fn(&str) -> bool) -> String {
        let until = Instant::now() + DEADLINE;
        loop {
            let said = self.stderr();
            if done(&said) || Instant::now() >= until {
                return said;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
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
    sent("POST", url, headers, body)
}

/// v0.7.1: a PUT with a body of its own (the policy is written with it).
fn put(url: &str, headers: &[(&str, &str)], body: &str) -> Answer {
    sent("PUT", url, headers, body)
}

/// A request of the two methods that write, with a body.
fn sent(method: &str, url: &str, headers: &[(&str, &str)], body: &str) -> Answer {
    sent_bytes(method, url, headers, body.as_bytes())
}

fn sent_bytes(method: &str, url: &str, headers: &[(&str, &str)], body: &[u8]) -> Answer {
    let agent = still();
    let mut builder = ureq::http::Request::builder()
        .method(method)
        .uri(url)
        .header("Connection", "close");
    for (name, value) in headers {
        builder = builder.header(*name, *value);
    }
    let req = builder.body(body).unwrap(/* t */);
    read(agent.run(req).unwrap(/* t */))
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

/// v0.7.1: the keys of a JSON object, in the order they are written — the
/// order a typed row keeps, and a hand-written `json!` could lose.
fn keys_in_order(value: &Value) -> Vec<&str> {
    value
        .as_object()
        .unwrap_or_else(|| panic!("an object: {value}"))
        .keys()
        .map(String::as_str)
        .collect()
}

/// The file says all it has to say, and nothing more: the address, the
/// port, the process, when, the secret — and the version (since v0.7.5).
const KEYS: [&str; 6] = [
    "listen",
    "mint_secret",
    "pid",
    "port",
    "started_at",
    "version",
];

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
    assert_eq!(found["version"], env!("CARGO_PKG_VERSION"));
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

#[test]
fn serve_service_flag_is_hidden_and_never_logs_an_entry_url() {
    let stage = Stage::new();

    // --service is hidden from `serve --help`
    let help = stage.run(&["serve", "--help"]);
    assert!(help.status.success(), "{}", said(&help));
    let help_out = String::from_utf8_lossy(&help.stdout);
    assert!(
        !help_out.contains("--service"),
        "--service must be hidden from --help: {help_out}"
    );

    // Start `serve --service` and capture its stdout line and stderr file
    let err = stage.dir.path().join("serve-service.stderr");
    let err_file = std::fs::File::create(&err).unwrap(/* t */);
    let mut cmd = stage.command(&["serve", "--service"]);
    let mut child = Running::spawn(&mut cmd, Stdio::from(err_file));
    let stdout = child.stdout.take().unwrap(/* t */);
    let (tx, lines) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let line = first_line(&mut child, &lines, &err);
    let (_, found) = discovery(&stage.root);
    let port = found["port"].as_u64().unwrap(/* t */);
    assert_eq!(
        line,
        format!("serve: listening on http://127.0.0.1:{port} (service)"),
        "service banner"
    );
    assert!(
        !line.contains("/enter?token=") && !line.contains("token="),
        "no entry URL in service stdout: {line}"
    );
    assert_eq!(found["version"], env!("CARGO_PKG_VERSION"));

    // `engramma app --no-open` still reuses it via POST /mint
    let out = stage.run(&["app", "--no-open"]);
    assert_eq!(out.status.code(), Some(0), "{}", said(&out));
    let app_line = String::from_utf8_lossy(&out.stdout);
    assert!(
        app_line.starts_with(&format!("app: http://127.0.0.1:{port}/enter?token=")),
        "{app_line}"
    );

    // Clean stop on SIGTERM, and stderr never contains an entry URL either
    let pid = child.id();
    // SAFETY: pid is a live child of this test process.
    assert_eq!(unsafe { libc::kill(pid as i32, libc::SIGTERM) }, 0);
    let status = ended(&mut child, STOP).expect(/* t */ "service exited cleanly");
    assert_eq!(status.code(), Some(0));
    assert!(!stage.file().exists(), "serve.json removed on clean stop");
    let stderr = stderr_of(&err);
    assert!(
        !stderr.contains("/enter?token=") && !stderr.contains("token="),
        "no entry URL in service stderr: {stderr}"
    );
}

#[test]
fn serve_service_exits_zero_when_another_serve_holds_the_root() {
    let stage = Stage::new();
    let first = Server::start(&stage, "serve", &[]);
    first.printed("serve", "127.0.0.1");

    let second = stage.run(&["serve", "--service"]);
    assert_eq!(second.status.code(), Some(0), "{}", said(&second));
    assert_eq!(
        String::from_utf8_lossy(&second.stdout),
        format!(
            "serve: the root is held by pid {}; the service stays idle\n",
            first.pid
        )
    );
    assert!(second.stderr.is_empty(), "{}", said(&second));

    // The first server and its serve.json are untouched
    let (_, found) = discovery(&stage.root);
    assert_eq!(found["pid"].as_u64(), Some(u64::from(first.pid)));
    first.serving();

    assert_eq!(first.stop(libc::SIGTERM).code(), Some(0));
    assert!(!stage.file().exists());
}

#[test]
fn app_reuses_legacy_five_key_serve_json_without_version() {
    let stage = Stage::new();
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");

    // Rewrite serve.json without the `version` key (as v0.7.4 wrote it)
    let (_, mut found) = discovery(&stage.root);
    found.as_object_mut().unwrap(/* t */).remove("version");
    assert_eq!(found.as_object().unwrap(/* t */).len(), 5);
    std::fs::write(stage.file(), found.to_string()).unwrap(/* t */);

    let out = stage.run(&["app", "--no-open"]);
    assert_eq!(out.status.code(), Some(0), "{}", said(&out));
    let app_line = String::from_utf8_lossy(&out.stdout);
    assert!(
        app_line.starts_with(&format!(
            "app: http://127.0.0.1:{}/enter?token=",
            server.port
        )),
        "{app_line}"
    );

    assert_eq!(server.stop(libc::SIGTERM).code(), Some(0));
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
        app_said(&server.base),
        "what `app` says on stderr"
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
    let tail = app_said(&server.base);
    let said = server.stderr_until(|s| {
        s.contains("Serving in this terminal: closing it stops the app.") && s.ends_with(&tail)
    });
    let mut lines = said.lines();
    let first = lines.next().unwrap_or_default();
    assert!(
        first.starts_with("Serving in this terminal: closing it stops the app."),
        "foreground hint on stderr: {said}"
    );
    let rest: String = lines.map(|l| format!("{l}\n")).collect();
    assert_eq!(
        rest, tail,
        "what `app` says on stderr after foreground hint"
    );
    assert!(
        !stage.root.join("service.json").exists(),
        "non-interactive run must not write service.json"
    );

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
    assert!(!stage.file().exists());
}

fn host_blocks_offer() -> bool {
    // SAFETY: `geteuid` has no preconditions and cannot fail.
    let is_root = unsafe { libc::geteuid() == 0 };
    let in_container =
        Path::new("/.dockerenv").exists() || Path::new("/run/.containerenv").exists();
    is_root || in_container
}

fn wait_for_file(path: &Path, timeout: Duration) {
    let until = Instant::now() + timeout;
    while !path.exists() {
        assert!(
            Instant::now() < until,
            "file never appeared: {}",
            path.display()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn app_interactive_offer_no_declines_then_skips_and_yes_installs() {
    if host_blocks_offer() {
        eprintln!("skipped: running as root or inside a container where offer is disabled");
        return;
    }
    let stage = Stage::new();
    let pref = stage.root.join("service.json");

    // 1. First interactive run: answer no -> writes service.json, serves in terminal,
    //    stdout carries ONLY the entry URL.
    let mut cmd1 = stage.command(&["app", "--no-open"]);
    cmd1.env("TERM", "xterm").env("NO_COLOR", "1");
    let mut tty1 = pty::Pty::with_piped_stdout(&mut cmd1);
    tty1.wait_for("Keep Engramma running in the background?", DEADLINE);
    tty1.wait_for_a_key_read(DEADLINE);
    tty1.send(b"n\r");
    tty1.wait_for(
        "Serving in this terminal: closing it stops the app. Run engramma service install to keep it in the background.",
        DEADLINE,
    );
    wait_for_file(&stage.file(), DEADLINE);
    tty1.send(b"\x03");
    let ended1 = tty1.finish_both();
    assert_eq!(ended1.status.code(), Some(0), "{}", ended1.terminal);
    let out1 = ended1.said();
    assert_eq!(
        out1.lines().count(),
        1,
        "stdout must carry only the entry URL: {out1:?}"
    );
    assert!(
        out1.starts_with("app: http://127.0.0.1:") && out1.contains("/enter?token="),
        "{out1:?}"
    );
    assert!(pref.exists(), "declining writes service.json");
    let pref_json: Value =
        serde_json::from_str(&std::fs::read_to_string(&pref).unwrap(/* t */)).unwrap(/* t */);
    assert_eq!(pref_json["background"], "declined");

    // 2. Second interactive run: does NOT ask again, serves straight in terminal.
    let mut cmd2 = stage.command(&["app", "--no-open"]);
    cmd2.env("TERM", "xterm").env("NO_COLOR", "1");
    let mut tty2 = pty::Pty::with_piped_stdout(&mut cmd2);
    tty2.wait_for(
        "Serving in this terminal: closing it stops the app. Run engramma service install to keep it in the background.",
        DEADLINE,
    );
    wait_for_file(&stage.file(), DEADLINE);
    tty2.send(b"\x03");
    let ended2 = tty2.finish_both();
    assert_eq!(ended2.status.code(), Some(0), "{}", ended2.terminal);
    assert!(
        !ended2
            .terminal
            .contains("Keep Engramma running in the background?"),
        "declined choice must not prompt again: {}",
        ended2.terminal
    );
    let out2 = ended2.said();
    assert_eq!(out2.lines().count(), 1, "{out2:?}");
    assert!(out2.starts_with("app: http://127.0.0.1:"), "{out2:?}");

    // 3. Remove service.json and answer yes -> writes unit file in ENGRAMMA_SERVICE_DIR
    //    and returns to prompt without starting a foreground server.
    std::fs::remove_file(&pref).unwrap(/* t */);
    let mut cmd3 = stage.command(&["app", "--no-open"]);
    cmd3.env("TERM", "xterm").env("NO_COLOR", "1");
    let mut tty3 = pty::Pty::with_piped_stdout(&mut cmd3);
    tty3.wait_for("Keep Engramma running in the background?", DEADLINE);
    tty3.wait_for_a_key_read(DEADLINE);
    tty3.send(b"\r");
    let ended3 = tty3.finish_both();
    assert_eq!(ended3.status.code(), Some(0), "{}", ended3.terminal);
    let units: Vec<_> = std::fs::read_dir(&stage.service_dir)
        .unwrap(/* t */)
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        units.len(),
        1,
        "unit file created in ENGRAMMA_SERVICE_DIR: {units:?}"
    );
    assert!(!pref.exists(), "accepting leaves no service.json");
    assert!(
        !stage.file().exists(),
        "no foreground serve started with ENGRAMMA_SERVICE_DIR"
    );
}

#[test]
fn app_interactive_offer_esc_does_not_record_declined() {
    if host_blocks_offer() {
        eprintln!("skipped: running as root or inside a container where offer is disabled");
        return;
    }
    let stage = Stage::new();
    let pref = stage.root.join("service.json");

    let mut cmd = stage.command(&["app", "--no-open"]);
    cmd.env("TERM", "xterm").env("NO_COLOR", "1");
    let mut tty = pty::Pty::with_piped_stdout(&mut cmd);
    tty.wait_for("Keep Engramma running in the background?", DEADLINE);
    tty.wait_for_a_key_read(DEADLINE);
    tty.send(b"\x1b");
    tty.wait_for(
        "Serving in this terminal: closing it stops the app. Run engramma service install to keep it in the background.",
        DEADLINE,
    );
    wait_for_file(&stage.file(), DEADLINE);
    tty.send(b"\x03");
    let ended = tty.finish_both();
    assert_eq!(ended.status.code(), Some(0), "{}", ended.terminal);
    assert!(!pref.exists(), "Esc must not write service.json");
}

#[test]
fn app_json_and_ci_never_prompt_or_install_in_terminal() {
    let stage = Stage::new();
    let pref = stage.root.join("service.json");

    // 1. `--json` in a real PTY never prompts and installs nothing.
    let mut cmd1 = stage.command(&["app", "--no-open", "--json"]);
    cmd1.env("TERM", "xterm").env("NO_COLOR", "1");
    let mut tty1 = pty::Pty::with_piped_stdout(&mut cmd1);
    tty1.wait_for(
        "Serving in this terminal: closing it stops the app.",
        DEADLINE,
    );
    wait_for_file(&stage.file(), DEADLINE);
    tty1.send(b"\x03");
    let ended1 = tty1.finish_both();
    assert_eq!(ended1.status.code(), Some(0), "{}", ended1.terminal);
    assert!(
        !ended1
            .terminal
            .contains("Keep Engramma running in the background?"),
        "--json must never prompt: {}",
        ended1.terminal
    );
    assert!(!pref.exists());

    // 2. `CI=1` in a real PTY never prompts, prints the CI reason, installs nothing.
    let mut cmd2 = stage.command(&["app", "--no-open"]);
    cmd2.env("CI", "1")
        .env("TERM", "xterm")
        .env("NO_COLOR", "1");
    let mut tty2 = pty::Pty::with_piped_stdout(&mut cmd2);
    tty2.wait_for(
        "Serving in this terminal: closing it stops the app. — CI is set",
        DEADLINE,
    );
    wait_for_file(&stage.file(), DEADLINE);
    tty2.send(b"\x03");
    let ended2 = tty2.finish_both();
    assert_eq!(ended2.status.code(), Some(0), "{}", ended2.terminal);
    assert!(
        !ended2
            .terminal
            .contains("Keep Engramma running in the background?"),
        "CI must never prompt: {}",
        ended2.terminal
    );
    assert!(!pref.exists());
    assert_eq!(
        std::fs::read_dir(&stage.service_dir)
            .unwrap(/* t */)
            .count(),
        0,
        "CI must never install a unit"
    );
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
        app_said(&server.base),
        "what `app` says on stderr"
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

    /// What every write of this person repeats.
    fn guards(&self) -> [(&'static str, &str); 4] {
        [
            ("Cookie", self.cookie.as_str()),
            ("Origin", self.base.as_str()),
            ("X-Engramma-CSRF", self.csrf.as_str()),
            ("Content-Type", "application/json"),
        ]
    }

    /// A write by this person, with every guard a write needs.
    fn write(&self, path: &str, body: &str) -> Answer {
        send(&format!("{}{path}", self.base), &self.guards(), body)
    }

    /// v0.7.1: the same, as a PUT.
    fn put(&self, path: &str, body: &str) -> Answer {
        put(&format!("{}{path}", self.base), &self.guards(), body)
    }

    /// v0.7.7b: the same, as a PATCH.
    fn patch(&self, path: &str, body: &str) -> Answer {
        sent(
            "PATCH",
            &format!("{}{path}", self.base),
            &self.guards(),
            body,
        )
    }

    /// v0.7.7: DELETE with a JSON body and all write guards.
    fn delete(&self, path: &str, body: &str) -> Answer {
        sent(
            "DELETE",
            &format!("{}{path}", self.base),
            &self.guards(),
            body,
        )
    }

    /// v0.7.7: upload raw bytes (`application/octet-stream`) with filename header.
    fn upload_bytes(&self, path: &str, filename: &str, bytes: &[u8]) -> Answer {
        let headers = [
            ("Cookie", self.cookie.as_str()),
            ("Origin", self.base.as_str()),
            ("X-Engramma-CSRF", self.csrf.as_str()),
            ("Content-Type", "application/octet-stream"),
            ("X-Engramma-Filename", filename),
        ];
        sent_bytes("POST", &format!("{}{path}", self.base), &headers, bytes)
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
    // v0.7.1: the note decided is named — a note with no title by the first line of its text
    assert_eq!(
        rows[0]["title"], "Claudio skis in the Dolomites.",
        "{listed}"
    );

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
fn a_note_detail_names_the_note_that_replaced_it() {
    let stage = Stage::new();
    let cell = bare(&stage);
    let old = note("Claudio lives in Rome.", &[], "cli");
    cell.put_note(&old, "test").unwrap(/* t */);
    let mut new = note("Claudio lives in Milan.", &[], "cli");
    new.supersedes = vec![old.id];
    new.valid_from = Some(Validity::parse("2026-06-01").unwrap(/* t */));
    cell.supersede(&old.id, &new, None, "test").unwrap(/* t */);

    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);

    // the old note, read by id, names the one that corrected it: a whole
    // id, as the API writes ids — the search of the present does not
    // show it, the detail says where the fact went
    let faded = app.get(&format!("{API}/notes/{}", old.id));
    assert_eq!(faded.status, 200, "{}", faded.body);
    let faded = faded.json();
    assert_eq!(faded["note"]["id"], old.id.to_string(), "{faded}");
    assert_eq!(faded["note"]["status"], "superseded", "{faded}");
    assert_eq!(faded["superseded_by"], new.id.to_string(), "{faded}");
    // the correction, read in its turn: it names the notes it replaced
    // in `supersedes`, and nobody replaced IT — the key is THERE, `null`
    // (`.get`: a missing key would read as `null` all the same)
    let correction = app.get(&format!("{API}/notes/{}", new.id)).json();
    assert_eq!(
        correction["note"]["supersedes"],
        serde_json::json!([old.id.to_string()]),
        "{correction}"
    );
    assert_eq!(
        correction.get("superseded_by"),
        Some(&Value::Null),
        "the key is always there: null when nobody corrected the note ({correction})"
    );

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

#[test]
fn a_note_detail_names_nobody_while_the_replacement_is_in_quarantine() {
    let stage = Stage::new();
    let cell = bare(&stage);
    let old = note("Claudio lives in Rome.", &[], "cli");
    cell.put_note(&old, "test").unwrap(/* t */);
    let mut new = note("Claudio lives in Milan.", &[], "cli");
    new.supersedes = vec![old.id];
    new.valid_from = Some(Validity::parse("2026-06-01").unwrap(/* t */));
    cell.supersede(&old.id, &new, None, "test").unwrap(/* t */);
    // the correction is no living note now: it is in quarantine, where
    // the notes the app lists are not. A status is the person's act
    // alone (`gestisci`: no agent holds it), so the hand is the app's
    let app_hand = "user@app";
    cell.set_status(&new.id, Status::Quarantined, app_hand)
        .unwrap(/* t */);

    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);

    // the premise first, on the server's own read: the correction IS in
    // quarantine — among the notes the app lists are not — and still
    // declares the closing
    let held = app.get(&format!("{API}/notes/{}", new.id));
    assert_eq!(held.status, 200, "{}", held.body);
    let held = held.json();
    assert_eq!(held["note"]["status"], "quarantined", "{held}");
    assert_eq!(
        held["note"]["supersedes"],
        serde_json::json!([old.id.to_string()]),
        "{held}"
    );

    // the closing stands — the old note is read by id, superseded, its
    // validity closed. And a correction is named only while it is a
    // living note: the key is THERE, `null`, as when nobody corrected
    // the note
    let faded = app.get(&format!("{API}/notes/{}", old.id));
    assert_eq!(faded.status, 200, "{}", faded.body);
    let faded = faded.json();
    assert_eq!(faded["note"]["status"], "superseded", "{faded}");
    assert_eq!(faded["note"]["valid_to"], "2026-06-01", "{faded}");
    assert_eq!(
        faded.get("superseded_by"),
        Some(&Value::Null),
        "a correction in quarantine is not named ({faded})"
    );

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
fn capabilities_name_the_cell_served() {
    // a root with a second cell: the server that serves IT names it —
    // the cell of the routes, read off the server, not a word written
    // by hand
    let stage = Stage::new();
    let created = stage.run(&["cell", "create", "ricette"]);
    assert!(
        created.status.success(),
        "`cell create` ended with {:?}: {}",
        created.status,
        said(&created)
    );
    let server = Server::start(&stage, "serve", &["--cell", "ricette"]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);
    let value = app.get("/api/v1/capabilities").json();
    assert_eq!(value["cell"], "ricette", "{value}");
    // and it IS the cell served: the memory answers under that name, and
    // `default` is not this server's to speak of
    assert_eq!(
        app.get("/api/v1/cells/ricette/overview").status,
        200,
        "the cell `capabilities` names is the cell served"
    );
    assert_eq!(
        app.get("/api/v1/cells/default/overview")
            .refusal(404, "NOT_FOUND"),
        "no such cell"
    );
    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));

    // the same root, served as the default cell: the name follows
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);
    let value = app.get("/api/v1/capabilities").json();
    assert_eq!(value["cell"], "default", "{value}");
    assert_eq!(app.get(&format!("{API}/overview")).status, 200);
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
    // a well-formed id that was never a decision is not there either: by
    // its whole id the engine's own classifier says so (`revert_preview`),
    // by the last characters the registry's listing; and a decision that
    // IS there, already reverted, keeps the engine's word (the 409 above)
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

// ---------------------------------------------------------------------------
// v0.7.1: grants, devices, assistants, settings, updates — the other
// sections of the app, under /api/v1
// ---------------------------------------------------------------------------

/// Where the routes of the other sections live.
const ACCESS: &str = "/api/v1";

/// The milliseconds of now, as the engine reads a set.
fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// The acts of a root's registry, read bare.
fn acts(root: &Path) -> Vec<engramma_core::grants::Act> {
    engramma_core::GrantRegistry::open(root)
        .unwrap(/* t */)
        .acts()
        .unwrap(/* t */)
}

/// A command of the CLI that must end well, its stdout read as JSON.
fn cli_json(stage: &Stage, args: &[&str]) -> Value {
    let out = stage.run(args);
    assert!(out.status.success(), "`{args:?}`: {}", said(&out));
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("`{args:?}`: not JSON ({e})"))
}

/// A concession of the CLI's: the tool `claude`, linked by hand, holding
/// `read, propose` on `default`. Back comes its id.
fn concede_read_propose(stage: &Stage) -> String {
    cli_json(stage, &["grants", "tool", "add", "claude", "--json"]);
    cli_json(
        stage,
        &[
            "grants",
            "concede",
            "--tool",
            "claude",
            "--on",
            "default",
            "--actions",
            "read,propose",
            "--json",
        ],
    )["id"]
    .as_str()
    .unwrap(/* t */)
    .to_string()
}

/// A request of the tool `claude`, as its server asks: `actions` on
/// `default`. Back comes its id.
fn ask(stage: &Stage, actions: &str) -> String {
    cli_json(
        stage,
        &[
            "grants",
            "request",
            "--tool",
            "claude",
            "--on",
            "default",
            "--actions",
            actions,
            "--json",
        ],
    )["id"]
    .as_str()
    .unwrap(/* t */)
    .to_string()
}

/// The concession `id` of a listing of the grants, or the panic.
fn concession<'a>(listed: &'a Value, id: &str) -> &'a Value {
    listed["grants"]
        .as_array()
        .unwrap(/* t */)
        .iter()
        .find(|g| g["id"] == id)
        .unwrap_or_else(|| panic!("no concession {id}: {listed}"))
}

/// A grant act has no actor by design: the device signs it. A revocation
/// from the app is then the very act the CLI writes — one more in the
/// registry, a `revoca` for that concession, signed by THIS device — and
/// no tool's key is anywhere in it.
#[test]
fn revoke_from_the_app_is_signed_by_a_person() {
    let stage = Stage::new();
    let grant = concede_read_propose(&stage);
    let device = engramma_sync::device::DeviceKey::load_or_create(&stage.root)
        .unwrap(/* t */)
        .device_id();
    let before = acts(&stage.root).len();
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);

    let revoked = app.write(
        &format!("{ACCESS}/grants/{grant}/revoke"),
        r#"{"note":"not any more"}"#,
    );
    assert_eq!(revoked.status, 200, "{}", revoked.body);
    let value = revoked.json();
    assert_eq!(value["done"], "revoked", "{value}");
    assert_eq!(value["kind"], "revoca", "{value}");
    assert_eq!(value["cell"], "default", "{value}");
    assert_eq!(value["by"], device, "the device signs: {value}");
    let act = Ulid::from_string(value["id"].as_str().unwrap(/* t */)).unwrap(/* t */);

    // the registry, read bare: one more act — the revoca of that
    // concession, by this device and by nobody else
    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
    let registry = engramma_core::GrantRegistry::open(&stage.root).unwrap(/* t */);
    let acts = registry.acts().unwrap(/* t */);
    assert_eq!(
        acts.len(),
        before + 1,
        "the revocation, and not an act more"
    );
    let last = acts.last().unwrap(/* t */);
    assert_eq!(last.id, act.to_string());
    assert!(
        matches!(
            &last.body,
            engramma_core::grants::ActBody::Revoca { grant: Some(id), .. } if id == &grant
        ),
        "{:?}",
        last.body
    );
    assert_eq!(last.by, device);
    assert!(
        acts.iter().all(|act| act.by == device),
        "no act carries a tool's key"
    );
    registry.verify_chain().unwrap(/* t */);
    let set = registry.set().unwrap(/* t */);
    assert!(
        !set
            .grants
            .iter()
            .find(|g| g.id == grant)
            .unwrap(/* t */)
            .is_in_force_at(now_ms(), None),
        "the concession is no longer in force"
    );
}

/// A restriction never widens: from the app too, an action the concession
/// does not hold is refused before anything is written — 400, with the
/// registry's words, and not one act more.
#[test]
fn restrict_never_widens() {
    let stage = Stage::new();
    let grant = concede_read_propose(&stage);
    let before = acts(&stage.root).len();
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);
    let restrict = format!("{ACCESS}/grants/{grant}/restrict");

    let refused = app.write(&restrict, r#"{"actions":["write"]}"#);
    let message = refused.refusal(400, "BAD_REQUEST");
    assert!(
        message.contains("never widens"),
        "the registry's words: {message}"
    );
    // a word that names no action, and an expiry that is not one: the
    // CLI's words
    for body in [
        r#"{"actions":["fly"]}"#,
        r#"{"until":"soon"}"#,
        r#"{"actions":["manage"]}"#,
    ] {
        let message = app.write(&restrict, body).refusal(400, "BAD_REQUEST");
        assert!(!message.is_empty(), "{body}");
    }
    assert_eq!(
        acts(&stage.root).len(),
        before,
        "nothing was written on a refusal"
    );

    // what it holds, it keeps: the concession goes on with `read` alone
    let answer = app.write(&restrict, r#"{"actions":["read"]}"#);
    assert_eq!(answer.status, 200, "{}", answer.body);
    let value = answer.json();
    assert_eq!(value["done"], "restricted", "{value}");
    // the wire: the subject of the act is a STRING — `tool:<id>` for the
    // tool this concession is for — as the document says of it
    assert!(
        value["subject"]
            .as_str()
            .is_some_and(|s| s.starts_with("tool:")),
        "{value}"
    );
    assert_eq!(value["actions"], serde_json::json!(["read"]), "{value}");
    let listed = app.get(&format!("{ACCESS}/grants")).json();
    let mine = concession(&listed, &grant);
    assert_eq!(mine["actions"], serde_json::json!(["read"]), "{mine}");

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
    let acts = acts(&stage.root);
    assert_eq!(
        acts.len(),
        before + 1,
        "the one restriction that was allowed"
    );
    assert!(matches!(
        acts.last().unwrap(/* t */).body,
        engramma_core::grants::ActBody::Restringi { .. }
    ));
}

/// The policy written from the app: each field on top of the document,
/// signed `user@app`, with the CLI's own warning when `write: auto` names
/// a reviewer `reviewers.yaml` has not.
#[test]
fn policy_from_the_app_and_the_missing_reviewer_warning() {
    let stage = Stage::new();
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);
    let policy = format!("{API}/policy");

    // a PUT is a write like the others: without its guards it is refused
    let unguarded = put(
        &format!("{}{policy}", server.base),
        &[("Cookie", app.cookie.as_str())],
        r#"{"write":"propose"}"#,
    );
    assert_eq!(
        unguarded.refusal(403, "FORBIDDEN"),
        "Missing or foreign Origin"
    );

    // before: the defaults, and no document set
    let shown = app.get(&policy).json();
    assert_eq!(shown["cell"], "default", "{shown}");
    assert_eq!(shown["set"], false, "{shown}");
    assert_eq!(shown["policy"]["write"], "off", "{shown}");
    assert_eq!(
        shown["policy"],
        serde_json::json!({
            "write": "off", "reviewer": null, "min_confidence": 0.8, "kinds": [],
            "allow_supersede": "none", "max_auto_per_hour": 20,
        }),
        "{shown}"
    );

    // written: the document, and the warning of the reviewer that is not there
    let written = app.put(&policy, r#"{"write":"auto","reviewer":"bravo"}"#);
    assert_eq!(written.status, 200, "{}", written.body);
    assert_eq!(
        keys(&written.json()),
        ["policy", "warnings"],
        "{}",
        written.body
    );
    let value = written.json();
    assert_eq!(
        value["policy"],
        serde_json::json!({ "write": "auto", "reviewer": "bravo" }),
        "{value}"
    );
    let warnings = value["warnings"].as_array().unwrap(/* t */);
    assert_eq!(warnings.len(), 1, "{value}");
    let warning = warnings[0].as_str().unwrap(/* t */);
    assert!(
        warning.contains("`bravo`") && warning.contains("reviewers.yaml"),
        "the CLI's own sentence: {warning}"
    );

    // and read back: the same
    let shown = app.get(&policy).json();
    assert_eq!(shown["set"], true, "{shown}");
    assert_eq!(shown["policy"]["write"], "auto", "{shown}");
    assert_eq!(shown["policy"]["reviewer"], "bravo", "{shown}");

    // each field on top of the rest: `null` takes one away
    let value = app
        .put(&policy, r#"{"reviewer":null,"write":"propose"}"#)
        .json();
    assert_eq!(
        value["policy"],
        serde_json::json!({ "write": "propose" }),
        "{value}"
    );
    assert_eq!(value["warnings"], serde_json::json!([]), "{value}");

    // what the engine cannot read: its words, 400, and nothing moves
    for body in [
        r#"{"write":"maybe"}"#,
        r#"{"min_confidence":2}"#,
        r#"{"kinds":"fact"}"#,
        r#"{"max_auto_per_hour":-1}"#,
    ] {
        let message = app.put(&policy, body).refusal(400, "BAD_REQUEST");
        assert!(message.contains("policy"), "{body}: {message}");
    }
    // an unknown field, and a body with nothing in it
    let message = app
        .put(&policy, r#"{"min_confidnce":1}"#)
        .refusal(400, "BAD_REQUEST");
    assert!(
        message.contains("min_confidnce") && message.contains("not a policy field"),
        "{message}"
    );
    app.put(&policy, "{}").refusal(400, "BAD_REQUEST");
    // `write: auto` with its reviewer taken away
    let message = app
        .put(&policy, r#"{"write":"auto"}"#)
        .refusal(400, "BAD_REQUEST");
    assert!(message.contains("reviewer"), "{message}");
    assert_eq!(app.get(&policy).json()["policy"]["write"], "propose");

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
    // the cell says who wrote: the person, in the app
    let cell = bare(&stage);
    let written: Vec<_> = cell
        .ops()
        .unwrap(/* t */)
        .into_iter()
        .filter(|op| op.kind.as_str() == "set_policy")
        .collect();
    assert_eq!(written.len(), 2, "the two writes that went through");
    assert!(
        written.iter().all(|op| op.actor == "user@app"),
        "{written:?}"
    );
}

/// v0.7.1: the body of `PUT …/policy` is typed in the document, and the
/// route still reads it by hand — so an unknown field and an empty body
/// are 400, with the CLI's own words (a typed extractor would answer
/// axum's), and nothing moves.
#[test]
fn policy_put_refuses_as_before() {
    let stage = Stage::new();
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);
    let policy = format!("{API}/policy");
    let unknown = "`min_confidnce` is not a policy field (write, reviewer, min_confidence, kinds, \
                   allow_supersede, max_auto_per_hour)";
    let nothing = "the policy takes at least one field (write, reviewer, min_confidence, kinds, \
                  allow_supersede, max_auto_per_hour)";

    // an unknown field — and an unknown field to take away
    for (body, field) in [
        (r#"{"min_confidnce":1}"#, "min_confidnce"),
        (r#"{"nope":null}"#, "nope"),
    ] {
        assert_eq!(
            app.put(&policy, body).refusal(400, "BAD_REQUEST"),
            format!(
                "`{field}` is not a policy field (write, reviewer, min_confidence, kinds, \
                     allow_supersede, max_auto_per_hour)"
            ),
            "{body}"
        );
    }
    // an empty body
    assert_eq!(app.put(&policy, "{}").refusal(400, "BAD_REQUEST"), nothing);
    // nothing moved: no document was ever written
    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
    assert!(bare(&stage).policy().unwrap(/* t */).is_none());

    // and the CLI says the same words of the same mistake
    let out = stage.run(&["policy", "set", "min_confidnce=1"]);
    assert!(
        !out.status.success(),
        "the CLI refuses it too: {}",
        said(&out)
    );
    assert!(
        said(&out).contains(unknown),
        "the CLI's own words: {}",
        said(&out)
    );
}

/// The app lists the reviewers — their names and their kind — and nothing
/// else of the file: never the name of the variable that holds a key.
#[test]
fn reviewers_never_show_the_key_variable() {
    let stage = Stage::new();
    std::fs::write(
        stage.root.join("reviewers.yaml"),
        "reviewers:\n  bravo:\n    openai:\n      base_url: http://127.0.0.1:9/v1\n      model: a-model\n      api_key_env: ENGRAMMA_TEST_KEY\n  swift:\n    command:\n      argv: [\"/bin/true\"]\n      timeout_secs: 5\n",
    )
    .unwrap(/* t */);
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);

    let answer = app.get(&format!("{ACCESS}/reviewers"));
    assert_eq!(answer.status, 200, "{}", answer.body);
    // the whole answer, as text: nothing of the definitions is in it
    for not_ours in [
        "ENGRAMMA_TEST_KEY",
        "a-model",
        "127.0.0.1:9",
        "/bin/true",
        "api_key_env",
        "base_url",
        "argv",
        "timeout_secs",
    ] {
        assert!(
            !answer.body.contains(not_ours),
            "{not_ours} is not the app's to read: {}",
            answer.body
        );
    }
    assert_eq!(
        answer.json(),
        serde_json::json!({
            "file": true,
            "reviewers": [
                { "name": "bravo", "kind": "openai" },
                { "name": "swift", "kind": "command" },
            ],
        })
    );
    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));

    // a file the engine cannot read: its words, and the client's fault
    std::fs::write(stage.root.join("reviewers.yaml"), "reviewers:\n  broken: 3\n").unwrap(/* t */);
    let server = Server::start(&stage, "serve", &[]);
    let message = App::enter(&server)
        .get(&format!("{ACCESS}/reviewers"))
        .refusal(400, "BAD_REQUEST");
    assert!(
        message.contains("reviewers.yaml") && message.contains("broken"),
        "{message}"
    );
    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

/// Both changelogs travel: the one of this binary, and the notes of the
/// release that is out — asked of the fake releases API, never of
/// GitHub. With the check off, nothing is asked and the state says so;
/// when nothing is learned, the state says that too — and `reason` says
/// why there is no `latest`, as `connect --status --json` does.
#[test]
fn updates_carry_both_changelogs() {
    use update_server::{Mode, Release, newer_than, tag_of};
    let notes = "A faster search, and a shorter start.\n\nsync-rules: 999\n";
    let newer = newer_than(env!("CARGO_PKG_VERSION"));
    let releases = update_server::Server::start(Mode::List(vec![
        Release::new(&tag_of(&newer)).with_notes(notes),
    ]));
    let api = releases.api();

    // the check speaks with the fake API: a version is out, with its notes
    let stage = Stage::new();
    let mut command = stage.command(&["serve"]);
    command.env("ENGRAMMA_UPDATE_API_URL", &api);
    let server = Server::start_with(&stage, "serve", &mut command);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);
    let answer = app.get(&format!("{ACCESS}/updates"));
    assert_eq!(answer.status, 200, "{}", answer.body);
    let value = answer.json();
    assert_eq!(
        keys(&value),
        [
            "checked_at",
            "command",
            "installed",
            "latest",
            "reason",
            "state",
        ],
        "{value}"
    );
    assert_eq!(value["reason"], Value::Null, "a release is out: {value}");
    assert_eq!(value["installed"]["version"], env!("CARGO_PKG_VERSION"));
    assert!(
        value["installed"]["changelog"]
            .as_str()
            .is_some_and(|text| text.starts_with("# Changelog")),
        "{}",
        value["installed"]
    );
    assert_eq!(
        value["latest"],
        serde_json::json!({ "version": newer, "notes": notes, "sync_rules_changed": true }),
        "{value}"
    );
    assert_eq!(value["state"], "outdated", "{value}");
    assert!(
        value["checked_at"]
            .as_u64()
            .is_some_and(|at| at > 1_700_000_000),
        "seconds of the Unix epoch: {value}"
    );
    assert_eq!(value["command"], "engramma self update");
    assert_eq!(
        releases.api_requests().len(),
        1,
        "one check, on the loopback"
    );
    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));

    // the check off: nothing is asked, and the state says so
    let asked = releases.api_requests().len();
    let mut command = stage.command(&["serve"]);
    command.env("ENGRAMMA_NO_UPDATE_CHECK", "1");
    let server = Server::start_with(&stage, "serve", &mut command);
    let app = App::enter(&server);
    let value = app.get(&format!("{ACCESS}/updates")).json();
    assert_eq!(value["latest"], Value::Null, "{value}");
    assert_eq!(value["state"], "off", "{value}");
    assert_eq!(
        value["reason"], "ENGRAMMA_NO_UPDATE_CHECK is set",
        "why there is no `latest`: {value}"
    );
    assert_eq!(value["checked_at"], Value::Null, "{value}");
    assert_eq!(value["command"], "engramma self update");
    assert_eq!(
        releases.api_requests().len(),
        asked,
        "nothing more was asked"
    );
    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));

    // nothing learned: the API refuses, no check on record — the state
    // says it, and the reason is the failure's own words
    releases.set(Mode::Status(
        403,
        "{\"message\": \"API rate limit exceeded\"}".into(),
    ));
    let _ = std::fs::remove_file(stage.root.join("update-check.json"));
    let mut command = stage.command(&["serve"]);
    command.env("ENGRAMMA_UPDATE_API_URL", &api);
    let server = Server::start_with(&stage, "serve", &mut command);
    let value = App::enter(&server).get(&format!("{ACCESS}/updates")).json();
    assert_eq!(value["state"], "failed", "{value}");
    assert_eq!(value["reason"], "the releases API answered 403", "{value}");
    assert_eq!(value["latest"], Value::Null, "{value}");
    assert_eq!(value["checked_at"], Value::Null, "{value}");
    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

/// The assistants the app lists are the ones `connect --status` lists:
/// the same reading, under the same `HOME` and `PATH`, row for row. And
/// no route touches a client: no file of theirs moves, no CLI of theirs
/// runs.
#[test]
fn assistants_matches_connect_status() {
    use machine::{Fake, Machine};
    let m = Machine::new();
    m.fake("claude", Fake::Claude);
    m.folder(".cursor");
    let stage = Stage::at(
        common::test_dir(),
        m.home.clone(),
        m._dir.path().join("root"),
    );
    std::fs::create_dir_all(&stage.root).unwrap(/* t */);
    let init = on_machine(&m, &stage, &["init"]);
    assert!(init.status.success(), "`init`: {}", said(&init));
    let connected = on_machine(&m, &stage, &["connect", "--yes"]);
    assert!(
        connected.status.success(),
        "`connect --yes`: {}{}",
        String::from_utf8_lossy(&connected.stdout),
        said(&connected)
    );
    let files = [
        m.home.join(".claude.json"),
        m.home.join(".cursor").join("mcp.json"),
    ];
    let before: Vec<Option<Vec<u8>>> = files.iter().map(|f| std::fs::read(f).ok()).collect();
    let calls = m.args_of("claude").len();

    let mut command = stage.command(&["serve"]);
    command
        .env("PATH", &m.bin)
        .env("ENGRAMMA_NO_UPDATE_CHECK", "1");
    let server = Server::start_with(&stage, "serve", &mut command);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);
    let answer = app.get(&format!("{ACCESS}/assistants"));
    assert_eq!(answer.status, 200, "{}", answer.body);
    let clients = answer.json()["clients"].clone();
    assert_eq!(
        answer.json().as_object().map(|o| o.len()),
        Some(1),
        "the clients, and nothing else"
    );
    assert!(!clients.as_array().unwrap(/* t */).is_empty(), "{clients}");
    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));

    // the same computer, read by the CLI: the same rows — field for field,
    // except `root`, which the route alone fills
    let shown = on_machine(&m, &stage, &["connect", "--status", "--json"]);
    assert!(shown.status.success(), "{}", said(&shown));
    let shown: Value = serde_json::from_slice(&shown.stdout).unwrap(/* t */);
    let terminal = shown["clients"].as_array().unwrap(/* t */);
    let ours = clients.as_array().unwrap(/* t */);
    assert_eq!(ours.len(), terminal.len(), "row for row: {clients}");
    for (mine, its) in ours.iter().zip(terminal) {
        let mut mine = mine.clone();
        let root = mine.as_object_mut().unwrap(/* t */).remove("root");
        assert_eq!(mine, *its, "the same reading, field for field");
        assert!(
            its.get("root").is_none(),
            "the terminal never carries `root`: {its}"
        );
        // the entry connect wrote names the root this server serves
        assert_eq!(root, Some(serde_json::json!("served")), "{its}");
    }
    // and nothing of theirs moved
    let after: Vec<Option<Vec<u8>>> = files.iter().map(|f| std::fs::read(f).ok()).collect();
    assert_eq!(before, after, "no client's file was written");
    assert_eq!(m.args_of("claude").len(), calls, "no client's CLI ran");
}

/// The binary on the stage's root, on the machine of the `connect`
/// suite: its `HOME`, its `PATH`, and the update check off — the same
/// environment `Machine::cmd` lends a command.
fn on_machine(m: &machine::Machine, stage: &Stage, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_engramma"));
    command
        .arg("--root")
        .arg(&stage.root)
        .args(args)
        .env("HOME", &m.home)
        .env("PATH", &m.bin)
        .env("TMPDIR", &m.tmp)
        .env("ENGRAMMA_NO_UPDATE_CHECK", "1")
        .env_remove("ENGRAMMA_ROOT");
    on_an_empty_computer(&mut command);
    finish(command, args)
}

/// The entry a client holds, written by hand as connect writes it: the
/// binary, `mcp`, a `--root` when one is named, the cell, the identity.
fn entry_of(id: &str, root: Option<&Path>) -> String {
    let mut args = vec!["mcp".to_string()];
    if let Some(root) = root {
        args.extend(["--root".to_string(), root.display().to_string()]);
    }
    args.extend([
        "--cells".to_string(),
        "default".to_string(),
        "--actor".to_string(),
        id.to_string(),
    ]);
    serde_json::json!({
        "mcpServers": { "engramma": { "command": machine::binary(), "args": args } }
    })
    .to_string()
}

/// v0.7.1: `GET /assistants` says which entries point at the root served.
/// An entry points at a root — the one its `--root` names, else the
/// default one — and `root` tells whether that is the root `serve`
/// serves: `served` or `another`. The terminal's `connect --status
/// --json` never carries `root`: it knows its own root. Under a fake
/// `HOME`, three clients found by their folders hold entries written by
/// hand: Cursor names the root served, Claude Desktop another root, Gemini
/// names none — so it points at the default one; a fourth, Codex, is found
/// with no entry, and its row carries no `root` at all.
#[test]
fn assistants_say_whose_entry_points_at_the_root_served() {
    use machine::Machine;
    let m = Machine::new();
    let files = [
        (".cursor", "mcp.json"),
        (
            "Library/Application Support/Claude",
            "claude_desktop_config.json",
        ),
        (".gemini", "settings.json"),
    ];
    for (folder, _) in &files {
        m.folder(folder);
    }
    // a client found by its folder, with no entry in it
    m.folder(".codex");
    let stage = Stage::at(
        common::test_dir(),
        m.home.clone(),
        m._dir.path().join("root"),
    );
    std::fs::create_dir_all(&stage.root).unwrap(/* t */);
    let init = on_machine(&m, &stage, &["init"]);
    assert!(init.status.success(), "`init`: {}", said(&init));
    let other = m._dir.path().join("another-root");
    std::fs::create_dir_all(&other).unwrap(/* t */);
    let entries = [
        (0, entry_of("cursor", Some(&stage.root))),
        (1, entry_of("claude-desktop", Some(&other))),
        (2, entry_of("gemini", None)),
    ];
    for (at, text) in entries {
        let (folder, file) = &files[at];
        std::fs::write(m.home.join(folder).join(file), text).unwrap(/* t */);
    }
    let mut command = stage.command(&["serve"]);
    command
        .env("PATH", &m.bin)
        .env("ENGRAMMA_NO_UPDATE_CHECK", "1")
        .env_remove("ENGRAMMA_ROOT");
    let server = Server::start_with(&stage, "serve", &mut command);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);
    let answer = app.get(&format!("{ACCESS}/assistants"));
    assert_eq!(answer.status, 200, "{}", answer.body);
    let clients = answer.json()["clients"].as_array().unwrap(/* t */).clone();
    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
    assert_eq!(
        clients.len(),
        4,
        "four clients on this computer: {clients:?}"
    );

    // the entry that names the root served; the one that names another;
    // the one that names none, which points at the default root — and the
    // root served is not the default one here
    let row = |id: &str| {
        clients
            .iter()
            .find(|client| client["id"] == id)
            .unwrap_or_else(|| panic!("no {id}: {clients:?}"))
    };
    for client in &clients {
        if client["id"] != "codex" {
            assert_eq!(client["connected"], true, "{client}");
        }
    }
    // a client found and not connected holds no entry: its row carries no
    // `root` at all — said of the real server, not of the code alone
    assert_eq!(row("codex")["connected"], false, "{}", row("codex"));
    assert!(row("codex").get("root").is_none(), "{}", row("codex"));
    assert_eq!(row("cursor")["root"], "served", "{}", row("cursor"));
    assert_eq!(
        row("claude-desktop")["root"],
        "another",
        "{}",
        row("claude-desktop")
    );
    assert_eq!(row("gemini")["root"], "another", "{}", row("gemini"));

    // the same computer, read by the CLI: the same rows, and no `root` in
    // any of them
    let shown = on_machine(&m, &stage, &["connect", "--status", "--json"]);
    assert!(shown.status.success(), "{}", said(&shown));
    let shown: Value = serde_json::from_slice(&shown.stdout).unwrap(/* t */);
    let terminal = shown["clients"].as_array().unwrap(/* t */);
    assert_eq!(terminal.len(), clients.len());
    for (mine, its) in clients.iter().zip(terminal) {
        assert!(
            its.get("root").is_none(),
            "the terminal never carries `root`: {its}"
        );
        let mut mine = mine.clone();
        mine.as_object_mut().unwrap(/* t */).remove("root");
        assert_eq!(mine, *its, "the same reading, field for field");
    }

    // a server on the DEFAULT root — nothing names a root on its command
    // line: the entry that names none points at it now, and the other two
    // point elsewhere
    let mut init = Command::new(env!("CARGO_BIN_EXE_engramma"));
    init.args(["init"])
        .env("HOME", &m.home)
        .env("PATH", &m.bin)
        .env("TMPDIR", &m.tmp)
        .env("ENGRAMMA_NO_UPDATE_CHECK", "1")
        .env_remove("ENGRAMMA_ROOT");
    on_an_empty_computer(&mut init);
    let init = finish(init, &["init"]);
    assert!(
        init.status.success(),
        "`init` on the default root: {}",
        said(&init)
    );
    let mut command = Command::new(env!("CARGO_BIN_EXE_engramma"));
    command
        .args(["serve"])
        .env("HOME", &m.home)
        .env("PATH", &m.bin)
        .env("TMPDIR", &m.tmp)
        .env("ENGRAMMA_NO_UPDATE_CHECK", "1")
        .env_remove("ENGRAMMA_ROOT");
    on_an_empty_computer(&mut command);
    let server = Server::start_with(&stage, "serve", &mut command);
    server.printed("serve", "127.0.0.1");
    let answer = App::enter(&server).get(&format!("{ACCESS}/assistants"));
    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
    assert_eq!(answer.status, 200, "{}", answer.body);
    let clients = answer.json()["clients"].as_array().unwrap(/* t */).clone();
    let row = |id: &str| {
        clients
            .iter()
            .find(|client| client["id"] == id)
            .unwrap_or_else(|| panic!("no {id}: {clients:?}"))
    };
    assert_eq!(row("cursor")["root"], "another", "{}", row("cursor"));
    assert_eq!(
        row("claude-desktop")["root"],
        "another",
        "{}",
        row("claude-desktop")
    );
    assert_eq!(row("gemini")["root"], "served", "{}", row("gemini"));
    assert!(row("codex").get("root").is_none(), "{}", row("codex"));
}

/// One walk through the other sections, on a root with no device list
/// and no reviewers: each answers, and each refusal is in the one shape.
#[test]
fn the_access_routes_answer() {
    let stage = Stage::new();
    let grant = concede_read_propose(&stage);
    let first = ask(&stage, "write");
    // the check off: this walk never finds the network. And the computer
    // is the stage's alone — `stage.command` takes away what would point
    // a client's configuration out of its empty `HOME` — so nobody is
    // connected here, whoever runs the suite
    let mut command = stage.command(&["serve"]);
    command.env("ENGRAMMA_NO_UPDATE_CHECK", "1");
    let server = Server::start_with(&stage, "serve", &mut command);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);
    let read = |path: &str| -> Value { app.get(path).json() };

    // the grants: the preset, the concession of the CLI and its tool, the
    // request in the queue
    let listed = read(&format!("{ACCESS}/grants"));
    assert_eq!(
        keys(&listed),
        ["access", "grants", "preset", "queue", "tools"],
        "{listed}"
    );
    assert_eq!(listed["preset"], "libero", "{listed}");
    let mine = concession(&listed, &grant);
    assert_eq!(mine["cell"], "default", "{mine}");
    assert_eq!(
        mine["actions"],
        serde_json::json!(["read", "propose"]),
        "{mine}"
    );
    assert_eq!(mine["in_force"], true, "{mine}");
    let tool = mine["subject"].as_str().unwrap(/* t */).to_string();
    assert!(tool.starts_with("tool:"), "{tool}");
    assert!(
        listed["tools"]
            .as_array()
            .unwrap(/* t */)
            .iter()
            .any(|t| {
                t["id"] == tool
                    && t["label"] == "claude"
                    && t["actor"] == "mcp:claude"
                    && t["source"] == "manual"
            }),
        "{listed}"
    );
    let queue = listed["queue"].as_array().unwrap(/* t */);
    assert_eq!(queue.len(), 1, "{listed}");
    assert_eq!(queue[0]["id"], first, "{listed}");
    assert_eq!(queue[0]["subject"], tool, "{listed}");
    assert_eq!(
        queue[0]["actions"],
        serde_json::json!(["write"]),
        "{listed}"
    );
    assert_eq!(queue[0]["closed"], Value::Null, "{listed}");

    // approved: exactly what was asked — the actions of the request, and
    // its own end, which is none
    let answer = app.write(
        &format!("{ACCESS}/asks/{first}/approve"),
        r#"{"note":"for a week"}"#,
    );
    assert_eq!(answer.status, 200, "{}", answer.body);
    let value = answer.json();
    assert_eq!(value["done"], "granted", "{value}");
    assert_eq!(value["kind"], "concedi", "{value}");
    assert_eq!(value["actions"], serde_json::json!(["write"]), "{value}");
    assert_eq!(value["until_ms"], Value::Null, "no other expiry: {value}");
    let listed = read(&format!("{ACCESS}/grants"));
    assert!(
        listed["queue"].as_array().unwrap(/* t */).is_empty(),
        "{listed}"
    );
    let given = listed["grants"]
        .as_array()
        .unwrap(/* t */)
        .iter()
        .find(|g| g["answers"] == first)
        .unwrap_or_else(|| panic!("the concession that answers the request: {listed}"));
    assert_eq!(given["actions"], serde_json::json!(["write"]), "{given}");
    assert_eq!(given["in_force"], true, "{given}");
    assert_eq!(given["note"], "for a week", "{given}");
    // a request is answered once: the CLI's refusal, with its words
    let message = app
        .write(&format!("{ACCESS}/asks/{first}/approve"), "{}")
        .refusal(400, "BAD_REQUEST");
    assert!(message.contains("already closed"), "{message}");

    // a second request, denied: closed, and nothing granted
    let second = ask(&stage, "delete");
    assert_eq!(read(&format!("{ACCESS}/grants"))["queue"][0]["id"], second);
    let answer = app.write(
        &format!("{ACCESS}/asks/{second}/deny"),
        r#"{"note":"not now"}"#,
    );
    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!(answer.json()["done"], "denied", "{}", answer.body);
    assert_eq!(answer.json()["kind"], "nega", "{}", answer.body);
    let listed = read(&format!("{ACCESS}/grants"));
    assert!(
        listed["queue"].as_array().unwrap(/* t */).is_empty(),
        "{listed}"
    );
    assert!(
        listed["grants"]
            .as_array()
            .unwrap(/* t */)
            .iter()
            .all(|g| g["answers"] != second),
        "{listed}"
    );

    // what is not there: a request, a concession — 404, whoever asks
    assert_eq!(
        app.write(
            &format!("{ACCESS}/asks/01AAAAAAAAAAAAAAAAAAAAAAAA/deny"),
            "{}"
        )
        .refusal(404, "NOT_FOUND"),
        "no such request"
    );
    assert_eq!(
        app.write(
            &format!("{ACCESS}/grants/01AAAAAAAAAAAAAAAAAAAAAAAA/revoke"),
            "{}"
        )
        .refusal(404, "NOT_FOUND"),
        "no such concession"
    );
    // a body that is no object: 400, in the one shape, before anything is read
    for body in ["[]", "not json"] {
        app.write(
            &format!("{ACCESS}/grants/01AAAAAAAAAAAAAAAAAAAAAAAA/revoke"),
            body,
        )
        .refusal(400, "BAD_REQUEST");
    }

    // the devices: no list, and none is born of the read
    assert!(
        !stage.root.join("devices.db").exists(),
        "the stage has no device list"
    );
    let value = read(&format!("{ACCESS}/devices"));
    assert_eq!(keys(&value), ["devices", "sync"], "{value}");
    assert_eq!(value["devices"], serde_json::json!([]), "{value}");
    assert_eq!(value["sync"], Value::Null, "{value}");
    assert!(
        !stage.root.join("devices.db").exists(),
        "a read never creates the list"
    );

    // the reviewers: no file, nobody
    assert_eq!(
        read(&format!("{ACCESS}/reviewers")),
        serde_json::json!({ "file": false, "reviewers": [] })
    );

    // the models: the ones this binary knows, none in the cell yet —
    // and nothing wrong with a folder, so nothing to say
    let value = read(&format!("{ACCESS}/models"));
    assert_eq!(
        keys(&value),
        ["builtin", "model_root", "models", "warnings"],
        "{value}"
    );
    assert_eq!(value["warnings"], serde_json::json!([]), "{value}");
    assert!(
        value["model_root"]
            .as_str()
            .is_some_and(|root| !root.is_empty()),
        "{value}"
    );
    let models = value["models"].as_array().unwrap(/* t */);
    assert!(!models.is_empty(), "{value}");
    assert!(
        models.iter().all(|m| m["id"].is_string()
            && m["dim"].is_u64()
            && m["downloaded"].is_boolean()
            && m["state"].is_null()),
        "{value}"
    );
    assert!(
        !stage
            .home
            .join(".cache")
            .join("engramma")
            .join("models")
            .exists(),
        "the read creates no folder"
    );

    // the updates, with the check off
    let value = read(&format!("{ACCESS}/updates"));
    assert_eq!(value["state"], "off", "{value}");
    assert_eq!(value["latest"], Value::Null, "{value}");
    assert_eq!(value["checked_at"], Value::Null, "{value}");
    assert_eq!(value["command"], "engramma self update");

    // the assistants: this computer as `connect --status` reads it. The
    // HOME of the stage is empty, and nothing points out of it, so nobody
    // is connected — on any machine; a client whose CLI is in the PATH of
    // the machine the suite runs on is found all the same, and listed —
    // found, not connected. So the rows depend on the machine; their
    // shape does not: the thirteen fields, each.
    let value = read(&format!("{ACCESS}/assistants"));
    assert_eq!(keys(&value), ["clients"], "{value}");
    for row in value["clients"].as_array().unwrap(/* t */) {
        assert_eq!(
            keys(row),
            [
                "also_in",
                "anonymous",
                "binary_exists",
                "connected",
                "entry",
                "error",
                "file",
                "grants",
                "how",
                "id",
                "identity",
                "name",
                "via",
            ],
            "{row}"
        );
        assert_eq!(row["connected"], false, "no entry on an empty HOME: {row}");
        assert_eq!(row["entry"], Value::Null, "{row}");
        assert_eq!(row["file"], Value::Null, "{row}");
    }

    // the policy of another cell is not this server's to speak of
    assert_eq!(
        app.get("/api/v1/cells/ricette/policy")
            .refusal(404, "NOT_FOUND"),
        "no such cell"
    );

    // and a stranger hears of none of it
    for path in [
        "grants",
        "devices",
        "assistants",
        "reviewers",
        "models",
        "updates",
        "cells/default/policy",
    ] {
        get(&format!("{}/api/v1/{path}", server.base)).refusal(401, "UNAUTHORIZED");
    }

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

/// A root with a device list and a shared cell: the devices as
/// `devices list --json` lists them, and `sync` the row `sync status
/// --json` gives for the cell this server serves.
#[test]
fn devices_come_from_the_list_and_the_sync_status() {
    let stage = Stage::new();
    for args in [&["devices", "init"][..], &["sync", "share", "default"][..]] {
        let out = stage.run(args);
        assert!(out.status.success(), "`{args:?}`: {}", said(&out));
    }
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);
    let value = app.get(&format!("{ACCESS}/devices")).json();
    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));

    let devices = value["devices"]
        .as_array()
        .unwrap_or_else(|| panic!("no devices: {value}"));
    assert_eq!(devices.len(), 1, "{value}");
    assert_eq!(devices[0]["name"], "laptop", "{value}");
    for short in ["device", "transport"] {
        assert!(
            devices[0][short].as_str().is_some_and(|s| s.len() == 8),
            "{short}: {value}"
        );
    }
    assert_eq!(
        value["devices"],
        cli_json(&stage, &["devices", "list", "--json"])["devices"],
        "the same list"
    );

    let sync = value["sync"].clone();
    assert_eq!(sync["cell"], "default", "{sync}");
    assert_eq!(sync["epoch"], 0, "{sync}");
    assert_eq!(sync["unsent"], 0, "{sync}");
    assert_eq!(sync["waiting"], 0, "{sync}");
    // what is pending is the head past the frontier — never below zero
    let (head, frontier) = (
        sync["head"].as_i64().unwrap(/* t */),
        sync["frontier"].as_i64().unwrap(/* t */),
    );
    assert_eq!(
        sync["pending"].as_i64(),
        Some((head - frontier).max(0)),
        "{sync}"
    );
    let status = cli_json(&stage, &["sync", "status", "--json"]);
    assert_eq!(
        status["cells"],
        serde_json::json!([sync]),
        "the same row the CLI prints"
    );
}

/// An object as `--json` prints it: each field on its own line, at that
/// depth — the layout the typed rows have to keep.
fn printed(indent: usize, fields: &[(&str, String)]) -> String {
    let pad = " ".repeat(indent);
    let inner = fields
        .iter()
        .map(|(key, value)| format!("{pad}  \"{key}\": {value}"))
        .collect::<Vec<_>>()
        .join(",\n");
    format!("{{\n{inner}\n{pad}}}")
}

/// v0.7.1: the rows of `devices list`, `sync status`, `policy show` and
/// `model list` are typed now — the API answers the same structs — and
/// the four commands print exactly what they printed when their JSON was
/// written by hand: the same keys, in the same order, byte for byte. What
/// is born of the run (the ids of a device, the head of a cell, where the
/// models are kept) is read back from the answer; the layout, the order
/// and the types are the test's.
#[test]
fn the_four_commands_print_the_json_they_always_did() {
    let stage = Stage::new();
    for args in [&["devices", "init"][..], &["sync", "share", "default"][..]] {
        let out = stage.run(args);
        assert!(out.status.success(), "`{args:?}`: {}", said(&out));
    }
    let said_json = |args: &[&str]| -> String {
        let out = stage.run(args);
        assert!(out.status.success(), "`{args:?}`: {}", said(&out));
        String::from_utf8(out.stdout).unwrap(/* t */)
    };

    // `devices list --json`: the name, the short id of the device, the
    // short id of its transport — three strings, nothing more
    let printed_out = said_json(&["devices", "list", "--json"]);
    let listed: Value = serde_json::from_str(&printed_out).unwrap(/* t */);
    assert_eq!(keys(&listed), ["devices"], "{listed}");
    let devices = listed["devices"].as_array().unwrap(/* t */);
    assert_eq!(devices.len(), 1, "{listed}");
    let device = &devices[0];
    assert!(
        device["name"].is_string()
            && device["device"].is_string()
            && device["transport"].is_string(),
        "{device}"
    );
    assert_eq!(
        printed_out,
        format!(
            "{{\n  \"devices\": [\n    {}\n  ]\n}}\n",
            printed(
                4,
                &[
                    ("name", device["name"].to_string()),
                    ("device", device["device"].to_string()),
                    ("transport", device["transport"].to_string()),
                ]
            )
        ),
        "the layout of `devices list --json`"
    );

    // `sync status --json`: how many devices, and the row of each shared
    // cell — its name and six integers
    let printed_out = said_json(&["sync", "status", "--json"]);
    let status: Value = serde_json::from_str(&printed_out).unwrap(/* t */);
    assert_eq!(keys(&status), ["cells", "devices"], "{status}");
    assert!(status["devices"].is_u64(), "{status}");
    let cells = status["cells"].as_array().unwrap(/* t */);
    assert_eq!(cells.len(), 1, "{status}");
    let cell = &cells[0];
    assert_eq!(
        keys(cell),
        [
            "cell", "epoch", "frontier", "head", "pending", "unsent", "waiting"
        ],
        "{cell}"
    );
    assert!(cell["cell"].is_string(), "{cell}");
    for integer in ["head", "frontier", "pending", "epoch", "unsent", "waiting"] {
        assert!(cell[integer].is_u64(), "{integer}: {cell}");
    }
    let row = printed(
        4,
        &[
            "cell", "head", "frontier", "pending", "epoch", "unsent", "waiting",
        ]
        .map(|field| (field, cell[field].to_string())),
    );
    assert_eq!(
        printed_out,
        format!(
            "{{\n  \"devices\": {},\n  \"cells\": [\n    {}\n  ]\n}}\n",
            status["devices"], row
        ),
        "the layout of `sync status --json`"
    );

    // `policy show --json`: the cell, whether a document was set, and the
    // six fields as the engine reads them — the defaults here, the
    // reviewer `null`, the confidence a decimal
    assert_eq!(
        said_json(&["policy", "show", "--json"]),
        "{\n  \"cell\": \"default\",\n  \"set\": false,\n  \"policy\": {\n    \"write\": \"off\",\n    \
         \"reviewer\": null,\n    \"min_confidence\": 0.8,\n    \"kinds\": [],\n    \
         \"allow_supersede\": \"none\",\n    \"max_auto_per_hour\": 20\n  }\n}\n",
        "the layout of `policy show --json`"
    );

    // `model list --json`: where the models are kept, and each model — two
    // strings, three integers, whether it is downloaded, and its state
    // (`null`: the cell knows no model yet)
    let printed_out = said_json(&["model", "list", "--json"]);
    let models: Value = serde_json::from_str(&printed_out).unwrap(/* t */);
    assert_eq!(keys(&models), ["model_root", "models"], "{models}");
    assert!(models["model_root"].is_string(), "{models}");
    let rows = models["models"].as_array().unwrap(/* t */);
    assert!(rows.len() >= 2, "the builtin models: {models}");
    let rows: Vec<String> = rows
        .iter()
        .map(|model| {
            assert_eq!(
                keys(model),
                [
                    "bytes",
                    "dim",
                    "downloaded",
                    "id",
                    "max_tokens",
                    "model_id",
                    "state"
                ],
                "{model}"
            );
            assert!(
                model["id"].is_string()
                    && model["model_id"].is_string()
                    && model["dim"].is_u64()
                    && model["max_tokens"].is_u64()
                    && model["bytes"].is_u64()
                    && model["downloaded"].is_boolean()
                    && model["state"].is_null(),
                "{model}"
            );
            printed(
                4,
                &[
                    ("id", model["id"].to_string()),
                    ("model_id", model["model_id"].to_string()),
                    ("dim", model["dim"].to_string()),
                    ("max_tokens", model["max_tokens"].to_string()),
                    ("bytes", model["bytes"].to_string()),
                    ("downloaded", model["downloaded"].to_string()),
                    ("state", "null".to_string()),
                ],
            )
        })
        .collect();
    assert_eq!(
        printed_out,
        format!(
            "{{\n  \"model_root\": {},\n  \"models\": [\n    {}\n  ]\n}}\n",
            models["model_root"],
            rows.join(",\n    ")
        ),
        "the layout of `model list --json`"
    );
}

/// The guards of a write hold on the grants as on the memory: a stranger's
/// write is 401 before anything is read of it; a session without the
/// request's own `Origin` is 403; with it but without the CSRF token, 403
/// too. And no act is written either way.
#[test]
fn a_stranger_cannot_write_the_grants() {
    let stage = Stage::new();
    let grant = concede_read_propose(&stage);
    let request = ask(&stage, "write");
    let before = acts(&stage.root).len();
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);
    let writes = [
        format!("{ACCESS}/grants/profile"),
        format!("{ACCESS}/grants/profiles"),
        format!("{ACCESS}/assistants/repair"),
        format!("{ACCESS}/verify"),
        format!("{ACCESS}/models/pull"),
        format!("{ACCESS}/models/use"),
        format!("{ACCESS}/assistants/link"),
        format!("{ACCESS}/grants/{grant}/revoke"),
        format!("{ACCESS}/grants/{grant}/restrict"),
        format!("{ACCESS}/asks/{request}/approve"),
        format!("{ACCESS}/asks/{request}/deny"),
    ];
    for path in &writes {
        let url = format!("{}{path}", server.base);
        // no session at all: the 401 of the gate, whatever the path holds
        let message = post(&url, &[]).refusal(401, "UNAUTHORIZED");
        assert!(message.starts_with("No session"), "{path}: {message}");
        // a session, and no guard of a write
        send(&url, &[("Cookie", app.cookie.as_str())], "{}").refusal(403, "FORBIDDEN");
        // …or the `Origin` without the CSRF token
        let message = send(
            &url,
            &[
                ("Cookie", app.cookie.as_str()),
                ("Origin", app.base.as_str()),
                ("Content-Type", "application/json"),
            ],
            "{}",
        )
        .refusal(403, "FORBIDDEN");
        assert!(message.contains("CSRF"), "{path}: {message}");
    }
    assert_eq!(
        acts(&stage.root).len(),
        before,
        "nothing was written on any of them"
    );
    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

/// The grants of a stage as a person makes them from the CLI: a tool
/// linked by hand, a concession of two actions on a cell for a month,
/// another on every cell, and a request that waits. With the era's own
/// concession the root then holds three concessions, one open request and
/// one tool.
fn grants_of_the_stage(stage: &Stage) {
    for args in [
        &["grants", "tool", "add", "claude"][..],
        &[
            "grants",
            "concede",
            "--tool",
            "claude",
            "--on",
            "default",
            "--actions",
            "read,write",
            "--until",
            "+30d",
            "--note",
            "for the weekly import",
        ][..],
        &["grants", "concede", "--tool", "claude", "--actions", "read"][..],
        &[
            "grants",
            "request",
            "--tool",
            "claude",
            "--on",
            "default",
            "--actions",
            "delete",
            "--until",
            "+10d",
            "--note",
            "the spring cleaning",
        ][..],
    ] {
        let out = stage.run(args);
        assert!(out.status.success(), "`{args:?}`: {}", said(&out));
    }
}

/// Whether a value is a string, or `null`.
fn text_or_nothing(value: &Value) -> bool {
    value.is_string() || value.is_null()
}

/// Whether a value is a list of strings.
fn words(value: &Value) -> bool {
    value
        .as_array()
        .is_some_and(|list| list.iter().all(|word| word.is_string()))
}

/// v0.7.1: `GET /grants` answers the view of `grants list --json` and of
/// `grants tools --json` — one reading, through the typed rows — and each
/// row says exactly what it always said: its keys, in their order, each
/// of its kind.
#[test]
fn the_grants_view_is_the_cli_s_row_for_row() {
    let stage = Stage::new();
    grants_of_the_stage(&stage);
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let answer = App::enter(&server).get(&format!("{ACCESS}/grants"));
    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
    let view = answer.json();

    // the view is what the CLI lists — `grants list --json` writes three
    // of its keys — and its tools are what the CLI lists apart
    let listed = cli_json(&stage, &["grants", "list", "--json"]);
    let three = {
        let mut three = view.clone();
        assert!(
            three.as_object_mut().unwrap(/* t */).remove("access").is_some_and(|v| v["agents"].is_array())
        );
        let tools = three.as_object_mut().unwrap(/* t */).remove("tools");
        assert!(
            tools.is_some(),
            "the view says `tools`, the list does not: {view}"
        );
        three
    };
    assert_eq!(three, listed, "the same reading, key for key: {three}");
    assert_eq!(
        view["queue"],
        cli_json(&stage, &["grants", "queue", "--json"])["queue"],
        "{view}"
    );
    assert_eq!(
        view["tools"],
        cli_json(&stage, &["grants", "tools", "--json"])["tools"],
        "{view}"
    );
    // and with its filters the CLI answers fewer rows of the same reading:
    // on a cell, the concessions of every cell hold there too
    let on = cli_json(&stage, &["grants", "list", "--json", "--on", "default"]);
    assert_eq!(on["grants"].as_array().unwrap(/* t */).len(), 3, "{on}");
    assert_eq!(on["queue"], view["queue"], "{on}");
    let elsewhere = cli_json(&stage, &["grants", "list", "--json", "--on", "ricette"]);
    assert_eq!(
        elsewhere["grants"].as_array().unwrap(/* t */).len(),
        2,
        "{elsewhere}"
    );
    let of = cli_json(&stage, &["grants", "list", "--json", "--tool", "claude"]);
    assert_eq!(of["grants"].as_array().unwrap(/* t */).len(), 2, "{of}");
    assert_eq!(of["preset"], view["preset"], "{of}");
    let one = cli_json(
        &stage,
        &[
            "grants", "list", "--json", "--tool", "claude", "--on", "ricette",
        ],
    );
    assert_eq!(one["grants"][0]["id"], view["grants"][2]["id"], "{one}");

    // the view: the four registry keys plus the local inspection; the concessions sorted by id, by id again
    assert_eq!(
        keys_in_order(&view),
        ["preset", "grants", "queue", "tools", "access"],
        "{view}"
    );
    assert_eq!(view["preset"], "libero", "{view}");
    let grants = view["grants"].as_array().unwrap(/* t */);
    assert_eq!(grants.len(), 3, "{view}");
    let mut ids: Vec<&str> = grants
        .iter()
        .map(|g| g["id"].as_str().unwrap(/* t */))
        .collect();
    let sorted = ids.clone();
    ids.sort_unstable();
    assert_eq!(ids, sorted, "by id: {view}");
    for grant in grants {
        assert_eq!(
            keys_in_order(grant),
            [
                "id", "subject", "actor", "cell", "actions", "in_force", "tracts", "answers",
                "note",
            ],
            "{grant}"
        );
        assert!(
            grant["id"].is_string()
                && grant["subject"].is_string()
                && text_or_nothing(&grant["actor"])
                && text_or_nothing(&grant["cell"])
                && words(&grant["actions"])
                && grant["in_force"].is_boolean()
                && text_or_nothing(&grant["answers"])
                && grant["note"].is_string(),
            "the kinds of a concession: {grant}"
        );
        for tract in grant["tracts"].as_array().unwrap(/* t */) {
            assert_eq!(
                keys_in_order(tract),
                ["from", "until", "actions", "cells"],
                "{tract}"
            );
            assert!(
                tract["from"].is_string()
                    && text_or_nothing(&tract["until"])
                    && words(&tract["actions"])
                    && (tract["cells"].is_string()
                        || (tract["cells"]["except"].is_array()
                            && words(&tract["cells"]["except"]))),
                "the kinds of a tract: {tract}"
            );
        }
    }
    // the era's concession: every host actor, on every cell
    let era = &grants[0];
    assert_eq!(
        (
            era["subject"].as_str(),
            era["actor"].as_str(),
            era["cell"].as_str()
        ),
        (Some("host:*"), None, None),
        "{era}"
    );
    assert_eq!(era["tracts"][0]["cells"], "*", "{era}");
    // the tool's, on the cell: two actions, until a day, its tract on that cell alone
    let on_cell = &grants[1];
    assert_eq!(
        (on_cell["cell"].as_str(), on_cell["actor"].as_str()),
        (Some("default"), Some("mcp:claude")),
        "{on_cell}"
    );
    assert_eq!(
        (
            on_cell["actions"].clone(),
            on_cell["in_force"].clone(),
            on_cell["note"].as_str()
        ),
        (
            serde_json::json!(["read", "write"]),
            serde_json::json!(true),
            Some("for the weekly import")
        ),
        "{on_cell}"
    );
    assert_eq!(on_cell["tracts"][0]["cells"], "default", "{on_cell}");
    assert!(on_cell["tracts"][0]["until"].is_string(), "{on_cell}");
    // the tool's, on every cell: no note, no end, its tract on `*`
    let everywhere = &grants[2];
    assert_eq!(
        (
            everywhere["cell"].as_str(),
            everywhere["note"].as_str(),
            everywhere["tracts"][0]["cells"].as_str(),
            everywhere["tracts"][0]["until"].as_str()
        ),
        (None, Some(""), Some("*"), None),
        "{everywhere}"
    );
    assert_eq!(
        everywhere["actions"],
        serde_json::json!(["read"]),
        "{everywhere}"
    );

    // the request that waits: eight keys, never a closing word while it waits
    let queue = view["queue"].as_array().unwrap(/* t */);
    assert_eq!(queue.len(), 1, "{view}");
    let request = &queue[0];
    assert_eq!(
        keys_in_order(request),
        [
            "id", "subject", "cell", "actions", "until", "note", "at", "closed"
        ],
        "{request}"
    );
    assert!(
        request["id"].is_string()
            && request["subject"].is_string()
            && request["cell"].is_string()
            && words(&request["actions"])
            && text_or_nothing(&request["until"])
            && request["note"].is_string()
            && request["at"].is_string(),
        "{request}"
    );
    assert_eq!(
        (
            request["cell"].as_str(),
            request["actions"].clone(),
            request["note"].as_str(),
            request["closed"].as_str()
        ),
        (
            Some("default"),
            serde_json::json!(["delete"]),
            Some("the spring cleaning"),
            None
        ),
        "{request}"
    );
    assert!(request["until"].is_string(), "{request}");

    // the tool: six keys
    let tools = view["tools"].as_array().unwrap(/* t */);
    assert_eq!(tools.len(), 1, "{view}");
    let tool = &tools[0];
    assert_eq!(
        keys_in_order(tool),
        ["id", "label", "actor", "source", "client", "oauth_grant"],
        "{tool}"
    );
    assert!(
        tool["id"].is_string()
            && tool["label"].is_string()
            && text_or_nothing(&tool["actor"])
            && tool["source"].is_string()
            && text_or_nothing(&tool["client"])
            && text_or_nothing(&tool["oauth_grant"]),
        "{tool}"
    );
    assert_eq!(
        (
            tool["label"].as_str(),
            tool["actor"].as_str(),
            tool["source"].as_str(),
            tool["client"].as_str(),
            tool["oauth_grant"].as_str()
        ),
        (
            Some("claude"),
            Some("mcp:claude"),
            Some("manual"),
            None,
            None
        ),
        "{tool}"
    );
    assert!(
        tool["id"]
            .as_str()
            .is_some_and(|id| id.starts_with("tool:") && id.len() == "tool:".len() + 64),
        "{tool}"
    );
}

/// v0.7.1: the rows of the grants are typed now, and the three commands
/// that print them say exactly what they said when their JSON was written
/// by hand — `grants tools --json` byte for byte (a tool has no instant
/// in it), and the three human forms line for line, rebuilt from the
/// rows the JSON gives.
#[test]
fn the_grants_commands_say_what_they_always_did() {
    let stage = Stage::new();
    let linked = cli_json(&stage, &["grants", "tool", "add", "claude", "--json"]);
    for args in [
        &[
            "grants",
            "concede",
            "--tool",
            "claude",
            "--on",
            "default",
            "--actions",
            "read,write",
            "--until",
            "+30d",
        ][..],
        &["grants", "concede", "--tool", "claude", "--actions", "read"][..],
        &[
            "grants",
            "request",
            "--tool",
            "claude",
            "--on",
            "default",
            "--actions",
            "delete",
            "--until",
            "+10d",
            "--note",
            "the spring cleaning",
        ][..],
    ] {
        let out = stage.run(args);
        assert!(out.status.success(), "`{args:?}`: {}", said(&out));
    }
    let stdout_of = |args: &[&str]| -> String {
        let out = stage.run(args);
        assert!(out.status.success(), "`{args:?}`: {}", said(&out));
        String::from_utf8(out.stdout).unwrap(/* t */)
    };

    // `grants tools --json`: the whole of it, as it was written
    let id = linked["id"].as_str().unwrap(/* t */);
    assert_eq!(
        stdout_of(&["grants", "tools", "--json"]),
        format!(
            "{{\n  \"tools\": [\n    {{\n      \"id\": \"{id}\",\n      \"label\": \"claude\",\n      \
             \"actor\": \"mcp:claude\",\n      \"source\": \"manual\",\n      \"client\": null,\n      \
             \"oauth_grant\": null\n    }}\n  ]\n}}\n"
        ),
        "the layout of `grants tools --json`"
    );

    // the human forms, from the rows the JSON gives
    let view = cli_json(&stage, &["grants", "list", "--json"]);
    let word = |value: &Value| value.as_str().unwrap(/* t */).to_string();
    let joined = |value: &Value| -> String {
        value
            .as_array()
            .unwrap(/* t */)
            .iter()
            .map(word)
            .collect::<Vec<_>>()
            .join(",")
    };
    let mut list = String::from("preset: libero (host actors hold the basic concession)\n");
    for grant in view["grants"].as_array().unwrap(/* t */) {
        let in_force = grant["in_force"].as_bool().unwrap(/* t */);
        list.push_str(&format!(
            "{} {} {} on {} [{}]{}\n",
            if in_force { "*" } else { "-" },
            word(&grant["id"]),
            word(&grant["subject"]),
            grant["cell"].as_str().unwrap_or("*"),
            joined(&grant["actions"]),
            if in_force { "" } else { " (not in force)" },
        ));
    }
    let queue = view["queue"].as_array().unwrap(/* t */);
    if !queue.is_empty() {
        list.push_str("open requests:\n");
        for request in queue {
            list.push_str(&format!(
                "  {} {} wants {} on {}\n",
                word(&request["id"]),
                word(&request["subject"]),
                joined(&request["actions"]),
                word(&request["cell"])
            ));
        }
    }
    assert_eq!(stdout_of(&["grants", "list"]), list, "`grants list`");
    let mut waiting = String::new();
    for request in queue {
        let note = request["note"].as_str().unwrap_or_default();
        waiting.push_str(&format!(
            "{} {} wants {} on {}{}\n",
            word(&request["id"]),
            word(&request["subject"]),
            joined(&request["actions"]),
            word(&request["cell"]),
            // the note, when the request gave one
            if note.is_empty() {
                String::new()
            } else {
                format!(": {note}")
            }
        ));
    }
    assert_eq!(stdout_of(&["grants", "queue"]), waiting, "`grants queue`");
    let tools = cli_json(&stage, &["grants", "tools", "--json"]);
    let mut listed = String::new();
    for tool in tools["tools"].as_array().unwrap(/* t */) {
        listed.push_str(&format!(
            "{} {} {} ({})\n",
            word(&tool["id"]),
            word(&tool["label"]),
            tool["actor"].as_str().unwrap_or("-"),
            word(&tool["source"])
        ));
    }
    assert_eq!(stdout_of(&["grants", "tools"]), listed, "`grants tools`");
}

/// The policy is the served cell's alone: a `PUT` under another cell's
/// name is 404 — every guard of the write in place — and the policy of the
/// cell served does not move.
#[test]
fn another_cells_policy_is_not_writable() {
    let stage = Stage::new();
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);

    let answer = app.put(
        "/api/v1/cells/ricette/policy",
        r#"{"write":"auto","reviewer":"bravo"}"#,
    );
    assert_eq!(
        answer.refusal(404, "NOT_FOUND"),
        "no such cell",
        "{}",
        answer.body
    );
    let value = app.get(&format!("{API}/policy")).json();
    assert_eq!(
        value["set"], false,
        "the served cell kept its policy: {value}"
    );
    assert_eq!(value["policy"]["write"], "off", "{value}");

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
    assert_eq!(
        bare(&stage).policy().unwrap(/* t */),
        None,
        "no document was written"
    );
}

/// The kinds of operation a write on the cell leaves behind.
const A_WRITE_LEAVES: [&str; 4] = ["decide", "restore", "revert_decision", "set_policy"];

/// An unknown key in the body of a write is 400, in the one shape, on
/// every route that writes — and nothing is written. A body whose fields
/// are all optional is where a misspelt key would change meaning
/// (`actons` for `actions`), so there the rule matters most; the policy,
/// which takes a free object, is the control: it always refused a key
/// the policy does not have.
#[test]
fn an_unknown_key_writes_nothing() {
    let stage = prepared();
    let cell = bare(&stage);
    // a note with a version to restore, a proposal to decide, a
    // concession to restrict, a request to answer
    let rome = note("Claudio lived in Rome.", &[], "cli");
    cell.put_note(&rome, "test").unwrap(/* t */);
    cell.patch_note(
        &rome.id,
        &NotePatch {
            body: Some("Claudio lived in Milan.".into()),
            ..Default::default()
        },
        "test",
    )
    .unwrap(/* t */);
    let queued = propose(
        &cell,
        note("Claudio skis in the Dolomites.", &[], PROPOSER),
        ProposalMode::New,
    );
    let grant = concede_read_propose(&stage);
    let request = ask(&stage, "write");
    // what the cell and the registry hold, before: the operations of the
    // kinds a write leaves (a decide, a restore, a revert, a policy), the
    // acts, the policy itself
    let written = |cell: &Cell| -> Vec<String> {
        cell.ops()
            .unwrap(/* t */)
            .into_iter()
            .map(|op| op.kind.as_str().to_string())
            .filter(|kind| A_WRITE_LEAVES.contains(&kind.as_str()))
            .collect()
    };
    let ops = written(&cell);
    let act_count = acts(&stage.root).len();
    let policy = cell.policy().unwrap(/* t */);
    // the fixtures are in: the server opens the cell on its own
    drop(cell);

    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);
    // a VALID body of each write, and one key that is not its own
    let extra = r#", "not_a_key": true"#;
    let writes = [
        (
            format!("{API}/proposals/{queued}/decision"),
            format!(r#"{{"decision": "accept"{extra}}}"#),
        ),
        (
            format!("{API}/notes/{}/restore", rome.id),
            format!(r#"{{"version": 1{extra}}}"#),
        ),
        (
            format!("{API}/decisions/01AAAAAAAAAAAAAAAAAAAAAAAA/revert"),
            format!(r#"{{"reason": "a change of mind"{extra}}}"#),
        ),
        (
            format!("{API}/decisions/revert"),
            format!(r#"{{"dry_run": true, "by": "user@app"{extra}}}"#),
        ),
        (
            format!("{ACCESS}/grants/{grant}/restrict"),
            format!(r#"{{"actions": ["read"]{extra}}}"#),
        ),
        (
            format!("{ACCESS}/grants/{grant}/revoke"),
            format!(r#"{{"note": "why"{extra}}}"#),
        ),
        (
            format!("{ACCESS}/asks/{request}/approve"),
            format!(r#"{{"note": "why"{extra}}}"#),
        ),
        (
            format!("{ACCESS}/asks/{request}/deny"),
            format!(r#"{{"note": "why"{extra}}}"#),
        ),
    ];
    for (path, body) in &writes {
        let message = app.write(path, body).refusal(400, "BAD_REQUEST");
        assert!(
            message.contains("unknown field") && message.contains("not_a_key"),
            "{path}: {message}"
        );
    }
    // the control: the policy takes a free object, and refuses a key it
    // does not have — as it always did
    let message = app
        .put(
            &format!("{API}/policy"),
            r#"{"write": "propose", "not_a_key": true}"#,
        )
        .refusal(400, "BAD_REQUEST");
    assert!(
        message.contains("not_a_key") && message.contains("not a policy field"),
        "{message}"
    );

    // nothing was written — read from the cell and the registry once the
    // server is gone: no operation, no act, the policy as it was, and
    // the proposal still waiting
    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
    let cell = bare(&stage);
    assert_eq!(written(&cell), ops, "no operation on the cell");
    assert_eq!(acts(&stage.root).len(), act_count, "no act in the registry");
    assert_eq!(
        cell.policy().unwrap(/* t */),
        policy,
        "the policy is as it was"
    );
    assert_eq!(
        cell.get(&queued).unwrap(/* t */).status,
        Status::Quarantined,
        "the proposal still waits"
    );
}

/// What is not a restriction is refused, and no act is appended. A key
/// that is not one of the body's is unknown — never read as "no
/// actions", a restriction the registry would take and that would change
/// nothing; and a restriction that names neither actions nor an expiry
/// is refused before the registry is asked. What names something is
/// still a restriction, and a date that is not one keeps the CLI's words.
#[test]
fn an_empty_restriction_is_refused() {
    let stage = Stage::new();
    let grant = concede_read_propose(&stage);
    let before = acts(&stage.root).len();
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);
    let path = format!("{ACCESS}/grants/{grant}/restrict");

    // the misspelt key: unknown, by its name
    let message = app
        .write(&path, r#"{"actons": ["read"]}"#)
        .refusal(400, "BAD_REQUEST");
    assert!(
        message.contains("unknown field") && message.contains("actons"),
        "{message}"
    );

    // a restriction that names neither actions nor an expiry: `never` and
    // an empty `until`, like an absent one, name none
    for body in [
        "{}",
        r#"{"note": "why"}"#,
        r#"{"until": ""}"#,
        r#"{"until": "never"}"#,
    ] {
        let message = app.write(&path, body).refusal(400, "BAD_REQUEST");
        assert_eq!(
            message, "a restriction names actions, an expiry, or both",
            "{body}"
        );
    }
    // a date that is not one is the CLI's own refusal
    let message = app
        .write(&path, r#"{"until": "soon"}"#)
        .refusal(400, "BAD_REQUEST");
    assert!(message.contains("is not a date"), "{message}");

    // the registry holds no new act, and the concession is as it was
    assert_eq!(acts(&stage.root).len(), before, "no act was appended");
    let listed = app.get(&format!("{ACCESS}/grants")).json();
    let mine = concession(&listed, &grant);
    assert_eq!(
        mine["actions"],
        serde_json::json!(["read", "propose"]),
        "{mine}"
    );
    assert_eq!(mine["in_force"], true, "{mine}");

    // and what names something is still a restriction: the one real act
    let answer = app.write(&path, r#"{"actions": ["read"]}"#);
    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!(acts(&stage.root).len(), before + 1, "the one real act");
    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

/// A model folder the binary cannot read is said in the answer, and
/// nowhere else: `GET /models` names it in `warnings`, it is not in the
/// list, the rest of the answer is as it was — and the server prints
/// nothing, a read route not being one to print. The CLI still says the
/// same line on stderr, where it always did.
#[test]
fn a_broken_model_folder_is_named_in_warnings() {
    let dir = common::test_dir();
    let models = dir.path().join("models");
    std::fs::create_dir_all(models.join("broken")).unwrap(/* t */);
    std::fs::write(
        models.join("broken").join("manifest.json"),
        "{ not a manifest",
    )
    .unwrap(/* t */);
    let stage = Stage::new();
    let mut command = stage.command(&["serve"]);
    command
        .env("ENGRAMMA_MODEL_DIR", &models)
        .env("ENGRAMMA_NO_UPDATE_CHECK", "1");
    let server = Server::start_with(&stage, "serve", &mut command);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);

    let answer = app.get(&format!("{ACCESS}/models"));
    // the server said nothing on stderr: a read route does not print (the
    // file is kept: the stop takes the server)
    let err = server.err.clone();
    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
    let on_stderr = stderr_of(&err);
    assert!(
        on_stderr.is_empty(),
        "a read route does not print: {on_stderr}"
    );

    // it is said in the answer instead
    assert_eq!(answer.status, 200, "{}", answer.body);
    let value = answer.json();
    assert_eq!(
        keys(&value),
        ["builtin", "model_root", "models", "warnings"],
        "{value}"
    );
    assert_eq!(value["model_root"], models.display().to_string(), "{value}");
    let warnings = value["warnings"].as_array().unwrap(/* t */);
    assert_eq!(warnings.len(), 1, "{value}");
    let warning = warnings[0].as_str().unwrap(/* t */);
    assert!(
        warning.starts_with("engramma: broken: ") && warning.contains("manifest"),
        "{warning}"
    );
    // the builtin models are the list; the broken folder is not a model
    let listed = value["models"].as_array().unwrap(/* t */);
    assert!(
        listed.iter().all(|m| m["id"] != "broken") && !listed.is_empty(),
        "{value}"
    );

    // and the CLI says that same line on stderr, and still lists the rest
    let mut cli = stage.command(&["model", "list"]);
    cli.env("ENGRAMMA_MODEL_DIR", &models)
        .env("ENGRAMMA_NO_UPDATE_CHECK", "1");
    let out = finish(cli, &["model", "list"]);
    assert!(out.status.success(), "{}", said(&out));
    assert!(
        said(&out).contains(warning),
        "the CLI's own line on stderr: {}",
        said(&out)
    );
}

// ---------------------------------------------------------------------------
// v0.7.1: the OpenAPI document — every route under /api/v1 is in it, with
// its class; each documented route is live; the document is behind the session
// ---------------------------------------------------------------------------

/// Person-only routes, including local configuration and session inspection.
const ONLY_THE_PERSON: [(&str, &str); 37] = [
    ("POST", "/api/v1/transfer/export"),
    ("GET", "/api/v1/transfer/file"),
    ("POST", "/api/v1/transfer/import"),
    ("POST", "/api/v1/transfer/apply"),
    ("GET", "/api/v1/indexing"),
    ("GET", "/api/v1/grants"),
    ("POST", "/api/v1/grants/profile"),
    ("POST", "/api/v1/grants/profiles"),
    ("POST", "/api/v1/assistants/repair"),
    ("POST", "/api/v1/verify"),
    ("POST", "/api/v1/models/pull"),
    ("POST", "/api/v1/models/use"),
    ("POST", "/api/v1/assistants/link"),
    ("POST", "/api/v1/ocr"),
    ("GET", "/api/v1/ocr/assets/{file}"),
    ("POST", "/api/v1/cells/{cell}/proposals/{id}/decision"),
    ("POST", "/api/v1/cells/{cell}/notes"),
    ("POST", "/api/v1/cells/{cell}/notes/{id}/restore"),
    ("POST", "/api/v1/cells/{cell}/decisions/revert"),
    ("POST", "/api/v1/cells/{cell}/decisions/{op}/revert"),
    ("POST", "/api/v1/grants/{id}/restrict"),
    ("POST", "/api/v1/grants/{id}/revoke"),
    ("POST", "/api/v1/asks/{id}/approve"),
    ("POST", "/api/v1/asks/{id}/deny"),
    ("PUT", "/api/v1/cells/{cell}/policy"),
    ("GET", "/api/v1/cells/{cell}/documents"),
    ("POST", "/api/v1/cells/{cell}/documents"),
    ("POST", "/api/v1/cells/{cell}/documents/folders"),
    ("GET", "/api/v1/cells/{cell}/documents/{id}"),
    ("PATCH", "/api/v1/cells/{cell}/documents/{id}"),
    ("GET", "/api/v1/cells/{cell}/documents/{id}/original"),
    ("POST", "/api/v1/cells/{cell}/documents/{id}/ocr"),
    ("PUT", "/api/v1/cells/{cell}/documents/{id}/ocr"),
    ("POST", "/api/v1/cells/{cell}/documents/{id}/reprocess"),
    ("PUT", "/api/v1/cells/{cell}/documents/{id}/page"),
    ("DELETE", "/api/v1/cells/{cell}/documents/{id}"),
    ("PUT", "/api/v1/cells/{cell}/documents/{id}/passages/{pid}"),
];

/// A template path asked for real: the cell is the one the server serves,
/// `{id}`, `{pid}`, and `{op}` a well-formed ULID that names nothing.
fn asked(path: &str) -> String {
    path.replace("{cell}", "default")
        .replace("{file}", "core.js")
        .replace("{id}", "01AAAAAAAAAAAAAAAAAAAAAAAA")
        .replace("{pid}", "01AAAAAAAAAAAAAAAAAAAAAAAA")
        .replace("{op}", "01AAAAAAAAAAAAAAAAAAAAAAAA")
}

/// The operations of an OpenAPI document: the method in capitals, the
/// path, the tags of the operation.
fn operations(document: &Value) -> Vec<(String, String, Vec<String>)> {
    let mut listed = Vec::new();
    for (path, item) in document["paths"].as_object().unwrap(/* t */) {
        for method in ["get", "post", "put", "delete", "patch", "head", "options"] {
            let Some(operation) = item.get(method) else {
                continue;
            };
            let tags = operation["tags"]
                .as_array()
                .unwrap(/* t */)
                .iter()
                .map(|tag| tag.as_str().unwrap(/* t */).to_string())
                .collect();
            listed.push((method.to_uppercase(), path.clone(), tags));
        }
    }
    listed
}

/// What the router says of a path that is not one: the one answer that
/// means "no such route", as against a 404 of the route's own.
fn is_no_such_route(answer: &Answer) -> bool {
    answer.status == 404 && answer.json()["error"]["message"] == "no such route"
}

/// Whether a route is LIVE — answered by the route itself, asked with ITS
/// method: neither the router's «no such route» nor the 405 of a path that
/// is there without that method.
fn is_live(answer: &Answer) -> bool {
    !is_no_such_route(answer) && answer.status != 405
}

/// A body no route of the API takes: a key that is not one of the body's.
/// Every write refuses it with 400 before anything is read or written —
/// so the probe below reaches each handler and leaves nothing behind.
const NOT_A_KEY: &str = r#"{"not_a_key": true}"#;

/// A documented operation asked for real, with ITS method: the way in
/// without a token, the mint without a bearer, a read with the session, a
/// write with every guard and a key no body takes. `{cell}` is the cell
/// the server serves, `{id}` and `{op}` a well-formed ULID that names
/// nothing.
fn probe(app: &App, base: &str, method: &str, path: &str) -> Answer {
    let target = asked(path);
    match (method, path) {
        ("GET", "/enter") => get(&format!("{base}{path}")),
        ("POST", "/mint") => post(&format!("{base}{path}"), &[]),
        ("GET", _) => app.get(&target),
        ("POST", _) => app.write(&target, NOT_A_KEY),
        ("PUT", _) => app.put(&target, NOT_A_KEY),
        ("PATCH", _) => app.patch(&target, NOT_A_KEY),
        ("DELETE", _) => app.delete(&target, NOT_A_KEY),
        (other, _) => panic!("{other} {path}: a method the probe does not speak"),
    }
}

/// What the probe of a documented operation must be answered: alive, and
/// by the route — the way in and the mint by their 401, a read by 200 or
/// its own refusals, a write by the 400 that refuses the key.
fn assert_probed(method: &str, path: &str, answer: &Answer) {
    assert!(
        is_live(answer),
        "{method} {path}: the document lists a route the router does not have as documented: {} {}",
        answer.status,
        answer.body
    );
    match (method, path) {
        // the two addresses behind no session: their key is asked for
        ("GET", "/enter") => {
            let message = answer.refusal(401, "UNAUTHORIZED");
            assert!(message.starts_with("Unknown or used token"), "{message}");
        }
        ("POST", "/mint") => {
            let message = answer.refusal(401, "UNAUTHORIZED");
            assert!(message.starts_with("A mint takes the bearer"), "{message}");
        }
        // a read answers 200, or 400 for a parameter it cannot do
        // without, or its own 404 (a note that is not there)
        ("GET", _) => assert!(
            matches!(answer.status, 200 | 400 | 404),
            "{method} {path}: {} {}",
            answer.status,
            answer.body
        ),
        // its body is a file, and that is no file of ours
        ("POST", "/api/v1/transfer/import") => {
            let message = answer.refusal(400, "BAD_REQUEST");
            assert!(message.contains("not a whole Engramma memory"), "{message}");
        }
        // a write refuses the key that is not its body's: 400, nothing more
        _ => {
            assert_eq!(answer.status, 400, "{method} {path}: {}", answer.body);
            assert_eq!(
                answer.json()["error"]["code"],
                "BAD_REQUEST",
                "{method} {path}"
            );
            assert!(
                answer.json()["error"]["message"]
                    .as_str()
                    .unwrap_or_default()
                    .contains("not_a_key"),
                "{method} {path}: the route's own refusal"
            );
        }
    }
}

#[test]
fn person_routes_are_exactly_these() {
    let mut person: Vec<(String, String)> = CLASSES
        .iter()
        .filter(|(_, _, class)| matches!(class, Class::Person))
        .map(|(method, path, _)| (method.as_str().to_uppercase(), (*path).to_string()))
        .collect();
    person.sort();
    let mut nine: Vec<(String, String)> = ONLY_THE_PERSON
        .iter()
        .map(|(method, path)| ((*method).to_string(), (*path).to_string()))
        .collect();
    nine.sort();
    assert_eq!(person, nine, "the Person rows match the expected routes");

    // Other reads may be shared, except for local grants inspection.
    for (method, path, class) in CLASSES {
        let write = matches!(method.as_str(), "POST" | "PUT" | "PATCH" | "DELETE");
        let docs_route = path.contains("/documents") || path.starts_with("/api/v1/ocr/");
        assert_eq!(
            matches!(class, Class::Person),
            write
                || docs_route
                || matches!(
                    *path,
                    "/api/v1/grants" | "/api/v1/indexing" | "/api/v1/transfer/file"
                ),
            "{method} {path}: check the person-only routes including the local inspection"
        );
        assert!(path.starts_with("/api/v1/"), "{path}: under the API");
    }
}

#[test]
fn openapi_lists_every_route() {
    let stage = Stage::new();
    // the check off: the walk below reaches `GET /updates`, and this test
    // never finds the network
    let mut command = stage.command(&["serve"]);
    command.env("ENGRAMMA_NO_UPDATE_CHECK", "1");
    let server = Server::start_with(&stage, "serve", &mut command);
    server.printed("serve", "127.0.0.1");

    // the document, from the real server: JSON, and OpenAPI 3.1
    let app = App::enter(&server);
    let answer = app.get("/api/v1/openapi.json");
    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!(answer.header("content-type"), Some("application/json"));
    let document = answer.json();
    let version = document["openapi"].as_str().unwrap(/* t */);
    assert!(version.starts_with("3.1"), "{version}");

    // every operation under /api/v1 is a row of the table, and every row
    // is an operation: the same methods, the same paths
    let listed = operations(&document);
    let mut under_api: Vec<(String, String)> = listed
        .iter()
        .filter(|(_, path, _)| path.starts_with("/api/v1/"))
        .map(|(method, path, _)| (method.clone(), path.clone()))
        .collect();
    under_api.sort();
    let mut table: Vec<(String, String)> = CLASSES
        .iter()
        .map(|(method, path, _)| (method.as_str().to_uppercase(), (*path).to_string()))
        .collect();
    table.sort();
    assert_eq!(
        under_api, table,
        "the document and the table say the same routes"
    );

    // and the tag of each is the class of its row
    for (method, path, tags) in &listed {
        let Some((_, _, class)) = CLASSES
            .iter()
            .find(|(m, p, _)| m.as_str().to_uppercase() == *method && *p == *path)
        else {
            continue;
        };
        assert_eq!(tags, &[class.as_str()], "{method} {path}");
    }
    // outside the API there is the way in and the mint, and nothing more
    let outside: Vec<String> = listed
        .iter()
        .filter(|(_, path, _)| !path.starts_with("/api/v1/"))
        .map(|(method, path, tags)| format!("{method} {path} {:?}", tags))
        .collect();
    assert_eq!(
        outside,
        ["GET /enter [\"session\"]", "POST /mint [\"session\"]"]
    );

    // …and every one is live on the router: asked for real, with ITS
    // method — the way in without a token, the mint without a bearer, the
    // cell the server serves, ids that name nothing — none gets the
    // router's own «no such route», none the 405 of a path that is there
    // without its method
    for (method, path) in [("GET", "/enter"), ("POST", "/mint")] {
        assert_probed(method, path, &probe(&app, &server.base, method, path));
    }
    for (method, path, _) in CLASSES {
        let answer = probe(&app, &server.base, method.as_str(), path);
        assert_probed(method.as_str(), path, &answer);
    }

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

#[test]
fn openapi_needs_the_session() {
    let stage = Stage::new();
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let path = format!("{}/api/v1/openapi.json", server.base);

    // without a cookie, and with a forged one: the 401 of the gate, in
    // the one shape — the document describes a private memory
    let message = get(&path).refusal(401, "UNAUTHORIZED");
    assert_eq!(
        message,
        "No session: open the address that engramma app prints"
    );
    let forged = format!("engramma_app_{}={}", server.port, "0".repeat(64));
    get_with(&path, &[("Cookie", forged.as_str())]).refusal(401, "UNAUTHORIZED");

    // in session: the document — JSON, and never stored
    let app = App::enter(&server);
    let answer = app.get("/api/v1/openapi.json");
    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!(answer.header("content-type"), Some("application/json"));
    assert_eq!(answer.header("cache-control"), Some("no-store"));
    let document = answer.json();
    assert_eq!(
        document["info"]["title"],
        "Engramma — the local API of the app"
    );
    assert_eq!(document["info"]["version"], env!("CARGO_PKG_VERSION"));

    // it says what the API is, and what its two classes mean
    let description = document["info"]["description"].as_str().unwrap(/* t */);
    for word in [
        "loopback",
        "HttpOnly",
        "Origin",
        "X-Engramma-CSRF",
        "Content-Type: application/json",
        "v0.7.1-b",
        "signed by the device",
        "`user@bulk-revert`",
    ] {
        assert!(description.contains(word), "{word}: {description}");
    }
    let tags: Vec<&str> = document["tags"]
        .as_array()
        .unwrap(/* t */)
        .iter()
        .map(|tag| tag["name"].as_str().unwrap(/* t */))
        .collect();
    assert_eq!(tags, ["person", "person-or-tool", "session"]);

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

#[test]
fn serve_catches_up_on_start_and_embeds_accepted_notes() {
    let fake = common::fake_embedder_server();
    let stage = prepared();
    std::fs::write(
        stage.root.join("config.json"),
        format!(
            r#"{{"allow_local_embedding_for_all_cells_queries_drafts_and_backlog":"http://127.0.0.1:{0}","embedder": {{"kind": "http", "model": "fake", "url": "http://127.0.0.1:{0}", "dim": 8}}}}"#,
            fake.port
        ),
    )
    .unwrap(/* t */);

    // Pre-existing active note accepted before vectors were computed on serve.
    let old_id = {
        let cell = bare(&stage);
        cell.add_model("http:fake", 8).unwrap(/* t */);
        let n = note("Claudio lavora a Torino.", &[], "user@app");
        let id = n.id;
        cell.put_note(&n, "user@app").unwrap(/* t */);
        assert_eq!(cell.pending_embeddings().unwrap(/* t */), 1);
        id
    };

    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");

    // 1. Startup catch-up embeds the pre-existing note in background.
    let deadline = Instant::now() + Duration::from_secs(10);
    while bare(&stage).pending_embeddings().unwrap(/* t */) > 0 {
        assert!(Instant::now() < deadline, "startup catch-up timed out");
        std::thread::sleep(Duration::from_millis(20));
    }

    // 2. Accepting a proposal via the HTTP API embeds it in background too.
    let app = App::enter(&server);
    let prop_id = propose(
        &bare(&stage),
        note("Gaia lavora a Genova.", &[], PROPOSER),
        ProposalMode::New,
    );
    let accepted = app.write(
        &format!("{API}/proposals/{prop_id}/decision"),
        r#"{"decision":"accept"}"#,
    );
    assert_eq!(accepted.status, 200, "{}", accepted.body);

    let deadline = Instant::now() + Duration::from_secs(10);
    while bare(&stage).pending_embeddings().unwrap(/* t */) > 0 {
        assert!(Instant::now() < deadline, "post-decide embed timed out");
        std::thread::sleep(Duration::from_millis(20));
    }

    // Both notes are now found by meaning (synonym `impiegato` -> `lavora`).
    let searched = stage.run(&["--json", "search", "--mode", "vector", "impiegato"]);
    assert!(searched.status.success(), "{}", said(&searched));
    let body: Value = serde_json::from_slice(&searched.stdout).unwrap(/* t */);
    let found: Vec<&str> = body["hits"]
        .as_array()
        .unwrap(/* t */)
        .iter()
        .filter_map(|h| h["note"]["id"].as_str())
        .collect();
    assert!(
        found.contains(&old_id.to_string().as_str()),
        "startup catch-up note found by meaning: {body}"
    );
    assert!(
        found.contains(&prop_id.to_string().as_str()),
        "app-accepted note found by meaning: {body}"
    );

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

// ---------------------------------------------------------------------------
// stage 4.1: documents routes end-to-end through the real `engramma serve`
// ---------------------------------------------------------------------------

fn spawn_local_html_server(html: String) -> (u16, JoinHandle<()>) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap(/* t */);
    let port = listener.local_addr().unwrap(/* t */).port();
    let handle = std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut req_buf = [0_u8; 4096];
            let _ = stream.read(&mut req_buf);
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                html.len(),
                html
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
        }
    });
    (port, handle)
}

#[test]
fn serve_documents_post_file_and_url_original_sandbox_search_and_delete() {
    let stage = prepared();
    // Seed a memory note so merged search proves both cells are queried.
    bare(&stage)
        .put_note(
            &note(
                "Claudio reviewed the Orion energy contract.",
                &["orion"],
                "user@cli",
            ),
            "user@cli",
        )
        .unwrap(/* t */);

    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);

    // 1. POST raw HTML file via application/octet-stream (auto-creates `docs`
    //    cell and parses strictly via the isolated `docs read-child` process).
    let file_html = concat!(
        "<!doctype html><html lang=\"en\"><head><title>Orion Contract</title></head>",
        "<body><script>window.__xss = 1;</script><article>",
        "<h1>Cancellation Terms</h1>",
        "<p>The Orion energy contract includes a thirty-day cancellation notice for Claudio and Gaia.</p>",
        "</article></body></html>"
    );
    let uploaded = app.upload_bytes(
        "/api/v1/cells/docs/documents",
        "orion-contract.html",
        file_html.as_bytes(),
    );
    assert_eq!(uploaded.status, 200, "{}", uploaded.body);
    let up_json = uploaded.json();
    assert_eq!(up_json["cell"], "docs", "{up_json}");
    assert_eq!(up_json["created_cell"], true, "{up_json}");
    assert_eq!(up_json["title"], "Orion Contract", "{up_json}");
    assert_eq!(up_json["duplicate"], false, "{up_json}");
    assert!(
        up_json["passages"].as_u64().unwrap(/* t */) >= 1,
        "{up_json}"
    );
    let file_doc_id = up_json["id"].as_str().unwrap(/* t */).to_string();
    let file_hash = up_json["hash"].as_str().unwrap(/* t */).to_string();

    let reread = format!("/api/v1/cells/docs/documents/{file_doc_id}/reprocess");
    let detail_path = format!("/api/v1/cells/docs/documents/{file_doc_id}");
    let before = app.get(&detail_path).json();
    for _ in 0..2 {
        let result = app.write(&reread, "{}");
        assert_eq!(result.status, 200, "{}", result.body);
        assert_eq!(result.json()["id"], file_doc_id);
        assert_eq!(app.get(&detail_path).json()["passages"], before["passages"]);
    }

    // Capabilities now report the newly created `docs` cell.
    let caps = app.get("/api/v1/capabilities").json();
    assert_eq!(caps["documents_cells"], serde_json::json!(["docs"]));

    // 2. GET original returns exact bytes with Content-Type, nosniff, and sandbox CSP.
    let orig = app.get(&format!(
        "/api/v1/cells/docs/documents/{file_doc_id}/original"
    ));
    assert_eq!(orig.status, 200, "{}", orig.body);
    assert_eq!(orig.header("content-type"), Some("text/html"));
    assert_eq!(orig.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(orig.header("content-security-policy"), Some("sandbox"));
    assert_eq!(orig.body, file_html);

    // 3. POST URL pointing at a local loopback HTTP server (German article).
    let url_html = concat!(
        "<!doctype html><html lang=\"de\"><head><title>Wartungshandbuch Orion</title></head>",
        "<body><article><h1>Prüfintervalle</h1>",
        "<p>Das Wartungshandbuch beschreibt die jährliche Sicherheitsprüfung der Solaranlage in Orion.</p>",
        "</article></body></html>"
    )
    .to_string();
    let (local_port, local_handle) = spawn_local_html_server(url_html);
    let local_url = format!("http://127.0.0.1:{local_port}/wartung");
    let from_url = app.write(
        "/api/v1/cells/docs/documents",
        &serde_json::json!({ "url": local_url }).to_string(),
    );
    local_handle.join().unwrap(/* t */);
    assert_eq!(from_url.status, 200, "{}", from_url.body);
    let url_json = from_url.json();
    assert_eq!(url_json["added_from"], "url", "{url_json}");
    assert_eq!(url_json["title"], "Wartungshandbuch Orion", "{url_json}");
    let url_doc_id = url_json["id"].as_str().unwrap(/* t */).to_string();

    // The local HTTP server has stopped. Reprocessing uses the saved snapshot.
    let cached = app.write(
        &format!("/api/v1/cells/docs/documents/{url_doc_id}/reprocess"),
        "{}",
    );
    assert_eq!(cached.status, 200, "{}", cached.body);

    // 4. GET list and detail on `docs`; unknown cell stays 404.
    let listed = app.get("/api/v1/cells/docs/documents");
    assert_eq!(listed.status, 200, "{}", listed.body);
    assert_eq!(
        listed.json()["documents"].as_array().unwrap(/* t */).len(),
        2
    );
    assert_eq!(
        app.get("/api/v1/cells/unknown/documents")
            .refusal(404, "NOT_FOUND"),
        "no such cell"
    );

    let detail = app.get(&format!("/api/v1/cells/docs/documents/{file_doc_id}"));
    assert_eq!(detail.status, 200, "{}", detail.body);
    assert!(!detail.json()["passages"].as_array().unwrap(/* t */).is_empty());

    // 5. Merged search on `/api/v1/cells/default/search` finds English memory +
    //    English passage AND German passage with citations.
    let en_search = app
        .get("/api/v1/cells/default/search?q=Orion%20contract")
        .json();
    let en_hits = en_search["hits"].as_array().unwrap(/* t */);
    assert!(
        en_hits
            .iter()
            .any(|h| h["kind"] == "note" && h["cell"] == "default"),
        "{en_search}"
    );
    assert!(
        en_hits.iter().any(|h| h["kind"] == "passage"
            && h["cell"] == "docs"
            && h["cite"]["document"] == "Orion Contract"
            && h["citation"]
                .as_str()
                .is_some_and(|c| c.contains("Orion Contract"))),
        "{en_search}"
    );

    let de_search = app
        .get("/api/v1/cells/default/search?q=Sicherheitspr%C3%BCfung")
        .json();
    let de_hits = de_search["hits"].as_array().unwrap(/* t */);
    assert!(
        de_hits.iter().any(|h| h["kind"] == "passage"
            && h["cell"] == "docs"
            && h["cite"]["document_id"] == url_doc_id),
        "{de_search}"
    );

    // A person's corrections block replacement even when the API is called directly.
    let pid = before["passages"][0]["id"].as_str().unwrap(/* test */);
    let corrected = app.put(
        &format!("{detail_path}/passages/{pid}"),
        r#"{"body":"Manually verified text"}"#,
    );
    assert_eq!(corrected.status, 200, "{}", corrected.body);
    let guarded = app.write(&reread, "{}");
    assert_eq!(guarded.status, 400, "{}", guarded.body);
    assert_eq!(
        app.get(&detail_path).json()["passages"][0]["text"],
        "Manually verified text"
    );

    // 6. DELETE forgets the document, its passages, and its unreferenced blob.
    let blob_file = stage.root.join("blobs").join(&file_hash);
    assert!(blob_file.is_file(), "blob present before forget");
    let forgotten = app.delete(
        &format!("/api/v1/cells/docs/documents/{file_doc_id}"),
        r#"{"reason":"done testing"}"#,
    );
    assert_eq!(forgotten.status, 200, "{}", forgotten.body);
    let fg_json = forgotten.json();
    assert_eq!(fg_json["forgotten"], file_doc_id, "{fg_json}");
    assert_eq!(fg_json["blob_removed"], true, "{fg_json}");
    assert!(
        !blob_file.exists(),
        "unreferenced blob removed after forget"
    );

    // Only the URL document remains.
    let after = app.get("/api/v1/cells/docs/documents").json();
    assert_eq!(after["documents"].as_array().unwrap(/* t */).len(), 1);
    assert_eq!(after["documents"][0]["id"], url_doc_id);

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

#[test]
fn serve_documents_ocr_adds_only_reviewed_scans() {
    let stage = prepared();
    let server = Server::start(&stage, "serve", &[]);
    let app = App::enter(&server);
    let uploaded = app
        .upload_bytes(
            "/api/v1/cells/docs/documents",
            "mixed.pdf",
            include_bytes!("../../engramma-docs/tests/ocr/misto.pdf"),
        )
        .json();
    let id = uploaded["id"].as_str().unwrap();
    let hash = &uploaded["hash"];
    let path = format!("/api/v1/cells/docs/documents/{id}");
    let ocr = format!("{path}/ocr");
    let before = app.get(&path).json();
    let save = |page: u32, hash: &Value, text: &str| {
        app.put(
            &ocr,
            &serde_json::json!({"page":page,"hash":hash,"text":text}).to_string(),
        )
    };
    for page in [0, 1, 3, 5, 6] {
        assert_eq!(save(page, hash, "invalid").status, 400);
    }
    assert_eq!(save(2, hash, "  ").status, 400);
    assert_eq!(save(2, &Value::from("stale"), "stale").status, 400);
    assert_eq!(app.get(&path).json()["passages"], before["passages"]);
    let accepted = save(2, hash, "Revisione Quarzo479");
    assert_eq!(accepted.status, 200, "{}", accepted.body);
    assert_eq!(save(2, hash, "duplicate").status, 400);
    let latin = serde_json::json!({"page":4,"hash":hash,"text":"Margine","latin":true});
    assert_eq!(app.put(&ocr, &latin.to_string()).status, 200);
    assert_eq!(save(4, hash, "duplicate").status, 400);
    assert_eq!(app.write(&format!("{path}/reprocess"), "{}").status, 400);
    let after = app.get(&path).json();
    assert_eq!(after["document"]["hash"], *hash);
    let passages = after["passages"].as_array().unwrap();
    for original in before["passages"].as_array().unwrap() {
        assert!(passages.contains(original));
    }
    assert_eq!(
        passages.len(),
        before["passages"].as_array().unwrap().len() + 2
    );
    assert!(
        passages
            .iter()
            .any(|p| p["text"] == "Margine" && p["anchor"]["primary"]["locator"] == "ocr:latin")
    );
    assert!(passages.iter().any(|p| p["text"] == "Revisione Quarzo479"
        && p["anchor"]["primary"]["page"] == 2
        && p["anchor"]["primary"]["locator"] == "ocr:fast"));

    let region = |page: u32, bounds: [f64; 4]| {
        app.put(
            &ocr,
            &serde_json::json!({
                "page":page,"hash":hash,"region":bounds,"text":"Selected table"
            })
            .to_string(),
        )
    };
    let bounds = [0.1, 0.2, 0.9, 0.4];
    assert_eq!(region(1, [0., 0., 1.1, 1.]).status, 400);
    assert_eq!(region(6, bounds).status, 400);
    assert_eq!(region(1, bounds).status, 200);
    assert_eq!(region(4, bounds).status, 200);
    assert_eq!(region(4, bounds).status, 400);
    assert_eq!(region(4, [0.1, 0.5, 0.9, 0.8]).status, 200);
    let revised = app.get(&path).json();
    let added = revised["passages"].as_array().unwrap();
    assert!(passages.iter().all(|p| added.contains(p)));
    assert_eq!(added.len(), passages.len() + 3);
    assert!(added.iter().any(|p| p["anchor"]["primary"]["page"] == 4
        && p["anchor"]["primary"]["bbox"] == serde_json::json!(bounds)));
}

#[test]
fn serve_documents_ocr_settings_are_local_and_explicit() {
    let stage = prepared();
    let server = Server::start(&stage, "serve", &[]);
    let app = App::enter(&server);
    let path = "/api/v1/ocr";
    let status = app.write(path, r#"{"action":"verify"}"#).json();
    assert_eq!(status["managed"], false);
    assert_eq!(app.write(path, r#"{"action":"browser"}"#).status, 400);
    assert_eq!(
        app.write(path, r#"{"action":"install","url":"other"}"#)
            .status,
        400
    );
    assert_eq!(
        app.write(path, r#"{"action":"disable"}"#).json()["mode"],
        "off"
    );
    assert_eq!(app.get("/api/v1/ocr/assets/core.js").status, 400);
    assert_eq!(
        app.write(path, r#"{"action":"remove"}"#).json()["mode"],
        "off"
    );
}

#[test]
fn profile_requires_an_unchanged_review_and_identity() {
    let stage = Stage::new();
    concede_read_propose(&stage);
    let key = cli_json(&stage, &["grants", "tools", "--json"])["tools"][0]["id"].clone();
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);
    let path = format!("{ACCESS}/grants/profile");
    let mut body = serde_json::json!({"tool":"claude","key":key,"profile":"consultation","on":["default"],"all_future":false,"exceptions":[]});
    let before = acts(&stage.root);
    let preview = app.write(&path, &body.to_string());
    assert_eq!(preview.status, 200, "{}", preview.body);
    assert_eq!(before.len(), acts(&stage.root).len());
    body["review"] = preview.json()["review"].clone();
    body["profile"] = serde_json::json!("autonomous");
    assert_eq!(app.write(&path, &body.to_string()).status, 400);
    body["profile"] = serde_json::json!("consultation");
    let applied = app.write(&path, &body.to_string());
    assert_eq!(applied.status, 200, "{}", applied.body);
    assert_eq!(app.write(&path, &body.to_string()).status, 400);
    assert_eq!(acts(&stage.root).len(), before.len() + 3);
    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

#[test]
fn group_profile_is_atomic_reviewed_and_scoped() {
    use serde_json::json;
    let stage = Stage::new();
    concede_read_propose(&stage);
    cli_json(&stage, &["grants", "tool", "add", "second", "--json"]);
    cli_json(&stage, &["cell", "create", "docs", "--documents", "--json"]);
    cli_json(&stage, &["cell", "create", "studio", "--json"]);
    cli_json(
        &stage,
        &[
            "grants",
            "concede",
            "--tool",
            "claude",
            "--on",
            "studio",
            "--actions",
            "read",
            "--json",
        ],
    );
    let list = cli_json(&stage, &["grants", "tools", "--json"]);
    let targets: Vec<_> = list["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| json!({"key":t["id"],"tool":t["label"]}))
        .collect();
    assert_eq!(targets.len(), 2);
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);
    let path = format!("{ACCESS}/grants/profiles");
    let send = |data: &Value| app.write(&path, &data.to_string());
    let mut body =
        json!({"targets":targets,"profile":"collaborative","on":["default","docs"],"hours":24});
    for hours in [0, 1, 25, 169] {
        let mut bad = body.clone();
        bad["hours"] = json!(hours);
        assert_eq!(send(&bad).status, 400);
    }
    let mut week = body.clone();
    week["hours"] = json!(168);
    let deadline = send(&week).json()["until_ms"].as_u64().unwrap();
    let before = acts(&stage.root).len();
    let preview = send(&body);
    assert_eq!(preview.status, 200, "{}", preview.body);
    let plan = preview.json();
    for row in plan["tools"].as_object().unwrap().values() {
        assert_eq!(
            row["planned"],
            json!({"default":"collaborative","docs":"consultation"})
        );
    }
    body["review"] = plan["review"].clone();
    assert_eq!(send(&body).status, 400);
    let end = plan["until_ms"].as_u64().unwrap();
    assert!((518_390_000..=518_400_000).contains(&(deadline - end)));
    body["until_ms"] = json!(end - 1);
    assert_eq!(send(&body).status, 400);
    body["until_ms"] = json!(end);
    for invalid in [
        json!([targets[0], targets[0]]),
        json!([targets[1]]),
        json!([targets[0],{"key":targets[1]["key"],"tool":"unknown"}]),
    ] {
        let mut changed = body.clone();
        changed["targets"] = invalid;
        assert_eq!(send(&changed).status, 400);
    }
    let mut changed = body.clone();
    changed["profile"] = json!("autonomous");
    assert_eq!(send(&changed).status, 400);
    assert_eq!(acts(&stage.root).len(), before);
    let result = send(&body);
    assert_eq!(result.status, 200, "{}", result.body);
    assert_eq!(send(&body).status, 400);
    assert_eq!(
        acts(&stage.root)
            .iter()
            .skip(before)
            .filter(|a| matches!(a.body,
        engramma_core::grants::ActBody::Concedi {until_ms: Some(t), ..} if t == end))
            .count(),
        4
    );
    let mut revoke = json!({"targets":targets,"profile":"deny","on":["default"]});
    let view = send(&revoke).json();
    for t in &targets {
        let rights = &view["tools"][t["key"].as_str().unwrap()]["current"]["rights"];
        assert_eq!(rights["default"], json!(["read", "propose"]));
        assert_eq!(rights["docs"], json!(["read"]));
        if t["tool"] == "claude" {
            assert_eq!(rights["studio"], json!(["read"]));
        }
    }
    revoke["review"] = view["review"].clone();
    assert_eq!(send(&revoke).status, 200);
    revoke["review"] = Value::Null;
    let next = send(&revoke).json();
    for row in next["tools"].as_object().unwrap().values() {
        assert_eq!(row["current"]["rights"]["default"], json!([]));
        assert_eq!(row["current"]["rights"]["docs"], json!(["read"]));
    }
    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

#[test]
fn group_profile_eight_tools_reject_a_stale_review_and_apply_one_read_each() {
    use serde_json::json;
    let stage = Stage::new();
    for n in 0..8 {
        cli_json(
            &stage,
            &["grants", "tool", "add", &format!("client-{n}"), "--json"],
        );
    }
    let list = cli_json(&stage, &["grants", "tools", "--json"]);
    let targets: Vec<_> = list["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| json!({"key":t["id"],"tool":t["label"]}))
        .collect();
    assert_eq!(targets.len(), 8);
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);
    let path = format!("{ACCESS}/grants/profiles");
    let send = |data: &Value| app.write(&path, &data.to_string());
    let mut body = json!({"targets":targets,"profile":"readonce","on":["default"]});
    let preview = send(&body);
    assert_eq!(preview.status, 200, "{}", preview.body);
    body["review"] = preview.json()["review"].clone();
    cli_json(
        &stage,
        &[
            "grants",
            "concede",
            "--tool",
            "client-7",
            "--on",
            "default",
            "--actions",
            "read",
            "--json",
        ],
    );
    let before = acts(&stage.root).len();
    assert_eq!(send(&body).status, 400);
    assert_eq!(acts(&stage.root).len(), before);
    body["review"] = Value::Null;
    let new = send(&body).json();
    assert_eq!(new["tools"].as_object().unwrap().len(), 8);
    body["review"] = new["review"].clone();
    let result = send(&body);
    assert_eq!(result.status, 200, "{}", result.body);
    body["review"] = Value::Null;
    let after = send(&body).json();
    assert_eq!(after["tools"].as_object().unwrap().len(), 8);
    for row in after["tools"].as_object().unwrap().values() {
        assert_eq!(row["current"]["rights"]["default"], json!(["readonce"]));
    }
    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

#[test]
fn launch_repair_is_reviewed_without_grant_or_identity_changes() {
    use serde_json::json;
    let stage = Stage::new();
    let dir = stage.home.join(".cursor");
    std::fs::create_dir_all(&dir).unwrap();
    let run = |args: &[&str]| {
        let out = stage.run(args);
        assert!(out.status.success(), "{}", said(&out));
    };
    run(&["policy", "set", "write=propose"]);
    run(&["grants", "revoke", "--all-hosts"]);
    run(&[
        "connect",
        "--client",
        "cursor",
        "--cells",
        "default",
        "--no-propose",
        "--no-hooks",
        "--yes",
    ]);
    run(&["cell", "create", "studio"]);
    run(&[
        "grants",
        "profile",
        "--tool",
        "cursor",
        "--on",
        "default,studio",
        "autonomous",
        "--apply",
    ]);
    let key = cli_json(&stage, &["grants", "tools", "--json"])["tools"][0]["id"].clone();
    let file = dir.join("mcp.json");
    // an entry of before: its cells were a limit, and the repair is the
    // last one it needs
    let mut entry: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    entry["mcpServers"]["engramma"]["args"]
        .as_array_mut()
        .unwrap()
        .retain(|a| a != "--follow-grants");
    let original = serde_json::to_string_pretty(&entry).unwrap();
    std::fs::write(&file, &original).unwrap();
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);
    let path = format!("{ACCESS}/assistants/repair");
    let send = |data: &Value| app.write(&path, &data.to_string());
    let mut body = json!({"client":"cursor","tool":key,"direct":true});
    let preview = send(&body);
    assert_eq!(preview.status, 200, "{}", preview.body);
    let result = preview.json();
    assert_eq!(result["after"]["direct"], true);
    assert_eq!(result["before"]["follow_grants"], false);
    assert_eq!(result["after"]["follow_grants"], true);
    assert_eq!(result["after"]["cells"], json!(["default", "studio"]));
    assert_eq!(result["reaches"], json!(["default", "studio"]));
    assert!(!preview.body.contains("agent-key"));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), original);
    // a memory the grants open in the meantime: the review is not this one
    body["review"] = result["review"].clone();
    run(&["cell", "create", "terza"]);
    run(&["grants", "concede", "--tool", "cursor", "--actions", "read"]);
    assert_eq!(send(&body).status, 400);
    body["review"] = Value::Null;
    let wide = send(&body).json();
    assert_eq!(wide["after"]["cells"], json!(["default", "studio"]));
    assert_eq!(wide["reaches"], json!(["default", "studio", "terza"]));
    let before = acts(&stage.root).len();
    body["review"] = wide["review"].clone();
    body["direct"] = json!(false);
    assert_eq!(send(&body).status, 400);
    body["direct"] = json!(true);
    std::fs::write(&file, format!("{original}\n")).unwrap();
    assert_eq!(send(&body).status, 400);
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        format!("{original}\n")
    );
    body["review"] = Value::Null;
    body["review"] = send(&body).json()["review"].clone();
    let saved = send(&body);
    assert_eq!(saved.status, 200, "{}", saved.body);
    assert_eq!(saved.json()["applied"], true);
    assert_eq!(
        std::fs::read_to_string(dir.join(saved.json()["backup"].as_str().unwrap())).unwrap(),
        format!("{original}\n")
    );
    assert_eq!(send(&body).status, 400);
    body["direct"] = json!(false);
    body["review"] = Value::Null;
    let proposal = send(&body).json();
    assert_eq!(proposal["after"]["direct"], false);
    assert_eq!(proposal["after"]["write"], json!(["default"]));
    assert_eq!(acts(&stage.root).len(), before);
    body["review"] = proposal["review"].clone();
    run(&[
        "grants",
        "profile",
        "--tool",
        "cursor",
        "--on",
        "default",
        "consultation",
        "--apply",
    ]);
    assert_eq!(send(&body).status, 400);
}

#[test]
fn local_link_reviews_files_and_keeps_permissions_separate() {
    use serde_json::json;
    let stage = Stage::new();
    let dir = stage.home.join(".cursor");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("mcp.json");
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);
    let send = |data: &Value| app.write(&format!("{ACCESS}/assistants/link"), &data.to_string());
    let mut body = json!({"client":"cursor","disconnect":false});
    let before = cli_json(&stage, &["grants", "list", "--json"]);
    let preview = send(&body);
    assert_eq!(preview.status, 200, "{}", preview.body);
    assert!(!file.exists());
    body["review"] = preview.json()["review"].clone();
    std::fs::write(&file, r#"{"keep": 1}"#).unwrap();
    assert_eq!(send(&body).status, 400);
    body["review"] = Value::Null;
    body["review"] = send(&body).json()["review"].clone();
    let done = send(&body);
    assert_eq!(done.status, 200, "{}", done.body);
    assert_eq!(done.json()["applied"], true);
    assert!(done.json()["backup"].is_string());
    assert_eq!(send(&body).status, 400);
    assert_eq!(
        cli_json(&stage, &["grants", "list", "--json"])["grants"],
        before["grants"]
    );
    let mut cut = json!({"client":"cursor","disconnect":true});
    let preview = send(&cut);
    assert_eq!(preview.status, 200, "{}", preview.body);
    cut["review"] = preview.json()["review"].clone();
    let grant = stage.run(&[
        "grants",
        "profile",
        "--tool",
        "cursor",
        "--on",
        "default",
        "consultation",
        "--apply",
    ]);
    assert!(grant.status.success(), "{}", said(&grant));
    assert_eq!(send(&cut).status, 400);
    cut["review"] = Value::Null;
    let updated = send(&cut).json();
    assert_eq!(updated["affected"], json!(["default"]));
    cut["review"] = updated["review"].clone();
    assert_eq!(send(&cut).json()["applied"], true);
    let saved: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(saved["keep"], 1);
    assert!(saved["mcpServers"]["engramma"].is_null());
    let grants = cli_json(&stage, &["grants", "list", "--json", "--tool", "cursor"]);
    assert!(
        grants["grants"]
            .as_array()
            .unwrap()
            .iter()
            .all(|g| g["in_force"] == false)
    );
    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

#[test]
fn audit_only_served_cells_matches_cli() {
    use serde_json::json;
    let stage = Stage::new();
    cli_json(&stage, &["cell", "create", "docs", "--documents", "--json"]);
    cli_json(&stage, &["cell", "create", "other", "--json"]);
    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);
    for cell in ["default", "docs", "other", "missing"] {
        let reply = app.write(
            &format!("{ACCESS}/verify"),
            &json!({"cell":cell}).to_string(),
        );
        if matches!(cell, "other" | "missing") {
            assert_eq!(reply.status, 404);
            continue;
        }
        assert_eq!(reply.status, 200, "{}", reply.body);
        let reference = cli_json(&stage, &["--cell", cell, "verify", "--json"]);
        for k in [
            "ok",
            "ops",
            "fts_ok",
            "replay_ok",
            "hash_chain_ok",
            "coverage",
            "awaits_catch_up",
        ] {
            assert_eq!(reply.json()[k], reference[k], "{cell} {k}");
        }
    }
    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

#[test]
fn model_commands_limit_inputs() {
    let stage = Stage::new();
    let mut command = stage.command(&["serve"]);
    command
        .env("ENGRAMMA_MODEL_DIR", stage.home.join("empty-models"))
        .env("ENGRAMMA_MODEL_BASE", "http://127.0.0.1:1");
    let server = Server::start_with(&stage, "serve", &mut command);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);
    let path = format!("{ACCESS}/models/pull");
    for body in [
        r#"{"id":"other"}"#,
        r#"{"id":"granite-embedding-97m-multilingual-r2","base":"invalid"}"#,
    ] {
        assert_eq!(app.write(&path, body).status, 400);
    }
    assert_eq!(
        app.write(&path, r#"{"id":"granite-embedding-97m-multilingual-r2"}"#)
            .status,
        500
    );
    let select = format!("{ACCESS}/models/use");
    assert_eq!(
        app.write(&select, r#"{"id":"granite-embedding-97m-multilingual-r2"}"#)
            .status,
        400
    );
    assert!(!stage.root.join("config.json").exists());
    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

/// The page tells of a following session what it serves NOW: a memory
/// given after its launch is in, one taken back is out.
#[test]
fn a_following_session_is_shown_with_the_memories_of_now() {
    use std::io::{BufRead as _, Write as _};
    let stage = Stage::new();
    cli_json(&stage, &["cell", "create", "studio", "--json"]);
    cli_json(&stage, &["cell", "create", "segreta", "--json"]);
    let key = common::provision(&stage.root, "cursor", "default", "");
    let mut mcp = std::process::Command::new(env!("CARGO_BIN_EXE_engramma"))
        .arg("--root")
        .arg(&stage.root)
        .args(["mcp", "--cells", "default", "--follow-grants"])
        .args(["--actor", "cursor", "--agent-key"])
        .arg(key)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = mcp.stdin.take().unwrap();
    let mut out = std::io::BufReader::new(mcp.stdout.take().unwrap());
    let mut say = |line: &str| writeln!(stdin, "{line}").unwrap();
    let mut answer = String::new();
    say(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}"#,
    );
    out.read_line(&mut answer).unwrap();
    say(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);

    let server = Server::start(&stage, "serve", &[]);
    server.printed("serve", "127.0.0.1");
    let app = App::enter(&server);
    let session = || {
        // the presence is announced right after the handshake, on its own
        let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
        loop {
            let view = app.get(&format!("{ACCESS}/grants")).json();
            let session = view["access"]["agents"][0]["sessions"][0].clone();
            if !session.is_null() {
                return session;
            }
            assert!(std::time::Instant::now() < until, "no session: {view}");
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    };
    let served = |s: &Value| -> Vec<String> {
        s["available"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["cell"].as_str().unwrap().to_string())
            .collect()
    };
    let now = session();
    assert_eq!(now["settings"]["follow_grants"], true, "{now}");
    assert_eq!(served(&now), ["default"], "{now}");
    let on = ["--tool", "cursor", "--on", "studio"];
    let give = [
        &["grants", "concede"][..],
        &on,
        &["--actions", "read", "--json"],
    ]
    .concat();
    cli_json(&stage, &give);
    let now = session();
    assert_eq!(served(&now), ["default", "studio"], "{now}");
    assert_eq!(now["available"][1]["actions"], serde_json::json!(["read"]));
    let take = stage.run(&[&["grants", "revoke"][..], &on].concat());
    assert!(take.status.success(), "{}", said(&take));
    assert_eq!(served(&session()), ["default"]);
    let _ = mcp.kill();
    let _ = mcp.wait();
}
