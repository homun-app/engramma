// SPDX-License-Identifier: Apache-2.0

//! v0.8.0-beta.8: what `connect` and `disconnect` may trust. A right is
//! given only for an entry that was read back; an entry is gone only when
//! its file says so; a client that left the computer leaves nothing of
//! Engramma's behind; and the profile a client was told to use is the one
//! Engramma reads.
#![cfg(unix)]

mod common;
#[path = "common/connect_machine.rs"]
mod machine;

use std::path::{Path, PathBuf};

use machine::{Fake, Machine, read_json, said as words};
use serde_json::{Value, json};

/// A CLI of one's own in the fake PATH: `body` is the inside of a `case` on
/// its first two words.
fn cli(m: &Machine, name: &str, body: &str) {
    use std::os::unix::fs::PermissionsExt as _;
    let path = m.bin.join(name);
    std::fs::write(
        &path,
        format!("#!/bin/sh\ncase \"$1 $2\" in\n{body}\nesac\nexit 0\n"),
    )
    .unwrap(/* t */);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap(/* t */);
}

fn may(m: &Machine, root: &[&str], client: &str, cell: &str, action: &str) -> bool {
    let actor = format!("mcp:{client}");
    let mut args = root.to_vec();
    args.extend(["grants", "explain", actor.as_str(), cell]);
    let v = m.json(&args);
    v["answers"]
        .as_array()
        .unwrap(/* t */)
        .iter()
        .find(|a| a["action"] == action)
        .unwrap_or_else(|| panic!("no answer for {action}: {v}"))["allowed"]
        == true
}

/// The CLI of OpenCode, writing its entry between `before` and `after`.
fn opencode(m: &Machine, before: &str, after: &str) -> PathBuf {
    let file = m.home.join(".config/opencode/opencode.json");
    cli(
        m,
        "opencode",
        &format!(
            r#""mcp add")
    shift 5
    list=""
    for a in "$@"; do list="$list\"$a\","; done
    /bin/mkdir -p "$HOME/.config/opencode"
    printf '%s"engramma":{{"type":"local","command":[%s]}}%s' '{before}' "${{list%,}}" '{after}' > "$HOME/.config/opencode/opencode.json"
    ;;"#
        ),
    );
    file
}

const OPENCODE: [&str; 7] = [
    "connect",
    "--yes",
    "--propose",
    "--client",
    "opencode",
    "--cells",
    "default,lavoro",
];

/// A CLI that ends well over a file nobody can read back: connected on its
/// word, and with no right until the person gives one. The line says how.
#[test]
fn an_entry_that_does_not_read_back_gets_no_rights() {
    let m = Machine::new();
    m.ok(&["init"]);
    m.ok(&["cell", "create", "lavoro"]);
    opencode(&m, "{ this is not a configuration ", "");
    let v = m.json(&OPENCODE);
    let row = &v["clients"][0];
    assert_eq!(row["verified"], false, "{v}");
    let note = row["note"].as_str().unwrap_or_default();
    assert!(note.contains("no access given"), "{v}");
    let told: Vec<&str> = note
        .split('`')
        .filter_map(|c| c.strip_prefix("engramma "))
        .collect();
    assert_eq!(told.len(), 2, "a command a cell: {v}");
    for cell in ["default", "lavoro"] {
        for action in ["read", "propose"] {
            assert!(!may(&m, &[], "opencode", cell, action));
        }
    }
    // the commands are the ones to run, as they are written
    for line in told {
        m.ok(&line.split(' ').collect::<Vec<_>>());
    }
    for cell in ["default", "lavoro"] {
        for action in ["read", "propose"] {
            assert!(may(&m, &[], "opencode", cell, action), "{cell} {action}");
        }
    }
}

/// What a person took back is not offered again.
#[test]
fn a_right_taken_back_is_not_offered_again() {
    let m = Machine::new();
    m.ok(&["init"]);
    m.ok(&["cell", "create", "lavoro"]);
    opencode(&m, "{\"mcp\":{\"servers\":{", "}}}");
    m.ok(&OPENCODE);
    m.ok(&["grants", "revoke", "--tool", "opencode", "--on", "lavoro"]);
    opencode(&m, "{ this is not a configuration ", "");
    std::fs::remove_file(m.home.join(".config/opencode/opencode.json")).unwrap(/* t */);
    let v = m.json(&OPENCODE);
    let note = v["clients"][0]["note"].as_str().unwrap_or_default();
    assert!(
        note.contains("not verified") && !note.contains("concede"),
        "{v}"
    );
    assert!(!may(&m, &[], "opencode", "lavoro", "read"));
}

