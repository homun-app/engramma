// SPDX-License-Identifier: Apache-2.0

//! v0.7.1: the interface of the app, inside the binary — the real binary
//! on the loopback, under a fake `HOME`, as `serve.rs` drives it (whose
//! stage, server and loopback client are copied here, trimmed to what
//! this file asks: that file's are its own). The binary serves what its
//! build baked from `app/dist/`: the page at every route of the app, its
//! hashed files kept for good, everything behind the session, under the
//! CSP the API already answers with — which does not move.
//!
//! A binary built without `app/dist/` carries no interface: the tests
//! that need one SKIP there, each with one line in the log
//! (`ENGRAMMA_APP_UI=0`, what the build script baked), as the model tests
//! skip under `ENGRAMMA_SKIP_MODEL_TESTS=1` — never a silent green, and
//! never a red for a page nobody built. What needs the server and not the
//! page runs all the same.

mod common;

use std::io::{BufRead, BufReader, Read};
use std::ops::{Deref, DerefMut};
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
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

/// The closed CSP of the server: the const `CSP` of `serve`, written out
/// as the in-process tests write it (a binary exports nothing). The exact
/// string the fence answers with on every route — this task does not move
/// it: the interface fits the CSP it found.
const CSP: &str = concat!(
    "default-src 'none'; style-src 'self'; form-action 'self'; frame-ancestors 'none'; ",
    "base-uri 'none'; script-src 'self'; img-src 'self' data:; connect-src 'self'",
);

/// How the build types the three files it bakes today, by their extension.
const HTML: &str = "text/html; charset=utf-8";
const JAVASCRIPT: &str = "text/javascript; charset=utf-8";
const CSS: &str = "text/css; charset=utf-8";

/// How a hashed file of the interface is kept: its name changes with its
/// content, so it never grows stale.
const IMMUTABLE: &str = "public, max-age=31536000, immutable";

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

    /// The binary on this root, under this `HOME`, with these arguments —
    /// and no other computer beside it ([`on_an_empty_computer`]).
    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_engramma"));
        command
            .arg("--root")
            .arg(&self.root)
            .env("HOME", &self.home)
            .args(args);
        on_an_empty_computer(&mut command);
        command
    }

    /// A command that is meant to end: its output.
    fn run(&self, args: &[&str]) -> Output {
        finish(self.command(args), args)
    }
}

