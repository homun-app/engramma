// SPDX-License-Identifier: Apache-2.0

//! `connect` and `disconnect` install and take away the hooks of Claude
//! Code in `~/.claude/settings.json`: after its entry, the two hooks of
//! Engramma — the same binary, root and cells as the entry — beside those of
//! every other plugin, which are never touched. Every proof runs on the
//! fake machine of `connect` (`common/connect_machine.rs`): never the real
//! `~/.claude`.

mod common;
#[path = "common/connect_machine.rs"]
mod machine;
#[path = "common/pty.rs"]
mod pty;

use std::path::{Path, PathBuf};
use std::time::Duration;

use machine::{Fake, Machine, binary, keys, read_json, said as words};
use serde_json::{Value, json};

/// The settings of Claude Code as another plugin leaves them: its own
/// `SessionStart` (the shape of Superpowers), keys of its own, and hooks
/// of Engramma's from a run of before — two for one event, one of them
/// in a group that is not ours alone.
const OTHERS: &str = r#"{
  "model": "opus",
  "hooks": {
    "SessionStart": [
      {"matcher": "startup|clear|compact", "hooks": [{"type": "command", "command": "\"${CLAUDE_PLUGIN_ROOT}/hooks/session-start.sh\"", "timeout": 60}]},
      {"hooks": [{"type": "command", "command": "/old/engramma hook claude-code session-start --cells default"}]},
      {"matcher": "startup", "hooks": [{"type": "command", "command": "echo hi"}, {"type": "command", "command": "/old/engramma hook claude-code session-start"}]}
    ],
    "Stop": [{"matcher": "", "hooks": [{"type": "command", "command": "echo stop"}]}]
  },
  "permissions": {"allow": ["Bash"]}
}
"#;

/// The settings with the hooks of another plugin alone: none of Engramma's.
const THEIRS_ALONE: &str = r#"{
  "model": "opus",
  "hooks": {
    "SessionStart": [
      {"matcher": "startup|clear|compact", "hooks": [{"type": "command", "command": "\"${CLAUDE_PLUGIN_ROOT}/hooks/session-start.sh\"", "timeout": 60}]}
    ]
  },
  "permissions": {"allow": ["Bash"]}
}
"#;

fn settings(m: &Machine) -> PathBuf {
    m.home.join(".claude").join("settings.json")
}

fn entry_file(m: &Machine) -> PathBuf {
    m.home.join(".claude.json")
}

fn bak_of(path: &Path) -> PathBuf {
    PathBuf::from(format!("{}.bak", path.display()))
}

fn bin() -> String {
    binary().display().to_string()
}

/// How many hooks of Engramma's a `"hooks"` object holds.
fn ours(hooks: &Value) -> usize {
    fn walk(v: &Value, n: &mut usize) {
        match v {
            Value::String(s) if s.contains(" hook claude-code ") => *n += 1,
            Value::Array(a) => a.iter().for_each(|v| walk(v, n)),
            Value::Object(o) => o.values().for_each(|v| walk(v, n)),
            _ => {}
        }
    }
    let mut n = 0;
    walk(hooks, &mut n);
    n
}