/// The configuration of OpenCode may hold comments and trailing commas:
/// they are read, so the entry is proven, and the second run finds it.
#[test]
fn an_entry_among_comments_reads_back() {
    let m = Machine::new();
    m.ok(&["init"]);
    m.ok(&["cell", "create", "lavoro"]);
    let file = opencode(
        &m,
        "{\n  // mine, see https://opencode.ai\n  \"theme\": \"a // b /* c */\", /* two\n lines */\n  \"mcp\": {\"servers\": {",
        ",}},\n}\n",
    );
    let v = m.json(&OPENCODE);
    assert_eq!(v["clients"][0]["verified"], true, "{v}");
    assert!(may(&m, &[], "opencode", "default", "read"));
    let v = m.json(&OPENCODE);
    assert_eq!(v["clients"][0]["result"], "up-to-date", "{v}");

    // and it is still never rewritten by connect: the comments are the person's
    let before = std::fs::read_to_string(&file).unwrap(/* t */);
    let out = m.run(&["disconnect", "opencode"]);
    assert_eq!(out.status.code(), Some(4), "{}", words(&out));
    assert!(words(&out).contains("by hand"), "{}", words(&out));
    assert_eq!(std::fs::read_to_string(&file).unwrap(/* t */), before);
}

/// The same memory under another spelling is the same memory: a cell left
/// out takes its rights with it.
#[test]
fn a_cell_left_out_loses_its_rights_however_the_root_is_written() {
    let m = Machine::new();
    m.folder(".cursor");
    let here = m._dir.path().to_path_buf();
    let whole = here.join("memoria");
    let whole = whole.to_str().unwrap(/* t */);
    m.ok(&["--root", whole, "init"]);
    m.ok(&["--root", whole, "cell", "create", "lavoro"]);
    std::os::unix::fs::symlink(whole, here.join("altra")).unwrap(/* t */);
    let connect = |spelled: &str, cells: &str| {
        let out = m
            .cmd()
            .current_dir(&here)
            .args(["--root", spelled, "connect", "--yes", "--client", "cursor"])
            .args(["--cells", cells])
            .output()
            .expect(/* t */ "the CLI runs");
        assert_eq!(out.status.code(), Some(0), "{}", words(&out));
    };
    for (first, then) in [
        ("memoria", "memoria"),
        (whole, "./memoria"),
        (whole, "altra"),
        ("altra", whole),
    ] {
        connect(first, "default,lavoro");
        m.ok(&[
            "--root",
            whole,
            "grants",
            "concede",
            "--tool",
            "cursor",
            "--on",
            "lavoro",
            "--actions",
            "read",
        ]);
        assert!(may(&m, &["--root", whole], "cursor", "lavoro", "read"));
        connect(then, "default");
        assert!(
            !may(&m, &["--root", whole], "cursor", "lavoro", "read"),
            "connected on `{first}`, then on `{then}`"
        );
    }
}

/// A CLI that writes the new entry and then fails has written it: the file
/// is what counts, and the cell left out loses its rights.
#[test]
fn an_entry_written_by_a_failing_cli_is_the_one_in_force() {
    let m = Machine::new();
    m.fake("claude", Fake::Claude);
    m.ok(&["init"]);
    m.ok(&["cell", "create", "lavoro"]);
    let connect = |cells: &str| {
        m.json(&[
            "connect",
            "--yes",
            "--client",
            "claude-code",
            "--cells",
            cells,
        ])
    };
    connect("default,lavoro");
    assert!(may(&m, &[], "claude-code", "lavoro", "read"));
    let path = m.bin.join("claude");
    let script = std::fs::read_to_string(&path).unwrap(/* t */);
    std::fs::write(
        &path,
        script.replace("exit 0", "[ \"$2\" = remove ] || { echo late >&2; exit 1; }"),
    )
    .unwrap(/* t */);
    let v = connect("default");
    let row = &v["clients"][0];
    assert_eq!(row["result"], "done", "{v}");
    assert!(
        row["note"].as_str().unwrap_or_default().contains("late"),
        "{v}"
    );
    assert!(may(&m, &[], "claude-code", "default", "read"));
    assert!(!may(&m, &[], "claude-code", "lavoro", "read"));
}

