// SPDX-License-Identifier: Apache-2.0

//! `engramma setup` from the command line — the memory, the assistants, the
//! search model. Every proof runs on the fake machine of `connect`
//! (`common/connect_machine.rs`): the real clients and the real `~/.cache`
//! are never read, never called. The list is not driven without a terminal,
//! so the proofs run `--yes`.

mod common;
#[path = "common/connect_machine.rs"]
mod machine;
#[path = "common/pty.rs"]
mod pty;

use std::time::Duration;

use machine::{Fake, Machine, read_json, said as words};

/// A fresh machine: Claude Code and Codex (CLIs), and Cursor (a folder).
fn fresh() -> Machine {
    let m = Machine::new();
    m.fake("claude", Fake::Claude);
    m.fake("codex", Fake::Codex);
    m.folder(".cursor");
    m
}

#[test]
fn setup_on_a_new_machine_creates_the_memory_and_connects() {
    let m = fresh();
    let out = m.ok(&["setup", "--yes", "--no-model"]);
    let said = words(&out);
    // the memory is born, as `init` does
    let root = m.home.join(".engramma");
    for born in ["cells/default.sqlite", "grants.db", "device.key"] {
        assert!(root.join(born).exists(), "{born} is born with the root");
    }
    // the assistants are connected
    assert!(m.home.join(".claude.json").exists(), "Claude Code's entry");
    assert!(m.home.join(".codex/config.toml").exists(), "Codex's entry");
    assert_eq!(
        read_json(&m.home.join(".cursor/mcp.json"))["mcpServers"]["engramma"]["command"],
        machine::binary().display().to_string(),
        "Cursor's entry"
    );
    assert!(said.contains("Connected 3"), "{said}");
    assert!(
        said.contains("Claude Code:     asks you in the chat"),
        "{said}"
    );
    assert!(
        said.contains("Cursor:          asks you in the chat"),
        "{said}"
    );
    assert!(
        said.contains("Codex / ChatGPT: asks in the chat if it can, otherwise the Queue"),
        "{said}"
    );
    assert!(said.contains("Background: on"), "{said}");
    assert!(
        m.service_unit("app.homun.engramma").exists(),
        "setup --yes installs the background service unit"
    );
    // the policy is opened to proposals (asked in the chat)
    let policy = m.json(&["policy", "show"]);
    assert_eq!(policy["policy"]["write"], "confirm");
    // `--no-model`: nothing was downloaded
    assert!(!m.home.join(".cache/engramma/models").exists());
}

#[test]
fn setup_again_changes_nothing() {
    let m = fresh();
    m.ok(&["setup", "--yes", "--no-model"]);
    let once = m.args_of("claude").len();
    assert_eq!(once, 1, "Claude Code ran once, the first time");
    // a second run: every step says it is in place, no client runs again
    let out = m.ok(&["setup", "--yes", "--no-model"]);
    assert_eq!(m.args_of("claude").len(), 1, "no client ran again");
    assert_eq!(m.args_of("codex").len(), 1);
    let said = words(&out);
    assert!(
        said.contains("0 notes"),
        "the memory says it is there: {said}"
    );
    assert!(
        said.contains("Decisions · confirm"),
        "the decisions step says the existing policy: {said}"
    );
    assert!(
        said.contains("Background · on"),
        "the background step says it is in place: {said}"
    );
    assert!(said.contains("Background: on"), "{said}");
}

#[test]
fn setup_no_model_does_not_download() {
    let m = fresh();
    m.ok(&["setup", "--yes", "--no-model"]);
    // nothing in the model cache, whatever the env would say
    assert!(!m.home.join(".cache/engramma/models").exists());
    let said = words(&m.ok(&["setup", "--yes", "--no-model"]));
    assert!(said.contains("not downloaded"), "{said}");
}