/// The command of the hook of an event, as connect writes it today.
fn command_of(hooks: &Value, event: &str) -> String {
    hooks[event]
        .as_array()
        .expect(/* t */ "the groups of the event")
        .last()
        .expect(/* t */ "a group")["hooks"][0]["command"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

/// A machine with Claude Code on it, and its settings written by `text`.
fn with_settings(text: &str) -> Machine {
    let m = Machine::new();
    m.fake("claude", Fake::Claude);
    m.folder(".claude");
    std::fs::write(settings(&m), text).unwrap(/* t */);
    m
}

/// The line of `connect --status` that speaks of Claude Code.
fn status_line(m: &Machine) -> String {
    words(&m.ok(&["connect", "--status"]))
        .lines()
        .find(|line| line.contains("Claude Code"))
        .unwrap_or_else(|| panic!("no line for Claude Code"))
        .to_string()
}

fn stamp(path: &Path) -> (std::time::SystemTime, Vec<u8>) {
    (
        std::fs::metadata(path)
            .unwrap(/* t */)
            .modified()
            .unwrap(/* t */),
        std::fs::read(path).unwrap(/* t */),
    )
}

/// After its entry, the two hooks: in the shape Claude Code reads, ending
/// with `|| true` (a binary older than the hooks exits 2, and on a prompt
/// a 2 blocks), and said in the summary — in force from the next session.
#[test]
fn connect_writes_the_hooks_of_claude_code_after_its_entry() {
    let m = Machine::new();
    m.fake("claude", Fake::Claude);
    let out = m.ok(&["connect", "--hooks", "--yes", "--client", "claude-code"]);

    // the entry came first, and it is the one of always
    assert_eq!(
        read_json(&entry_file(&m))["mcpServers"]["engramma"]["command"],
        bin()
    );
    let file = settings(&m);
    let doc = read_json(&file);
    assert_eq!(keys(&doc), ["hooks"], "nothing else is written");
    let hooks = &doc["hooks"];
    assert_eq!(keys(hooks), ["SessionStart", "UserPromptSubmit"]);
    assert_eq!(
        hooks["SessionStart"],
        json!([{
            "matcher": "startup|clear|compact",
            "hooks": [{"type": "command",
                       "command": format!("{} hook claude-code session-start --cells default --agent-key '{}' || true", bin(),m.key("claude-code")),
                       "timeout": 10}]
        }])
    );
    assert_eq!(
        hooks["UserPromptSubmit"],
        json!([{
            "hooks": [{"type": "command",
                       "command": format!("{} hook claude-code user-prompt-submit --cells default --agent-key '{}' || true", bin(),m.key("claude-code")),
                       "timeout": 5}]
        }])
    );
    assert!(
        !bak_of(&file).exists(),
        "no copy of a file that was not there"
    );

    let said = words(&out);
    assert!(
        said.contains("hooks") && said.contains(".claude/settings.json"),
        "{said}"
    );
    assert!(
        said.contains("in force from the next session of Claude Code"),
        "{said}"
    );
    let v = m.json(&[
        "connect",
        "--hooks",
        "--yes",
        "--client",
        "claude-code",
        "--json",
    ]);
    let row = &v["clients"][0];
    assert_eq!(row["result"], "up-to-date", "the entry did not move");
    assert_eq!(row["hooks"]["result"], "up-to-date", "{row}");
    assert_eq!(row["hooks"]["file"], file.display().to_string());
}

/// A hook and the entry point at the same memory: the binary, the root
/// and the cells are the entry's own, quoted as the entry's words are.
#[test]
fn the_hooks_speak_of_the_same_memory_as_the_entry() {
    let m = Machine::new();
    m.fake("claude", Fake::Claude);
    let root = m._dir.path().join("root elsewhere");
    let root = root.to_str().unwrap(/* t */);
    m.ok(&["--root", root, "init"]);
    m.ok(&["--root", root, "cell", "create", "lavoro"]);
    m.ok(&[
        "--root",
        root,
        "connect",
        "--propose",
        "--hooks",
        "--yes",
        "--client",
        "claude-code",
        "--cells",
        "default,lavoro",
    ]);
    let entry = read_json(&entry_file(&m))["mcpServers"]["engramma"].clone();
    let args: Vec<&str> = entry["args"]
        .as_array()
        .unwrap(/* t */)
        .iter()
        .filter_map(|a| a.as_str())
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
            &common::key_path(Path::new(root), "claude-code"),
            "--actor",
            "claude-code"
        ]
    );
    let hooks = &read_json(&settings(&m))["hooks"];
    for (event, word) in [
        ("SessionStart", "session-start"),
        ("UserPromptSubmit", "user-prompt-submit"),
    ] {
        let command = command_of(hooks, event);
        assert_eq!(
            command,
            format!(
                "{} --root '{}' hook claude-code {word} --cells default,lavoro --agent-key '{}' || true",
                bin(),
                root,
                common::key_path(Path::new(root), "claude-code")
            ),
            "{event}"
        );
    }
}