/// VS Code reads two files: with an entry in each, taking one away is not
/// a disconnection.
#[test]
fn a_second_entry_of_the_same_client_is_not_forgotten() {
    let m = Machine::new();
    m.fake("code", Fake::Code);
    m.ok(&[
        "connect", "--yes", "--client", "vscode", "--cells", "default",
    ]);
    let other = m.folder(".copilot").join("mcp-config.json");
    std::fs::write(
        &other,
        r#"{"mcpServers":{"engramma":{"command":"/x/engramma","args":["mcp"]}}}"#,
    )
    .unwrap(/* t */);
    let out = m.run(&["disconnect", "vscode"]);
    assert_eq!(out.status.code(), Some(4), "{}", words(&out));
    assert!(
        words(&out).contains("still in ~/.copilot/mcp-config.json"),
        "{}",
        words(&out)
    );
    m.ok(&["disconnect", "vscode"]);
    assert_eq!(read_json(&other), json!({"mcpServers": {}}));
}

/// A `remove` that ends well proves nothing: the entry is gone when the
/// file, read, does not hold the name.
#[test]
fn an_entry_is_gone_only_when_its_file_says_so() {
    for left in [
        "{ cut short",
        r#"{"mcpServers":{"engramma":{"type":"http","url":"https://example.com/mcp"}}}"#,
    ] {
        let m = Machine::new();
        m.fake("claude", Fake::Claude);
        m.ok(&[
            "connect",
            "--yes",
            "--client",
            "claude-code",
            "--cells",
            "default",
        ]);
        cli(
            &m,
            "claude",
            &format!("\"mcp remove\") printf '%s' '{left}' > \"$HOME/.claude.json\" ;;"),
        );
        let out = m.run(&["disconnect", "claude-code"]);
        assert_eq!(out.status.code(), Some(4), "{left}: {}", words(&out));
        assert!(words(&out).contains("not disconnected"), "{}", words(&out));
        // the rights go all the same
        assert!(!may(&m, &[], "claude-code", "default", "read"));
    }
}

/// Claude Code uninstalled before Engramma: its files are still there, and
/// what is Engramma's in them goes.
#[test]
fn a_client_that_left_takes_its_entry_and_hooks_along() {
    let m = Machine::new();
    m.fake("claude", Fake::Claude);
    m.ok(&[
        "connect",
        "--yes",
        "--hooks",
        "--client",
        "claude-code",
        "--cells",
        "default",
    ]);
    std::fs::remove_file(m.bin.join("claude")).unwrap(/* t */);
    let out = m.ok(&["disconnect", "claude-code"]);
    let said = words(&out);
    assert!(
        said.contains("entry removed") && said.contains("hooks removed"),
        "{said}"
    );
    assert_eq!(
        read_json(&m.home.join(".claude.json")),
        json!({"mcpServers": {}})
    );
    assert_eq!(read_json(&m.home.join(".claude/settings.json")), json!({}));

    // nothing left: the client is not here, as before
    let out = m.run(&["disconnect", "claude-code"]);
    assert_eq!(out.status.code(), Some(3), "{}", words(&out));

    // the hooks alone are enough to look
    std::fs::write(
        m.home.join(".claude/settings.json"),
        r#"{"hooks":{"SessionStart":[{"hooks":[{"type":"command","command":"/x/engramma hook claude-code session-start || true"}]}]}}"#,
    )
    .unwrap(/* t */);
    let said = words(&m.ok(&["disconnect", "claude-code"]));
    assert!(said.contains("hooks removed"), "{said}");
}

/// `self uninstall` does not say it took away what stayed.
#[test]
fn uninstall_says_which_assistant_stayed() {
    let m = Machine::new();
    m.fake("claude", Fake::Claude);
    m.ok(&[
        "connect",
        "--yes",
        "--hooks",
        "--client",
        "claude-code",
        "--cells",
        "default",
    ]);
    std::fs::write(m.home.join(".claude/settings.json"), "{ // mine\n}").unwrap(/* t */);
    let out = m.run(&["self", "uninstall", "--yes", "--keep-model"]);
    let said = words(&out);
    assert!(said.contains("claude-code was not disconnected"), "{said}");
    assert!(
        said.contains("Removed: the assistants and their hooks (not claude-code)"),
        "{said}"
    );
}

