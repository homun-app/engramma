// SPDX-License-Identifier: Apache-2.0

//! v0.7.0.1: `engramma self update` — the receipt decides what it may
//! replace, and when it may not it says why and what to run instead.
//!
//! The updater speaks with a server on the loopback, twice told: the check
//! through `ENGRAMMA_UPDATE_API_URL`, axoupdater through its own
//! `ENGRAMMA_CLI_INSTALLER_GHE_BASE_URL`. **No real update ever runs**: the
//! «installer» is a script of the proof's, served by the proof's server,
//! which writes one marker inside the proof's folder and nothing else; the
//! HOME is a fake one, and the binary under proof is compared with itself
//! before and after.

mod common;
#[path = "common/connect_machine.rs"]
mod machine;
#[path = "common/pty.rs"]
mod pty;
#[path = "common/update_server.rs"]
mod server;

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use machine::{Lossy as _, Machine, binary, read_json};
use serde_json::{Value, json};
use server::{Mode, Release, Server, newer_than, tag_of};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const SYNC: &str = "this version changes the sync rules: update every device";
const GHE: &str = "ENGRAMMA_CLI_INSTALLER_GHE_BASE_URL";

fn notice(version: &str) -> String {
    format!("engramma {version} is out (you have {VERSION}) — run: engramma self update")
}

/// A machine with a data root and a server with these releases.
fn staged(releases: Vec<Release>) -> (Machine, Server) {
    let m = Machine::new();
    m.ok(&["init"]);
    (m, Server::start(Mode::List(releases)))
}

/// Where the release installer leaves its receipt.
fn receipt_of(m: &Machine) -> PathBuf {
    m.home
        .join(".config")
        .join("engramma-cli")
        .join("engramma-cli-receipt.json")
}

/// The receipt cargo-dist's installer writes, as this one would have.
fn write_receipt(m: &Machine, version: &str, prefix: &Path, modify_path: bool) -> PathBuf {
    let file = receipt_of(m);
    std::fs::create_dir_all(file.parent().unwrap(/* t */)).unwrap(/* t */);
    std::fs::write(
        &file,
        serde_json::to_string_pretty(&json!({
            "binaries": ["engramma"],
            "cdylibs": [],
            "install_prefix": prefix.display().to_string(),
            "provider": {"source": "cargo-dist", "version": "0.34.0"},
            "source": {"app_name": "engramma-cli", "name": "engramma", "owner": "homun-app",
                       "release_type": "github"},
            "version": version,
            "modify_path": modify_path,
        }))
        .unwrap(/* t */),
    )
    .unwrap(/* t */);
    file
}

/// The folder of the binary under proof: the install prefix a receipt must
/// name for axoupdater to see «this binary» in it.
fn where_the_binary_is() -> PathBuf {
    binary()
        .parent()
        .unwrap(/* t */)
        .to_path_buf()
}

/// The stand-in of the release installer: it writes where it was told to
/// install, and says so — and nothing else.
fn stand_in(marker: &Path, exit: i32) -> String {
    format!(
        "#!/bin/sh\n\
         printf '%s\\n%s\\n%s\\n' \"$CARGO_DIST_FORCE_INSTALL_DIR\" \"$ENGRAMMA_CLI_INSTALL_DIR\" \
         \"${{ENGRAMMA_CLI_NO_MODIFY_PATH:-}}\" > '{}'\n\
         echo \"the stand-in installer ran\"\n\
         exit {exit}\n",
        marker.display()
    )
}

/// The binary under proof, as it is: its date and its size.
fn as_it_is() -> (SystemTime, u64) {
    let meta = std::fs::metadata(binary()).unwrap(/* t */);
    (meta.modified().unwrap(/* t */), meta.len())
}

fn said(out: &std::process::Output) -> (String, String) {
    (out.stdout_lossy(), out.stderr_lossy())
}