/// The hooks of others stay as they are — the group of another plugin,
/// an event that is not ours, the keys of the file — and ours are one per
/// event: the old ones go, a group that held one of ours keeps what is
/// its own, a group left with nothing goes. Run again, nothing moves.
#[test]
fn the_hooks_of_others_stay_and_ours_are_one_per_event() {
    let m = with_settings(OTHERS);
    let file = settings(&m);
    let others: Value = serde_json::from_str(OTHERS).unwrap(/* t */);
    m.ok(&["connect", "--hooks", "--yes", "--client", "claude-code"]);

    let after = read_json(&file);
    assert_eq!(keys(&after), ["model", "hooks", "permissions"]);
    assert_eq!(after["model"], others["model"]);
    assert_eq!(after["permissions"], others["permissions"]);
    let hooks = &after["hooks"];
    assert_eq!(keys(hooks), ["SessionStart", "Stop", "UserPromptSubmit"]);
    assert_eq!(
        hooks["Stop"], others["hooks"]["Stop"],
        "an event that is not ours: the same value, byte for byte"
    );
    let start = hooks["SessionStart"].as_array().unwrap(/* t */);
    assert_eq!(start.len(), 3, "{start:?}");
    assert_eq!(
        start[0], others["hooks"]["SessionStart"][0],
        "the group of the other plugin, first as it was"
    );
    assert_eq!(
        start[1],
        json!({"matcher": "startup", "hooks": [{"type": "command", "command": "echo hi"}]}),
        "a group that was not ours alone keeps what is its own"
    );
    assert_eq!(
        ours(hooks),
        2,
        "one hook of Engramma's in each of the two events"
    );
    assert_eq!(
        hooks["UserPromptSubmit"].as_array().unwrap(/* t */).len(),
        1
    );
    assert!(
        command_of(hooks, "SessionStart").ends_with(" || true"),
        "{}",
        command_of(hooks, "SessionStart")
    );
    assert_eq!(
        std::fs::read_to_string(bak_of(&file)).unwrap(/* t */),
        OTHERS,
        "the copy is the file as it was"
    );
    let text = std::fs::read_to_string(&file).unwrap(/* t */);
    assert!(
        text.starts_with("{\n  \"model\": \"opus\",\n  \"hooks\": {\n    \"SessionStart\": [\n"),
        "the file keeps its indentation: {text}"
    );

    // run again: nothing moves, in the settings any more than in the entry
    let files = [file.clone(), bak_of(&file), entry_file(&m)];
    let before: Vec<_> = files.iter().map(|p| stamp(p)).collect();
    std::thread::sleep(Duration::from_millis(30));
    let out = m.ok(&["connect", "--hooks", "--yes", "--client", "claude-code"]);
    for (p, before) in files.iter().zip(before) {
        assert_eq!(stamp(p), before, "{} moved", p.display());
    }
    let said = words(&out);
    assert!(said.contains("already connected · up to date"), "{said}");
    assert!(
        !said.contains("hooks:"),
        "nothing is said of the hooks: {said}"
    );
    assert_eq!(
        m.args_of("claude").len(),
        1,
        "the CLI ran once, the first time"
    );
}

