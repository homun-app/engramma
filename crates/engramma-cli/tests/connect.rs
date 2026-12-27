// SPDX-License-Identifier: Apache-2.0

//! v0.7.0.1: `engramma connect` from the command line — what it detects,
//! how it writes (the client's CLI as an argv, or the file, surgically),
//! the questions it asks and the ones it cannot ask without a terminal,
//! the identity it links (never `write`), the root it creates. Every proof
//! runs on a fake HOME and a fake PATH (`common/connect_machine.rs`): the
//! real clients of the machine are never read, never called.

mod common;
#[path = "common/connect_machine.rs"]
mod machine;
#[path = "common/pty.rs"]
mod pty;

use std::path::{Path, PathBuf};
use std::time::Duration;

use machine::{Fake, Machine, binary, keys, read_json, said as words};
use serde_json::{Value, json};

const OTHERS: [&str; 7] = [
    "Claude Desktop",
    "VS Code",
    "Codex",
    "Gemini CLI",
    "OpenCode",
    "Z Code",
    "Grok",
];

const OLD_ENTRY: &str =
    r#"{ "command": "/old/place/engramma", "args": ["mcp", "--cells", "default"] }"#;

/// The arguments of the server `connect` writes, before the `--actor`.
fn server_args() -> Vec<String> {
    [
        "mcp",
        "--cells",
        "default",
        "--write",
        "default",
        "--follow-grants",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// The binary as `connect` writes it.
fn bin() -> String {
    binary().display().to_string()
}

/// The copy connect leaves beside a file.
fn bak_of(file: &Path) -> PathBuf {
    PathBuf::from(format!("{}.bak", file.display()))
}

/// Cursor's file, with its folder: Cursor is on this computer.
fn cursor(m: &Machine) -> PathBuf {
    m.folder(".cursor").join("mcp.json")
}

/// Claude Desktop's file, with its folder.
fn claude_desktop(m: &Machine) -> PathBuf {
    m.folder("Library/Application Support/Claude")
        .join("claude_desktop_config.json")
}

/// A Cursor file with a given `engramma` entry beside another server.
fn cursor_file(m: &Machine, entry: &str) -> (PathBuf, String) {
    let file = cursor(m);
    let text = format!(
        "{{\n  \"mcpServers\": {{\n    \"other\": {{ \"command\": \"x\", \"args\": [] }},\n    \"engramma\": {entry}\n  }}\n}}\n"
    );
    std::fs::write(&file, &text).unwrap(/* t */);
    (file, text)
}

/// The ids the JSON lists, in the order of the table.
fn ids(v: &Value) -> Vec<String> {
    v["clients"]
        .as_array()
        .expect(/* t */ "the clients")
        .iter()
        .map(|c| c["id"].as_str().unwrap_or_default().to_string())
        .collect()
}

fn row<'a>(v: &'a Value, id: &str) -> &'a Value {
    v["clients"]
        .as_array()
        .expect(/* t */ "the clients")
        .iter()
        .find(|c| c["id"] == id)
        .unwrap_or_else(|| panic!("no row for {id}: {v}"))
}

/// What `grants explain` answers for an action.
fn allowed(v: &Value, action: &str) -> bool {
    v["answers"]
        .as_array()
        .unwrap(/* t */)
        .iter()
        .find(|a| a["action"] == action)
        .unwrap_or_else(|| panic!("no answer for {action}: {v}"))["allowed"]
        == true
}

/// Only what is on the computer is found — and only what is found is
/// touched: no folder of a client that is not there is created.
#[test]
fn connect_detects_only_what_is_there() {
    let m = Machine::new();
    m.fake("claude", Fake::Claude);
    let cursor_file = cursor(&m);
    let out = m.ok(&["connect", "--yes"]);
    let said = words(&out);
    assert!(
        said.contains("Found 2 assistants on this computer"),
        "{said}"
    );
    assert!(
        said.contains("✓ Claude Code") && said.contains("✓ Cursor"),
        "{said}"
    );
    for gone in OTHERS {
        assert!(!said.contains(gone), "{gone} is not there: {said}");
    }
    assert!(cursor_file.exists(), "the file was written");
    for absent in [
        ".codex",
        ".gemini",
        ".zcode",
        ".grok",
        ".config",
        "Library/Application Support/Claude",
        "Library/Application Support/Code",
    ] {
        assert!(!m.home.join(absent).exists(), "{absent} was created");
    }
    let v = m.json(&["connect", "--yes", "--json"]);
    assert_eq!(ids(&v), ["claude-code", "cursor"]);
    assert_eq!(row(&v, "claude-code")["via"], "cli");
    assert_eq!(row(&v, "cursor")["via"], "file");
}

