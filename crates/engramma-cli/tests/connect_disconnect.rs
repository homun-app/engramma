// SPDX-License-Identifier: Apache-2.0

//! v0.7.0.1: `engramma disconnect <client>` — the entry goes (through the
//! client's CLI when it has a remove, else from the file, surgically) and
//! the concessions of its tool are revoked; connecting again gives a
//! working connection.

mod common;
#[path = "common/connect_machine.rs"]
mod machine;

use std::path::{Path, PathBuf};

use machine::{Fake, Machine, read_json, said as words};
use serde_json::Value;

fn bin() -> String {
    machine::binary().display().to_string()
}

fn bak_of(file: &Path) -> PathBuf {
    PathBuf::from(format!("{}.bak", file.display()))
}

fn cursor(m: &Machine) -> PathBuf {
    m.folder(".cursor").join("mcp.json")
}

fn allowed(v: &Value, action: &str) -> bool {
    v["answers"]
        .as_array()
        .unwrap(/* t */)
        .iter()
        .find(|a| a["action"] == action)
        .unwrap_or_else(|| panic!("no answer for {action}: {v}"))["allowed"]
        == true
}

fn explain(m: &Machine, tool: &str) -> Value {
    let actor = format!("mcp:{tool}");
    m.json(&["grants", "explain", actor.as_str(), "default"])
}

/// The entry goes — by the CLI that added it, in its scope — the copy
/// stays, the concessions die, and a new connect links the tool again.
#[test]
fn disconnect_removes_the_entry_and_revokes() {
    let m = Machine::new();
    m.fake("claude", Fake::Claude);
    let cursor_file = cursor(&m);
    std::fs::write(
        &cursor_file,
        "{\n  \"mcpServers\": {\n    \"other\": { \"command\": \"x\", \"args\": [] }\n  }\n}\n",
    )
    .unwrap(/* t */);
    m.ok(&[
        "connect",
        "--yes",
        "--propose",
        "--client",
        "cursor,claude-code",
        "--cells",
        "default",
    ]);
    assert!(allowed(&explain(&m, "claude-code"), "read"));
    assert!(allowed(&explain(&m, "cursor"), "propose"));

    let out = m.ok(&["disconnect", "claude-code"]);
    assert_eq!(
        m.args_of("claude")[1],
        ["mcp", "remove", "--scope", "user", "engramma"],
        "the CLI removes it, in the scope it was added in"
    );
    assert!(!m.home.join(".claude.json").exists(), "the entry is gone");
    assert!(
        m.home.join(".claude.json.bak").exists(),
        "the copy is there from before the CLI ran"
    );
    let v = explain(&m, "claude-code");
    assert!(!allowed(&v, "read") && !allowed(&v, "propose"), "{v}");
    let said = words(&out);
    assert!(
        said.contains("disconnected: claude-code") && said.contains("revoked"),
        "{said}"
    );
    assert!(
        words(&m.ok(&["connect", "--status"])).contains("not connected"),
        "status says so"
    );

    // the file road: the entry goes, the other server stays
    let out = m.ok(&["disconnect", "cursor"]);
    let after = read_json(&cursor_file);
    assert!(after["mcpServers"].get("engramma").is_none(), "{after}");
    assert_eq!(after["mcpServers"]["other"]["command"], "x");
    assert!(bak_of(&cursor_file).exists());
    let v = explain(&m, "cursor");
    assert!(!allowed(&v, "read"), "{v}");
    assert!(
        words(&out).contains("disconnected: cursor"),
        "{}",
        words(&out)
    );

    // and connecting again installs the entry without restoring revoked rights
    m.ok(&["connect", "--yes", "--client", "claude-code"]);
    let v = explain(&m, "claude-code");
    assert!(
        !allowed(&v, "read") && !allowed(&v, "propose") && !allowed(&v, "write"),
        "{v}"
    );
    assert_eq!(m.args_of("claude").len(), 3, "add, remove, add");
    assert_eq!(
        read_json(&m.home.join(".claude.json"))["mcpServers"]["engramma"]["command"],
        bin()
    );
    let v = m.json(&["disconnect", "cursor", "--json"]);
    assert_eq!(v["client"], "cursor");
    assert_eq!(v["entry"], "absent");
    assert_eq!(v["grants"], "held nothing");
}

/// What is not there is said: an id connect does not know, a client that
/// is not on the computer, a client that was never connected. A file that
/// is not plain JSON is not touched — the concessions die all the same.
#[test]
fn disconnect_names_what_is_not_there() {
    let m = Machine::new();
    let out = m.run(&["disconnect", "nope"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        words(&out).contains("unknown client `nope`"),
        "{}",
        words(&out)
    );
    let out = m.run(&["disconnect", "cursor"]);
    assert_eq!(out.status.code(), Some(3));
    assert!(
        words(&out).contains("cursor is not on this computer"),
        "{}",
        words(&out)
    );
    // on the computer, never connected
    let cursor_file = cursor(&m);
    let out = m.ok(&["disconnect", "cursor"]);
    assert!(words(&out).contains("no entry"), "{}", words(&out));
    assert!(!cursor_file.exists(), "nothing was written");
    // a config that is not plain JSON keeps its entry: said, with the way
    let file = m
        .folder("Library/Application Support/Claude")
        .join("claude_desktop_config.json");
    let original = "{\n  // mine\n  \"mcpServers\": {\"engramma\": {\"command\": \"/x/engramma\", \"args\": []}}\n}\n";
    std::fs::write(&file, original).unwrap(/* t */);
    m.ok(&["grants", "tool", "add", "claude-desktop"]);
    assert!(!allowed(&explain(&m, "claude-desktop"), "read"));
    let out = m.run(&["disconnect", "claude-desktop", "--json"]);
    assert_eq!(out.status.code(), Some(4), "{}", words(&out));
    assert_eq!(std::fs::read_to_string(&file).unwrap(/* t */), original);
    let v: Value = serde_json::from_slice(&out.stdout).unwrap(/* t */);
    assert_eq!(v["entry"], "failed");
    // the words of the human run say the same, with the way
    let out = m.run(&["disconnect", "claude-desktop"]);
    let said = words(&out);
    assert!(
        said.contains("not plain JSON") && said.contains("by hand"),
        "{said}"
    );
}