/// An entry connected by a version without hooks gets them at the next
/// `connect`: the entry is not written again.
#[test]
fn an_entry_that_is_already_there_gets_its_hooks() {
    let m = Machine::new();
    m.fake("claude", Fake::Claude);
    m.ok(&["connect", "--yes", "--client", "claude-code", "--no-hooks"]);
    let entry = entry_file(&m);
    let before = stamp(&entry);
    std::thread::sleep(Duration::from_millis(30));

    let out = m.ok(&["connect", "--hooks", "--yes", "--client", "claude-code"]);
    assert!(settings(&m).exists(), "the hooks are written");
    assert_eq!(stamp(&entry), before, "the entry is the one of before");
    assert_eq!(
        m.args_of("claude").len(),
        1,
        "and the CLI did not run again"
    );
    let said = words(&out);
    assert!(
        said.contains("already connected · up to date")
            && said.contains("hooks:")
            && said.contains("in force from the next session of Claude Code"),
        "{said}"
    );
    let v = m.json(&[
        "connect",
        "--hooks",
        "--yes",
        "--client",
        "claude-code",
        "--json",
    ]);
    assert_eq!(v["clients"][0]["hooks"]["result"], "up-to-date");
}

/// `--no-hooks`: the entry alone. A settings file that holds no hook of
/// Engramma's is not touched, and nothing is said of hooks.
#[test]
fn no_hooks_connects_the_entry_alone() {
    let m = with_settings(THEIRS_ALONE);
    let file = settings(&m);
    let out = m.ok(&["connect", "--yes", "--client", "claude-code", "--no-hooks"]);
    assert_eq!(std::fs::read_to_string(&file).unwrap(/* t */), THEIRS_ALONE);
    assert!(
        !bak_of(&file).exists(),
        "no copy of a file it did not touch"
    );
    assert!(read_json(&entry_file(&m))["mcpServers"]["engramma"]["command"] == bin());
    assert!(!words(&out).contains("hooks"), "{}", words(&out));
    let v = m.json(&[
        "connect",
        "--yes",
        "--client",
        "claude-code",
        "--no-hooks",
        "--json",
    ]);
    assert_eq!(v["clients"][0]["hooks"]["result"], "off");

    // a machine without the folder: not even the folder is born
    let bare = Machine::new();
    bare.fake("claude", Fake::Claude);
    bare.ok(&["connect", "--yes", "--client", "claude-code", "--no-hooks"]);
    assert!(!bare.home.join(".claude").exists());

    // `--status` is not a connection: the flag means nothing there
    let out = m.run(&["connect", "--status", "--no-hooks"]);
    assert_eq!(out.status.code(), Some(2), "{}", words(&out));
}

/// `--no-hooks` is also the way to take the hooks away: an entry that is
/// connected with it leaves none of Engramma's in the settings.
#[test]
fn no_hooks_takes_the_hooks_that_are_there_away() {
    let m = Machine::new();
    m.fake("claude", Fake::Claude);
    m.ok(&["connect", "--hooks", "--yes", "--client", "claude-code"]);
    let file = settings(&m);
    let out = m.ok(&["connect", "--yes", "--client", "claude-code", "--no-hooks"]);
    assert_eq!(
        read_json(&file),
        json!({}),
        "no `hooks` key is left: {}",
        std::fs::read_to_string(&file).unwrap(/* t */)
    );
    assert!(bak_of(&file).exists(), "the copy of the file it rewrote");
    let said = words(&out);
    assert!(
        said.contains("hooks removed") && said.contains(".claude/settings.json.bak"),
        "{said}"
    );
    assert!(
        status_line(&m).contains("hooks: off"),
        "{}",
        status_line(&m)
    );
    // again: nothing is left to take, and nothing is said
    std::fs::remove_file(bak_of(&file)).unwrap(/* t */);
    let out = m.ok(&["connect", "--yes", "--client", "claude-code", "--no-hooks"]);
    assert!(!words(&out).contains("hooks"), "{}", words(&out));
    let v = m.json(&[
        "connect",
        "--yes",
        "--client",
        "claude-code",
        "--no-hooks",
        "--json",
    ]);
    assert_eq!(v["clients"][0]["hooks"]["result"], "off", "{v}");
}