/// The client's CLI writes when there is one, and it gets an argv: the
/// canonical binary as one argument, the identity as another — never a
/// string for a shell to split.
#[test]
fn connect_uses_the_client_cli_with_argv() {
    let m = Machine::new();
    for (name, fake) in [
        ("claude", Fake::Claude),
        ("codex", Fake::Codex),
        ("code", Fake::Code),
        ("gemini", Fake::Gemini),
        ("opencode", Fake::OpenCode),
    ] {
        m.fake(name, fake);
    }
    m.ok(&["connect", "--propose", "--yes"]);
    let want = |head: &[&str], id: &str| -> Vec<String> {
        let mut v: Vec<String> = head.iter().map(|s| s.to_string()).collect();
        v.push(bin());
        v.extend(server_args());
        v.extend([
            "--agent-key".into(),
            m.key(id),
            "--actor".to_string(),
            id.to_string(),
        ]);
        v
    };
    assert_eq!(
        m.args_of("claude"),
        [want(
            &["mcp", "add", "--scope", "user", "engramma", "--"],
            "claude-code"
        )]
    );
    assert_eq!(
        m.args_of("codex"),
        [want(&["mcp", "add", "engramma", "--"], "codex")]
    );
    // Gemini: the command before `--`, the args after it (its parser
    // takes everything after `--` as args, the command included)
    let mut gemini: Vec<String> = ["mcp", "add", "--scope", "user", "engramma"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    gemini.push(bin());
    gemini.push("--".to_string());
    gemini.extend(server_args());
    gemini.extend([
        "--agent-key".into(),
        m.key("gemini"),
        "--actor".to_string(),
        "gemini".to_string(),
    ]);
    assert_eq!(m.args_of("gemini"), [gemini]);
    assert_eq!(
        m.args_of("opencode"),
        [want(
            &["mcp", "add", "--global", "engramma", "--"],
            "opencode"
        )]
    );
    // VS Code takes one JSON object, as one argument
    let code = m.args_of("code");
    assert_eq!(code.len(), 1, "the CLI ran once: {code:?}");
    assert_eq!(code[0].len(), 2, "one option, one object: {code:?}");
    assert_eq!(code[0][0], "--add-mcp");
    let entry: Value = serde_json::from_str(&code[0][1]).expect(/* t */ "one JSON object");
    assert_eq!(
        entry,
        json!({"name": "engramma", "type": "stdio", "command": bin(),
               "args": server_args().into_iter().chain(["--agent-key".into(),m.key("vscode"),"--actor".to_string(), "vscode".to_string()]).collect::<Vec<_>>()})
    );
    // each ran once, and each entry reads back as it should (that is why
    // the run exits 0): the fakes keep their word, and connect checks
    for name in ["claude", "codex", "code", "gemini", "opencode"] {
        assert_eq!(m.args_of(name).len(), 1, "{name} ran once");
    }
    assert_eq!(
        read_json(&m.home.join(".claude.json"))["mcpServers"]["engramma"]["command"],
        bin()
    );
    assert!(
        std::fs::read_to_string(m.home.join(".codex/config.toml"))
            .unwrap(/* t */)
            .contains(&format!("command = \"{}\"", bin())),
        "Codex wrote its TOML"
    );
}

/// A file with other servers keeps them: the same bytes in their values,
/// the same order — `engramma` takes its place among them, where it stood.
#[test]
fn connect_merges_without_touching_other_servers() {
    let m = Machine::new();
    let file = cursor(&m);
    let original = r#"{
  "mcpServers": {
    "zeta": { "command": "z", "args": ["--x", "1"], "env": {"A": "b"} },
    "alpha": { "type": "stdio", "command": "a", "args": [] },
    "engramma": { "command": "/old/engramma", "args": ["mcp", "--cells", "default"] }
  },
  "otherTop": [1, 2, {"k": null}],
  "zzLast": true
}
"#;
    std::fs::write(&file, original).unwrap(/* t */);
    m.ok(&["connect", "--yes", "--client", "cursor", "--propose"]);
    let before: Value = serde_json::from_str(original).unwrap(/* t */);
    let after = read_json(&file);
    assert_eq!(keys(&after), ["mcpServers", "otherTop", "zzLast"]);
    assert_eq!(keys(&after["mcpServers"]), ["zeta", "alpha", "engramma"]);
    for kept in ["zeta", "alpha"] {
        assert_eq!(
            after["mcpServers"][kept].to_string(),
            before["mcpServers"][kept].to_string(),
            "{kept} is the same value, byte for byte"
        );
    }
    assert_eq!(
        after["otherTop"].to_string(),
        before["otherTop"].to_string()
    );
    assert_eq!(after["zzLast"], true);
    let entry = &after["mcpServers"]["engramma"];
    assert_eq!(entry["command"], bin());
    assert_eq!(
        entry["args"],
        json!([
            "mcp",
            "--cells",
            "default",
            "--write",
            "default",
            "--follow-grants",
            "--agent-key",
            &m.key("cursor"),
            "--actor",
            "cursor"
        ])
    );
    assert_eq!(entry["type"], "stdio");
    // the file keeps its indentation (two spaces) and its last newline
    let text = std::fs::read_to_string(&file).unwrap(/* t */);
    assert!(
        text.starts_with("{\n  \"mcpServers\": {\n    \"zeta\""),
        "{text}"
    );
    assert!(text.ends_with("\n"), "{text}");
}

/// Before the write a copy `.bak`; the write is whole or nothing: no
/// temporary file stays, and the file keeps its permissions.
#[test]
fn connect_writes_a_backup_and_atomically() {
    use std::os::unix::fs::PermissionsExt;
    let m = Machine::new();
    let file = cursor(&m);
    let dir = file.parent().unwrap(/* t */).to_path_buf();
    let original =
        "{\n  \"mcpServers\": {\n    \"other\": { \"command\": \"x\", \"args\": [] }\n  }\n}\n";
    std::fs::write(&file, original).unwrap(/* t */);
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap(/* t */);
    let out = m.ok(&["connect", "--yes", "--client", "cursor"]);
    let bak = bak_of(&file);
    assert_eq!(std::fs::read_to_string(&bak).unwrap(/* t */), original);
    assert_eq!(
        std::fs::metadata(&file)
            .unwrap(/* t */)
            .permissions()
            .mode()
            & 0o777,
        0o600,
        "the permissions stay"
    );
    assert_eq!(m.names_in(&dir), ["mcp.json", "mcp.json.bak"]);
    let said = words(&out);
    assert!(said.contains("backup:"), "{said}");
    // the second run has nothing to write: the copy stays the one before
    let before = std::fs::metadata(&bak)
        .unwrap(/* t */)
        .modified()
        .unwrap(/* t */);
    m.ok(&["connect", "--yes", "--client", "cursor"]);
    assert_eq!(
        std::fs::metadata(&bak)
            .unwrap(/* t */)
            .modified()
            .unwrap(/* t */),
        before
    );
}

/// A file that is not plain JSON — a comment is enough — is never
/// rewritten: connect says which file and why, shows the block to paste by
/// hand, and goes on with the others.
#[test]
fn connect_refuses_invalid_json_and_shows_the_block() {
    let m = Machine::new();
    let file = claude_desktop(&m);
    let original = "{\n  // added by hand\n  \"mcpServers\": {}\n}\n";
    std::fs::write(&file, original).unwrap(/* t */);
    let cursor_file = cursor(&m);
    let out = m.run(&["connect", "--yes"]);
    assert_eq!(out.status.code(), Some(4), "{}", words(&out));
    assert_eq!(std::fs::read_to_string(&file).unwrap(/* t */), original);
    assert!(
        !bak_of(&file).exists(),
        "no copy of a file it did not touch"
    );
    let said = words(&out);
    assert!(said.contains("not plain JSON"), "{said}");
    assert!(said.contains("claude_desktop_config.json"), "{said}");
    assert!(said.contains("by hand"), "{said}");
    assert!(said.contains("\"engramma\": {"), "{said}");
    assert!(
        said.contains("--actor") && said.contains("claude-desktop"),
        "{said}"
    );
    assert!(said.contains("✗ Claude Desktop"), "{said}");
    // the others go on
    assert!(said.contains("✓ Cursor"), "{said}");
    assert!(read_json(&cursor_file)["mcpServers"]["engramma"]["command"] == bin());
    // the JSON twin says the same (the run exits 4: a client was not connected)
    let out = m.run(&["connect", "--yes", "--json"]);
    assert_eq!(out.status.code(), Some(4));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap(/* t */);
    let r = row(&v, "claude-desktop");
    assert_eq!(r["result"], "refused");
    assert!(
        r["error"]
            .as_str()
            .unwrap_or_default()
            .contains("not plain JSON"),
        "{r}"
    );
    assert!(
        r["by_hand"]
            .as_str()
            .is_some_and(|s| s.contains("\"engramma\": {")),
        "{r}"
    );
    assert_eq!(row(&v, "cursor")["result"], "up-to-date");
}