/// `CLAUDE_CONFIG_DIR` and `CODEX_HOME` move the files of the two clients:
/// the copy, the proof and the hooks are of the file their CLI writes.
#[test]
fn the_profile_a_client_is_told_to_use_is_the_one_read() {
    let m = Machine::new();
    let claude = m._dir.path().join("claude lavoro");
    let codex = m._dir.path().join("codex lavoro");
    std::fs::create_dir_all(&claude).unwrap(/* t */);
    std::fs::create_dir_all(&codex).unwrap(/* t */);
    let entry = r#"command=$1; shift
    list=""
    for a in "$@"; do list="$list\"$a\","; done"#;
    cli(
        &m,
        "claude",
        &format!(
            r#""mcp add") shift 6; {entry}
    printf '{{"mcpServers":{{"engramma":{{"command":"%s","args":[%s]}}}}}}' "$command" "${{list%,}}" > "$CLAUDE_CONFIG_DIR/.claude.json" ;;
"mcp remove") printf '{{}}' > "$CLAUDE_CONFIG_DIR/.claude.json" ;;"#
        ),
    );
    cli(
        &m,
        "codex",
        &format!(
            r#""mcp add") shift 4; {entry}
    printf '[mcp_servers.engramma]\ncommand = "%s"\nargs = [%s]\n' "$command" "${{list%,}}" > "$CODEX_HOME/config.toml" ;;
"mcp remove") printf '' > "$CODEX_HOME/config.toml" ;;"#
        ),
    );
    std::fs::write(claude.join(".claude.json"), "{\"mine\": 1}").unwrap(/* t */);
    let run = |claude_dir: &Path, args: &[&str]| {
        let out = m
            .cmd()
            .current_dir(m._dir.path())
            .env("CLAUDE_CONFIG_DIR", claude_dir)
            .env("CODEX_HOME", &codex)
            .args(args)
            .output()
            .expect(/* t */ "the CLI runs");
        assert_eq!(out.status.code(), Some(0), "{args:?}: {}", words(&out));
        out
    };
    let out = run(
        &claude,
        &[
            "connect",
            "--yes",
            "--hooks",
            "--client",
            "claude-code,codex",
            "--cells",
            "default",
            "--json",
        ],
    );
    let v: Value = serde_json::from_slice(&out.stdout).unwrap(/* t */);
    for (row, file) in [
        (&v["clients"][0], claude.join(".claude.json")),
        (&v["clients"][1], codex.join("config.toml")),
    ] {
        assert_eq!(row["file"], file.display().to_string(), "{v}");
        assert_eq!(row["verified"], true, "{v}");
    }
    assert_eq!(
        read_json(&claude.join(".claude.json.bak")),
        json!({"mine": 1}),
        "the copy is of the file that changed"
    );
    assert!(claude.join("settings.json").exists(), "the hooks");
    assert!(!m.home.join(".claude").exists() && !m.home.join(".claude.json").exists());
    assert!(!m.home.join(".codex").exists());

    // a relative one hangs from the current folder, as the client reads it
    let said = words(&run(Path::new("claude lavoro"), &["connect", "--status"]));
    assert!(said.contains("mcp:claude-code"), "{said}");
    run(&claude, &["disconnect", "claude-code"]);
    run(&claude, &["disconnect", "codex"]);
    assert_eq!(read_json(&claude.join("settings.json")), json!({}));
}