/// A `settings.json` connect cannot read — or whose `hooks` is not an
/// object — keeps the entry going: the hooks alone are not written, and
/// the summary says so in a line, with the reason and the way by hand.
#[test]
fn a_settings_file_that_cannot_be_read_leaves_the_entry_going() {
    let m = Machine::new();
    m.fake("claude", Fake::Claude);
    let file = settings(&m);
    m.folder(".claude");
    let original = "{\n  // added by hand\n  \"hooks\": {}\n}\n";
    std::fs::write(&file, original).unwrap(/* t */);

    let out = m.ok(&["connect", "--hooks", "--yes", "--client", "claude-code"]);
    assert_eq!(
        read_json(&entry_file(&m))["mcpServers"]["engramma"]["command"],
        bin(),
        "the entry is written all the same"
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(/* t */), original);
    assert!(
        !bak_of(&file).exists(),
        "no copy of a file it did not touch"
    );
    let said = words(&out);
    assert!(said.contains("✓ Claude Code"), "{said}");
    assert!(
        said.contains("hooks not written")
            && said.contains(".claude/settings.json")
            && said.contains("not plain JSON"),
        "{said}"
    );
    assert!(said.contains("paste this by hand"), "{said}");
    let v = m.json(&[
        "connect",
        "--hooks",
        "--yes",
        "--client",
        "claude-code",
        "--json",
    ]);
    let hooks = &v["clients"][0]["hooks"];
    assert_eq!(hooks["result"], "failed", "{v}");
    assert_eq!(
        v["clients"][0]["result"], "up-to-date",
        "the entry is connected"
    );
    assert!(
        hooks["error"]
            .as_str()
            .unwrap_or_default()
            .contains("not plain JSON"),
        "{hooks}"
    );

    // `hooks` that is not an object
    let not_an_object = "{\"hooks\": []}\n";
    std::fs::write(&file, not_an_object).unwrap(/* t */);
    let out = m.ok(&["connect", "--hooks", "--yes", "--client", "claude-code"]);
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(/* t */),
        not_an_object
    );
    let said = words(&out);
    assert!(
        said.contains("hooks not written") && said.contains("`hooks` is an array"),
        "{said}"
    );
}

/// `--dry-run` shows the hooks with the rest of the plan, and writes
/// nothing — not even the folder of Claude Code.
#[test]
fn a_dry_run_shows_the_hooks_and_writes_nothing() {
    let m = Machine::new();
    m.fake("claude", Fake::Claude);
    let out = m.ok(&["connect", "--hooks", "--dry-run", "--client", "claude-code"]);
    let said = words(&out);
    assert!(
        said.contains("would run: claude mcp add --scope user engramma -- "),
        "{said}"
    );
    assert!(
        said.contains("would write: ~/.claude/settings.json"),
        "{said}"
    );
    assert!(said.contains("\"SessionStart\": ["), "{said}");
    assert!(said.contains("\"UserPromptSubmit\": ["), "{said}");
    assert!(
        said.contains("hook claude-code session-start --cells default || true"),
        "{said}"
    );
    assert!(said.contains("nothing was written"), "{said}");
    assert!(m.args_of("claude").is_empty(), "no CLI ran");
    assert!(
        !m.home.join(".claude").exists(),
        "not even the folder is created"
    );
    let v = m.json(&[
        "connect",
        "--hooks",
        "--dry-run",
        "--client",
        "claude-code",
        "--json",
    ]);
    assert_eq!(v["clients"][0]["hooks"]["result"], "planned", "{v}");
    assert!(!m.home.join(".claude").exists());
}