/// A config that is a symlink is followed: the symlink stays, the file it
/// points to gets the entry, and the copy sits where the person looks.
#[test]
fn connect_follows_a_symlinked_config() {
    let m = Machine::new();
    let link = claude_desktop(&m);
    let elsewhere = m._dir.path().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap(/* t */);
    let real = elsewhere.join("config.json");
    let original = "{\n  \"mcpServers\": {\"other\": { \"command\": \"x\", \"args\": [] }}\n}\n";
    std::fs::write(&real, original).unwrap(/* t */);
    std::os::unix::fs::symlink(&real, &link).unwrap(/* t */);
    let out = m.ok(&["connect", "--yes", "--client", "claude-desktop"]);
    assert!(
        std::fs::symlink_metadata(&link)
            .unwrap(/* t */)
            .file_type()
            .is_symlink(),
        "the symlink is still a symlink"
    );
    assert_eq!(read_json(&real)["mcpServers"]["engramma"]["command"], bin());
    assert_eq!(m.names_in(&elsewhere), ["config.json"]);
    assert_eq!(
        std::fs::read_to_string(bak_of(&link)).unwrap(/* t */),
        original
    );
    let said = words(&out);
    assert!(said.contains("restart Claude Desktop"), "{said}");
    assert!(said.contains("claude_desktop_config.json.bak"), "{said}");
}

/// Run again, connect changes nothing: same mtime, same content — the
/// files, and the copies — and it says so.
#[test]
fn connect_is_idempotent() {
    let m = Machine::new();
    m.fake("claude", Fake::Claude);
    // Claude Code is installed: its configuration is there already, and
    // so is Cursor's
    std::fs::write(m.home.join(".claude.json"), "{\"mcpServers\": {}}\n").unwrap(/* t */);
    let cursor_file = cursor(&m);
    std::fs::write(&cursor_file, "{\n  \"mcpServers\": {}\n}\n").unwrap(/* t */);
    m.ok(&["connect", "--yes"]);
    let files = [
        m.home.join(".claude.json"),
        m.home.join(".claude.json.bak"),
        m.home.join(".cursor/mcp.json"),
        m.home.join(".cursor/mcp.json.bak"),
    ];
    let stamp = |p: &Path| {
        (
            std::fs::metadata(p).unwrap(/* t */).modified().unwrap(/* t */),
            std::fs::read(p).unwrap(/* t */),
        )
    };
    let before: Vec<_> = files.iter().map(|p| stamp(p)).collect();
    std::thread::sleep(Duration::from_millis(30));
    let out = m.ok(&["connect", "--yes"]);
    for (p, before) in files.iter().zip(before) {
        assert_eq!(stamp(p), before, "{} moved", p.display());
    }
    let said = words(&out);
    assert_eq!(
        said.matches("already connected · up to date").count(),
        2,
        "{said}"
    );
    assert_eq!(
        m.args_of("claude").len(),
        1,
        "the CLI ran once, the first time"
    );
}

/// An entry of before was limited to its cells. The new one follows the
/// grants: on its own `--yes` replaces it only when nothing more opens.
#[test]
fn an_unattended_connect_does_not_open_more_memories() {
    let m = Machine::new();
    let file = cursor(&m);
    std::fs::write(&file, "{\"mcpServers\": {}}\n").unwrap(/* t */);
    m.ok(&["connect", "--yes"]);
    let limited = || {
        let mut doc: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&file).unwrap(/* t */)).unwrap(/* t */);
        doc["mcpServers"]["engramma"]["args"]
            .as_array_mut()
            .unwrap(/* t */)
            .retain(|a| a != "--follow-grants");
        std::fs::write(&file, doc.to_string()).unwrap(/* t */);
    };
    let follows = || {
        std::fs::read_to_string(&file)
            .unwrap(/* t */)
            .contains("--follow-grants")
    };
    limited();
    m.ok(&["connect", "--yes"]);
    assert!(follows(), "nothing more to open: replaced");

    limited();
    m.ok(&["cell", "create", "lavoro"]);
    m.ok(&[
        "grants",
        "concede",
        "--tool",
        "cursor",
        "--on",
        "lavoro",
        "--actions",
        "read",
    ]);
    let out = m.run(&["connect", "--yes"]);
    assert!(!out.status.success(), "{}", words(&out));
    let said = String::from_utf8_lossy(&out.stderr).into_owned() + &words(&out);
    assert!(said.contains("lavoro"), "{said}");
    assert!(!follows(), "the entry is the one of before");
    // named, with its cells: the person decided
    m.ok(&[
        "connect", "--client", "cursor", "--cells", "default", "--yes",
    ]);
    assert!(follows());
}

/// No terminal and no `--yes`: connect lists what it found and what it
/// would do, writes nothing — no file, no root — and exits with 2.
#[test]
fn connect_without_tty_and_without_yes_writes_nothing() {
    let m = Machine::new();
    m.fake("claude", Fake::Claude);
    let cursor_file = cursor(&m);
    let out = m.run(&["connect"]);
    assert_eq!(out.status.code(), Some(2), "{}", words(&out));
    assert!(m.args_of("claude").is_empty(), "no CLI ran");
    assert!(!m.home.join(".claude.json").exists());
    assert!(!cursor_file.exists());
    assert!(
        !m.home.join(".engramma").exists(),
        "the root is not created"
    );
    let said = words(&out);
    assert!(
        said.contains("Found 2 assistants on this computer"),
        "{said}"
    );
    assert!(
        said.contains("Claude Code") && said.contains("Cursor"),
        "{said}"
    );
    assert!(
        said.contains("nothing was written") && said.contains("--yes"),
        "{said}"
    );
    // the JSON twin carries the same plan
    let out = m.run(&["connect", "--json"]);
    assert_eq!(out.status.code(), Some(2));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap(/* t */);
    assert_eq!(ids(&v), ["claude-code", "cursor"]);
    assert_eq!(row(&v, "cursor")["result"], "planned");
    assert_eq!(row(&v, "cursor")["action"], "connect");
    assert!(!m.home.join(".engramma").exists());
}

/// After connect the tool holds `read` and `propose` — never `write`; with
/// `--no-propose` only `read`, and the entry has no `--write`.
#[test]
fn connect_never_grants_write() {
    let m = Machine::new();
    cursor(&m);
    m.ok(&[
        "connect",
        "--propose",
        "--yes",
        "--client",
        "cursor",
        "--cells",
        "default",
    ]);
    let v = m.json(&["grants", "explain", "mcp:cursor", "default", "--json"]);
    assert!(allowed(&v, "read"), "read is granted: {v}");
    assert!(allowed(&v, "propose"), "propose is granted: {v}");
    assert!(!allowed(&v, "write"), "write is never granted: {v}");
    assert!(!allowed(&v, "delete"), "delete is never granted: {v}");
    let tools = m.json(&["grants", "tools", "--json"]);
    assert_eq!(tools["tools"][0]["label"], "cursor");
    assert_eq!(tools["tools"][0]["actor"], "mcp:cursor");
    assert_eq!(tools["tools"][0]["source"], "stdio");
    // read only
    let m = Machine::new();
    let cursor_file = cursor(&m);
    m.ok(&[
        "connect",
        "--yes",
        "--client",
        "cursor",
        "--no-propose",
        "--cells",
        "default",
    ]);
    let v = m.json(&["grants", "explain", "mcp:cursor", "default", "--json"]);
    assert!(
        allowed(&v, "read") && !allowed(&v, "propose") && !allowed(&v, "write"),
        "{v}"
    );
    let entry = read_json(&cursor_file);
    let args: Vec<&str> = entry["mcpServers"]["engramma"]["args"]
        .as_array()
        .unwrap(/* t */)
        .iter()
        .filter_map(|a| a.as_str())
        .collect();
    assert_eq!(
        args,
        [
            "mcp",
            "--cells",
            "default",
            "--follow-grants",
            "--agent-key",
            &m.key("cursor"),
            "--actor",
            "cursor"
        ]
    );
}