#[test]
fn setup_never_overwrites_an_existing_propose_policy() {
    let m = fresh();
    m.ok(&["init"]);
    m.ok(&["policy", "set", "write=propose"]);
    let said = words(&m.ok(&["setup", "--yes", "--no-model"]));
    assert_eq!(
        m.json(&["policy", "show"])["policy"]["write"],
        "propose",
        "setup --yes never changes an existing policy"
    );
    assert!(said.contains("Decisions · propose"), "{said}");
    assert!(
        said.contains("Claude Code:     waits in the Queue"),
        "{said}"
    );
    assert!(
        said.contains("Cursor:          waits in the Queue"),
        "{said}"
    );
    assert!(
        said.contains("Codex / ChatGPT: waits in the Queue"),
        "{said}"
    );
    assert!(!said.contains("asks you in the chat"), "{said}");

    // interactive run on a root with `propose` already set: no Decisions question
    let m = Machine::new();
    m.ok(&["init"]);
    m.ok(&["policy", "set", "write=propose"]);
    m.folder(".cursor");
    let mut cmd = m.cmd();
    cmd.args(["setup", "--no-model"])
        .env("TERM", "xterm")
        .env("NO_COLOR", "1");
    let mut tty = pty::Pty::spawn(&mut cmd);
    tty.wait_for(
        "Which assistants should use your memory?",
        Duration::from_secs(30),
    );
    tty.wait_for_a_key_read(Duration::from_secs(30));
    tty.send(b"\r");
    tty.wait_for(
        "Keep Engramma running in the background?",
        Duration::from_secs(30),
    );
    tty.wait_for_a_key_read(Duration::from_secs(30));
    tty.send(b"\r");
    let (status, shown) = tty.finish();
    assert!(status.success(), "{status}: {shown:?}");
    assert!(
        !shown.contains("Where do you decide"),
        "must not ask when default already had a policy: {shown:?}"
    );
    assert!(shown.contains("Decisions · propose"), "{shown:?}");
    assert!(shown.contains("Cursor: waits in the Queue"), "{shown:?}");
    assert!(shown.contains("Background: on"), "{shown:?}");
    assert!(!shown.contains("asks you in the chat"), "{shown:?}");
    assert_eq!(m.json(&["policy", "show"])["policy"]["write"], "propose");
}

#[test]
fn setup_interactive_decisions_choices_and_summary_lines() {
    // 0: In the chat (confirm), 1: In the Queue (propose), 2: A reviewer (confirm + hint)
    for (downs, expected_write, expect_reviewer_hint) in [
        (0_usize, "confirm", false),
        (1, "propose", false),
        (2, "confirm", true),
    ] {
        let m = Machine::new();
        m.fake("claude", Fake::Claude);
        m.folder("Library/Application Support/Claude");
        let mut cmd = m.cmd();
        cmd.args(["setup", "--no-model"])
            .env("TERM", "xterm")
            .env("NO_COLOR", "1");
        let mut tty = pty::Pty::spawn(&mut cmd);
        tty.wait_for(
            "Which assistants should use your memory?",
            Duration::from_secs(30),
        );
        tty.wait_for_a_key_read(Duration::from_secs(30));
        tty.send(b"\r");
        tty.wait_for("Claude Code: add the two hooks?", Duration::from_secs(30));
        tty.wait_for_a_key_read(Duration::from_secs(30));
        tty.send(b"\r");
        tty.wait_for(
            "Where do you decide what your assistants want to remember?",
            Duration::from_secs(30),
        );
        tty.wait_for_a_key_read(Duration::from_secs(30));
        for _ in 0..downs {
            tty.send(b"\x1b[B");
        }
        tty.send(b"\r");
        tty.wait_for(
            "Keep Engramma running in the background?",
            Duration::from_secs(30),
        );
        tty.wait_for_a_key_read(Duration::from_secs(30));
        tty.send(b"\r");
        let (status, shown) = tty.finish();
        assert!(status.success(), "{status}: {shown:?}");
        assert_eq!(
            m.json(&["policy", "show"])["policy"]["write"],
            expected_write,
            "choice {downs}: {shown:?}"
        );
        if expect_reviewer_hint {
            assert!(
                shown.contains(
                    "Set the reviewer and its limits with: engramma policy set write=auto reviewer=…"
                ),
                "{shown:?}"
            );
        }
        assert!(shown.contains("Background: on"), "{shown:?}");
        if expected_write == "propose" {
            assert!(
                shown.contains("Claude Code:    waits in the Queue"),
                "{shown:?}"
            );
            assert!(
                shown.contains("Claude Desktop: waits in the Queue"),
                "{shown:?}"
            );
            assert!(!shown.contains("asks you in the chat"), "{shown:?}");
            assert!(!shown.contains("it can't ask in the chat"), "{shown:?}");
        } else {
            assert!(
                shown.contains("Claude Code:    asks you in the chat"),
                "{shown:?}"
            );
            assert!(
                shown.contains("Claude Desktop: waits in the Queue (it can't ask in the chat)"),
                "{shown:?}"
            );
        }
    }
}