/// Without a receipt nothing is overwritten: the binary is as it was, no
/// installer runs, and the command says why — with the two ways to take the
/// new version. `--check` answers the question all the same.
#[test]
fn self_update_without_a_receipt_overwrites_nothing() {
    let newer = newer_than(VERSION);
    let tag = tag_of(&newer);
    let (m, s) = staged(vec![Release::new(&tag)]);
    assert!(!receipt_of(&m).exists(), "no receipt on this computer");
    let before = as_it_is();

    let out = m.update_run(&s.api(), &["self", "update"], &[]);
    assert_eq!(
        out.status.code(),
        Some(3),
        "{}{}",
        out.stdout_lossy(),
        out.stderr_lossy()
    );
    let (stdout, stderr) = said(&out);
    assert!(stdout.contains(&notice(&newer)), "{stdout}");
    assert!(stderr.contains("no install receipt"), "{stderr}");
    assert!(
        stderr.contains("`self update` replaces only what that installer put"),
        "{stderr}"
    );
    let installer = s.download(&tag, "engramma-cli-installer.sh");
    assert!(
        stderr.contains(&format!(
            "curl --proto '=https' --tlsv1.2 -LsSf {installer} | sh"
        )),
        "the installer of the new release: {stderr}"
    );
    assert!(
        stderr.contains(
            "cargo install --git https://github.com/homun-app/engramma engramma-cli --locked"
        ),
        "the way of cargo: {stderr}"
    );

    // nothing was touched
    assert_eq!(as_it_is(), before, "the binary is as it was");
    assert!(!receipt_of(&m).exists(), "no receipt is written");
    let asked = s.requests();
    assert_eq!(asked.len(), 1, "the list, and nothing else: {asked:?}");
    assert!(
        asked[0]
            .path
            .starts_with("/api/v3/repos/homun-app/engramma/releases")
    );

    // the JSON says the same
    let out = m.update_run(&s.api(), &["self", "update", "--json"], &[]);
    assert_eq!(out.status.code(), Some(3));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap(/* t */);
    assert_eq!(v["current"], VERSION);
    assert_eq!(v["latest"], newer);
    assert_eq!(v["tag"], tag);
    assert_eq!(v["outdated"], true);
    assert_eq!(v["check"], false);
    assert_eq!(v["updated"], Value::Null);
    assert_eq!(v["receipt"], false);
    assert_eq!(v["installed_binary"], false);
    assert_eq!(v["installer"], installer);
    assert_eq!(
        v["error"],
        "no install receipt: the release installer did not put this binary, nothing was touched"
    );
    assert_eq!(v["by_hand"].as_array().unwrap(/* t */).len(), 2);

    // --check answers the question: a version is out, 10
    let out = m.update_run(&s.api(), &["self", "update", "--check"], &[]);
    assert_eq!(out.status.code(), Some(10));
    let (stdout, stderr) = said(&out);
    assert_eq!(stdout.trim(), notice(&newer));
    assert!(stderr.is_empty(), "{stderr}");
    assert_eq!(as_it_is(), before);

    // at the newest, with or without a receipt: nothing to do
    let (m, s) = staged(vec![Release::new(&format!("v{VERSION}"))]);
    let out = m.update_run(&s.api(), &["self", "update"], &[]);
    assert!(out.status.success(), "{}", out.stderr_lossy());
    assert_eq!(
        out.stdout_lossy().trim(),
        format!("engramma {VERSION} is the latest")
    );
    let out = m.update_run(&s.api(), &["self", "update", "--check"], &[]);
    assert_eq!(out.status.code(), Some(0));
}