/// A command that sees no computer but the `HOME` it is given — the four
/// `serve.rs` takes away, for the same reasons.
fn on_an_empty_computer(command: &mut Command) {
    command
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("COPILOT_HOME")
        .env_remove("CLAUDE_CONFIG_DIR")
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
/// killed.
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
fn ended(child: &mut Child, limit: Duration) -> Option<std::process::ExitStatus> {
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
    /// `http://127.0.0.1:<port>`: where it answers.
    base: String,
    port: u16,
    token: String,
}

impl Server {
    /// Start `serve` and take its banner.
    fn start(stage: &Stage) -> Self {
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
    fn printed(&self) {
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

    /// Make sure it serves, signal it, and wait for its clean end (at
    /// most [`STOP]`): how it ended.
    fn stop(mut self, signal: i32) -> std::process::ExitStatus {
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
fn first_line(child: &mut Child, lines: &Receiver<String>, err: &std::path::Path) -> String {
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
fn way_in(banner: &str) -> (String, u16, String) {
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

fn is_hex_256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Come in through the banner's token — good once: the cookie of the
/// session, as the server set it.
fn let_in(server: &Server) -> String {
    let spent = get(&format!("{}/enter?token={}", server.base, server.token));
    assert_eq!(spent.status, 303, "{}", spent.body);
    let name = format!("engramma_app_{}=", server.port);
    let secret = spent
        .header("set-cookie")
        .and_then(|set| set.strip_prefix(&name))
        .and_then(|rest| rest.split(';').next())
        .unwrap_or_else(|| panic!("the cookie of a session: {}", spent.body));
    format!("{name}{secret}")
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

    /// Whether the answer is the page of the interface: it is not, when
    /// the first markup of an HTML document is nowhere in it.
    fn is_html(&self) -> bool {
        self.body.contains("<!doctype html") || self.body.contains("<html")
    }
}

/// The agent of every request — a fresh one each time, dropped with the
/// answer: the suites' loopback agent (`common::loopback_agent`: no
/// redirect, no status turned into an error, no proxy of the
/// environment, and no answer waited for longer than 10 s).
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

/// A HEAD, with headers of its own: what the GET answers, without a body.
fn head_with(url: &str, headers: &[(&str, &str)]) -> Answer {
    let agent = still();
    let mut request = agent.head(url).header("Connection", "close");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    read(request.call().unwrap(/* t */))
}

/// A POST with no body of note, with headers of its own.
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
// the interface, or its absence
// ---------------------------------------------------------------------------

/// Whether the test named was SKIPPED: `true` — after ONE line on
/// stderr — when the binary carries no interface, because it was built
/// without `app/dist/` (`cargo build` alone). Said, never silent: the
/// harness captures the stderr of a pass, so `-- --nocapture` shows the
/// line, as the model tests' skip shows theirs.
fn skipped(test: &str) -> bool {
    if common::carries_the_interface() {
        return false;
    }
    eprintln!(
        "ENGRAMMA_APP_UI=0: skipping {test}: this binary carries no app interface \
         (build it first — in app/, `npm ci && npm run build`)"
    );
    true
}

/// The `/assets/…` address in `attr` of the first `<tag>` of the page —
/// read from the index the SERVER answered, never written by hand: the
/// hash in the name changes at every build.
fn asset_of<'a>(html: &'a str, tag: &str, attr: &str) -> &'a str {
    let opening = html
        .split(tag)
        .nth(1)
        .unwrap_or_else(|| panic!("no {tag} in the page: {html}"))
        // the opening tag alone: its attributes end at its `>`
        .split('>')
        .next()
        .unwrap_or_default();
    opening
        .split(attr)
        .nth(1)
        .and_then(|after| after.split('"').next())
        .unwrap_or_else(|| panic!("no {attr} on the {tag}: {html}"))
}

/// Every value of `attr="…"` in the page, in its order.
fn attributes<'a>(html: &'a str, attr: &str) -> Vec<&'a str> {
    html.split(&format!("{attr}=\""))
        .skip(1)
        .filter_map(|after| after.split('"').next())
        .collect()
}

/// Whether two JSON values say the same thing: maps by key (each key of
/// one in the other), arrays in order, and NUMBERS BY VALUE — the copy is
/// printed by JavaScript, where a `1.0` of the server is a `1`. `road` is
/// the way to the value, so the first difference says where it is.
fn same_json(copy: &Value, served: &Value, road: &str) -> Result<(), String> {
    let here = |said: String| format!("{road}: {said}");
    match (copy, served) {
        (Value::Null, Value::Null) => Ok(()),
        (Value::Bool(a), Value::Bool(b)) if a == b => Ok(()),
        (Value::String(a), Value::String(b)) if a == b => Ok(()),
        (Value::Number(a), Value::Number(b)) => {
            // two integers as what they are; the rest as the numbers they
            // spell — `1` and `1.0` are one
            let same = match (a.as_i64(), b.as_i64()) {
                (Some(x), Some(y)) => x == y,
                _ => a.as_f64() == b.as_f64(),
            };
            if same {
                Ok(())
            } else {
                Err(here(format!("the copy says {a}, the server {b}")))
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                return Err(here(format!("{} entries against {}", a.len(), b.len())));
            }
            a.iter()
                .zip(b)
                .enumerate()
                .try_for_each(|(i, (x, y))| same_json(x, y, &format!("{road}[{i}]")))
        }
        (Value::Object(a), Value::Object(b)) => {
            // the same keys on both sides, before anything is compared
            if let Some(key) = a.keys().find(|key| !b.contains_key(*key)) {
                return Err(here(format!("`{key}` is in the copy, not in the server")));
            }
            if let Some(key) = b.keys().find(|key| !a.contains_key(*key)) {
                return Err(here(format!("`{key}` is in the server, not in the copy")));
            }
            a.iter()
                .try_for_each(|(key, x)| same_json(x, &b[key], &format!("{road}.{key}")))
        }
        (a, b) => Err(here(format!("{} against {}", kind(a), kind(b)))),
    }
}

fn kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "an array",
        Value::Object(_) => "an object",
    }
}

// ---------------------------------------------------------------------------
// the page, behind the session, under the CSP
// ---------------------------------------------------------------------------

#[test]
fn index_is_served_with_the_closed_csp() {
    if skipped("index_is_served_with_the_closed_csp") {
        return;
    }
    let stage = Stage::new();
    let server = Server::start(&stage);
    server.printed();
    let cookie = let_in(&server);
    let with_cookie = [("Cookie", cookie.as_str())];
    let at = format!("{}/", server.base);

    let answer = get_with(&at, &with_cookie);
    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!(answer.header("content-type"), Some(HTML), "{}", answer.body);
    assert_eq!(
        answer.header("content-security-policy"),
        Some(CSP),
        "the CSP of the Constraints: the server's own, not one directive wider"
    );
    assert_eq!(answer.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(answer.header("referrer-policy"), Some("no-referrer"));
    assert_eq!(
        answer.header("cache-control"),
        Some("no-store"),
        "the index is never stored: a new build is a new page"
    );
    assert!(
        answer.body.starts_with("<!doctype html>"),
        "the built page: {}",
        answer.body
    );
    assert!(
        answer.body.contains("<html lang=\"en\">"),
        "the page declares its language: {}",
        answer.body
    );

    // a HEAD is the GET it is: the same headers, and no body
    let head = head_with(&at, &with_cookie);
    assert_eq!(head.status, 200);
    assert_eq!(head.header("content-type"), Some(HTML));
    assert_eq!(head.header("content-security-policy"), Some(CSP));
    assert_eq!(head.header("cache-control"), Some("no-store"));
    assert!(head.body.is_empty(), "a HEAD has no body: {}", head.body);

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

#[test]
fn hashed_assets_are_immutable() {
    if skipped("hashed_assets_are_immutable") {
        return;
    }
    let stage = Stage::new();
    let server = Server::start(&stage);
    server.printed();
    let cookie = let_in(&server);
    let with_cookie = [("Cookie", cookie.as_str())];
    let index = get_with(&format!("{}/", server.base), &with_cookie);
    assert_eq!(index.status, 200, "{}", index.body);

    // the names are the ones the index the server answered carries: they
    // change at every build, and none is written here
    let script = asset_of(&index.body, "<script", "src=\"");
    let stylesheet = asset_of(&index.body, "<link", "href=\"");
    assert_ne!(script, stylesheet, "{}", index.body);
    for (what, path, mime) in [
        ("the script", script, JAVASCRIPT),
        ("the stylesheet", stylesheet, CSS),
    ] {
        assert!(
            path.starts_with("/assets/"),
            "{what} is a hashed file of the interface: {path}"
        );
        let answer = get_with(&format!("{}{path}", server.base), &with_cookie);
        assert_eq!(answer.status, 200, "{what}: {}", answer.body);
        assert_eq!(answer.header("content-type"), Some(mime), "{what}");
        assert_eq!(
            answer.header("cache-control"),
            Some(IMMUTABLE),
            "{what}: its name carries its content"
        );
        assert!(!answer.body.is_empty(), "{what}");
        // closed like every answer
        assert_eq!(
            answer.header("content-security-policy"),
            Some(CSP),
            "{what}"
        );
        assert_eq!(
            answer.header("x-content-type-options"),
            Some("nosniff"),
            "{what}"
        );
    }

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

#[test]
fn history_routes_fall_back_to_index() {
    if skipped("history_routes_fall_back_to_index") {
        return;
    }
    let stage = Stage::new();
    let server = Server::start(&stage);
    server.printed();
    let cookie = let_in(&server);
    let with_cookie = [("Cookie", cookie.as_str())];
    let index = get_with(&format!("{}/", server.base), &with_cookie);
    assert_eq!(index.status, 200, "{}", index.body);

    // the routes of the app — the History API, a reload on any of them —
    // answer the index: the page's own router reads the address
    for path in ["/queue", "/notes/01ABC"] {
        let answer = get_with(&format!("{}{path}", server.base), &with_cookie);
        assert_eq!(answer.status, 200, "{path}: {}", answer.body);
        assert_eq!(answer.header("content-type"), Some(HTML), "{path}");
        assert_eq!(answer.header("cache-control"), Some("no-store"), "{path}");
        assert_eq!(
            answer.header("content-security-policy"),
            Some(CSP),
            "{path}"
        );
        assert_eq!(
            answer.body, index.body,
            "{path}: the index, and nothing else"
        );
    }

    // no route of the app writes: another method is 405, in the one shape
    // — never the index
    for path in ["/", "/queue", "/notes/01ABC"] {
        let answer = post(&format!("{}{path}", server.base), &with_cookie);
        assert_eq!(
            answer.refusal(405, "NOT_FOUND"),
            "no such route for this method",
            "{path}"
        );
    }

    // under the API nothing changed: an unknown path is a 404 in the one
    // shape — in session or out of it — and never the index, a dot in the
    // path or not
    for path in ["/api/v1/nope", "/api/v1/nope.js"] {
        let answer = get_with(&format!("{}{path}", server.base), &with_cookie);
        assert_eq!(
            answer.refusal(404, "NOT_FOUND"),
            "no such route",
            "{path}: {}",
            answer.body
        );
        assert!(!answer.is_html(), "{path}: {}", answer.body);
        assert_eq!(answer.header("cache-control"), Some("no-store"), "{path}");
        let stranger = get(&format!("{}{path}", server.base));
        assert_eq!(
            stranger.refusal(401, "UNAUTHORIZED"),
            "No session: open the address that engramma app prints",
            "{path}"
        );
    }

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

#[test]
fn index_needs_the_session() {
    if skipped("index_needs_the_session") {
        return;
    }
    let stage = Stage::new();
    let server = Server::start(&stage);
    server.printed();

    // without a cookie the way in is said, in the one shape — and the
    // page is not: the words name `engramma app`, the shape is JSON's
    let stranger = get(&format!("{}/", server.base));
    assert_eq!(
        stranger.refusal(401, "UNAUTHORIZED"),
        "No session: open the address that engramma app prints"
    );
    assert!(stranger.body.contains("engramma app"), "{}", stranger.body);
    assert!(!stranger.is_html(), "not the interface: {}", stranger.body);

    // and a forged cookie is no cookie, on every route of the app and on
    // the index by its own name
    let forged = format!("engramma_app_{}={}", server.port, "0".repeat(64));
    for path in ["/", "/queue", "/notes/01ABC", "/index.html", "/favicon.ico"] {
        let answer = get_with(
            &format!("{}{path}", server.base),
            &[("Cookie", forged.as_str())],
        );
        assert_eq!(
            answer.refusal(401, "UNAUTHORIZED"),
            "No session: open the address that engramma app prints",
            "{path}"
        );
        assert!(!answer.is_html(), "{path}: {}", answer.body);
    }

    // in session: the page — and so the name of a hashed file…
    let cookie = let_in(&server);
    let with_cookie = [("Cookie", cookie.as_str())];
    let index = get_with(&format!("{}/", server.base), &with_cookie);
    assert_eq!(index.status, 200, "{}", index.body);
    let script = asset_of(&index.body, "<script", "src=\"");

    // …which a stranger is answered as little as the page: nothing of the
    // interface reaches anyone without the session
    let stranger = get(&format!("{}{script}", server.base));
    assert_eq!(
        stranger.refusal(401, "UNAUTHORIZED"),
        "No session: open the address that engramma app prints",
        "{script}"
    );
    let file = get_with(&format!("{}{script}", server.base), &with_cookie);
    assert_eq!(file.status, 200, "{}", file.body);
    assert_ne!(stranger.body, file.body, "the stranger got the file");

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

#[test]
fn no_inline_script_or_style() {
    if skipped("no_inline_script_or_style") {
        return;
    }
    let stage = Stage::new();
    let server = Server::start(&stage);
    server.printed();
    let cookie = let_in(&server);
    let index = get_with(&format!("{}/", server.base), &[("Cookie", cookie.as_str())]);
    assert_eq!(index.status, 200, "{}", index.body);

    // read as text, as the browser will read it: no inline style — a
    // class, or the stylesheet of the build — and no inline script
    assert!(
        !index.body.contains("<style"),
        "the CSP allows no <style>: {}",
        index.body
    );
    assert!(
        !index.body.contains("style="),
        "the CSP allows no style attribute: {}",
        index.body
    );
    for script in index.body.split("<script").skip(1) {
        let opening = script.split('>').next().unwrap_or_default();
        assert!(
            opening.contains(" src=\""),
            "a script without a src is inline, and the CSP forbids it: {script}"
        );
    }
    // and nothing from elsewhere: every src and every href is the server's
    // own — a hashed file of the interface
    for value in attributes(&index.body, "src")
        .into_iter()
        .chain(attributes(&index.body, "href"))
    {
        assert!(
            value.starts_with("/assets/"),
            "the page loads from here and from nowhere else: {value}"
        );
    }

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

#[test]
fn a_missing_file_is_a_404_not_the_index() {
    if skipped("a_missing_file_is_a_404_not_the_index") {
        return;
    }
    let stage = Stage::new();
    let server = Server::start(&stage);
    server.printed();
    let cookie = let_in(&server);
    let with_cookie = [("Cookie", cookie.as_str())];

    // a file that is not there — the icon no build writes yet, a hashed
    // name nobody built — is a 404 in the one shape: an HTML 200 would be
    // a lie the browser tries to decode
    for path in ["/favicon.ico", "/assets/nope.js", "/assets/nope.css"] {
        let answer = get_with(&format!("{}{path}", server.base), &with_cookie);
        assert_eq!(
            answer.refusal(404, "NOT_FOUND"),
            "no such route",
            "{path}: {}",
            answer.body
        );
        assert!(!answer.is_html(), "{path}: {}", answer.body);
    }

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

// ---------------------------------------------------------------------------
// the copy of the OpenAPI document — whatever the binary carries
// ---------------------------------------------------------------------------

#[test]
fn openapi_copy_is_current() {
    // this one needs the server and not the page: it runs all the same
    let stage = Stage::new();
    let server = Server::start(&stage);
    server.printed();
    let cookie = let_in(&server);
    let answer = get_with(
        &format!("{}/api/v1/openapi.json", server.base),
        &[("Cookie", cookie.as_str())],
    );
    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!(answer.header("content-type"), Some("application/json"));
    let served: Value = serde_json::from_str(&answer.body).unwrap(/* t */);

    // the copy the app is built with, in the repository: not there is a
    // red, never a skip
    let copy_at = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/openapi.json");
    let copy: Value = serde_json::from_slice(
        &std::fs::read(&copy_at)
            .unwrap_or_else(|e| panic!("{}: {e} — run `npm run openapi` in app/", copy_at.display())),
    )
    .unwrap(/* t */);
    if let Err(said) = same_json(&copy, &served, "the document") {
        panic!(
            "app/openapi.json is not the document the server answers — run \
             `npm run openapi` in app/ and commit the copy: {said}"
        );
    }

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}