#[test]
fn setup_decisions_esc_exits_cleanly() {
    let m = Machine::new();
    m.folder(".cursor");
    let mut cmd = m.cmd();
    cmd.args(["setup", "--no-model"])
        .env("TERM", "xterm")
        .env("NO_COLOR", "1");
    let mut tty = pty::Pty::spawn(&mut cmd);
    tty.wait_for(
        "Which assistants should use your memory?",
        Duration::from_secs(30),
    );
    tty.wait_for_a_key_read(Duration::from_secs(30));
    tty.send(b"\r");
    tty.wait_for(
        "Where do you decide what your assistants want to remember?",
        Duration::from_secs(30),
    );
    tty.wait_for_a_key_read(Duration::from_secs(30));
    tty.send(b"\x1b");
    let (status, shown) = tty.finish();
    assert!(!status.success(), "Esc should exit non-zero: {shown:?}");
    assert!(
        shown.contains("Run engramma setup to continue."),
        "{shown:?}"
    );
}

#[test]
fn setup_opens_and_asks_when_default_cell_was_closed() {
    let m = Machine::new();
    m.ok(&["init"]);
    m.folder(".cursor");
    let mut cmd = m.cmd();
    cmd.args(["setup", "--no-model"])
        .env("TERM", "xterm")
        .env("NO_COLOR", "1");
    let mut tty = pty::Pty::spawn(&mut cmd);
    tty.wait_for(
        "Which assistants should use your memory?",
        Duration::from_secs(30),
    );
    tty.wait_for_a_key_read(Duration::from_secs(30));
    tty.send(b"\r");
    tty.wait_for(
        "Where do you decide what your assistants want to remember?",
        Duration::from_secs(30),
    );
    tty.wait_for_a_key_read(Duration::from_secs(30));
    tty.send(b"\x1b[B\r");
    tty.wait_for(
        "Keep Engramma running in the background?",
        Duration::from_secs(30),
    );
    tty.wait_for_a_key_read(Duration::from_secs(30));
    tty.send(b"\r");
    let (status, shown) = tty.finish();
    assert!(status.success(), "{status}: {shown:?}");
    assert_eq!(m.json(&["policy", "show"])["policy"]["write"], "propose");
    assert!(shown.contains("Cursor: waits in the Queue"), "{shown:?}");
    assert!(shown.contains("Background: on"), "{shown:?}");
    assert!(!shown.contains("asks you in the chat"), "{shown:?}");
}

#[test]
fn setup_interactive_background_no_and_esc() {
    // 1. Declining the background service leaves no unit file and prints Background: off.
    let m = Machine::new();
    m.folder(".cursor");
    let mut cmd = m.cmd();
    cmd.args(["setup", "--no-model"])
        .env("TERM", "xterm")
        .env("NO_COLOR", "1");
    let mut tty = pty::Pty::spawn(&mut cmd);
    tty.wait_for(
        "Which assistants should use your memory?",
        Duration::from_secs(30),
    );
    tty.wait_for_a_key_read(Duration::from_secs(30));
    tty.send(b"\r");
    tty.wait_for(
        "Where do you decide what your assistants want to remember?",
        Duration::from_secs(30),
    );
    tty.wait_for_a_key_read(Duration::from_secs(30));
    tty.send(b"\r");
    tty.wait_for(
        "Keep Engramma running in the background?",
        Duration::from_secs(30),
    );
    tty.wait_for_a_key_read(Duration::from_secs(30));
    tty.send(b"n\r");
    let (status, shown) = tty.finish();
    assert!(status.success(), "{status}: {shown:?}");
    assert!(
        shown.contains("It starts when you log in, so the app is always one click away."),
        "{shown:?}"
    );
    assert!(shown.contains("Background: off"), "{shown:?}");
    assert!(
        !m.service_unit("app.homun.engramma").exists(),
        "declining installs no unit file"
    );

    // 2. Pressing Esc at the background prompt exits non-zero cleanly without installing.
    let m2 = Machine::new();
    m2.folder(".cursor");
    let mut cmd2 = m2.cmd();
    cmd2.args(["setup", "--no-model"])
        .env("TERM", "xterm")
        .env("NO_COLOR", "1");
    let mut tty2 = pty::Pty::spawn(&mut cmd2);
    tty2.wait_for(
        "Which assistants should use your memory?",
        Duration::from_secs(30),
    );
    tty2.wait_for_a_key_read(Duration::from_secs(30));
    tty2.send(b"\r");
    tty2.wait_for(
        "Where do you decide what your assistants want to remember?",
        Duration::from_secs(30),
    );
    tty2.wait_for_a_key_read(Duration::from_secs(30));
    tty2.send(b"\r");
    tty2.wait_for(
        "Keep Engramma running in the background?",
        Duration::from_secs(30),
    );
    tty2.wait_for_a_key_read(Duration::from_secs(30));
    tty2.send(b"\x1b");
    let (status2, shown2) = tty2.finish();
    assert!(!status2.success(), "Esc should exit non-zero: {shown2:?}");
    assert!(
        shown2.contains("Run engramma setup to continue."),
        "{shown2:?}"
    );
    assert!(!m2.service_unit("app.homun.engramma").exists());
}

