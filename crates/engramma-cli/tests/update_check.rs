// SPDX-License-Identifier: Apache-2.0

//! v0.7.0.1: the update check and its notice, from the command line —
//! where it prints (stderr, a terminal, never `mcp` or `--json`), how often
//! it asks (a completed check a day, in `<root>/update-check.json`), that it
//! never makes a command slow, that it is silent when it cannot know, and
//! the two switches that turn it off. Every proof speaks with a server of
//! its own on the loopback (`common/update_server.rs`), under a fake HOME:
//! GitHub is never reached, and the real root is never read.
//!
//! A terminal here is a pseudo-terminal on **stderr alone**
//! (`pty::Pty::on_stderr`): stdout is a pipe of its own, so a proof can say
//! that the notice went to one and not to the other.
//!
//! The command that starts a check does not wait for it: it leaves it
//! behind (`engramma self update --check`, in a process of its own) and
//! says nothing; the notice is for the command after, which reads the file.
//! So a proof runs a command, waits for the file, and runs another.

mod common;
#[path = "common/connect_machine.rs"]
mod machine;
#[path = "common/pty.rs"]
mod pty;
#[path = "common/update_server.rs"]
mod server;

use std::os::unix::fs::PermissionsExt as _;
use std::time::{Duration, Instant};

use engramma_sync::protocol::PROTOCOL_VERSION;
use machine::{Lossy as _, Machine, read_json};
use serde_json::{Value, json};
use server::{Mode, Release, Server, dead_port, newer_than, tag_of};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const CHECK: &str = "ENGRAMMA_NO_UPDATE_CHECK";
const SYNC: &str = "this version changes the sync rules: update every device";

/// The first line of the notice, for a release.
fn notice(version: &str) -> String {
    format!("engramma {version} is out (you have {VERSION}) — run: engramma self update")
}

/// A machine with a data root (as `engramma init` makes one) and a server
/// answering with these releases.
fn staged(releases: Vec<Release>) -> (Machine, Server) {
    let m = Machine::new();
    m.ok(&["init"]);
    (m, Server::start(Mode::List(releases)))
}

/// The cache of the update check, in the machine's root.
fn cache_of(m: &Machine) -> std::path::PathBuf {
    m.home.join(".engramma").join("update-check.json")
}

/// What a terminal shows, without the carriage returns a terminal adds.
fn shown(text: &str) -> String {
    text.replace("\r\n", "\n").trim().to_string()
}

/// Run the command with stderr on a terminal and stdout on a pipe: both,
/// as text, and whether it ended well.
fn under_a_terminal(m: &Machine, api: &str, args: &[&str]) -> (String, String, bool) {
    let mut cmd = m.update_cmd(api);
    cmd.args(args).env("TERM", "xterm");
    let ended = pty::Pty::on_stderr(&mut cmd).finish_both();
    (ended.said(), shown(&ended.terminal), ended.status.success())
}

/// Run a command under a terminal on every stream, wait (when there is
/// something to wait for) until it shows `ready`, leave it `for_a_while`
/// longer, then stop it: what it showed. It must not have died on an error.
fn serving(
    m: &Machine,
    api: &str,
    args: &[&str],
    ready: Option<&str>,
    for_a_while: Duration,
) -> String {
    let mut cmd = m.update_cmd(api);
    cmd.args(args).env("TERM", "xterm");
    let tty = pty::Pty::spawn(&mut cmd);
    if let Some(ready) = ready {
        tty.wait_for(ready, Duration::from_secs(90));
    }
    std::thread::sleep(for_a_while);
    let out = tty.output();
    let ended = tty.stop();
    assert!(
        !out.contains("engramma: "),
        "`{args:?}` died on an error: {}",
        shown(&ended.terminal)
    );
    shown(&out)
}

