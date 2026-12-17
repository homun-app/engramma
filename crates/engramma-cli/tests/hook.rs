// SPDX-License-Identifier: Apache-2.0

//! `engramma hook claude-code <event>` from the command line: the two hooks
//! of Claude Code read their event on stdin and answer on stdout — the rule
//! and the index of the notes at the start of a session, a reminder when a
//! message asks to remember — and never block: whatever is wrong, the exit
//! is 0 and a line on stderr says it.
//!
//! Every proof runs on a fake HOME and a fake PATH (`common/connect_machine.rs`),
//! on a memory as `connect` leaves it for Claude Code.

mod common;
#[path = "common/connect_machine.rs"]
mod machine;

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::time::Instant;

use engramma_core::format::{At, Confidence, Lang, Note, NoteType, Status};
use machine::{Fake, Lossy, Machine};
use serde_json::{Value, json};
use time::OffsetDateTime;

/// The rule of `SessionStart`, as the spec fixes it: the binary is held to
/// these words.
const RULE: &str = "Engramma is this user's shared memory, across assistants and people (MCP server `engramma`).\n\
                    - When the user asks you to remember a fact about people, projects, dates, decisions or preferences, propose it to Engramma with `memory_propose`. Do NOT write it to your own file memory: that is only for your working notes about code and how to work.\n\
                    - To correct a fact listed below, propose with `supersedes` set to its id.\n\
                    - Before answering about the user's facts, look at the index below; use `memory_search` for anything not in it.";

/// The reminder of `UserPromptSubmit`.
const REMINDER: &str = "If the user is asking you to remember a fact for later, propose it to Engramma with memory_propose (server engramma), not to your file memory. If it is only an instruction for the current task, ignore this note.";

/// What the hook says on stderr when something is wrong.
const SAID: &str = "engramma hook:";

/// A memory as `connect` leaves it for Claude Code: a root in a temporary
/// folder, the `default` cell, and the tool `mcp:claude-code` linked with
/// `read` and `propose` on it.
struct Memory {
    m: Machine,
    root: PathBuf,
}

impl Memory {
    fn connected() -> Self {
        let m = Machine::new();
        m.fake("claude", Fake::Claude);
        let root = m._dir.path().join("root");
        let said = root.display().to_string();
        m.ok(&[
            "--root",
            &said,
            "connect",
            "--hooks",
            "--propose",
            "--yes",
            "--client",
            "claude-code",
            "--cells",
            "default",
        ]);
        Self { m, root }
    }

    /// A folder of the memory's own: the project Claude Code starts in.
    fn project(&self, name: &str) -> PathBuf {
        let dir = self.m._dir.path().join(name);
        std::fs::create_dir_all(&dir).unwrap(/* t */);
        dir
    }

    /// A note of the `default` cell, through the CLI: `stated` is active,
    /// `external` is born in quarantine. Back comes its id.
    fn add(&self, title: &str, body: &str, confidence: &str) -> String {
        let file = self.m._dir.path().join("note.md");
        std::fs::write(&file, body).unwrap(/* t */);
        let out = self.m.ok(&[
            "--root",
            &self.root.display().to_string(),
            "add",
            file.to_str().unwrap(/* t */),
            "--source",
            "cli",
            "--confidence",
            confidence,
            "--title",
            title,
        ]);
        out.stdout_lossy()
            .split_whitespace()
            .last()
            .unwrap_or_default()
            .to_string()
    }

    /// Run the hook on `root` (this memory's by default) with `event` on
    /// stdin, from `cwd`.
    fn hook(
        &self,
        root: Option<&Path>,
        event: &str,
        stdin: Option<&str>,
        cwd: &Path,
        cells: &[&str],
    ) -> Output {
        let mut cmd = self.m.cmd();
        cmd.arg("--root").arg(root.unwrap_or(&self.root)).args([
            "hook",
            "claude-code",
            event,
            "--agent-key",
            &common::key_path(&self.root, "claude-code"),
        ]);
        if !cells.is_empty() {
            cmd.arg("--cells").arg(cells.join(","));
        }
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .current_dir(cwd);
        let mut child = cmd.spawn().expect(/* t */ "the hook runs");
        let mut pipe = child.stdin.take().expect(/* t */ "the hook's stdin");
        if let Some(text) = stdin {
            pipe.write_all(text.as_bytes()).expect(/* t */ "the event");
        }
        drop(pipe);
        child.wait_with_output().expect(/* t */ "the hook ends")
    }
}