/// `--check` says only whether a version is out: 10 when one is, 0 at the
/// newest — and the line under when the move changes the sync rules.
#[test]
fn self_update_check_says_whether_a_new_version_is_there() {
    let newer = newer_than(VERSION);
    let tag = tag_of(&newer);
    let (m, s) = staged(vec![Release::new(&tag)]);
    write_receipt(&m, VERSION, &where_the_binary_is(), true);

    let out = m.update_run(&s.api(), &["self", "update", "--check"], &[]);
    assert_eq!(out.status.code(), Some(10));
    assert_eq!(out.stdout_lossy().trim(), notice(&newer));
    assert!(out.stderr.is_empty());
    let v = m.update_run(&s.api(), &["self", "update", "--check", "--json"], &[]);
    assert_eq!(
        v.status.code(),
        Some(10),
        "the code is the answer, in JSON too"
    );
    let said: Value = serde_json::from_slice(&v.stdout).unwrap(/* t */);
    assert_eq!(said["outdated"], true);
    assert_eq!(said["check"], true);
    assert_eq!(said["latest"], newer);
    assert_eq!(said["sync_rules_change"], Value::Null);
    assert_eq!(said["receipt"], true);
    assert_eq!(said["installed_binary"], true);
    assert_eq!(said["updated"], Value::Null);
    assert!(
        v.stderr.is_empty(),
        "a code is not an error: {}",
        v.stderr_lossy()
    );

    // the sync rules change: the line under. Every `--check` asks now: the
    // file the one before wrote is not read back
    s.set(Mode::List(vec![
        Release::new(&tag).with_notes("sync-rules: 999\n"),
    ]));
    let out = m.update_run(&s.api(), &["self", "update", "--check"], &[]);
    assert_eq!(out.status.code(), Some(10));
    assert_eq!(
        out.stdout_lossy().trim(),
        format!("{}\n{SYNC}", notice(&newer))
    );

    // at the newest: 0
    s.set(Mode::List(vec![Release::new(&format!("v{VERSION}"))]));
    let out = m.update_run(&s.api(), &["self", "update", "--check"], &[]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        out.stdout_lossy().trim(),
        format!("engramma {VERSION} is the latest")
    );
    let out = m.update_run(&s.api(), &["self", "update", "--check", "--json"], &[]);
    assert_eq!(out.status.code(), Some(0));
    let said: Value = serde_json::from_slice(&out.stdout).unwrap(/* t */);
    assert_eq!(said["outdated"], false);
    assert_eq!(said["latest"], Value::Null);

    // the file of the check is written by it: the notice agrees from now on
    assert_eq!(
        read_json(&m.home.join(".engramma").join("update-check.json"))["releases"][0]["version"],
        VERSION
    );
    // and nothing was installed: no tag was ever asked for — and each
    // `--check` asked the list once (five)
    let asked = s.requests();
    assert_eq!(asked.len(), 5, "asked now, every time: {asked:?}");
    assert!(
        asked.iter().all(|r| r
            .path
            .starts_with("/api/v3/repos/homun-app/engramma/releases?per_page")),
        "{asked:?}"
    );
}

/// With a receipt for this binary, the update goes: the list, the release
/// by its tag, its installer — run with the install prefix of the receipt,
/// where it is told to.
#[test]
fn self_update_runs_the_installer_of_the_new_release() {
    let newer = newer_than(VERSION);
    let tag = tag_of(&newer);
    let (m, s) = staged(vec![Release::new(&tag).with_notes("sync-rules: 999\n")]);
    let prefix = where_the_binary_is();
    write_receipt(&m, VERSION, &prefix, false);
    let marker = m.tmp.join("installed");
    s.serve(
        &format!("/download/{tag}/engramma-cli-installer.sh"),
        stand_in(&marker, 0),
    );
    let before = as_it_is();

    let out = m.update_run(&s.api(), &["self", "update"], &[(GHE, &s.base())]);
    assert!(
        out.status.success(),
        "{}{}",
        out.stdout_lossy(),
        out.stderr_lossy()
    );
    let stdout = out.stdout_lossy();
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines[0], notice(&newer), "{stdout}");
    assert_eq!(lines[1], SYNC, "{stdout}");
    assert!(
        stdout.contains(&format!("updating {VERSION} → {newer}")),
        "{stdout}"
    );
    assert!(
        stdout.contains("the stand-in installer ran"),
        "the installer speaks for itself: {stdout}"
    );
    assert!(
        stdout.contains(&format!(
            "updated: engramma {newer} (was {VERSION}) — the release installer put it in {}",
            prefix.display()
        )),
        "{stdout}"
    );
    // the installer was told where to install, and not to touch the PATH (the receipt says so)
    assert_eq!(
        std::fs::read_to_string(&marker).unwrap(/* t */),
        format!("{}\n{}\n1\n", prefix.display(), prefix.display())
    );
    // the chain, on record: the list, the release by its tag, the installer
    let paths: Vec<String> = s.requests().into_iter().map(|r| r.path).collect();
    assert_eq!(
        paths,
        [
            "/api/v3/repos/homun-app/engramma/releases?per_page=10".to_string(),
            format!("/api/v3/repos/homun-app/engramma/releases/tags/{tag}"),
            format!("/download/{tag}/engramma-cli-installer.sh"),
        ]
    );
    // the binary under proof is as it was: the stand-in installed nothing
    assert_eq!(as_it_is(), before);
    // and the download of the updater left nothing behind in the temporary folder
    let left: Vec<String> = m
        .names_in(&m.tmp)
        .into_iter()
        .filter(|n| n.starts_with(".tmp"))
        .collect();
    assert!(left.is_empty(), "{left:?}");

    // --json: the answer alone, the installer quiet (asked again, whatever
    // the file of the check says: `self update` never trusts the morning)
    std::fs::remove_file(&marker).unwrap(/* t */);
    let out = m.update_run(&s.api(), &["self", "update", "--json"], &[(GHE, &s.base())]);
    assert!(out.status.success(), "{}", out.stderr_lossy());
    let v: Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("not JSON: {e}: {}", out.stdout_lossy()));
    assert_eq!(v["updated"], true);
    assert_eq!(v["latest"], newer);
    assert_eq!(v["tag"], tag);
    assert_eq!(v["sync_rules_change"], 999);
    assert_eq!(v["install_prefix"], prefix.display().to_string());
    assert_eq!(v["service_restarted"], false);
    assert_eq!(v["service_installed"], false);
    assert!(marker.exists(), "and it ran all the same");

    // with a receipt that lets the installer touch the PATH, nothing says not to
    write_receipt(&m, VERSION, &prefix, true);
    std::fs::remove_file(&marker).unwrap(/* t */);
    let out = m.update_run(&s.api(), &["self", "update", "--json"], &[(GHE, &s.base())]);
    assert!(out.status.success(), "{}", out.stderr_lossy());
    assert_eq!(
        std::fs::read_to_string(&marker).unwrap(/* t */),
        format!("{}\n{}\n\n", prefix.display(), prefix.display())
    );
}

