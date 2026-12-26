// SPDX-License-Identifier: Apache-2.0

//! v0.7.1: the stage of the suites that drive the real binary — a folder
//! of ours with a fake `HOME` and a root `engramma init` prepared, children
//! that end or serve, and the loopback client that reads every answer as
//! it comes. `app_ui.rs` includes it (`#[path = "common/stage.rs"]`), the
//! way `connect_machine.rs` and `update_server.rs` are included in this
//! directory. `serve.rs` still carries its own copy of the same stage —
//! wider: the `app:` banner, a command of the caller's, a second `serve`,
//! the discovery file — and moves here the next time it is touched: a fix
//! to the stage (a deadline, a zombie, a flaky `first_line`) is made once,
//! here. What this file holds is the trimmed stage, no more.
//!
//! Nothing here reaches the computer the suite runs on. Every child gets
//! the `HOME` of the stage and none of the machine's client configuration
//! ([`on_an_empty_computer`]). Every request goes through the suites'
//! loopback agent: no proxy of the environment, no redirect followed, no
//! status turned into an error, and no answer waited for longer than
//! ten seconds.

#![allow(dead_code)]

use std::io::{BufRead, BufReader, Read};
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::Value;

/// How long a child has to say its first line — or to end, when it is
/// meant to end. A server that died says why, and a command that hangs
/// is killed: a test fails, it never waits for good.
pub const DEADLINE: Duration = Duration::from_secs(30);
/// How long a signalled server has to end.
pub const STOP: Duration = Duration::from_secs(10);

/// The stage of a test: a folder of ours with a fake `HOME` and a root
/// that `engramma init` prepared. Every child gets that `HOME`.
pub struct Stage {
    /// The folder of the stage: it has to live as long as its server.
    pub dir: tempfile::TempDir,
    /// The `HOME` every child is given.
    pub home: PathBuf,
    /// The data root: the cell lives there.
    pub root: PathBuf,
    /// Isolated service unit directory so `launchctl`/`systemctl` are never called.
    pub service_dir: PathBuf,
}

impl Stage {
    /// A fresh stage, its root prepared by `engramma init`.
    pub fn new() -> Self {
        let dir = crate::common::test_dir();
        let (home, root, service_dir) = (
            dir.path().join("home"),
            dir.path().join("root"),
            dir.path().join("service-dir"),
        );
        std::fs::create_dir_all(&home).unwrap(/* t */);
        std::fs::create_dir_all(&root).unwrap(/* t */);
        std::fs::create_dir_all(&service_dir).unwrap(/* t */);
        let stage = Self {
            dir,
            home,
            root,
            service_dir,
        };
        let init = stage.run(&["init"]);
        assert!(
            init.status.success(),
            "`init` ended with {:?}: {}",
            init.status,
            said(&init)
        );
        stage
    }