/// Wait until a check completed after `after`: the file the one left
/// behind wrote.
fn wait_for_the_file(path: &std::path::Path, after: u64) -> Value {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Ok(file) = read_json_quiet(path)
            && let Some(at) = file["checked_at"].as_u64()
            && at > after
        {
            return file;
        }
        assert!(
            Instant::now() < deadline,
            "the check left behind did not end"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A JSON file as text, parsed — `Err` when it is not there (yet).
fn read_json_quiet(path: &std::path::Path) -> Result<Value, ()> {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .ok_or(())
}

/// Wait until the server got `n` requests.
fn wait_until_asked(s: &Server, n: usize) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while s.requests().len() < n {
        assert!(
            Instant::now() < deadline,
            "{} of {n} requests arrived",
            s.requests().len()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Wait until `n` connections the server left hanging went away.
fn wait_until_gone(s: &Server, n: usize) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while s.gone() < n {
        assert!(
            Instant::now() < deadline,
            "{} of {n} checks left behind ended",
            s.gone()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Move the instants of the cache back in time.
fn age_the_file(m: &Machine, back: u64) {
    let path = cache_of(m);
    let mut v = read_json(&path);
    for key in ["checked_at", "attempted_at"] {
        if let Some(at) = v[key].as_u64() {
            v[key] = json!(at - back);
        }
    }
    std::fs::write(&path, serde_json::to_vec_pretty(&v).unwrap(/* t */)).unwrap(/* t */);
}

/// The shortest of a few runs: the time of a command at its best.
/// `before` runs first, every time.
fn quickest(before: impl Fn(), run: impl Fn() -> Duration) -> Duration {
    let mut best = Duration::MAX;
    for _ in 0..5 {
        before();
        let took = run();
        if took < best {
            best = took;
        }
    }
    best
}

/// What `connect --status` prints, with this environment on it.
fn status_of(m: &Machine, s: &Server, env: &[(&str, &str)]) -> String {
    let out = m.update_run(&s.api(), &["connect", "--status"], env);
    assert!(out.status.success(), "{}", out.stderr_lossy());
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// A completed check stands a day in the root — `0600`, with the answer —
/// and the commands after it read the file: one request, however many run.
/// The command that starts it says nothing and waits nothing: the notice
/// is for the command after. Twenty-five hours later the file is stale, and
/// one more request is made (a conditional one: a `304` keeps the list).
#[test]
fn update_check_runs_at_most_once_a_day() {
    let newer = newer_than(VERSION);
    let (m, s) = staged(vec![Release::new(&tag_of(&newer))]);
    let cache = cache_of(&m);
    assert!(!cache.exists(), "no check, no file");

    // the first command of the day leaves a check behind, and says nothing:
    // stdout and stderr are its own
    let (out, err, ok) = under_a_terminal(&m, &s.api(), &["cell", "list"]);
    assert!(ok);
    assert_eq!(out, "default  memory\n", "stdout is the command's own");
    assert!(err.is_empty(), "nothing is known yet: {err}");

    // the check ends by itself: one request, and the file with the answer
    let file = wait_for_the_file(&cache_of(&m), 0);
    let asked = s.api_requests();
    assert_eq!(asked.len(), 1, "one request: {asked:?}");
    assert_eq!(asked[0].method, "GET");
    assert_eq!(
        asked[0].path,
        "/api/v3/repos/homun-app/engramma/releases?per_page=10"
    );
    assert_eq!(
        asked[0].header("user-agent"),
        Some(format!("engramma/{VERSION}").as_str())
    );
    assert!(
        asked[0].header("authorization").is_none(),
        "nothing of anybody's travels"
    );
    assert_eq!(
        asked[0].header("if-none-match"),
        None,
        "the first time there is no tag"
    );

    // the file: the person's alone, with the answer
    assert_eq!(
        std::fs::metadata(&cache).unwrap(/* t */).permissions().mode() & 0o777,
        0o600
    );
    assert!(file["checked_at"].is_u64(), "{file}");
    assert!(file["attempted_at"].is_u64(), "{file}");
    assert_eq!(file["releases"][0]["version"], newer);
    let etag = file["etag"].as_str().unwrap(/* t */).to_string();
    assert!(etag.starts_with("W/\"list-"), "a tag of the answer: {file}");

    // the day: read, not asked over — and said from now on, on stderr only
    for _ in 0..2 {
        let (out, err, ok) = under_a_terminal(&m, &s.api(), &["cell", "list"]);
        assert!(ok);
        assert_eq!(out, "default  memory\n");
        assert_eq!(err, notice(&newer));
    }
    let v = m.update_json(&s.api(), &["connect", "--status"], &[]);
    assert_eq!(v["update"]["state"], "outdated", "{v}");
    assert_eq!(v["update"]["latest"], newer);
    assert_eq!(v["update"]["current"], VERSION);
    assert!(v["update"]["checked_at"].is_u64(), "{v}");
    assert_eq!(s.api_requests().len(), 1, "the day: no request more");

    // twenty-five hours later: stale, one request more — conditional
    age_the_file(&m, 25 * 60 * 60);
    let aged = read_json(&cache)["checked_at"].as_u64().unwrap(/* t */);
    let (out, err, ok) = under_a_terminal(&m, &s.api(), &["cell", "list"]);
    assert!(ok);
    assert_eq!(out, "default  memory\n");
    assert_eq!(
        err,
        notice(&newer),
        "what the old file said is said while the new check is on its way"
    );
    let file = wait_for_the_file(&cache_of(&m), aged);
    let asked = s.api_requests();
    assert_eq!(asked.len(), 2, "{asked:?}");
    assert_eq!(asked[1].header("if-none-match"), Some(etag.as_str()));
    assert_eq!(
        file["releases"][0]["version"], newer,
        "a 304 keeps the list"
    );
    assert!(
        file["checked_at"].as_u64().unwrap(/* t */) > aged + 24 * 60 * 60,
        "and the file is fresh again: {file}"
    );
}

/// The check left behind is the same command on the same root — the root
/// the command was given, not the one of HOME.
#[test]
fn the_check_left_behind_reads_the_root_it_was_given() {
    let newer = newer_than(VERSION);
    let m = Machine::new();
    let s = Server::start(Mode::List(vec![Release::new(&tag_of(&newer))]));
    let root = m.home.join("a root of its own");
    m.cmd()
        .args(["--root", root.to_str().unwrap(/* t */), "init"])
        .output()
        .expect(/* t */ "the CLI runs");
    let mut cmd = m.update_cmd(&s.api());
    cmd.args(["--root", root.to_str().unwrap(/* t */), "cell", "list"])
        .env("TERM", "xterm");
    let ended = pty::Pty::on_stderr(&mut cmd).finish_both();
    assert!(ended.status.success(), "{}", ended.said());
    assert!(ended.terminal.trim().is_empty());
    let file = root.join("update-check.json");
    assert_eq!(
        wait_for_the_file(&file, 0)["releases"][0]["version"],
        newer,
        "in the root it was given"
    );
    assert!(
        !m.home.join(".engramma").exists(),
        "and the root of HOME is not born for it"
    );
}

/// Never in the commands a program reads — `--json`, an MCP server — nor
/// in the ones that do not end (`sync serve`, the review page, the
/// mailbox): nothing is printed, and nothing is asked — not even behind.
#[test]
fn update_check_never_prints_in_mcp_or_json() {
    let newer = newer_than(VERSION);
    let (m, s) = staged(vec![Release::new(&tag_of(&newer))]);

    // --json under a terminal: the answer alone, and no request at all
    for args in [
        vec!["cell", "list", "--json"],
        vec!["search", "zzz", "--json"],
    ] {
        let (out, err, ok) = under_a_terminal(&m, &s.api(), &args);
        assert!(ok, "`{args:?}`");
        serde_json::from_str::<Value>(out.trim())
            .unwrap_or_else(|e| panic!("`{args:?}`: stdout is JSON, alone: {e}: {out}"));
        assert!(err.is_empty(), "`{args:?}` said: {err}");
    }
    assert!(s.api_requests().is_empty(), "--json asks nothing");

    // a server on stdio: it waits for a client, and never asks
    let said = serving(
        &m,
        &s.api(),
        &[
            "mcp",
            "--cells",
            "default",
            "--actor",
            "x",
            "--agent-key",
            &common::provision(&m.home.join(".engramma"), "x", "default", "")
                .display()
                .to_string(),
        ],
        None,
        Duration::from_millis(800),
    );
    assert!(!said.contains("is out"), "{said:?}");
    // the ones that do not end
    let said = serving(
        &m,
        &s.api(),
        &["sync", "serve", "--no-relay"],
        Some("sync serve listening"),
        Duration::from_millis(500),
    );
    assert!(!said.contains("is out"), "{said:?}");
    let said = serving(
        &m,
        &s.api(),
        &["review"],
        Some("review: http://127.0.0.1"),
        Duration::from_millis(500),
    );
    assert!(!said.contains("is out"), "{said:?}");
    // the mailbox: it ends at once, and asks nothing
    let (out, err, ok) = under_a_terminal(&m, &s.api(), &["mailbox", "status"]);
    assert!(ok);
    assert_eq!(out, "no mailbox configured\n");
    assert!(err.is_empty(), "{err}");
    // and none left a check behind: a while after, nothing was asked
    std::thread::sleep(Duration::from_millis(700));
    assert!(
        s.requests().is_empty(),
        "none of them reached the network: {:?}",
        s.requests()
    );
    assert!(!cache_of(&m).exists(), "and no file was written");
}

/// Without a terminal there is no notice — and no request, none left
/// behind: a script never finds Engramma on the network.
#[test]
fn update_check_never_prints_without_a_tty() {
    let newer = newer_than(VERSION);
    let (m, s) = staged(vec![Release::new(&tag_of(&newer))]);
    let out = m.update_run(&s.api(), &["cell", "list"], &[]);
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "default  memory\n");
    assert_eq!(out.stderr, b"", "nothing on stderr");
    assert!(s.requests().is_empty(), "no terminal, no request");
    assert!(!cache_of(&m).exists(), "and no file");
}

/// A network that does not answer does not make the command slow: it ends
/// within a fifth of a second of its own time. The checks left behind wait
/// for their answer up to their timeout, then end by themselves; the
/// attempt is on record, and the next command does not start another.
#[test]
fn update_check_does_not_delay_the_command() {
    let (m, _) = staged(vec![]);
    let hanging = Server::start(Mode::Hang);
    let cache = cache_of(&m);
    let under = |api: &str| {
        let mut cmd = m.update_cmd(api);
        cmd.args(["cell", "list"]).env("TERM", "xterm");
        let started = Instant::now();
        let ended = pty::Pty::spawn(&mut cmd).finish_both();
        assert!(ended.status.success(), "{}", ended.said());
        started.elapsed()
    };
    let own = quickest(
        || {},
        || {
            let mut cmd = m.cmd();
            cmd.args(["cell", "list"]).env("TERM", "xterm");
            let started = Instant::now();
            let ended = pty::Pty::spawn(&mut cmd).finish();
            assert!(ended.0.success(), "{}", ended.1);
            started.elapsed()
        },
    );
    let slow = quickest(
        || {
            let _ = std::fs::remove_file(&cache);
        },
        || under(&hanging.api()),
    );
    assert!(
        slow < own + Duration::from_millis(200),
        "with a network that hangs the command took {slow:?}, on its own {own:?}"
    );

    // the checks left behind asked, and are waiting — they are not the
    // command
    wait_until_asked(&hanging, 5);
    assert_eq!(
        hanging.requests().len(),
        5,
        "one a run, while the file was taken away"
    );
    let left = Instant::now();
    wait_until_gone(&hanging, 5);
    assert!(
        left.elapsed() < Duration::from_secs(10),
        "each ends by itself within its timeout: {:?}",
        left.elapsed()
    );

    // the attempt is on record, nothing was learned
    let file = read_json(&cache);
    assert!(file["checked_at"].is_null(), "{file}");
    assert!(file["attempted_at"].is_u64(), "{file}");
    // and the next command does not start another
    let (out, err, ok) = under_a_terminal(&m, &hanging.api(), &["cell", "list"]);
    assert!(ok);
    assert_eq!(out, "default  memory\n");
    assert!(err.is_empty(), "no network is no notice: {err}");
    assert_eq!(
        hanging.requests().len(),
        5,
        "an hour goes by before another starts"
    );
}

/// Offline, or refused by a rate limit: no output, no error, the command
/// ends as it would, and the check left behind ends without a word. The one
/// that asks out loud — `--status` — says it could not, and ends well all
/// the same.
#[test]
fn update_check_is_silent_offline_and_on_rate_limit() {
    let (m, s) = staged(vec![]);
    let cases: [(Option<u16>, Option<String>); 2] = [
        // GitHub's rate limit, with the body it sends
        (Some(403), None),
        // nothing listening
        (
            None,
            Some(format!("http://127.0.0.1:{}/api/v3", dead_port())),
        ),
    ];
    for (status, api) in cases {
        let m = Machine::new();
        m.ok(&["init"]);
        if let Some(status) = status {
            s.set(Mode::Status(
                status,
                r#"{"message": "API rate limit exceeded"}"#.into(),
            ));
        }
        let api = api.unwrap_or_else(|| s.api());
        for _ in 0..2 {
            let (out, err, ok) = under_a_terminal(&m, &api, &["cell", "list"]);
            assert!(ok);
            assert_eq!(out, "default  memory\n");
            assert!(err.is_empty(), "no output, no error: {err}");
        }
        let file = read_json(&cache_of(&m));
        assert!(file["checked_at"].is_null(), "nothing was learned: {file}");
        assert!(
            file["attempted_at"].is_u64(),
            "the attempt is on record: {file}"
        );
    }
    wait_until_asked(&s, 1);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        s.api_requests().len(),
        1,
        "the rate limit was asked once: not again within the hour"
    );

    // `--status` says it could not — and ends well
    let out = m.update_run(&s.api(), &["connect", "--status"], &[]);
    assert!(out.status.success());
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        said.contains("update: could not check: the releases API answered 403"),
        "{said}"
    );
    assert!(
        out.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v = m.update_json(&s.api(), &["connect", "--status"], &[]);
    assert_eq!(v["update"]["state"], "failed", "{v}");
    assert_eq!(v["update"]["latest"], Value::Null, "{v}");
    assert_eq!(v["update"]["reason"], "the releases API answered 403");

    // an answer that is not the list is the same silence
    s.set(Mode::Status(200, "{\"message\": \"not a list\"}".into()));
    let m = Machine::new();
    m.ok(&["init"]);
    let (out, err, ok) = under_a_terminal(&m, &s.api(), &["cell", "list"]);
    assert!(ok);
    assert_eq!(out, "default  memory\n");
    assert!(err.is_empty(), "{err}");
    std::thread::sleep(Duration::from_millis(700));
    let file = read_json(&cache_of(&m));
    assert!(file["checked_at"].is_null(), "{file}");
    assert!(file["attempted_at"].is_u64(), "{file}");
}

/// `ENGRAMMA_NO_UPDATE_CHECK=1`, or `"update_check": false` in the root's
/// `config.json`: no notice, no request, nothing left behind. `--status`
/// says the check is off; the commands that ask out loud still ask.
#[test]
fn update_check_respects_the_env_and_the_config() {
    let newer = newer_than(VERSION);
    let (m, s) = staged(vec![Release::new(&tag_of(&newer))]);
    let config = m.home.join(".engramma").join("config.json");

    // the environment
    let mut cmd = m.update_cmd(&s.api());
    cmd.args(["cell", "list"])
        .env(CHECK, "1")
        .env("TERM", "xterm");
    let ended = pty::Pty::on_stderr(&mut cmd).finish_both();
    assert!(ended.status.success());
    assert!(ended.terminal.trim().is_empty(), "off: no notice");
    std::thread::sleep(Duration::from_millis(700));
    assert!(
        s.api_requests().is_empty(),
        "off: no request, none left behind"
    );
    let said = status_of(&m, &s, &[(CHECK, "1")]);
    assert!(
        said.contains(&format!("update: check off, {CHECK} is set")),
        "{said}"
    );
    let v = m.update_json(&s.api(), &["connect", "--status"], &[(CHECK, "1")]);
    assert_eq!(v["update"]["state"], "off", "{v}");
    assert_eq!(v["update"]["reason"], format!("{CHECK} is set"));
    assert!(
        !cache_of(&m).exists(),
        "off asks nothing, and keeps nothing"
    );

    // the config: `false` turns it off — and the rest of the file is no
    // business of the check
    let text = "{\n  \"embedder\": {\"kind\": \"ollama\", \"model\": \"m\"},\n  \"update_check\": false,\n  \"mine\": [1, 2]\n}\n";
    std::fs::write(&config, text).unwrap(/* t */);
    let (out, err, ok) = under_a_terminal(&m, &s.api(), &["cell", "list"]);
    assert!(ok);
    assert_eq!(out, "default  memory\n");
    assert!(err.is_empty(), "off by the config: {err}");
    std::thread::sleep(Duration::from_millis(700));
    assert!(s.api_requests().is_empty(), "off by the config: no request");
    let said = status_of(&m, &s, &[]);
    assert!(
        said.contains("update: check off, ~/.engramma/config.json says `update_check: false`"),
        "{said}"
    );
    let v = m.update_json(&s.api(), &["connect", "--status"], &[]);
    assert_eq!(v["update"]["state"], "off", "{v}");
    assert_eq!(
        v["update"]["reason"],
        format!("{} says `update_check: false`", config.display())
    );
    assert_eq!(
        std::fs::read_to_string(&config).unwrap(/* t */),
        text,
        "a file that is read is not written"
    );

    // `true`, or a value of another kind: on again — a check is left
    // behind, and the notice comes with the command after
    for text in [
        "{\"embedder\": {\"kind\": \"ollama\", \"model\": \"m\"}, \"update_check\": true}",
        "{\"update_check\": 1}",
    ] {
        let _ = std::fs::remove_file(cache_of(&m));
        std::fs::write(&config, text).unwrap(/* t */);
        let (out, err, ok) = under_a_terminal(&m, &s.api(), &["cell", "list"]);
        assert!(ok);
        assert_eq!(out, "default  memory\n");
        assert!(err.is_empty(), "nothing is known yet: {err}");
        wait_for_the_file(&cache_of(&m), 0);
        let (out, err, ok) = under_a_terminal(&m, &s.api(), &["cell", "list"]);
        assert!(ok);
        assert_eq!(out, "default  memory\n");
        assert_eq!(err, notice(&newer), "{text}");
    }

    // the commands that ask out loud ask, switch or not
    let out = m.update_run(&s.api(), &["self", "update", "--check"], &[(CHECK, "1")]);
    assert_eq!(
        out.status.code(),
        Some(10),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains(&notice(&newer)));
}

/// `engramma model use` rewrites `<root>/config.json` to say which model
/// embeds: the rest of the file — the switch of the update check included —
/// stays, in its place; a file that is not JSON is said, and left alone.
#[test]
fn model_use_keeps_the_switch_of_the_update_check() {
    let m = Machine::new();
    m.ok(&["init"]);
    let config = m.home.join(".engramma").join("config.json");
    std::fs::write(&config, "{\n  \"update_check\": false,\n  \"mine\": \"kept\"\n}\n").unwrap(/* t */);
    let out = m.run(&["model", "use", "granite-embedding-97m-multilingual-r2"]);
    assert!(out.status.success(), "{}", out.stderr_lossy());
    let text = std::fs::read_to_string(&config).unwrap(/* t */);
    assert!(
        text.starts_with("{\n  \"update_check\": false,\n  \"mine\": \"kept\",\n  \"embedder\": {"),
        "{text}"
    );
    assert_eq!(read_json(&config)["embedder"]["kind"], "builtin");
    // a file that is not JSON is said, and left alone
    std::fs::write(&config, "{ // mine\n}\n").unwrap(/* t */);
    let out = m.run(&["model", "use", "granite-embedding-97m-multilingual-r2"]);
    assert_eq!(out.status.code(), Some(2), "{}", out.stderr_lossy());
    assert_eq!(
        std::fs::read_to_string(&config).unwrap(/* t */),
        "{ // mine\n}\n"
    );
}

/// When the release out changes the sync rules — a `sync-rules: <n>` line
/// in its notes, with a number other than the protocol this binary speaks —
/// the notice says so, on the line under.
#[test]
fn update_notice_names_a_sync_rules_change() {
    let newer = newer_than(VERSION);
    let same = PROTOCOL_VERSION.to_string();
    let other = (PROTOCOL_VERSION + 1).to_string();
    let cases = [
        (
            Release::new(&tag_of(&newer))
                .with_notes(&format!("A release.\n\nsync-rules: {other}\n")),
            true,
        ),
        (
            Release::new(&tag_of(&newer)).with_notes(&format!("sync-rules: {same}")),
            false,
        ),
        (Release::new(&tag_of(&newer)), false),
    ];
    for (release, changes) in cases {
        let (m, s) = staged(vec![release]);
        // the command that leaves the check behind says nothing
        let (out, err, ok) = under_a_terminal(&m, &s.api(), &["cell", "list"]);
        assert!(ok);
        assert_eq!(out, "default  memory\n");
        assert!(err.is_empty(), "{err}");
        wait_for_the_file(&cache_of(&m), 0);
        // the one after says it
        let (out, err, ok) = under_a_terminal(&m, &s.api(), &["cell", "list"]);
        assert!(ok);
        assert_eq!(out, "default  memory\n");
        let lines: Vec<&str> = err.lines().collect();
        assert_eq!(lines[0], notice(&newer), "{err}");
        if changes {
            assert_eq!(
                lines,
                [notice(&newer).as_str(), SYNC],
                "the line under says it"
            );
        } else {
            assert_eq!(
                lines,
                [notice(&newer).as_str()],
                "nothing of the rules: {err}"
            );
        }
        // --status says it in its own words
        let said = status_of(&m, &s, &[]);
        assert!(said.contains(&notice(&newer)), "{said}");
        assert_eq!(
            said.contains("it changes the sync rules: update every device"),
            changes,
            "{said}"
        );
        let v = m.update_json(&s.api(), &["connect", "--status"], &[]);
        assert_eq!(
            v["update"]["sync_rules_change"],
            if changes {
                json!(PROTOCOL_VERSION + 1)
            } else {
                Value::Null
            },
            "{v}"
        );
    }
    // a release without the installer over the newest is not «out»: what is
    // said is what `self update` could install. The rules are read wider:
    // the one that could not be installed declares others, and the one that
    // could says nothing — the line under stays (better one more warning
    // than devices that stop talking to each other)
    let higher = format!("{newer}.1");
    let (m, s) = staged(vec![
        Release::new(&tag_of(&higher))
            .with_notes(&format!("sync-rules: {other}"))
            .without_installer(),
        Release::new(&tag_of(&newer)),
    ]);
    let (_, err, ok) = under_a_terminal(&m, &s.api(), &["cell", "list"]);
    assert!(ok);
    assert!(err.is_empty());
    wait_for_the_file(&cache_of(&m), 0);
    let (out, err, ok) = under_a_terminal(&m, &s.api(), &["cell", "list"]);
    assert!(ok);
    assert_eq!(out, "default  memory\n");
    assert_eq!(
        err.lines().collect::<Vec<_>>(),
        [notice(&newer).as_str(), SYNC],
        "the release that counts is the newest with an installer"
    );
    // and with nothing declared anywhere above, nothing is said of the rules
    let (m, s) = staged(vec![
        Release::new(&tag_of(&higher)).without_installer(),
        Release::new(&tag_of(&newer)),
    ]);
    let (_, err, ok) = under_a_terminal(&m, &s.api(), &["cell", "list"]);
    assert!(ok);
    assert!(err.is_empty());
    wait_for_the_file(&cache_of(&m), 0);
    let (out, err, ok) = under_a_terminal(&m, &s.api(), &["cell", "list"]);
    assert!(ok);
    assert_eq!(out, "default  memory\n");
    assert_eq!(err.lines().collect::<Vec<_>>(), [notice(&newer).as_str()]);
}

/// At the newest of its channel, the notice is silence, and `--status` says
/// the version is the latest.
#[test]
fn the_notice_is_silence_at_the_newest() {
    let (m, s) = staged(vec![
        Release::new(&format!("v{VERSION}")),
        Release::new("v0.0.1").stable(),
    ]);
    let (out, err, ok) = under_a_terminal(&m, &s.api(), &["cell", "list"]);
    assert!(ok);
    assert_eq!(out, "default  memory\n");
    assert!(err.is_empty(), "nothing is known yet: {err}");
    wait_for_the_file(&cache_of(&m), 0);
    assert_eq!(s.api_requests().len(), 1, "but it asked, once");
    let (out, err, ok) = under_a_terminal(&m, &s.api(), &["cell", "list"]);
    assert!(ok);
    assert_eq!(out, "default  memory\n");
    assert!(err.is_empty(), "nothing is out: {err}");
    let said = status_of(&m, &s, &[]);
    assert!(
        said.contains(&format!("update: engramma {VERSION} is the latest")),
        "{said}"
    );
    let v = m.update_json(&s.api(), &["connect", "--status"], &[]);
    assert_eq!(v["update"]["state"], "current", "{v}");
    assert_eq!(v["update"]["latest"], Value::Null, "{v}");
    assert!(v["update"]["checked_at"].is_u64(), "{v}");
}

/// `connect --status` without a data root asks all the same, and says — and
/// keeps nothing: no root is born for a check.
#[test]
fn the_status_without_a_root_asks_and_keeps_nothing() {
    let newer = newer_than(VERSION);
    let m = Machine::new();
    let s = Server::start(Mode::List(vec![Release::new(&tag_of(&newer))]));
    let out = m.update_run(&s.api(), &["connect", "--status"], &[]);
    assert!(out.status.success());
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(said.contains(&notice(&newer)), "{said}");
    assert!(!m.home.join(".engramma").exists(), "no root is born");
    assert_eq!(s.api_requests().len(), 1);
    let v = m.update_json(&s.api(), &["connect", "--status"], &[]);
    assert_eq!(v["update"]["state"], "outdated", "{v}");
}