/// A receipt for another binary: this one is left alone, that one is named,
/// and the installer is not fetched.
#[test]
fn self_update_leaves_a_binary_the_receipt_is_not_for_alone() {
    let newer = newer_than(VERSION);
    let tag = tag_of(&newer);
    let (m, s) = staged(vec![Release::new(&tag)]);
    let elsewhere = m.home.join(".cargo");
    std::fs::create_dir_all(&elsewhere).unwrap(/* t */);
    write_receipt(&m, VERSION, &elsewhere, true);
    let before = as_it_is();
    let installer = s.download(&tag, "engramma-cli-installer.sh");

    let out = m.update_run(&s.api(), &["self", "update"], &[(GHE, &s.base())]);
    assert_eq!(
        out.status.code(),
        Some(2),
        "{}{}",
        out.stdout_lossy(),
        out.stderr_lossy()
    );
    let (stdout, stderr) = said(&out);
    assert!(stdout.contains(&notice(&newer)), "{stdout}");
    assert!(
        stderr.contains("leaves this binary alone:")
            && stderr.contains("is not the one the release installer put in"),
        "{stderr}"
    );
    assert!(
        stderr.contains(&format!("{}/bin", elsewhere.display())),
        "{stderr}"
    );
    assert!(
        stderr.contains(&format!(
            "curl --proto '=https' --tlsv1.2 -LsSf {installer} | sh"
        )),
        "{stderr}"
    );
    assert_eq!(as_it_is(), before);
    assert_eq!(
        s.requests().len(),
        1,
        "the list, and no installer: {:?}",
        s.requests()
    );

    // --check is a question about the version: it answers, and says nothing of receipts
    let out = m.update_run(&s.api(), &["self", "update", "--check"], &[]);
    assert_eq!(out.status.code(), Some(10));
    assert!(out.stderr.is_empty(), "{}", out.stderr_lossy());

    // the JSON: the error and the ways
    let out = m.update_run(&s.api(), &["self", "update", "--json"], &[(GHE, &s.base())]);
    assert_eq!(out.status.code(), Some(2));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap(/* t */);
    assert_eq!(v["receipt"], true);
    assert_eq!(v["installed_binary"], false);
    assert_eq!(v["updated"], Value::Null);
    assert_eq!(
        v["error"],
        "not the installed binary: the receipt is for another one, nothing was touched"
    );
    assert_eq!(v["by_hand"].as_array().unwrap(/* t */).len(), 2);
}