/// `connect --status` says whether the hooks are there: on, off, one
/// event alone, or unknown when the file cannot be read. The JSON twin
/// says it under its own key, and only where Claude Code is.
#[test]
fn status_says_whether_the_hooks_are_there() {
    let m = Machine::new();
    m.fake("claude", Fake::Claude);
    assert!(
        status_line(&m).contains("hooks: off"),
        "{}",
        status_line(&m)
    );
    m.ok(&["connect", "--hooks", "--yes", "--client", "claude-code"]);
    assert!(status_line(&m).contains("hooks: on"), "{}", status_line(&m));

    let file = settings(&m);
    let mut doc = read_json(&file);
    doc["hooks"]
        .as_object_mut()
        .unwrap(/* t */)
        .remove("UserPromptSubmit");
    std::fs::write(&file, doc.to_string()).unwrap(/* t */);
    assert!(
        status_line(&m).contains("hooks: SessionStart only"),
        "{}",
        status_line(&m)
    );
    std::fs::write(&file, "{oops").unwrap(/* t */);
    assert!(
        status_line(&m).contains("hooks: unknown"),
        "{}",
        status_line(&m)
    );

    std::fs::remove_file(&file).unwrap(/* t */);
    m.ok(&["connect", "--hooks", "--yes", "--client", "claude-code"]);
    let v = m.json(&["connect", "--status", "--json"]);
    assert_eq!(
        v["hooks"],
        json!({
            "file": file.display().to_string(),
            "events": ["SessionStart", "UserPromptSubmit"],
            "error": null,
        }),
        "{v}"
    );
    // a computer without Claude Code says nothing of hooks
    let other = Machine::new();
    other.folder(".cursor");
    let v = other.json(&["connect", "--status", "--json"]);
    assert!(v.get("hooks").is_none(), "{v}");
    assert!(!words(&other.ok(&["connect", "--status"])).contains("hooks"));
}

/// `disconnect` takes the hooks of Engramma away, and only those: the
/// group of another plugin and an event that is not ours stay, a group
/// that held one of ours keeps what is its own, the copy is made first.
#[test]
fn disconnect_takes_our_hooks_and_only_those() {
    let m = with_settings(OTHERS);
    m.ok(&["connect", "--hooks", "--yes", "--client", "claude-code"]);
    let file = settings(&m);
    let before = std::fs::read_to_string(&file).unwrap(/* t */);
    let others: Value = serde_json::from_str(OTHERS).unwrap(/* t */);

    let out = m.ok(&["disconnect", "claude-code"]);
    assert!(!entry_file(&m).exists(), "the entry is gone");
    let after = read_json(&file);
    assert_eq!(
        after["hooks"]["SessionStart"],
        json!([
            others["hooks"]["SessionStart"][0].clone(),
            json!({"matcher": "startup", "hooks": [{"type": "command", "command": "echo hi"}]})
        ]),
        "{after}"
    );
    assert!(
        after["hooks"].get("UserPromptSubmit").is_none(),
        "an event left with no hook goes"
    );
    assert_eq!(after["hooks"]["Stop"], others["hooks"]["Stop"]);
    assert_eq!(after["model"], others["model"]);
    assert_eq!(ours(&after["hooks"]), 0);
    assert_eq!(
        std::fs::read_to_string(bak_of(&file)).unwrap(/* t */),
        before,
        "the copy is the file as it was"
    );
    let said = words(&out);
    assert!(
        said.contains("hooks removed") && said.contains(".claude/settings.json.bak"),
        "{said}"
    );
}