/// Without a data root, connect creates it as `init` does — and says so.
#[test]
fn connect_creates_the_root_when_missing() {
    let m = Machine::new();
    cursor(&m);
    let root = m.home.join(".engramma");
    assert!(!root.exists());
    let out = m.ok(&["connect", "--yes", "--client", "cursor"]);
    for born in ["cells/default.sqlite", "grants.db", "device.key"] {
        assert!(root.join(born).exists(), "{born} is born with the root");
    }
    let said = words(&out);
    assert!(
        said.contains("created") && said.contains(".engramma") && said.contains("init"),
        "{said}"
    );
    // the JSON twin says it too
    let m = Machine::new();
    cursor(&m);
    let v = m.json(&["connect", "--yes", "--client", "cursor", "--json"]);
    assert_eq!(v["created_root"], true);
    assert_eq!(v["root"], m.home.join(".engramma").display().to_string());
}

/// A client's CLI that fails does not stop the others: that client is
/// «not connected», with the CLI's words, and the run exits non-zero.
#[test]
fn connect_reports_a_failing_client_cli_and_goes_on() {
    let m = Machine::new();
    m.fake("codex", Fake::Broken);
    let cursor_file = cursor(&m);
    let out = m.run(&["connect", "--yes"]);
    assert_eq!(out.status.code(), Some(4), "{}", words(&out));
    let said = words(&out);
    assert!(
        said.contains("✗ Codex") && said.contains("not connected"),
        "{said}"
    );
    assert!(
        said.contains("the config could not be written"),
        "the CLI's words travel: {said}"
    );
    assert!(
        said.contains("codex mcp add engramma --"),
        "how to do it by hand: {said}"
    );
    assert!(said.contains("✓ Cursor"), "{said}");
    assert!(read_json(&cursor_file)["mcpServers"]["engramma"]["command"] == bin());
}