/// A receipt that cannot be read is said — nothing is guessed over it — and
/// an installer that fails leaves its words in the error.
#[test]
fn self_update_says_what_went_wrong() {
    let newer = newer_than(VERSION);
    let tag = tag_of(&newer);
    let (m, s) = staged(vec![Release::new(&tag)]);

    // a receipt that is not one
    let file = receipt_of(&m);
    std::fs::create_dir_all(file.parent().unwrap(/* t */)).unwrap(/* t */);
    std::fs::write(&file, "{ not a receipt").unwrap(/* t */);
    let out = m.update_run(&s.api(), &["self", "update"], &[]);
    assert_eq!(out.status.code(), Some(4));
    assert!(
        out.stderr_lossy()
            .contains("the install receipt is there and cannot be read"),
        "{}",
        out.stderr_lossy()
    );
    assert_eq!(s.requests().len(), 1, "the list, and no more");

    // an installer that fails: an error, nothing is assumed — and in a
    // terminal its own words are where it left them
    let marker = m.tmp.join("installed");
    std::fs::remove_file(&file).unwrap(/* t */);
    write_receipt(&m, VERSION, &where_the_binary_is(), true);
    s.serve(
        &format!("/download/{tag}/engramma-cli-installer.sh"),
        stand_in(&marker, 1),
    );
    let out = m.update_run(&s.api(), &["self", "update"], &[(GHE, &s.base())]);
    assert_eq!(
        out.status.code(),
        Some(4),
        "{}{}",
        out.stdout_lossy(),
        out.stderr_lossy()
    );
    let stderr = out.stderr_lossy();
    assert!(
        stderr.contains(&format!("the installer of `{tag}` ended with 1")),
        "{stderr}"
    );
    assert!(stderr.contains("engramma --version"), "{stderr}");
    assert!(
        out.stdout_lossy().contains("the stand-in installer ran"),
        "inherited"
    );

    // with --json its words are kept out of the answer, and come back in the error
    let out = m.update_run(&s.api(), &["self", "update", "--json"], &[(GHE, &s.base())]);
    assert_eq!(out.status.code(), Some(4));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap(/* t */);
    assert_eq!(v["updated"], Value::Null);
    let stderr = out.stderr_lossy();
    assert!(stderr.contains("it said:"), "{stderr}");
    assert!(stderr.contains("the stand-in installer ran"), "{stderr}");

    // nothing learned: an error, not a silence (a command that asks is told)
    s.set(Mode::Status(
        403,
        "{\"message\": \"API rate limit exceeded\"}".into(),
    ));
    let out = m.update_run(&s.api(), &["self", "update"], &[]);
    assert_eq!(out.status.code(), Some(4));
    assert!(
        out.stderr_lossy()
            .contains("could not learn what is out: the releases API answered 403"),
        "{}",
        out.stderr_lossy()
    );
}

#[test]
fn self_update_restarts_installed_service_and_announces_it() {
    let newer = newer_than(VERSION);
    let tag = tag_of(&newer);
    let (m, s) = staged(vec![Release::new(&tag)]);
    let prefix = where_the_binary_is();
    write_receipt(&m, VERSION, &prefix, false);
    let marker = m.tmp.join("installed");
    s.serve(
        &format!("/download/{tag}/engramma-cli-installer.sh"),
        stand_in(&marker, 0),
    );

    // Install a background service unit in the fake service dir.
    m.ok(&["service", "install"]);
    assert!(m.service_unit("app.homun.engramma").exists());

    let out = m.update_run(&s.api(), &["self", "update"], &[(GHE, &s.base())]);
    assert!(
        out.status.success(),
        "{}{}",
        out.stdout_lossy(),
        out.stderr_lossy()
    );
    let stdout = out.stdout_lossy();
    assert!(
        stdout.contains("service: restarted · app.homun.engramma"),
        "expected service restart line: {stdout}"
    );

    let out_json = m.update_run(&s.api(), &["self", "update", "--json"], &[(GHE, &s.base())]);
    assert!(out_json.status.success(), "{}", out_json.stderr_lossy());
    let v: Value = serde_json::from_slice(&out_json.stdout).unwrap(/* t */);
    assert_eq!(v["updated"], true);
    assert_eq!(v["service_restarted"], true);
    assert_eq!(v["service_installed"], false);
}

fn host_blocks_offer() -> bool {
    // SAFETY: `geteuid` has no preconditions and cannot fail.
    let is_root = unsafe { libc::geteuid() == 0 };
    let in_container =
        Path::new("/.dockerenv").exists() || Path::new("/run/.containerenv").exists();
    is_root || in_container
}