    /// The binary on this root, under this `HOME`, with these arguments —
    /// and no other computer beside it ([`on_an_empty_computer`]).
    pub fn command(&self, args: &[&str]) -> Command {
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
    pub fn run(&self, args: &[&str]) -> Output {
        finish(self.command(args), args)
    }
}

/// A command that sees no computer but the `HOME` it is given — the four
/// `serve.rs` takes away, for the same reasons: where a client keeps its
/// configuration can be moved out of `HOME` by the environment, and the
/// models' root can point at the runner's.
pub fn on_an_empty_computer(command: &mut Command) {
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
pub struct Running(Child);

impl Running {
    /// Start the command: no stdin, its stdout piped, its stderr as given.
    pub fn spawn(command: &mut Command, stderr: Stdio) -> Self {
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
/// killed.
pub fn finish(mut command: Command, what: &[&str]) -> Output {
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
pub fn drain<R: Read + Send + 'static>(pipe: R) -> JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut pipe = pipe;
        let mut taken = Vec::new();
        let _ = pipe.read_to_end(&mut taken);
        taken
    })
}

/// How a child ended, waiting no longer than `limit`: `None` while it
/// still runs.
pub fn ended(child: &mut Child, limit: Duration) -> Option<std::process::ExitStatus> {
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
pub fn said(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// A child of the binary that serves. Its stdout lines arrive on a
/// channel — a reader thread sends them, so nobody blocks on a child that
/// died — and its stderr goes to a file the failures quote. Dropping it
/// kills the child: nothing is left running, however a test ends.
pub struct Server {
    child: Running,
    pid: u32,
    err: PathBuf,
    /// The first line it printed.
    pub banner: String,
    /// `http://127.0.0.1:<port>`: where it answers.
    pub base: String,
    /// The port it bound: the cookie's name carries it.
    pub port: u16,
    /// The token of the banner: the way in, good once.
    pub token: String,
}

impl Server {
    /// Start `serve` and take its banner.
    pub fn start(stage: &Stage) -> Self {
        let nth = SERVERS.fetch_add(1, Ordering::Relaxed);
        let err = stage.dir.path().join(format!("serve-{nth}.stderr"));
        let said_to = std::fs::File::create(&err).unwrap(/* t */);
        let (tx, lines) = mpsc::channel();
        // under its guard from the first moment: a failure while the
        // banner is read must not leave the server behind
        let mut command = stage.command(&["serve"]);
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

    /// The banner, as this build must print it: `serve: http://127.0.0.1:
    /// <port>/enter?token=<64 hex>`, and the whole line is that.
    pub fn printed(&self) {
        assert_eq!(
            self.banner,
            format!(
                "serve: http://127.0.0.1:{}/enter?token={}",
                self.port, self.token
            ),
            "the first line of stdout"
        );
        assert!(is_hex_256(&self.token), "{}", self.token);
    }

    /// Make sure it serves: a stranger at the API gets the 401 of the
    /// fence and the gate.
    pub fn serving(&self) {
        let answered = get(&format!("{}/api/v1/capabilities", self.base));
        assert_eq!(
            answered.status, 401,
            "it must be serving: {} {}",
            answered.status, answered.body
        );
    }

    /// Send it a signal.
    pub fn signal(&self, signal: i32) {
        // SAFETY: the pid is a child of this process, alive a moment ago.
        assert_eq!(unsafe { libc::kill(self.pid as i32, signal) }, 0);
    }

    /// Make sure it serves, signal it, and wait for its clean end (at
    /// most [`STOP`]): how it ended.
    pub fn stop(mut self, signal: i32) -> std::process::ExitStatus {
        self.serving();
        self.signal(signal);
        ended(&mut self.child, STOP).unwrap_or_else(|| {
            panic!(
                "the server did not end within {STOP:?} after signal {signal}: {}",
                std::fs::read_to_string(&self.err).unwrap_or_default()
            )
        })
    }
}

/// The servers started so far: each leaves its stderr in a file of its own.
static SERVERS: AtomicUsize = AtomicUsize::new(0);

/// The first line of a server's stdout, within [`DEADLINE`] — or the test
/// fails, with the child's stderr when it died first.
pub fn first_line(child: &mut Child, lines: &Receiver<String>, err: &Path) -> String {
    let until = Instant::now() + DEADLINE;
    loop {
        match lines.recv_timeout(Duration::from_millis(20)) {
            Ok(line) => return line,
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {}
        }
        if let Some(status) = child.try_wait().unwrap(/* t */) {
            panic!(
                "the server ended with {status} before a banner: {}",
                std::fs::read_to_string(err).unwrap_or_default()
            );
        }
        if Instant::now() >= until {
            panic!(
                "no banner within {DEADLINE:?}: {}",
                std::fs::read_to_string(err).unwrap_or_default()
            );
        }
    }
}

/// Where the banner says the way in is: the base (`http://…`, with the
/// port), the port, the token.
pub fn way_in(banner: &str) -> (String, u16, String) {
    let url = banner
        .trim()
        .strip_prefix("serve: ")
        .unwrap_or_else(|| panic!("unexpected banner: {banner}"));
    let (authority, rest) = url
        .strip_prefix("http://")
        .and_then(|after| after.split_once('/'))
        .unwrap_or_else(|| panic!("unexpected banner: {banner}"));
    let port = authority
        .rsplit_once(':')
        .and_then(|(_, port)| port.parse::<u16>().ok())
        .unwrap_or_else(|| panic!("unexpected banner: {banner}"));
    let token = rest
        .strip_prefix("enter?token=")
        .unwrap_or_else(|| panic!("unexpected banner: {banner}"))
        .to_string();
    (format!("http://{authority}"), port, token)
}

/// Whether a text is 256 bits in hex: the token of a way in, or its cookie.
pub fn is_hex_256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

// ---------------------------------------------------------------------------
// loopback HTTP: every answer read as it comes
// ---------------------------------------------------------------------------

/// What an answer says, read to its end.
pub struct Answer {
    /// The status, as a number.
    pub status: u16,
    /// The headers, as they came.
    pub headers: ureq::http::HeaderMap,
    /// The whole body, as text.
    pub body: String,
}

impl Answer {
    /// A header as text, if it is there and it is text.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|value| value.to_str().ok())
    }

    /// The body as JSON.
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|e| panic!("not JSON ({e}): {}", self.body))
    }

    /// The refusal the body carries — the one shape,
    /// `{"error":{"code":…,"message":…}}` and nothing else — with this
    /// status and this code, as JSON. Back comes the message.
    pub fn refusal(&self, status: u16, code: &str) -> String {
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

    /// Whether the answer is the page of the interface: it is not, when
    /// the first markup of an HTML document is nowhere in it.
    pub fn is_html(&self) -> bool {
        self.body.contains("<!doctype html") || self.body.contains("<html")
    }
}

/// The agent of every request — a fresh one each time, dropped with the
/// answer: the suites' loopback agent (`common::loopback_agent`: no
/// redirect, no status turned into an error, no proxy of the
/// environment, and no answer waited for longer than 10 s).
pub fn still() -> ureq::Agent {
    crate::common::loopback_agent()
}

/// A GET as a stranger sends it.
pub fn get(url: &str) -> Answer {
    get_with(url, &[])
}

/// A GET with headers of its own (a cookie). The path is sent as it is
/// written — the client decodes nothing of it.
pub fn get_with(url: &str, headers: &[(&str, &str)]) -> Answer {
    let agent = still();
    let mut request = agent.get(url).header("Connection", "close");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    read(request.call().unwrap(/* t */))
}

/// A HEAD, with headers of its own: what the GET answers, without a body.
pub fn head_with(url: &str, headers: &[(&str, &str)]) -> Answer {
    let agent = still();
    let mut request = agent.head(url).header("Connection", "close");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    read(request.call().unwrap(/* t */))
}

/// A POST with no body of note, with headers of its own.
pub fn post(url: &str, headers: &[(&str, &str)]) -> Answer {
    let agent = still();
    let mut request = agent.post(url).header("Connection", "close");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    read(request.send_empty().unwrap(/* t */))
}

/// An answer read to its end: the status, the headers, the body.
pub fn read(mut response: ureq::http::Response<ureq::Body>) -> Answer {
    let status = response.status().as_u16();
    let headers = std::mem::take(response.headers_mut());
    let body = response.body_mut().read_to_string().unwrap_or_default();
    Answer {
        status,
        headers,
        body,
    }
}