/// The event of `SessionStart`, as Claude Code writes it.
fn session_start(cwd: &Path) -> String {
    json!({
        "session_id": "abc123",
        "transcript_path": "/nowhere/transcript.jsonl",
        "cwd": cwd,
        "hook_event_name": "SessionStart",
        "source": "startup",
    })
    .to_string()
}

/// The event of `UserPromptSubmit`, as Claude Code writes it.
fn user_prompt(prompt: &str) -> String {
    json!({
        "session_id": "abc123",
        "cwd": "/nowhere",
        "permission_mode": "default",
        "hook_event_name": "UserPromptSubmit",
        "prompt": prompt,
    })
    .to_string()
}

/// What the hook answered: the only object of stdout is the one of the
/// spec, and back come its event and its context.
fn answered(out: &Output) -> (String, String) {
    let v: Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("not JSON ({e}):\n{}", out.stdout_lossy()));
    assert_eq!(v.as_object().map(|o| o.len()), Some(1), "{v}");
    let specific = &v["hookSpecificOutput"];
    assert_eq!(specific.as_object().map(|o| o.len()), Some(2), "{v}");
    (
        specific["hookEventName"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
        specific["additionalContext"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
    )
}

/// A fact born now, in English.
fn note(title: &str, body: &str) -> Note {
    let now = At(OffsetDateTime::now_utc());
    Note {
        id: engramma_core::id::new_ulid().unwrap(/* t */),
        note_type: NoteType::Fact,
        title: Some(title.to_string()),
        body: body.to_string(),
        tags: vec![],
        scope: None,
        lang: Some(Lang::En),
        source: "cli".to_string(),
        confidence: Confidence::Stated,
        status: Status::Active,
        valid_from: None,
        valid_to: None,
        supersedes: vec![],
        created_at: now,
        updated_at: now,
        extensions: vec![],
    }
}

/// At the start of a session: the rule, and under it the index — an active
/// note in it, a note in quarantine never. The note of the project comes
/// first although it is the oldest one.
#[test]
fn session_start_puts_the_rule_and_the_index_in_the_context() {
    let memory = Memory::connected();
    let active = memory.add(
        "Kite launch",
        "The Kite launch is on 20 January 2027.",
        "stated",
    );
    let newer = memory.add("Grocery list", "Buy oat milk and lentils.", "stated");
    let rumour = memory.add("A rumour", "The launch is said to slip.", "external");
    let project = memory.project("Kite");

    let out = memory.hook(
        None,
        "session-start",
        Some(&session_start(&project)),
        &project,
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", out.stderr_lossy());
    assert_eq!(out.stderr, Vec::<u8>::new(), "nothing is wrong");
    assert_eq!(
        out.stdout.iter().filter(|b| **b == b'\n').count(),
        1,
        "one line of JSON"
    );

    let (event, context) = answered(&out);
    assert_eq!(event, "SessionStart");
    let index = context
        .strip_prefix(RULE)
        .expect(/* t */ "the rule comes first");
    assert!(index.starts_with("\n\n<<<BEGIN ENGRAMMA INDEX"), "{index}");
    assert!(index.ends_with("<<<END ENGRAMMA INDEX>>>"), "{index}");
    assert!(
        !index.contains("active notes"),
        "everything is shown: {index}"
    );
    let id8 = |id: &str| id[id.len() - 8..].to_string();
    assert!(
        index.contains(&format!(
            "{} · Kite launch — The Kite launch is on 20 January 2027.",
            id8(&active)
        )),
        "{index}"
    );
    // the note of the project first, the newer one after it
    let kite = index.find(&id8(&active)).unwrap(/* t */);
    let grocery = index.find(&id8(&newer)).unwrap(/* t */);
    assert!(kite < grocery, "{index}");
    let hidden = id8(&rumour);
    assert!(
        !index.contains(&hidden) && !index.contains("A rumour") && !index.contains("said to slip"),
        "a note in quarantine is in the index: {index}"
    );
}

/// The index ends at its forty lines, and the last line counts what stayed
/// out. Without `--cells`, it is the `default` cell; without a `cwd` in the
/// event, the project is the folder of the process.
#[test]
fn the_index_ends_at_forty_lines_and_says_how_many_are_active() {
    let memory = Memory::connected();
    {
        let cell = engramma_core::Cell::open_unjudged(
            &memory.root.join("cells").join("default.sqlite"),
        )
        .unwrap(/* t */);
        for n in 0..45 {
            let n = note(&format!("Fact {n}"), &format!("The fact number {n}."));
            cell.put_note(&n, "user").unwrap(/* t */);
        }
    }
    let project = memory.project("Harbor");
    let out = memory.hook(None, "session-start", Some("{}"), &project, &[]);
    assert_eq!(out.status.code(), Some(0), "{}", out.stderr_lossy());
    assert_eq!(out.stderr, Vec::<u8>::new(), "nothing is wrong");
    let (event, context) = answered(&out);
    assert_eq!(event, "SessionStart");
    let lines: Vec<&str> = context
        .lines()
        .filter(|line| line.contains(" · "))
        .collect();
    assert_eq!(lines.len(), 40, "{context}");
    // the newest first
    assert!(
        lines[0].contains("Fact 44") && lines[1].contains("Fact 43"),
        "{context}"
    );
    assert!(
        context.ends_with("(40 of 45 active notes; use memory_search for the rest)"),
        "{context}"
    );
}

/// A message that asks to remember gets the reminder; one that only asks
/// about the memory gets nothing — and the memory is never opened for it.
#[test]
fn user_prompt_submit_reminds_only_when_asked_to_remember() {
    let memory = Memory::connected();
    let nowhere = memory.m._dir.path().join("nowhere");
    let project = memory.project("Kite");

    let out = memory.hook(
        Some(&nowhere),
        "user-prompt-submit",
        Some(&user_prompt("Remember this: Marta moved the Kite launch")),
        &project,
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", out.stderr_lossy());
    assert_eq!(out.stderr, Vec::<u8>::new(), "nothing is wrong");
    assert_eq!(
        answered(&out),
        ("UserPromptSubmit".to_string(), REMINDER.to_string())
    );

    let out = memory.hook(
        Some(&nowhere),
        "user-prompt-submit",
        Some(&user_prompt("what did Marta say?")),
        &project,
        &[],
    );
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(out.stdout, Vec::<u8>::new(), "nothing is printed");
    assert_eq!(out.stderr, Vec::<u8>::new(), "and nothing is wrong");
    assert!(!nowhere.exists(), "the hook wrote nothing anywhere");

    // instructions about the work in hand, not facts to remember: nothing
    for prompt in [
        "Save this file and run the tests",
        "Speichere die Datei",
        "Don't forget to run clippy",
        "Note that this fails on Linux",
    ] {
        let out = memory.hook(
            Some(&nowhere),
            "user-prompt-submit",
            Some(&user_prompt(prompt)),
            &project,
            &[],
        );
        assert_eq!(out.status.code(), Some(0), "{prompt}");
        assert_eq!(out.stdout, Vec::<u8>::new(), "no reminder for `{prompt}`");
    }
}

/// Nothing blocks Claude Code: a root that is not there, a stdin that is
/// empty or is not JSON, a memory without a registry — the exit is 0, the
/// rule is there all the same, and one line on stderr says why.
#[test]
fn nothing_ever_blocks_claude_code() {
    let memory = Memory::connected();
    let project = memory.project("Kite");

    // a root that is not there: the rule alone, and nothing is born
    let nowhere = memory.m._dir.path().join("nowhere");
    let out = memory.hook(
        Some(&nowhere),
        "session-start",
        Some(&session_start(&project)),
        &project,
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", out.stderr_lossy());
    assert_eq!(
        answered(&out),
        ("SessionStart".to_string(), RULE.to_string())
    );
    let said = out.stderr_lossy();
    assert!(said.starts_with(SAID), "{said}");
    assert_eq!(said.lines().count(), 1, "one line: {said}");
    assert!(!nowhere.exists(), "the hook creates no root");

    // an empty stdin
    for event in ["session-start", "user-prompt-submit"] {
        let out = memory.hook(None, event, None, &project, &[]);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{event}: {}",
            out.stderr_lossy()
        );
        if event == "session-start" {
            assert_eq!(answered(&out).1, RULE, "the rule alone");
        } else {
            assert_eq!(out.stdout, Vec::<u8>::new(), "nothing is printed");
        }
        assert!(
            out.stderr_lossy().starts_with(SAID),
            "{}",
            out.stderr_lossy()
        );
    }

    // a stdin that is not JSON, and one that is not an object
    for stdin in ["{oops", "[]", "\"a string\""] {
        let out = memory.hook(None, "session-start", Some(stdin), &project, &[]);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{stdin}: {}",
            out.stderr_lossy()
        );
        assert_eq!(answered(&out).1, RULE, "the rule alone");
        assert!(
            out.stderr_lossy().starts_with(SAID),
            "{}",
            out.stderr_lossy()
        );
    }

    // a memory of before the grants: a cell, no registry — and none is born
    let old = memory.m._dir.path().join("old root");
    std::fs::create_dir_all(old.join("cells")).unwrap(/* t */);
    {
        let cell = engramma_core::Cell::create_unjudged(
            &old.join("cells").join("default.sqlite"),
            "default",
            "user",
        )
        .unwrap(/* t */);
        cell.put_note(&note("Kite launch", "The Kite launch is on 20 January 2027."), "cli")
            .unwrap(/* t */);
    }
    let out = memory.hook(
        Some(&old),
        "session-start",
        Some(&session_start(&project)),
        &project,
        &[],
    );
    assert_eq!(out.status.code(), Some(0), "{}", out.stderr_lossy());
    assert_eq!(
        answered(&out).1,
        RULE,
        "the rule alone: no registry, no index"
    );
    assert!(
        out.stderr_lossy().contains("agent key"),
        "{}",
        out.stderr_lossy()
    );
    assert!(
        !old.join("grants.db").exists(),
        "the hook writes no registry"
    );
    assert!(!old.join("device.key").exists(), "and no device key");
}

/// Only the cells the tool may read enter the index: a cell it holds
/// nothing on stays out — said — and the rule is there all the same.
#[test]
fn only_the_cells_the_tool_may_read_enter_the_index() {
    let memory = Memory::connected();
    let root = memory.root.display().to_string();
    memory.add(
        "Kite launch",
        "The Kite launch is on 20 January 2027.",
        "stated",
    );
    memory.m.ok(&["--root", &root, "cell", "create", "lavoro"]);
    let body = memory.m._dir.path().join("lavoro.md");
    std::fs::write(&body, "The payroll runs on the 27th.").unwrap(/* t */);
    memory.m.ok(&[
        "--root",
        &root,
        "--cell",
        "lavoro",
        "add",
        body.to_str().unwrap(/* t */),
        "--source",
        "cli",
        "--confidence",
        "stated",
        "--title",
        "Payroll run",
    ]);
    let project = memory.project("Kite");
    let event = session_start(&project);

    let out = memory.hook(
        None,
        "session-start",
        Some(&event),
        &project,
        &["default", "lavoro"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", out.stderr_lossy());
    let context = answered(&out).1;
    assert!(context.contains("Kite launch"), "{context}");
    assert!(!context.contains("Payroll run"), "{context}");
    let said = out.stderr_lossy();
    assert!(
        said.starts_with(SAID) && said.contains("`lavoro`"),
        "{said}"
    );

    // the person concedes the cell: its notes enter, and a line says its cell
    memory.m.ok(&[
        "--root",
        &root,
        "grants",
        "concede",
        "--tool",
        "claude-code",
        "--on",
        "lavoro",
        "--actions",
        "read",
    ]);
    let out = memory.hook(
        None,
        "session-start",
        Some(&event),
        &project,
        &["default", "lavoro"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", out.stderr_lossy());
    assert_eq!(out.stderr, Vec::<u8>::new(), "nothing is left out");
    let context = answered(&out).1;
    let lines: Vec<&str> = context
        .lines()
        .filter(|line| line.contains(" · "))
        .collect();
    assert_eq!(lines.len(), 2, "{context}");
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("default/") && line.contains("Kite launch")),
        "{context}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("lavoro/") && line.contains("Payroll run")),
        "{context}"
    );
}

/// The hook is Claude Code's alone, and a program's: hidden from the help.
#[test]
fn the_hook_is_hidden_from_the_help() {
    let memory = Memory::connected();
    let help = memory.m.ok(&["--help"]).stdout_lossy();
    assert!(!help.contains("hook"), "{help}");
}

/// The hook never exits 2 — on `UserPromptSubmit` a 2 blocks the prompt. A
/// client or an event it does not know, or none named at all, is said on
/// stderr in one line and the exit is 0 all the same: nothing on stdout,
/// save the rule alone for `session-start`.
#[test]
fn an_error_of_use_never_blocks_claude_code() {
    let memory = Memory::connected();
    let project = memory.project("Kite");
    let event = session_start(&project);
    let run = |args: &[&str]| -> Output {
        let mut cmd = memory.m.cmd();
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .args(args);
        let mut child = cmd.spawn().unwrap(/* t */);
        child
            .stdin
            .take()
            .unwrap(/* t */)
            .write_all(event.as_bytes())
            .unwrap(/* t */);
        child.wait_with_output().unwrap(/* t */)
    };

    // an event it does not know: nothing on stdout, and the line says the event
    let out = run(&["hook", "claude-code", "session-startt"]);
    assert_eq!(out.status.code(), Some(0), "{}", out.stderr_lossy());
    assert_eq!(out.stdout, Vec::<u8>::new());
    let said = out.stderr_lossy();
    assert!(
        said.starts_with(SAID) && said.contains("session-startt"),
        "{said}"
    );

    // a client it does not know: the rule alone for `session-start`,
    // nothing for a prompt
    let out = run(&["hook", "other-tool", "session-start"]);
    assert_eq!(out.status.code(), Some(0), "{}", out.stderr_lossy());
    assert_eq!(
        answered(&out),
        ("SessionStart".to_string(), RULE.to_string())
    );
    let said = out.stderr_lossy();
    assert!(
        said.starts_with(SAID) && said.contains("other-tool"),
        "{said}"
    );
    let out = run(&["hook", "other-tool", "user-prompt-submit"]);
    assert_eq!(out.status.code(), Some(0), "{}", out.stderr_lossy());
    assert_eq!(out.stdout, Vec::<u8>::new());
    assert!(
        out.stderr_lossy().starts_with(SAID) && out.stderr_lossy().contains("other-tool"),
        "{}",
        out.stderr_lossy()
    );

    // nothing named at all
    for args in [vec!["hook"], vec!["hook", "claude-code"]] {
        let out = run(&args);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{args:?}: {}",
            out.stderr_lossy()
        );
        assert_eq!(out.stdout, Vec::<u8>::new(), "{args:?}");
        let said = out.stderr_lossy();
        assert!(
            said.starts_with(SAID) && said.lines().count() == 1,
            "{args:?}: {said}"
        );
    }
}

/// 2000 notes with entities and relations, the real binary: the whole hook
/// stays under 200 ms in a release build (in a debug one the test only says
/// the measure). Two folders: one whose name is in no note, and one that is
/// a project of many.
#[test]
#[ignore = "it writes 2000 notes and times the binary: run it in release, with --nocapture"]
fn two_thousand_notes_stay_under_two_hundred_milliseconds() {
    const NOTES: usize = 2000;
    let memory = Memory::connected();
    {
        let cell = engramma_core::Cell::open_unjudged(
            &memory.root.join("cells").join("default.sqlite"),
        )
        .unwrap(/* t */);
        for n in 0..NOTES {
            let n = note(
                &format!("Fact {n}"),
                &format!(
                    "Note number {n} speaks of topic {}: [[Person {}]] works on [[Project {}]] \
                     and lives in [[City {}]].",
                    n % 37,
                    n % 50,
                    n % 11,
                    n % 23,
                ),
            );
            cell.put_note(&n, "user").unwrap(/* t */);
        }
    }
    let release = !cfg!(debug_assertions);
    for project in ["Kite", "Project 3"] {
        // the folder is the project; its name is in no note, or in many
        let project = memory.project(project);
        let event = session_start(&project);
        let run = || memory.hook(None, "session-start", Some(&event), &project, &[]);
        let first = run();
        assert_eq!(first.status.code(), Some(0), "{}", first.stderr_lossy());
        assert_eq!(first.stderr, Vec::<u8>::new(), "nothing is wrong");
        let context = answered(&first).1;
        assert!(context.contains("<<<END ENGRAMMA INDEX>>>"), "{context}");
        // lines or characters end the index: the count says what stayed out
        assert!(
            context.ends_with(&format!(
                "of {NOTES} active notes; use memory_search for the rest)"
            )),
            "{context}"
        );

        let mut millis = Vec::new();
        for _ in 0..15 {
            let start = Instant::now();
            let out = run();
            millis.push(start.elapsed().as_secs_f64() * 1000.0);
            assert_eq!(out.status.code(), Some(0), "{}", out.stderr_lossy());
        }
        millis.sort_by(|a, b| a.partial_cmp(b).unwrap(/* t */));
        let median = millis[millis.len() / 2];
        let project = project.file_name().unwrap(/* t */).to_string_lossy();
        println!(
            "engramma hook claude-code session-start on {NOTES} notes, folder `{project}`: \
             median {median:.1} ms (min {:.1}, max {:.1}), {}",
            millis[0],
            millis[millis.len() - 1],
            if release {
                "release build"
            } else {
                "DEBUG build"
            },
        );
        if release {
            assert!(
                median < 200.0,
                "the hook takes {median:.1} ms on {NOTES} notes, folder `{project}`"
            );
        }
    }
}