#[test]
fn self_update_offers_background_service_and_honours_decline_hint_and_ci() {
    use std::time::Duration;

    let newer = newer_than(VERSION);
    let tag = tag_of(&newer);
    let (m, s) = staged(vec![Release::new(&tag)]);
    let prefix = where_the_binary_is();
    write_receipt(&m, VERSION, &prefix, false);
    let marker = m.tmp.join("installed");
    s.serve(
        &format!("/download/{tag}/engramma-cli-installer.sh"),
        stand_in(&marker, 0),
    );
    let pref = m.home.join(".engramma/service.json");
    let unit = m.service_unit("app.homun.engramma");

    // 1. With CI=1 (non-interactive) -> no hint line on stderr, no install, no service.json.
    let out_ci = m.update_run(
        &s.api(),
        &["self", "update"],
        &[(GHE, &s.base()), ("CI", "1")],
    );
    assert!(out_ci.status.success(), "{}", out_ci.stderr_lossy());
    assert!(
        out_ci.stderr_lossy().is_empty(),
        "CI must print no extra lines: {}",
        out_ci.stderr_lossy()
    );
    assert!(!unit.exists());
    assert!(!pref.exists());

    if host_blocks_offer() {
        eprintln!("skipped: running as root or inside a container where offer is disabled");
        return;
    }

    // 2. Non-interactive without CI -> hint line on stderr, no install, no service.json.
    let out_hint = m.update_run(&s.api(), &["self", "update"], &[(GHE, &s.base())]);
    assert!(out_hint.status.success(), "{}", out_hint.stderr_lossy());
    assert!(
        out_hint
            .stderr_lossy()
            .contains("Run engramma service install to keep Engramma running in the background."),
        "expected hint on stderr: {}",
        out_hint.stderr_lossy()
    );
    assert!(!unit.exists());
    assert!(!pref.exists());

    // 3. Interactive in PTY: answer no -> writes service.json, no service: on line.
    let mut cmd_no = m.update_cmd(&s.api());
    cmd_no
        .args(["self", "update"])
        .env(GHE, s.base())
        .env("TERM", "xterm")
        .env("NO_COLOR", "1");
    let mut tty_no = pty::Pty::spawn(&mut cmd_no);
    tty_no.wait_for(
        "Keep Engramma running in the background?",
        Duration::from_secs(30),
    );
    tty_no.wait_for_a_key_read(Duration::from_secs(30));
    tty_no.send(b"n\r");
    let (status_no, shown_no) = tty_no.finish();
    assert!(status_no.success(), "{status_no}: {shown_no:?}");
    assert!(!shown_no.contains("service: on"), "{shown_no:?}");
    assert!(pref.exists(), "declining writes service.json");
    assert!(!unit.exists());

    // 4. Non-interactive after decline -> quiet (no hint line).
    let out_declined = m.update_run(&s.api(), &["self", "update"], &[(GHE, &s.base())]);
    assert!(
        out_declined.status.success(),
        "{}",
        out_declined.stderr_lossy()
    );
    assert!(
        out_declined.stderr_lossy().is_empty(),
        "declined must print no hint: {}",
        out_declined.stderr_lossy()
    );

    // 5. Remove service.json, interactive yes -> installs unit and prints service: on line.
    std::fs::remove_file(&pref).unwrap(/* t */);
    let mut cmd_yes = m.update_cmd(&s.api());
    cmd_yes
        .args(["self", "update"])
        .env(GHE, s.base())
        .env("TERM", "xterm")
        .env("NO_COLOR", "1");
    let mut tty_yes = pty::Pty::spawn(&mut cmd_yes);
    tty_yes.wait_for(
        "Keep Engramma running in the background?",
        Duration::from_secs(30),
    );
    tty_yes.wait_for_a_key_read(Duration::from_secs(30));
    tty_yes.send(b"\r");
    let (status_yes, shown_yes) = tty_yes.finish();
    assert!(status_yes.success(), "{status_yes}: {shown_yes:?}");
    assert!(
        shown_yes.contains(
            "service: on · app.homun.engramma — it starts when you log in (engramma service uninstall takes it away)"
        ),
        "expected service: on confirmation line: {shown_yes:?}"
    );
    assert!(unit.exists(), "accepting installs the service unit");
    assert!(!pref.exists());
}