#[test]
fn setup_declining_records_service_json_and_esc_or_install_handles_it() {
    // 1. Answering no writes ~/.engramma/service.json.
    let m = Machine::new();
    m.folder(".cursor");
    let mut cmd = m.cmd();
    cmd.args(["setup", "--no-model"])
        .env("TERM", "xterm")
        .env("NO_COLOR", "1");
    let mut tty = pty::Pty::spawn(&mut cmd);
    tty.wait_for(
        "Which assistants should use your memory?",
        Duration::from_secs(30),
    );
    tty.wait_for_a_key_read(Duration::from_secs(30));
    tty.send(b"\r");
    tty.wait_for(
        "Where do you decide what your assistants want to remember?",
        Duration::from_secs(30),
    );
    tty.wait_for_a_key_read(Duration::from_secs(30));
    tty.send(b"\r");
    tty.wait_for(
        "Keep Engramma running in the background?",
        Duration::from_secs(30),
    );
    tty.wait_for_a_key_read(Duration::from_secs(30));
    tty.send(b"n\r");
    let (status, shown) = tty.finish();
    assert!(status.success(), "{status}: {shown:?}");

    let pref = m.home.join(".engramma/service.json");
    assert!(pref.exists(), "declining in setup writes service.json");
    let v = read_json(&pref);
    assert_eq!(v["background"], "declined");

    // Re-running `setup --yes` respects the recorded decline and does not
    // install over it; re-running interactively does not ask again either.
    let rerun = words(&m.ok(&["setup", "--yes", "--no-model"]));
    assert!(rerun.contains("Background · off"), "{rerun}");
    assert!(rerun.contains("Background: off"), "{rerun}");
    assert!(
        !m.service_unit("app.homun.engramma").exists(),
        "setup --yes must not install after a recorded decline"
    );
    assert!(pref.exists(), "decline stays recorded");

    // Re-running `setup` interactively does not prompt for the background service again.
    let mut cmd_again = m.cmd();
    cmd_again
        .args(["setup", "--no-model"])
        .env("TERM", "xterm")
        .env("NO_COLOR", "1");
    let tty_again = pty::Pty::spawn(&mut cmd_again);
    let (status_again, shown_again) = tty_again.finish();
    assert!(status_again.success(), "{status_again}: {shown_again:?}");
    assert!(
        !shown_again.contains("Keep Engramma running in the background?"),
        "declined choice must not prompt again in setup: {shown_again:?}"
    );
    assert!(shown_again.contains("Background · off"), "{shown_again:?}");
    assert!(shown_again.contains("Background: off"), "{shown_again:?}");

    // Running `engramma service install` clears service.json and installs it.
    m.ok(&["service", "install"]);
    assert!(!pref.exists(), "service install clears service.json");
    assert!(m.service_unit("app.homun.engramma").exists());

    // 2. Pressing Esc at the background prompt does NOT write service.json.
    let m2 = Machine::new();
    m2.folder(".cursor");
    let mut cmd2 = m2.cmd();
    cmd2.args(["setup", "--no-model"])
        .env("TERM", "xterm")
        .env("NO_COLOR", "1");
    let mut tty2 = pty::Pty::spawn(&mut cmd2);
    tty2.wait_for(
        "Which assistants should use your memory?",
        Duration::from_secs(30),
    );
    tty2.wait_for_a_key_read(Duration::from_secs(30));
    tty2.send(b"\r");
    tty2.wait_for(
        "Where do you decide what your assistants want to remember?",
        Duration::from_secs(30),
    );
    tty2.wait_for_a_key_read(Duration::from_secs(30));
    tty2.send(b"\r");
    tty2.wait_for(
        "Keep Engramma running in the background?",
        Duration::from_secs(30),
    );
    tty2.wait_for_a_key_read(Duration::from_secs(30));
    tty2.send(b"\x1b");
    let (status2, _shown2) = tty2.finish();
    assert!(!status2.success());
    assert!(
        !m2.home.join(".engramma/service.json").exists(),
        "Esc in setup must not write service.json"
    );
}
