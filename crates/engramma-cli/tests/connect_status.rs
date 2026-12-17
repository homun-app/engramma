// SPDX-License-Identifier: Apache-2.0

//! v0.7.0.1: `engramma connect --status` — what is connected, with which
//! identity, whether the entry still points at a binary that exists, what
//! the tool holds. It reads: no CLI runs, no root is born.

mod common;
#[path = "common/connect_machine.rs"]
mod machine;

use std::path::PathBuf;

use machine::{Fake, Machine, read_json, said as words};
use serde_json::Value;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn cursor(m: &Machine) -> PathBuf {
    m.folder(".cursor").join("mcp.json")
}

/// The entry connect writes for Cursor, around a binary of one's choosing.
fn entry(command: &str) -> String {
    format!(
        r#"{{"command": "{command}", "args": ["mcp", "--cells", "default", "--write", "default", "--actor", "cursor"]}}"#
    )
}

/// An entry that points at a binary which is not there any more is said so,
/// with the command that mends it.
#[test]
fn status_says_when_the_binary_is_gone() {
    let m = Machine::new();
    let file = cursor(&m);
    let text = format!(
        "{{\n  \"mcpServers\": {{\n    \"engramma\": {}\n  }}\n}}\n",
        entry("/gone/place/engramma")
    );
    std::fs::write(&file, &text).unwrap(/* t */);
    let out = m.ok(&["connect", "--status"]);
    let said = words(&out);
    assert!(said.contains("binary gone: /gone/place/engramma"), "{said}");
    assert!(said.contains("engramma connect --client cursor"), "{said}");
    assert!(said.contains("mcp:cursor"), "{said}");
    assert!(
        !said.contains("read, propose"),
        "no root, no concessions to show: {said}"
    );
    // it reads, and only reads
    assert!(!m.home.join(".engramma").exists(), "the root is not born");
    assert_eq!(std::fs::read_to_string(&file).unwrap(/* t */), text);
    let v = m.json(&["connect", "--status", "--json"]);
    assert_eq!(v["version"], VERSION);
    // the update check is off in a proof that does not ask for it
    // (`Machine::cmd`, v0.7.0.1): said, not guessed
    assert_eq!(v["update"]["state"], "off", "{v}");
    let clients = v["clients"].as_array().unwrap(/* t */);
    assert_eq!(clients.len(), 1, "Cursor alone is on this computer: {v}");
    let row = &clients[0];
    assert_eq!(row["id"], "cursor");
    assert_eq!(row["connected"], true);
    assert_eq!(row["identity"], "mcp:cursor");
    assert_eq!(row["binary_exists"], false);
    assert_eq!(row["entry"]["command"], "/gone/place/engramma");
    assert_eq!(row["grants"], Value::Null);
    assert_eq!(row["file"], file.display().to_string());
}

/// Identity, concessions and age come from what is there: a linked tool
/// shows what it holds, an entry of before its anonymity, a client that is
/// not on the computer nothing at all.
#[test]
fn status_reads_identity_and_what_the_tool_holds() {
    let m = Machine::new();
    m.fake("claude", Fake::Claude);
    cursor(&m);
    m.ok(&[
        "connect",
        "--yes",
        "--propose",
        "--client",
        "cursor,claude-code",
        "--cells",
        "default",
    ]);
    // an entry of before, by hand, in Gemini's settings
    let gemini = m.home.join(".gemini/settings.json");
    std::fs::create_dir_all(gemini.parent().unwrap(/* t */)).unwrap(/* t */);
    std::fs::write(
        &gemini,
        r#"{"mcpServers": {"engramma": {"command": "/old/engramma", "args": ["mcp", "--cells", "default"]}}}"#,
    )
    .unwrap(/* t */);
    let out = m.ok(&["connect", "--status"]);
    let said = words(&out);
    assert!(said.contains(&format!("engramma {VERSION}")), "{said}");
    assert!(said.contains("mcp:claude-code · read, propose"), "{said}");
    assert!(said.contains("mcp:cursor · read, propose"), "{said}");
    assert!(said.contains("anonymous (before 0.7.0)"), "{said}");
    for gone in ["VS Code", "Codex", "OpenCode", "Claude Desktop"] {
        assert!(
            !said.contains(gone),
            "{gone} is not on this computer: {said}"
        );
    }
    assert_eq!(m.args_of("claude").len(), 1, "status never calls a CLI");
    let v = m.json(&["connect", "--status", "--json"]);
    let row = |id: &str| -> Value {
        v["clients"]
            .as_array()
            .unwrap(/* t */)
            .iter()
            .find(|c| c["id"] == id)
            .unwrap_or_else(|| panic!("no {id}: {v}"))
            .clone()
    };
    assert_eq!(
        row("cursor")["grants"],
        serde_json::json!({"default": ["read", "propose"]})
    );
    assert_eq!(row("gemini")["identity"], Value::Null);
    assert_eq!(row("gemini")["anonymous"], true);
    // the person revoked the tool: status says it holds nothing
    m.ok(&["grants", "revoke", "--tool", "cursor"]);
    let said = words(&m.ok(&["connect", "--status"]));
    assert!(said.contains("mcp:cursor · holds nothing"), "{said}");
    assert!(!said.contains("mcp:cursor · read, propose"), "{said}");
    read_json(&gemini); // untouched
}