/// A different entry is shown old → new and replaced only on a yes. With
/// no terminal the question cannot be asked: the plan says «replace» and
/// nothing moves. In a terminal, «no» to the replacement leaves the old
/// entry where it is, and «yes» replaces it with a copy beside.
#[test]
fn connect_asks_before_replacing_a_different_entry() {
    let m = Machine::new();
    m.fake("claude", Fake::Claude);
    let (file, old) = cursor_file(&m, OLD_ENTRY);
    let out = m.run(&["connect"]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(std::fs::read_to_string(&file).unwrap(/* t */), old);
    let said = words(&out);
    assert!(said.contains("replace"), "{said}");
    assert!(
        said.contains("now: /old/place/engramma mcp --cells default"),
        "{said}"
    );
    assert!(said.contains("new: "), "{said}");

    // in a terminal: the list, «yes» to connect, then the replacement's own question
    for (answer, replaced) in [("n", false), ("y", true)] {
        let m = Machine::new();
        m.fake("claude", Fake::Claude);
        let (file, old) = cursor_file(&m, OLD_ENTRY);
        let mut cmd = m.cmd();
        cmd.args(["connect", "--hooks"])
            .env("TERM", "xterm")
            .env("NO_COLOR", "1");
        let mut tty = pty::Pty::spawn(&mut cmd);
        let shown = tty.wait_for(
            "Which assistants should use your memory?",
            Duration::from_secs(30),
        );
        assert!(
            shown.contains("Which assistants should use your memory?"),
            "{shown:?}"
        );
        assert!(!pty::has_color(&shown), "NO_COLOR is honoured");
        // the list is up, the two pre-checked: Enter accepts it — the
        // confirmation, since the list no longer has a question after it
        tty.wait_for_a_key_read(Duration::from_secs(30));
        tty.send(b"\r");
        let shown = tty.wait_for(
            "Replace the `engramma` entry of Cursor?",
            Duration::from_secs(30),
        );
        assert!(
            shown.contains("now: /old/place/engramma mcp --cells default"),
            "{shown:?}"
        );
        tty.wait_for_a_key_read(Duration::from_secs(30));
        tty.send(answer.as_bytes());
        let (status, shown) = tty.finish();
        assert!(status.success(), "{status}: {shown:?}");
        assert!(shown.contains("✓ Claude Code"), "{shown:?}");
        // the hooks of Claude Code ride with the entry, written right after
        // the list — Claude Code is connected in both rounds; what the
        // answer declines is Cursor's replacement
        assert!(
            shown.contains("hooks: SessionStart, UserPromptSubmit written in"),
            "{shown:?}"
        );
        assert!(
            m.home.join(".claude").join("settings.json").exists(),
            "the hooks are written with the entry: {shown:?}"
        );
        if replaced {
            assert_eq!(
                read_json(&file)["mcpServers"]["engramma"]["command"],
                bin(),
                "«yes» replaces the entry"
            );
            assert_eq!(std::fs::read_to_string(bak_of(&file)).unwrap(/* t */), old);
            assert!(shown.contains("replaced"), "{shown:?}");
        } else {
            assert_eq!(
                std::fs::read_to_string(&file).unwrap(/* t */),
                old,
                "«no» leaves the entry"
            );
            assert!(!bak_of(&file).exists());
            assert!(shown.contains("left as it was"), "{shown:?}");
        }
    }
}

/// `--dry-run` shows what would change — the diff of a file, the command
/// of a CLI — and writes nothing.
#[test]
fn connect_dry_run_shows_the_diff_and_writes_nothing() {
    let m = Machine::new();
    m.fake("claude", Fake::Claude);
    let (file, original) = cursor_file(&m, OLD_ENTRY);
    let out = m.ok(&["connect", "--dry-run"]);
    assert!(m.args_of("claude").is_empty(), "no CLI ran");
    assert!(!m.home.join(".claude.json").exists());
    assert_eq!(std::fs::read_to_string(&file).unwrap(/* t */), original);
    assert!(!bak_of(&file).exists());
    assert!(!m.home.join(".engramma").exists(), "no root either");
    let said = words(&out);
    assert!(
        said.contains("would run: claude mcp add --scope user engramma -- "),
        "{said}"
    );
    assert!(said.contains("+++ ") && said.contains("@@"), "{said}");
    assert!(
        said.contains("-    \"engramma\": { \"command\": \"/old/place/engramma\""),
        "{said}"
    );
    assert!(said.contains("+    \"engramma\": {"), "{said}");
    assert!(said.contains("nothing was written"), "{said}");
    let v = m.json(&["connect", "--dry-run", "--json"]);
    assert_eq!(v["dry_run"], true);
    assert_eq!(row(&v, "cursor")["result"], "planned");
    assert_eq!(row(&v, "cursor")["action"], "replace");
    assert!(!m.home.join(".engramma").exists());
}

/// A client that is not on the computer, or that connect does not know,
/// is a usage error: nothing is written.
#[test]
fn connect_names_what_is_not_there_as_a_usage_error() {
    let m = Machine::new();
    let cursor_file = cursor(&m);
    let out = m.run(&["connect", "--yes", "--client", "nope"]);
    assert_eq!(out.status.code(), Some(2));
    let said = words(&out);
    assert!(said.contains("unknown client `nope`"), "{said}");
    assert!(
        said.contains(
            "claude-code, claude-desktop, cursor, vscode, codex, gemini, opencode, zcode, grok"
        ),
        "{said}"
    );
    let out = m.run(&["connect", "--yes", "--client", "cursor,vscode"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        words(&out).contains("vscode is not on this computer"),
        "{}",
        words(&out)
    );
    assert!(!cursor_file.exists(), "nothing was written");
}

/// An entry of before, without `--actor`, reads as anonymous — and connect
/// links it again with an identity.
#[test]
fn connect_relinks_an_anonymous_entry_with_an_identity() {
    let m = Machine::new();
    let (file, _) = cursor_file(&m, OLD_ENTRY);
    let said = words(&m.ok(&["connect", "--status"]));
    assert!(said.contains("anonymous (before 0.7.0)"), "{said}");
    let v = m.json(&["connect", "--yes", "--client", "cursor", "--json"]);
    let r = row(&v, "cursor");
    assert_eq!(r["action"], "replace");
    assert_eq!(r["before"]["args"], json!(["mcp", "--cells", "default"]));
    assert_eq!(r["identity"], "mcp:cursor");
    let entry = &read_json(&file)["mcpServers"]["engramma"];
    assert_eq!(
        entry["args"].as_array().unwrap(/* t */).last().unwrap(/* t */),
        "cursor"
    );
    assert!(entry["args"].to_string().contains("--actor"), "{entry}");
    let said = words(&m.ok(&["connect", "--status"]));
    assert!(said.contains("mcp:cursor"), "{said}");
    assert!(!said.contains("anonymous"), "{said}");
}

/// A file that is valid JSON but not the client's shape is not touched
/// either.
#[test]
fn connect_refuses_a_file_whose_shape_is_not_the_clients() {
    let m = Machine::new();
    let file = cursor(&m);
    let original = "[1, 2, 3]\n";
    std::fs::write(&file, original).unwrap(/* t */);
    let out = m.run(&["connect", "--yes", "--client", "cursor"]);
    assert_eq!(out.status.code(), Some(4));
    assert_eq!(std::fs::read_to_string(&file).unwrap(/* t */), original);
    assert!(!bak_of(&file).exists());
    let said = words(&out);
    assert!(
        said.contains("not an object") && said.contains("by hand"),
        "{said}"
    );
}

/// The cells given are the cells exposed; a root that is not the default
/// travels in the entry, absolute.
#[test]
fn connect_takes_the_cells_and_the_root_it_is_given() {
    let m = Machine::new();
    let file = cursor(&m);
    let root = m._dir.path().join("root elsewhere");
    let root = root.to_str().unwrap(/* t */);
    m.ok(&["--root", root, "init"]);
    m.ok(&["--root", root, "cell", "create", "lavoro"]);
    // a cell that does not exist is a usage error, before anything is written
    let out = m.run(&[
        "--root",
        root,
        "connect",
        "--yes",
        "--cells",
        "default,nope",
    ]);
    assert_eq!(out.status.code(), Some(2));
    assert!(words(&out).contains("nope"), "{}", words(&out));
    assert!(!file.exists());
    m.ok(&[
        "--root",
        root,
        "connect",
        "--propose",
        "--yes",
        "--cells",
        "default,lavoro",
    ]);
    let args: Vec<String> = read_json(&file)["mcpServers"]["engramma"]["args"]
        .as_array()
        .unwrap(/* t */)
        .iter()
        .map(|a| a.as_str().unwrap_or_default().to_string())
        .collect();
    assert_eq!(
        args,
        [
            "mcp",
            "--root",
            root,
            "--cells",
            "default,lavoro",
            "--write",
            "default,lavoro",
            "--follow-grants",
            "--agent-key",
            &common::key_path(std::path::Path::new(root), "cursor"),
            "--actor",
            "cursor"
        ]
    );
}

/// A root that connect creates is opened to proposals: nobody chose a
/// policy yet, and a proposal waits for the person. The run says so, with
/// the command that closes it; `--no-propose` leaves the cell closed.
#[test]
fn connect_opens_proposals_on_the_root_it_creates() {
    let m = Machine::new();
    cursor(&m);
    let said = words(&m.ok(&[
        "connect",
        "--propose",
        "--yes",
        "--client",
        "cursor",
        "--cells",
        "default",
    ]));
    assert!(!said.contains("refuses proposals"), "{said}");
    assert!(
        said.contains("default takes proposals") && said.contains("engramma policy set write=off"),
        "{said}"
    );
    let policy = m.json(&["policy", "show"]);
    assert_eq!(policy["policy"]["write"], "confirm");
    // run again: the policy is the person's now, nothing is said twice
    let said = words(&m.ok(&[
        "connect",
        "--propose",
        "--yes",
        "--client",
        "cursor",
        "--cells",
        "default",
    ]));
    assert!(!said.contains("takes proposals"), "{said}");
    assert!(!said.contains("refuses proposals"), "{said}");

    // the JSON twin
    let m = Machine::new();
    cursor(&m);
    let v = m.json(&[
        "connect",
        "--propose",
        "--yes",
        "--client",
        "cursor",
        "--json",
    ]);
    assert_eq!(v["policy"]["default"], "confirm");
    assert_eq!(v["opened"], json!(["default"]));

    // the dry run says it and writes nothing
    let m = Machine::new();
    cursor(&m);
    let said = words(&m.ok(&["connect", "--propose", "--dry-run", "--client", "cursor"]));
    assert!(
        said.contains(
            "Would open default to proposals (policy write: confirm): connect creates the data root.\n\
             each assistant asks you in the chat, or leaves it in the Queue"
        ),
        "{said}"
    );
    assert!(!said.contains("asked in the chat"), "{said}");
    assert!(!m.home.join(".engramma").exists());

    // read only: no proposal to take, the cell stays closed
    let m = Machine::new();
    cursor(&m);
    let said = words(&m.ok(&[
        "connect",
        "--yes",
        "--client",
        "cursor",
        "--no-propose",
        "--cells",
        "default",
    ]));
    assert!(!said.contains("proposals"), "{said}");
    assert_eq!(m.json(&["policy", "show"])["policy"]["write"], "off");
}

/// On a root that was there, the policy is the person's: `--yes` never
/// changes it, and says the command that opens it — the real one.
#[test]
fn connect_leaves_the_policy_of_a_root_that_was_there() {
    let m = Machine::new();
    m.ok(&["init"]);
    cursor(&m);
    let said = words(&m.ok(&[
        "connect",
        "--propose",
        "--yes",
        "--client",
        "cursor",
        "--cells",
        "default",
    ]));
    assert!(
        said.contains("default refuses proposals")
            && said.contains("`engramma policy set write=propose`"),
        "{said}"
    );
    assert_eq!(m.json(&["policy", "show"])["policy"]["write"], "off");
    let v = m.json(&[
        "connect",
        "--propose",
        "--yes",
        "--client",
        "cursor",
        "--json",
    ]);
    assert_eq!(v["policy"]["default"], "off");
    assert_eq!(v["opened"], json!([]));
    // the command it says works
    m.ok(&["policy", "set", "write=propose"]);
    let said = words(&m.ok(&[
        "connect",
        "--propose",
        "--yes",
        "--client",
        "cursor",
        "--cells",
        "default",
    ]));
    assert!(!said.contains("refuses proposals"), "{said}");
    let said = words(&m.ok(&["connect", "--propose", "--dry-run", "--client", "cursor"]));
    assert!(!said.contains("refuses proposals"), "{said}");
    assert!(
        said.contains("Auto can accept without human review"),
        "{said}"
    );

    // another cell: the command names it
    let m = Machine::new();
    m.ok(&["init"]);
    m.ok(&["cell", "create", "lavoro"]);
    cursor(&m);
    let said = words(&m.ok(&[
        "connect",
        "--propose",
        "--yes",
        "--client",
        "cursor",
        "--cells",
        "lavoro",
    ]));
    assert!(
        said.contains("`engramma policy set --cell lavoro write=propose`"),
        "{said}"
    );
    m.ok(&["--cell", "lavoro", "policy", "set", "write=propose"]);
    let said = words(&m.ok(&[
        "connect",
        "--propose",
        "--yes",
        "--client",
        "cursor",
        "--cells",
        "lavoro",
    ]));
    assert!(!said.contains("refuses proposals"), "{said}");
}

/// `--status` says a cell that refuses proposals: the assistants hold
/// `propose`, and without it they would look connected and be refused.
#[test]
fn connect_status_says_a_cell_that_refuses_proposals() {
    let m = Machine::new();
    m.ok(&["init"]);
    cursor(&m);
    m.ok(&[
        "connect",
        "--propose",
        "--yes",
        "--client",
        "cursor",
        "--cells",
        "default",
    ]);
    let said = words(&m.ok(&["connect", "--status"]));
    assert!(
        said.contains("default refuses proposals")
            && said.contains("`engramma policy set write=propose`"),
        "{said}"
    );
    let v = m.json(&["connect", "--status"]);
    assert_eq!(v["policy"]["default"], "off");
    m.ok(&["policy", "set", "write=propose"]);
    let said = words(&m.ok(&["connect", "--status"]));
    assert!(!said.contains("refuses proposals"), "{said}");
    assert_eq!(
        m.json(&["connect", "--status"])["policy"]["default"],
        "propose"
    );
}

#[test]
fn connect_keeps_closed_policy_even_when_proposals_requested() {
    let m = Machine::new();
    m.ok(&["init"]);
    cursor(&m);
    m.ok(&["connect", "--propose", "--yes"]);
    assert_eq!(m.json(&["policy", "show"])["policy"]["write"], "off");
}

/// A cell that already has a policy other than `off` (such as `propose`) is
/// never changed by `connect` — neither with `--yes` nor in a terminal.
#[test]
fn connect_never_changes_a_cell_that_already_has_propose() {
    let m = Machine::new();
    m.ok(&["init"]);
    m.ok(&["policy", "set", "write=propose"]);
    cursor(&m);
    m.ok(&["connect", "--yes", "--client", "cursor"]);
    assert_eq!(
        m.json(&["policy", "show"])["policy"]["write"],
        "propose",
        "connect --yes never overwrites an existing policy"
    );

    // interactive terminal run on another machine with `propose` already set
    let m = Machine::new();
    m.ok(&["init"]);
    m.ok(&["policy", "set", "write=propose"]);
    cursor(&m);
    let mut cmd = m.cmd();
    cmd.args(["connect"])
        .env("TERM", "xterm")
        .env("NO_COLOR", "1");
    let mut tty = pty::Pty::spawn(&mut cmd);
    tty.wait_for(
        "Which assistants should use your memory?",
        Duration::from_secs(30),
    );
    tty.wait_for_a_key_read(Duration::from_secs(30));
    tty.send(b"\r");
    let (status, shown) = tty.finish();
    assert!(status.success(), "{status}: {shown:?}");
    assert!(
        !shown.contains("Open default to proposals"),
        "must not ask to open a cell that already has a policy: {shown:?}"
    );
    assert_eq!(
        m.json(&["policy", "show"])["policy"]["write"],
        "propose",
        "interactive connect never overwrites an existing policy"
    );
}

/// A client with a CLI that is not in the PATH is written in its file: the
/// words say the file, not a command that is not there.
#[test]
fn connect_writes_the_file_when_the_client_cli_is_missing() {
    let m = Machine::new();
    let file = m.folder(".gemini").join("settings.json");
    std::fs::write(&file, "{\"theme\": \"Default\", \"mcpServers\": {}}\n").unwrap(/* t */);
    let out = m.ok(&["connect", "--yes", "--client", "gemini"]);
    let said = words(&out);
    assert!(said.contains("~/.gemini/settings.json (backup:"), "{said}");
    assert!(!said.contains("gemini mcp add"), "{said}");
    let after = read_json(&file);
    assert_eq!(after["theme"], "Default", "the rest of the file stays");
    assert_eq!(
        after["mcpServers"]["engramma"]["args"].as_array().unwrap(/* t */).last().unwrap(/* t */),
        "gemini"
    );
    // and it goes the same way
    let out = m.ok(&["disconnect", "gemini"]);
    assert!(
        words(&out).contains("entry removed from ~/.gemini/settings.json"),
        "{}",
        words(&out)
    );
    assert!(read_json(&file)["mcpServers"].get("engramma").is_none());
}

/// v0.7.0.2: Codex without its CLI — the ChatGPT app reads
/// `~/.codex/config.toml` and brings no `codex`. The folder is enough to
/// find it; connect writes the TOML itself, surgically: an entry of before
/// (a tunnel's `url`, long dead) is replaced whole, the comments and the
/// other servers stay, the copy is left beside it. And it goes the same way.
#[test]
fn connect_writes_codex_toml_when_its_cli_is_missing() {
    let m = Machine::new();
    let file = m.folder(".codex").join("config.toml");
    let before = "# mine\nmodel = \"gpt-5\"\n\n[mcp_servers.playwright]\ncommand = \"npx\" # the browser\nargs = [\"@playwright/mcp\"]\n\n[mcp_servers.engramma]\nenabled = true\nurl = \"https://old.example/mcp\"\n";
    std::fs::write(&file, before).unwrap(/* t */);
    let said = words(&m.ok(&["connect", "--status"]));
    assert!(said.contains("Codex / ChatGPT"), "{said}");
    let out = m.ok(&["connect", "--yes", "--client", "codex"]);
    let said = words(&out);
    assert!(said.contains("~/.codex/config.toml (backup:"), "{said}");
    assert!(!said.contains("codex mcp add"), "{said}");
    assert_eq!(
        std::fs::read_to_string(bak_of(&file)).unwrap(/* t */),
        before
    );
    let after = std::fs::read_to_string(&file).unwrap(/* t */);
    assert!(
        after.starts_with("# mine\nmodel = \"gpt-5\"\n\n[mcp_servers.playwright]\ncommand = \"npx\" # the browser\n"),
        "{after}"
    );
    let v: toml::Value = toml::from_str(&after).unwrap(/* t */);
    let e = &v["mcp_servers"]["engramma"];
    assert_eq!(e["command"].as_str(), Some(bin().as_str()));
    assert_eq!(
        e["args"].as_array().unwrap(/* t */).last().and_then(|a| a.as_str()),
        Some("codex")
    );
    assert!(
        e.get("url").is_none() && e.get("enabled").is_none(),
        "{after}"
    );
    let v = m.json(&["connect", "--status", "--json"]);
    assert_eq!(row(&v, "codex")["connected"], true, "{v}");
    assert_eq!(row(&v, "codex")["identity"], "mcp:codex", "{v}");
    assert_eq!(row(&v, "codex")["via"], "file", "{v}");
    let out = m.ok(&["disconnect", "codex"]);
    assert!(
        words(&out).contains("entry removed from ~/.codex/config.toml"),
        "{}",
        words(&out)
    );
    let after = std::fs::read_to_string(&file).unwrap(/* t */);
    assert!(
        !after.contains("engramma") && after.contains("[mcp_servers.playwright]"),
        "{after}"
    );
}

/// v0.7.0.2: Grok — found by its folder, its own `config.toml` born with
/// the entry alone. Grok reads Cursor's file too, below its own: the entry
/// of its own is what gives it its own identity.
#[test]
fn connect_writes_grok_its_own_entry() {
    let m = Machine::new();
    let dir = m.folder(".grok");
    let out = m.ok(&["connect", "--yes", "--client", "grok"]);
    assert!(
        words(&out).contains("~/.grok/config.toml"),
        "{}",
        words(&out)
    );
    let text = std::fs::read_to_string(dir.join("config.toml")).unwrap(/* t */);
    assert!(text.starts_with("[mcp_servers.engramma]\n"), "{text}");
    let v: toml::Value = toml::from_str(&text).unwrap(/* t */);
    assert_eq!(
        v["mcp_servers"]["engramma"]["args"].as_array().unwrap(/* t */).last().and_then(|a| a.as_str()),
        Some("grok")
    );
    assert!(
        !bak_of(&dir.join("config.toml")).exists(),
        "no copy of nothing"
    );
    m.ok(&["disconnect", "grok"]);
    let text = std::fs::read_to_string(dir.join("config.toml")).unwrap(/* t */);
    assert!(!text.contains("engramma"), "{text}");
}

/// v0.7.0.2: Z Code — `~/.zcode/cli/config.json`, under `mcp.servers`,
/// with the type its document carries; its other servers stay.
#[test]
fn connect_writes_zcode_under_mcp_servers() {
    let m = Machine::new();
    let file = m.folder(".zcode/cli").join("config.json");
    std::fs::write(
        &file,
        "{\n  \"mcp\": {\n    \"servers\": {\n      \"context7\": { \"type\": \"stdio\", \"command\": \"npx\", \"args\": [] }\n    }\n  }\n}\n",
    )
    .unwrap(/* t */);
    let out = m.ok(&["connect", "--yes", "--client", "zcode"]);
    let said = words(&out);
    assert!(said.contains("~/.zcode/cli/config.json (backup:"), "{said}");
    assert!(
        said.contains("Restart Z Code") || said.to_lowercase().contains("restart"),
        "{said}"
    );
    let after = read_json(&file);
    assert_eq!(after["mcp"]["servers"]["context7"]["command"], "npx");
    let e = &after["mcp"]["servers"]["engramma"];
    assert_eq!(e["type"], "stdio");
    assert_eq!(e["command"], bin());
    assert_eq!(
        e["args"].as_array().unwrap(/* t */).last().unwrap(/* t */),
        "zcode"
    );
    m.ok(&["disconnect", "zcode"]);
    assert!(read_json(&file)["mcp"]["servers"].get("engramma").is_none());
}

/// Under «gestisci i permessi» nothing is granted implicitly: the tool is
/// linked, it ASKS, and the person answers from the queue.
#[test]
fn connect_asks_instead_of_granting_under_gestisci() {
    let m = Machine::new();
    cursor(&m);
    m.ok(&["init"]);
    m.ok(&["grants", "revoke", "--all-hosts"]);
    let out = m.ok(&[
        "connect",
        "--propose",
        "--yes",
        "--client",
        "cursor",
        "--cells",
        "default",
    ]);
    let said = words(&out);
    assert!(
        said.contains("asked to read and propose on default")
            && said.contains("engramma grants queue"),
        "{said}"
    );
    let v = m.json(&["grants", "explain", "mcp:cursor", "default"]);
    assert!(!allowed(&v, "read") && !allowed(&v, "propose"), "{v}");
    let queue = m.json(&["grants", "queue"]);
    let asks = queue["queue"].as_array().unwrap(/* t */);
    assert_eq!(asks.len(), 1, "{queue}");
    assert_eq!(asks[0]["actions"], json!(["read", "propose"]));
    let id = asks[0]["id"].as_str().unwrap(/* t */).to_string();
    m.ok(&["grants", "answer", &id]);
    let v = m.json(&["grants", "explain", "mcp:cursor", "default"]);
    assert!(
        allowed(&v, "read") && allowed(&v, "propose") && !allowed(&v, "write"),
        "{v}"
    );
    let v = m.json(&[
        "connect",
        "--propose",
        "--yes",
        "--client",
        "cursor",
        "--json",
    ]);
    assert_eq!(row(&v, "cursor")["result"], "up-to-date");
    assert_eq!(
        row(&v, "cursor")["grants"],
        json!({"default": ["read", "propose"]})
    );
}

/// A client's CLI that never ends does not hold connect forever: past the
/// timeout it is stopped and said, and the others go on.
#[test]
fn connect_gives_up_on_a_cli_that_does_not_end() {
    let m = Machine::new();
    m.fake("codex", Fake::Hanging);
    let cursor_file = cursor(&m);
    let start = std::time::Instant::now();
    let mut cmd = m.cmd();
    cmd.args(["connect", "--yes"])
        .env("ENGRAMMA_CONNECT_CLI_TIMEOUT_MS", "600");
    let out = cmd.output().expect(/* t */ "the CLI runs");
    assert_eq!(out.status.code(), Some(4), "{}", words(&out));
    assert!(start.elapsed() < Duration::from_secs(20), "it did not wait");
    let said = words(&out);
    assert!(
        said.contains("`codex mcp add` did not end within 600 ms"),
        "{said}"
    );
    assert!(said.contains("✓ Cursor"), "{said}");
    assert!(read_json(&cursor_file)["mcpServers"]["engramma"]["command"] == bin());
}

/// v0.8.0-beta.8: a CLI that ends and leaves something running behind it —
/// an updater, holding the CLI's own output open — is not waited for: what
/// counts is that the CLI ended, and what it said.
#[test]
fn connect_does_not_wait_for_what_a_cli_leaves_running() {
    use std::os::unix::fs::PermissionsExt as _;
    let m = Machine::new();
    m.fake("codex", Fake::Hanging);
    let codex = m.bin.join("codex");
    std::fs::write(
        &codex,
        "#!/bin/sh\n/bin/sleep 40 &\necho 'no room left' >&2\nexit 3\n",
    )
    .unwrap(/* t */);
    std::fs::set_permissions(&codex, std::fs::Permissions::from_mode(0o755)).unwrap(/* t */);
    let start = std::time::Instant::now();
    let out = m.run(&["connect", "--yes"]);
    assert!(start.elapsed() < Duration::from_secs(20), "it did not wait");
    let said = words(&out);
    assert!(said.contains("exited with code 3: no room left"), "{said}");
}

/// Cursor installs a `code` of its own: it is not VS Code's. Cursor is
/// found by its folder, and its CLI is never asked a flag of another.
#[test]
fn connect_does_not_mistake_cursors_cli_for_vs_code() {
    let m = Machine::new();
    let inside = m.bin.join("Cursor.app/Contents/Resources/app/bin");
    std::fs::create_dir_all(&inside).unwrap(/* t */);
    m.fake("code", Fake::Code);
    std::fs::rename(m.bin.join("code"), inside.join("code")).unwrap(/* t */);
    std::os::unix::fs::symlink(
        "../Cursor.app/Contents/Resources/app/bin/code",
        m.bin.join("code"),
    )
    .unwrap(/* t */);
    m.folder(".cursor");
    m.ok(&["connect", "--yes"]);
    assert!(
        m.args_of("code").is_empty(),
        "Cursor's CLI was not asked to write for VS Code"
    );
    let v = m.json(&["connect", "--yes", "--json"]);
    assert_eq!(ids(&v), ["cursor"]);
    assert!(
        !m.home.join("Library/Application Support/Code").exists(),
        "no VS Code profile was made"
    );
}

/// An `engramma` entry Claude Code keeps in the LOCAL scope of a project
/// wins there over the user-scope one `connect` writes — it is what its
/// command writes without `--scope user`. Said in the summary and in
/// `--status`, with the way; never touched.
#[test]
fn connect_says_when_older_entries_hide_in_projects() {
    // a computer where Claude Code holds an `engramma` entry in one project
    let computer = || {
        let m = Machine::new();
        m.fake("claude", Fake::Claude);
        let one = m.folder("proj/one");
        let two = m.folder("proj/two");
        let doc = json!({
            "projects": {
                one.display().to_string(): { "mcpServers": { "engramma": { "command": "/old/engramma", "args": [] } } },
                two.display().to_string(): { "mcpServers": { "other": {} } },
            },
            "mcpServers": {},
        });
        std::fs::write(m.home.join(".claude.json"), doc.to_string()).unwrap(/* t */);
        m
    };
    let m = computer();
    let file = m.home.join(".claude.json");
    let before = std::fs::read(&file).unwrap(/* t */);
    let said = words(&m.ok(&["connect", "--status"]));
    assert!(
        said.contains("1 other project holds an `engramma` entry of its own (local scope)")
            && said.contains("claude mcp remove engramma")
            && said.contains("~/proj/one"),
        "{said}"
    );
    assert!(!said.contains("~/proj/two"), "{said}");
    // said, not touched
    assert_eq!(std::fs::read(&file).unwrap(/* t */), before);
    let said = words(&m.ok(&["connect", "--yes", "--client", "claude-code"]));
    assert!(
        said.contains("1 other project holds") && said.contains("~/proj/one"),
        "{said}"
    );
    // the JSON twin
    let m = computer();
    let v = m.json(&["connect", "--yes", "--client", "claude-code", "--json"]);
    assert_eq!(row(&v, "claude-code")["also_in"], json!(["~/proj/one"]));
}

/// `engramma init` ends by saying what comes next — and its JSON stays
/// what it was.
#[test]
fn init_says_connect_comes_next() {
    let m = Machine::new();
    let said = words(&m.ok(&["init"]));
    assert!(said.ends_with("Next: engramma connect\n"), "{said}");
    let v = m.json(&["init"]);
    assert_eq!(
        v,
        json!({"root": m.home.join(".engramma").display().to_string()})
    );
}

#[test]
fn unattended_discovery_requests_instead_of_granting_even_in_free_mode() {
    for flags in [&[][..], &["--client", "cursor"], &["--cells", "default"]] {
        let m = Machine::new();
        cursor(&m);
        let mut args = vec!["connect", "--yes"];
        args.extend_from_slice(flags);
        let v = m.json(&args);
        assert_eq!(row(&v, "cursor")["asked"], json!(["default"]));
        assert!(!allowed(
            &m.json(&["grants", "explain", "mcp:cursor", "default"]),
            "read"
        ));
    }
}

#[test]
fn recovery_offers_only_explicit_new_read_choices_in_one_step() {
    let m = Machine::new();
    cursor(&m);
    m.ok(&[
        "connect",
        "--client",
        "cursor",
        "--cells",
        "default",
        "--yes",
        "--propose",
    ]);
    for (name, keys, read) in [("skip", &b"\r"[..], false), ("select", &b" \r"[..], true)] {
        let dest = m._dir.path().join(name);
        let mut cmd = m.cmd();
        cmd.arg("--root")
            .arg(&dest)
            .arg("recover-archive")
            .arg(m.home.join(".engramma"))
            .arg("--apply");
        let mut tty = pty::Pty::spawn(&mut cmd);
        tty.wait_for("Grant read access", Duration::from_secs(8));
        tty.wait_for_a_key_read(Duration::from_secs(8));
        tty.send(keys);
        let (status, text) = tty.finish();
        assert!(status.success(), "{text}");
        let v = m.json(&[
            "--root",
            dest.to_str().unwrap(),
            "grants",
            "explain",
            "mcp:cursor",
            "default",
        ]);
        assert_eq!(allowed(&v, "read"), read, "{v} {text}");
        assert!(!allowed(&v, "propose"));
        assert!(!dest.join(".agent-keys").exists());
    }
}