/// A replacement is a `remove` and an `add`: when the second fails, the
/// entry of before is put back as it was, and the copy of before stays.
#[test]
fn a_replacement_that_fails_puts_the_old_entry_back() {
    let m = Machine::new();
    let claude = m.home.join(".claude.json");
    let old = r#"{"mcpServers":{"other":{"command":"x"},"engramma":{"command":"/old/engramma","args":["mcp"],"env":{"A":"1"}}}}"#;
    std::fs::write(&claude, old).unwrap(/* t */);
    cli(
        &m,
        "claude",
        r#""mcp remove") printf '{"mcpServers":{"other":{"command":"x"}},"seen":2}' > "$HOME/.claude.json" ;;
"mcp add") echo "no room" >&2; exit 1 ;;"#,
    );
    let codex = m.folder(".codex").join("config.toml");
    let old_toml = "model = \"m\" # mine\n\n[mcp_servers.engramma]\ncommand = \"/old/engramma\"\nargs = [\"mcp\"]\n\n[mcp_servers.engramma.env]\nA = \"1\"\n";
    std::fs::write(&codex, old_toml).unwrap(/* t */);
    cli(
        &m,
        "codex",
        r#""mcp remove") printf 'model = "m" # mine\n' > "$HOME/.codex/config.toml" ;;
"mcp add") echo "no room" >&2; exit 1 ;;"#,
    );
    let out = m.run(&[
        "connect",
        "--yes",
        "--client",
        "claude-code,codex",
        "--cells",
        "default",
    ]);
    let said = words(&out);
    assert_eq!(out.status.code(), Some(4), "{said}");
    assert_eq!(
        said.matches("the entry of before is back").count(),
        2,
        "{said}"
    );
    assert!(
        said.contains("by hand: engramma connect --client claude-code --cells default"),
        "{said}"
    );
    let now = read_json(&claude);
    assert_eq!(now["seen"], 2, "what the client wrote since stays: {now}");
    assert_eq!(
        now["mcpServers"]["engramma"],
        serde_json::from_str::<Value>(old).unwrap(/* t */)["mcpServers"]["engramma"]
    );
    let now: Value =
        toml::from_str(&std::fs::read_to_string(&codex).unwrap(/* t */)).unwrap(/* t */);
    assert_eq!(
        now["mcp_servers"]["engramma"],
        json!({"command": "/old/engramma", "args": ["mcp"], "env": {"A": "1"}})
    );
    assert_eq!(
        std::fs::read_to_string(m.home.join(".claude.json.bak")).unwrap(/* t */),
        old,
        "the copy is the file of before, not the one in between"
    );
    assert_eq!(
        std::fs::read_to_string(m.home.join(".codex/config.toml.bak")).unwrap(/* t */),
        old_toml
    );
}

/// A `remove` that takes the whole file along, or writes it again for
/// everybody: what is put back may hold a secret of the old entry, and is
/// read by nobody who could not read it before.
#[test]
fn what_is_put_back_is_as_private_as_it_was() {
    use std::os::unix::fs::PermissionsExt as _;
    for removed in [
        "/bin/rm \"$HOME/.claude.json\"",
        "/bin/rm \"$HOME/.claude.json\"; printf '{}' > \"$HOME/.claude.json\"; /bin/chmod 644 \"$HOME/.claude.json\"",
    ] {
        let m = Machine::new();
        let file = m.home.join(".claude.json");
        std::fs::write(
            &file,
            r#"{"mcpServers":{"engramma":{"command":"/old/engramma","args":["mcp"],"env":{"KEY":"s"}}}}"#,
        )
        .unwrap(/* t */);
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap(/* t */);
        cli(
            &m,
            "claude",
            &format!("\"mcp remove\") {removed} ;;\n\"mcp add\") exit 1 ;;"),
        );
        let out = m.run(&[
            "connect",
            "--yes",
            "--client",
            "claude-code",
            "--cells",
            "default",
        ]);
        assert_eq!(out.status.code(), Some(4), "{}", words(&out));
        assert_eq!(
            read_json(&file)["mcpServers"]["engramma"]["env"]["KEY"],
            "s"
        );
        let mode = std::fs::metadata(&file).unwrap(/* t */).permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "{removed}");
    }
}

/// A hook under another matcher does not fire at the start of a session:
/// it is not the one of today, and `connect --hooks` makes it so.
#[test]
fn a_hook_under_another_matcher_is_written_again() {
    let m = Machine::new();
    m.fake("claude", Fake::Claude);
    let connect = [
        "connect",
        "--yes",
        "--hooks",
        "--client",
        "claude-code",
        "--cells",
        "default",
    ];
    m.ok(&connect);
    let file = m.home.join(".claude/settings.json");
    let good = read_json(&file);
    let mut bad = good.clone();
    bad["hooks"]["SessionStart"][0]["matcher"] = json!("resume");
    std::fs::write(&file, bad.to_string()).unwrap(/* t */);
    m.ok(&connect);
    assert_eq!(read_json(&file), good);
}