/// `disconnect` says what it did of the hooks in its JSON too; with
/// nothing left to take, it says so and makes no copy.
#[test]
fn disconnect_says_what_it_did_of_the_hooks() {
    let m = Machine::new();
    m.fake("claude", Fake::Claude);
    m.ok(&["connect", "--hooks", "--yes", "--client", "claude-code"]);
    let file = settings(&m);
    let out = m.run(&["disconnect", "claude-code", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", words(&out));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap(/* t */);
    assert_eq!(v["hooks"], "removed", "{v}");
    assert_eq!(v["hooks_file"], file.display().to_string());
    assert!(bak_of(&file).exists(), "the copy of the file it rewrote");
    assert_eq!(
        read_json(&file),
        json!({}),
        "a `hooks` key left with nothing goes"
    );

    // again: nothing to take, no copy, exit 0
    std::fs::remove_file(bak_of(&file)).unwrap(/* t */);
    let out = m.run(&["disconnect", "claude-code", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", words(&out));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap(/* t */);
    assert_eq!(v["hooks"], "absent", "{v}");
    assert!(!bak_of(&file).exists(), "no copy when nothing was touched");
}

/// A `settings.json` connect cannot read when `disconnect` runs: the
/// entry goes all the same, the hooks stay — said, with the reason — and
/// the exit says the client was not disconnected whole.
#[test]
fn disconnect_says_when_the_hooks_stay() {
    let m = Machine::new();
    m.fake("claude", Fake::Claude);
    m.ok(&["connect", "--hooks", "--yes", "--client", "claude-code"]);
    let file = settings(&m);
    let broken = "{\n  // added by hand\n  \"hooks\": {}\n}\n";
    std::fs::write(&file, broken).unwrap(/* t */);

    let out = m.run(&["disconnect", "claude-code"]);
    assert_eq!(out.status.code(), Some(4), "{}", words(&out));
    assert!(!entry_file(&m).exists(), "the entry is gone all the same");
    assert_eq!(std::fs::read_to_string(&file).unwrap(/* t */), broken);
    let said = words(&out);
    assert!(
        said.contains("hooks stay") && said.contains("not plain JSON"),
        "{said}"
    );
}

/// No terminal and no `--yes`: the plan shows the hooks with the rest,
/// and nothing is written.
#[test]
fn without_a_terminal_the_plan_shows_the_hooks_and_nothing_is_written() {
    let m = Machine::new();
    m.fake("claude", Fake::Claude);
    let out = m.run(&["connect", "--hooks", "--client", "claude-code"]);
    assert_eq!(out.status.code(), Some(2), "{}", words(&out));
    let said = words(&out);
    assert!(
        said.contains("hooks") && said.contains(".claude/settings.json"),
        "{said}"
    );
    assert!(!m.home.join(".claude").exists(), "nothing is written");
    assert!(m.args_of("claude").is_empty());
}

/// In a terminal, when the entry is already the one of today and only the
/// hooks are missing, they are asked for on their own: a yes writes them,
/// a no leaves everything as it was.
#[test]
fn in_a_terminal_the_hooks_of_an_entry_that_is_there_are_asked() {
    for (answer, written) in [("y", true), ("n", false)] {
        let m = Machine::new();
        m.fake("claude", Fake::Claude);
        m.ok(&["connect", "--yes", "--client", "claude-code", "--no-hooks"]);
        let mut cmd = m.cmd();
        cmd.args(["connect", "--hooks"])
            .env("TERM", "xterm")
            .env("NO_COLOR", "1");
        let mut tty = pty::Pty::spawn(&mut cmd);
        tty.wait_for(
            "Write the hooks of Claude Code in ~/.claude/settings.json?",
            Duration::from_secs(30),
        );
        tty.wait_for_a_key_read(Duration::from_secs(30));
        tty.send(answer.as_bytes());
        let (status, shown) = tty.finish();
        assert!(status.success(), "{status}: {shown:?}");
        assert_eq!(settings(&m).exists(), written, "{shown:?}");
        if written {
            assert!(
                shown.contains("in force from the next session of Claude Code"),
                "{shown:?}"
            );
        } else {
            assert!(shown.contains("hooks left as they were"), "{shown:?}");
        }
        assert_eq!(
            m.args_of("claude").len(),
            1,
            "the entry is not written again"
        );
    }
}

/// A client with no hooks says nothing of them, in the words or in the JSON.
#[test]
fn the_other_clients_say_nothing_of_hooks() {
    let m = Machine::new();
    m.folder(".cursor");
    let v = m.json(&["connect", "--yes", "--client", "cursor", "--json"]);
    assert!(v["clients"][0].get("hooks").is_none(), "{v}");
    assert!(!words(&m.ok(&["connect", "--yes", "--client", "cursor"])).contains("hooks"));
    let v = m.json(&["disconnect", "cursor", "--json"]);
    assert!(v.get("hooks").is_none(), "{v}");
}

fn root(m: &Machine, name: &str) -> String {
    let root = m._dir.path().join(name);
    let root = root.to_str().unwrap(/* t */).to_string();
    m.ok(&["--root", root.as_str(), "init"]);
    root
}

fn hooked_to_another_root() -> (Machine, String, String) {
    let m = Machine::new();
    m.fake("claude", Fake::Claude);
    let a = root(&m, "root a");
    let b = root(&m, "root b");
    m.ok(&[
        "--root",
        a.as_str(),
        "connect",
        "--hooks",
        "--yes",
        "--client",
        "claude-code",
        "--cells",
        "default",
    ]);
    (m, a, b)
}

fn entry_names(m: &Machine, root: &str) -> bool {
    read_json(&entry_file(m))["mcpServers"]["engramma"]["args"]
        .as_array()
        .is_some_and(|args| args.contains(&json!(root)))
}

#[test]
fn switching_archive_removes_only_incompatible_hooks_and_needs_new_opt_in() {
    let (m, a, b) = hooked_to_another_root();
    let file = settings(&m);
    let mut doc = read_json(&file);
    let other: Value = serde_json::from_str(THEIRS_ALONE).unwrap(/* t */);
    doc["hooks"]["SessionStart"].as_array_mut().unwrap(/* t */).push(other["hooks"]["SessionStart"][0].clone());
    std::fs::write(&file, doc.to_string()).unwrap(/* t */);
    let before = stamp(&file);
    let run = |root: &str, flag: &str| {
        m.ok(&[
            "--root",
            root,
            "connect",
            flag,
            "--client",
            "claude-code",
            "--cells",
            "default",
        ])
    };
    run(&a, "--yes");
    assert_eq!(stamp(&file), before);
    let plan = run(&b, "--dry-run");
    assert!(words(&plan).contains("Incompatible Engramma hooks"));
    assert_eq!(stamp(&file), before);
    assert!(entry_names(&m, &a));
    let out = run(&b, "--yes");
    assert!(words(&out).contains("hooks removed"));
    assert!(entry_names(&m, &b));
    assert_eq!(read_json(&file)["hooks"], other["hooks"]);
    assert_eq!(read_json(&bak_of(&file)), doc);
    let after = stamp(&file);
    run(&b, "--yes");
    assert_eq!(stamp(&file), after);
}

#[test]
fn unreadable_hook_settings_block_archive_replacement() {
    let (m, a, b) = hooked_to_another_root();
    let file = settings(&m);
    std::fs::write(&file,"{broken").unwrap(/* t */);
    let before = stamp(&file);
    let out = m.run(&[
        "--root",
        &b,
        "connect",
        "--yes",
        "--client",
        "claude-code",
        "--cells",
        "default",
    ]);
    assert!(!out.status.success());
    assert!(entry_names(&m, &a));
    assert_eq!(stamp(&file), before);
}

#[test]
fn reconnecting_an_unchanged_entry_clears_an_older_archives_hooks() {
    let (m, _, b) = hooked_to_another_root();
    let file = settings(&m);
    let old = std::fs::read(&file).unwrap(/* t */);
    let args = [
        "--root",
        &b,
        "connect",
        "--yes",
        "--client",
        "claude-code",
        "--cells",
        "default",
        "--json",
    ];
    let result = m.json(&args);
    assert_eq!(result["clients"][0]["hooks"]["result"], "off");
    std::fs::write(&file,old).unwrap(/* t */);
    let result = m.json(&args);
    assert_eq!(result["clients"][0]["result"], "up-to-date");
    assert_eq!(read_json(&file), json!({}));
}
