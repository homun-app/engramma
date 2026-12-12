// SPDX-License-Identifier: Apache-2.0

//! `engramma setup` from the command line — the memory, the assistants, the
//! search model. Every proof runs on the fake machine of `connect`
//! (`common/connect_machine.rs`): the real clients and the real `~/.cache`
//! are never read, never called. The list is not driven without a terminal,
//! so the proofs run `--yes`.

mod common;
#[path = "common/connect_machine.rs"]
mod machine;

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
