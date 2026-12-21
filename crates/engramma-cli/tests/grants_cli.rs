// SPDX-License-Identifier: Apache-2.0

//! v0.7.0: `engramma grants` from the command line — the registry born with
//! the root, the era, the human actors of the CLI (D10), the concessions
//! (concede, restrict, revoke), the judge's answers, the queue of requests,
//! and the errors of use. The MCP side of the linking (`--actor` at the
//! first start, `NOT_GRANTED` over stdio) is in `mcp.rs`.

mod common;

use std::process::{Command, Output};

use engramma_core::format::{At, Note, NoteType};
use engramma_core::{Confidence, Status};
use serde_json::Value;

struct Fixture {
    root: std::path::PathBuf,
    _dir: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let dir = common::test_dir();
        let root = dir.path().join("root");
        let f = Self {
            root: root.clone(),
            _dir: dir,
        };
        let out = f.run(&["init"]);
        assert_eq!(out.status.code(), Some(0), "{}", out.stderr_lossy());
        f
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_engramma"))
            .arg("--root")
            .arg(&self.root)
            .args(args)
            .output()
            .unwrap(/* t */)
    }

    fn ok(&self, args: &[&str]) -> Output {
        let out = self.run(args);
        assert_eq!(
            out.status.code(),
            Some(0),
            "`{args:?}`\nstdout: {}\nstderr: {}",
            out.stdout_lossy(),
            out.stderr_lossy()
        );
        out
    }

    fn json(&self, args: &[&str]) -> Value {
        // every JSON answer says so
        let mut all = args.to_vec();
        if !all.contains(&"--json") {
            all.push("--json");
        }
        let out = self.ok(&all);
        serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|e| panic!("`{args:?}`: {e}\n{}", out.stdout_lossy()))
    }

    fn code(&self, args: &[&str], code: i32, words: &str) -> Output {
        let out = self.run(args);
        assert_eq!(
            out.status.code(),
            Some(code),
            "`{args:?}`\nstdout: {}\nstderr: {}",
            out.stdout_lossy(),
            out.stderr_lossy()
        );
        let said = format!("{}{}", out.stdout_lossy(), out.stderr_lossy());
        assert!(
            said.contains(words),
            "`{args:?}` does not say «{words}»: {said}"
        );
        out
    }
}

trait Lossy {
    fn stdout_lossy(&self) -> String;
    fn stderr_lossy(&self) -> String;
}

impl Lossy for Output {
    fn stdout_lossy(&self) -> String {
        String::from_utf8_lossy(&self.stdout).to_string()
    }
    fn stderr_lossy(&self) -> String {
        String::from_utf8_lossy(&self.stderr).to_string()
    }
}

/// `init` creates the registry with the root, and its first act is the
/// basic concession of «personale libero»: the owner sees it, in force,
/// and the preset says so.
#[test]
fn init_creates_the_registry_and_the_era() {
    let f = Fixture::new();
    assert!(
        f.root.join("grants.db").exists(),
        "the registry is born with the root"
    );
    assert!(
        f.root.join("device.key").exists(),
        "and the device key with it"
    );
    let list = f.json(&["grants", "list", "--json"]);
    assert_eq!(list["preset"], "libero");
    let grants = list["grants"].as_array().unwrap(/* t */);
    assert_eq!(grants.len(), 1, "nothing but the era: {grants:?}");
    assert_eq!(grants[0]["subject"], "host:*");
    assert_eq!(grants[0]["in_force"], true);
    let mut actions: Vec<&str> =
        grants[0]["actions"].as_array().unwrap(/* t */).iter().filter_map(|a| a.as_str()).collect();
    actions.sort();
    assert_eq!(
        actions,
        ["delete", "propose", "read", "write"],
        "never manage, never share"
    );
    // the human form
    let said = f.ok(&["grants", "list"]).stdout_lossy();
    assert!(said.contains("preset: libero"), "{said}");
    assert!(said.contains("host:*"), "{said}");
    // no tools, no requests
    assert!(
        f.ok(&["grants", "tools"])
            .stdout_lossy()
            .contains("no tools linked")
    );
    assert!(
        f.ok(&["grants", "queue"])
            .stdout_lossy()
            .contains("no open requests")
    );
    // the chain of the registry verifies
    let reg = engramma_core::GrantRegistry::open(&f.root).unwrap(/* t */);
    reg.verify_chain().unwrap(/* t */);
    assert_eq!(reg.acts().unwrap(/* t */).len(), 1);
}

/// D10: the CLI is a human surface, and writes with an actor of the human
/// class — `user@cli` — on every road: add, edit, rm, confirm, policy set,
/// cell create, import.
#[test]
fn the_cli_writes_with_a_human_actor() {
    let f = Fixture::new();
    let body = f._dir.path().join("n.md");
    std::fs::write(&body, "Ada Lovelace wrote the first algorithm.").unwrap(/* t */);
    let id = f
        .ok(&[
            "add",
            body.to_str().unwrap(),
            "--source",
            "cli",
            "--confidence",
            "external",
        ])
        .stdout_lossy()
        .split_whitespace()
        .last()
        .unwrap(/* t */)
        .to_string();
    f.ok(&["confirm", &id]);
    f.ok(&["policy", "set", "write=propose"]);
    f.ok(&["rm", &id]);
    f.ok(&["cell", "create", "seconda"]);
    let cell =
        engramma_core::Cell::open_as_is(&f.root.join("cells/default.sqlite")).unwrap(/* t */);
    let actors: Vec<String> = cell.ops().unwrap(/* t */).iter().map(|o| o.actor.clone()).collect();
    assert!(actors.len() >= 4, "{actors:?}");
    assert!(
        actors.iter().all(|a| a == "user@cli"),
        "every operation of the CLI is the person's: {actors:?}"
    );
    let cell =
        engramma_core::Cell::open_as_is(&f.root.join("cells/seconda.sqlite")).unwrap(/* t */);
    assert_eq!(cell.ops().unwrap(/* t */)[0].actor, "user@cli");
}

/// A root of before — a cell, no registry — gets the registry (and its
/// era) at its first access by the CLI, and nothing of its past changes.
#[test]
fn an_older_root_gets_its_registry_at_the_first_access() {
    let dir = common::test_dir();
    let root = dir.path().join("root");
    std::fs::create_dir_all(root.join("cells")).unwrap(/* t */);
    let t = At(time::OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap(/* t */));
    let note = Note {
        id: ulid::Ulid::from_string("01ARZ3NDEKTSV4RRFFQ69G5FAV").unwrap(/* t */),
        note_type: NoteType::Fact,
        title: None,
        body: "the past stays".to_string(),
        tags: vec![],
        scope: None,
        lang: None,
        source: "cli".to_string(),
        confidence: Confidence::Stated,
        status: Status::Active,
        valid_from: None,
        valid_to: None,
        supersedes: vec![],
        created_at: t,
        updated_at: t,
        extensions: vec![],
    };
    {
        let cell = engramma_core::Cell::create_unjudged(&root.join("cells/default.sqlite"), "default", "user").unwrap(/* t */);
        cell.put_note(&note, "cli").unwrap(/* t */);
    }
    assert!(!root.join("grants.db").exists());
    let run = |args: &[&str]| Command::new(env!("CARGO_BIN_EXE_engramma")).arg("--root").arg(&root).args(args).output().unwrap(/* t */);
    let out = run(&["grants", "list", "--json"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(root.join("grants.db").exists());
    let list: Value = serde_json::from_slice(&out.stdout).unwrap(/* t */);
    assert_eq!(list["preset"], "libero");
    // the past did not move: the operation of before is still there, as it was
    let cell = engramma_core::Cell::open_as_is(&root.join("cells/default.sqlite")).unwrap(/* t */);
    let ops = cell.ops().unwrap(/* t */);
    assert_eq!(ops.len(), 2);
    assert_eq!(ops[1].actor, "cli");
    assert!(cell.verify().unwrap(/* t */).ok());
}

/// Concede, look, restrict, revoke: the judge's answers follow the acts,
/// the list tells the story, and a restriction never widens.
#[test]
fn concede_restrict_revoke_and_the_judges_answers() {
    let f = Fixture::new();
    let tool = f.json(&["grants", "tool", "add", "claude"]);
    assert!(tool["id"].as_str().unwrap().starts_with("tool:"));
    assert_eq!(tool["actor"], "mcp:claude");
    let tools = f.json(&["grants", "tools", "--json"]);
    assert_eq!(tools["tools"][0]["id"], tool["id"]);
    assert_eq!(tools["tools"][0]["label"], "claude");
    assert_eq!(tools["tools"][0]["source"], "manual");

    // before anything: nothing — an unlinked alias nobody's, a linked tool nothing's
    let said = f
        .ok(&["grants", "explain", "mcp:claude", "default"])
        .stdout_lossy();
    assert_eq!(
        said.lines().filter(|l| l.starts_with("allow")).count(),
        0,
        "{said}"
    );
    assert!(said.contains("deny read"), "{said}");
    assert!(said.contains("deny manage"), "{said}");

    let granted = f.json(&[
        "grants",
        "concede",
        "--tool",
        "claude",
        "--on",
        "default",
        "--actions",
        "read,write",
        "--note",
        "for the project",
    ]);
    assert_eq!(granted["done"], "granted");
    assert_eq!(granted["actions"], serde_json::json!(["read", "write"]));
    let said = f
        .ok(&["grants", "explain", "mcp:claude", "default"])
        .stdout_lossy();
    assert!(
        said.contains("allow read") && said.contains("allow write"),
        "{said}"
    );
    assert!(
        said.contains("deny delete") && said.contains("deny manage") && said.contains("deny share"),
        "{said}"
    );
    // the same by the id, and nothing on another cell
    f.ok(&[
        "grants",
        "explain",
        &format!("tool:{}", &tool["id"].as_str().unwrap()["tool:".len()..]),
        "default",
    ]);
    assert!(
        f.ok(&["grants", "explain", "mcp:claude", "altra"])
            .stdout_lossy()
            .contains("deny read")
    );
    // the owner: everything
    let said = f
        .ok(&["grants", "explain", "user@cli", "default"])
        .stdout_lossy();
    assert_eq!(
        said.lines().filter(|l| l.starts_with("allow")).count(),
        13,
        "{said}"
    );

    assert!(said.lines().any(|l| l == "allow importdocs"), "{said}");

    // a restriction never widens: an action the grant does not hold
    f.code(
        &[
            "grants",
            "restrict",
            granted["id"].as_str().unwrap(),
            "--actions",
            "read,delete",
        ],
        2,
        "never widens",
    );
    // restrict: read only
    let restricted = f.json(&[
        "grants",
        "restrict",
        granted["id"].as_str().unwrap(),
        "--actions",
        "read",
    ]);
    assert_eq!(restricted["done"], "restricted");
    let said = f
        .ok(&["grants", "explain", "mcp:claude", "default"])
        .stdout_lossy();
    assert!(
        said.contains("allow read") && said.contains("deny write"),
        "{said}"
    );
    // the list tells the tracts
    let list = f.json(&["grants", "list", "--json", "--on", "default"]);
    let g = list["grants"].as_array().unwrap(/* t */).iter().find(|g| g["id"] == granted["id"]).unwrap(/* t */).clone();
    assert_eq!(g["tracts"].as_array().unwrap(/* t */).len(), 2, "{g}");
    assert_eq!(g["note"], "for the project");

    // revoke the subject: nothing left, on every cell
    let revoked = f.json(&["grants", "revoke", "--tool", "claude"]);
    assert_eq!(revoked["done"], "revoked");
    assert!(
        f.ok(&["grants", "explain", "mcp:claude", "default"])
            .stdout_lossy()
            .contains("deny read")
    );
    let list = f.json(&["grants", "list", "--json", "--tool", "claude"]);
    assert!(
        list["grants"].as_array().unwrap(/* t */).iter().all(|g| g["in_force"] == false),
        "{list}"
    );
    // the human form names the acts
    assert!(
        f.ok(&["grants", "list"])
            .stdout_lossy()
            .contains("not in force")
    );
}

/// v0.7.0 (the fine fase, the reviewer's fourth decision): `user:x` looks
/// like a person and is not one. A surface refuses it as a usage error with
/// the three forms of the human class; `explain` writes nothing, and says
/// it is an agent — one line, the same in the JSON — instead of answering
/// an agent's answers in silence. And an agent's they are: in «personale
/// libero» the basic concession of the host actors covers the label (four
/// actions allowed), and `share` and `manage` are denied — never an
/// agent's. A person, by every form, and a host actor get no line.
#[test]
fn explain_says_that_user_x_is_an_agent() {
    let f = Fixture::new();
    let said = f
        .ok(&["grants", "explain", "user:fabio", "default"])
        .stdout_lossy();
    let line = said
        .lines()
        .find(|l| l.starts_with("`user:fabio`"))
        .unwrap_or_else(|| panic!("{said}"));
    assert_eq!(
        line,
        "`user:fabio` is not of the human class (the forms are `user`, `<something>:user`, \
         `user@<something>`): it is an agent"
    );
    // an agent's answers: the basic concession of the «libero» covers a
    // host actor on every cell; `share` and `manage` are never an agent's
    assert_eq!(
        said.lines().filter(|l| l.starts_with("allow")).count(),
        4,
        "{said}"
    );
    assert!(said.lines().any(|l| l == "deny importdocs"), "{said}");
    for word in ["read", "propose", "write", "delete"] {
        assert!(said.contains(&format!("allow {word}")), "{said}");
    }
    assert_eq!(
        said.lines().filter(|l| l.starts_with("deny")).count(),
        9,
        "{said}"
    );
    assert!(
        said.contains("deny share") && said.contains("deny manage"),
        "{said}"
    );
    // the line comes first, before the answers
    assert_eq!(said.lines().next().unwrap(/* t */), line, "{said}");
    // the same in the JSON, beside the answers
    let out = f.json(&["grants", "explain", "user:fabio", "default"]);
    assert_eq!(out["note"], line, "{out}");
    let allowed = out["answers"]
        .as_array()
        .unwrap(/* t */)
        .iter()
        .filter(|r| r["allowed"] == true)
        .count();
    assert_eq!(allowed, 4, "{out}");
    // a person, by every form, and a host actor: nothing to say
    for actor in [
        "user",
        "homun:user",
        "user@cli",
        "homun:bot-7",
        "mcp:claude",
    ] {
        let out = f.json(&["grants", "explain", actor, "default"]);
        assert!(out["note"].is_null(), "`{actor}`: {out}");
    }
}

/// The queue: a request on behalf of a tool, answered with what it asked
/// (the request closes), and one denied.
#[test]
fn the_queue_of_requests_round_trips() {
    let f = Fixture::new();
    f.json(&["grants", "tool", "add", "cursor"]);
    let asked = f.json(&[
        "grants",
        "request",
        "--tool",
        "cursor",
        "--on",
        "lavoro",
        "--actions",
        "write",
        "--note",
        "for the project",
    ]);
    assert_eq!(asked["done"], "requested");
    let queue = f.json(&["grants", "queue", "--json"]);
    assert_eq!(queue["queue"].as_array().unwrap(/* t */).len(), 1);
    assert_eq!(queue["queue"][0]["subject"], asked["subject"]);
    assert_eq!(queue["queue"][0]["actions"], serde_json::json!(["write"]));
    assert!(
        f.ok(&["grants", "queue"])
            .stdout_lossy()
            .contains("wants write on lavoro: for the project")
    );
    // answering twice is a usage error: the request is closed
    let id = queue["queue"][0]["id"].as_str().unwrap().to_string();
    let answered = f.json(&["grants", "answer", &id, "--until", "+10d"]);
    assert_eq!(answered["done"], "granted");
    assert!(f.json(&["grants", "queue", "--json"])["queue"].as_array().unwrap(/* t */).is_empty());
    f.code(&["grants", "answer", &id], 2, "already closed");
    // the judge says yes on that cell only
    let said = f
        .ok(&["grants", "explain", "mcp:cursor", "lavoro"])
        .stdout_lossy();
    assert!(
        said.contains("allow write") && said.contains("deny read"),
        "{said}"
    );
    assert!(
        f.ok(&["grants", "explain", "mcp:cursor", "default"])
            .stdout_lossy()
            .contains("deny write")
    );
    // the list remembers the request, closed as granted
    let list = f.json(&["grants", "list", "--json"]);
    let asks = list["queue"].as_array().unwrap(/* t */);
    assert!(
        asks.is_empty(),
        "the closed one is not in the open queue: {list}"
    );
    // a request denied
    f.json(&[
        "grants",
        "request",
        "--tool",
        "cursor",
        "--on",
        "lavoro",
        "--actions",
        "delete",
    ]);
    let queue = f.json(&["grants", "queue", "--json"]);
    let id = queue["queue"][0]["id"].as_str().unwrap().to_string();
    f.json(&["grants", "deny", &id, "--note", "not now"]);
    assert!(f.json(&["grants", "queue", "--json"])["queue"].as_array().unwrap(/* t */).is_empty());
    assert!(
        f.ok(&["grants", "explain", "mcp:cursor", "lavoro"])
            .stdout_lossy()
            .contains("deny delete")
    );
}

/// The preset «gestisci i permessi» is the revoca of the basic concession:
/// one act, reversible with a new one.
#[test]
fn the_presets_are_one_act() {
    let f = Fixture::new();
    let list = f.json(&["grants", "list", "--json"]);
    assert_eq!(list["preset"], "libero");
    assert!(
        f.ok(&["grants", "explain", "homun:bot-7", "default"])
            .stdout_lossy()
            .contains("allow write")
    );
    f.json(&["grants", "revoke", "--all-hosts"]);
    let list = f.json(&["grants", "list", "--json"]);
    assert_eq!(list["preset"], "gestisci");
    assert!(
        f.ok(&["grants", "explain", "homun:bot-7", "default"])
            .stdout_lossy()
            .contains("deny write")
    );
    // a host actor conceded by hand still writes
    f.json(&[
        "grants",
        "concede",
        "--host",
        "homun:bot-7",
        "--on",
        "default",
        "--actions",
        "write",
    ]);
    assert!(
        f.ok(&["grants", "explain", "homun:bot-7", "default"])
            .stdout_lossy()
            .contains("allow write")
    );
    assert!(
        f.ok(&["grants", "explain", "homun:story", "default"])
            .stdout_lossy()
            .contains("deny write")
    );
    // back to «libero»: a new basic act
    f.json(&[
        "grants",
        "concede",
        "--all-hosts",
        "--actions",
        "read,propose,write,delete",
    ]);
    let list = f.json(&["grants", "list", "--json"]);
    assert_eq!(list["preset"], "libero");
    assert!(
        f.ok(&["grants", "explain", "homun:story", "default"])
            .stdout_lossy()
            .contains("allow write")
    );
    // the owner never needed any of it
    assert!(
        f.ok(&["grants", "explain", "user@cli", "default"])
            .stdout_lossy()
            .contains("allow manage")
    );
}

/// The errors of use: the actions by name, the subjects, the dates.
#[test]
fn the_errors_of_use() {
    let f = Fixture::new();
    f.json(&["grants", "tool", "add", "claude"]);
    f.code(
        &[
            "grants",
            "concede",
            "--tool",
            "claude",
            "--actions",
            "manage",
        ],
        2,
        "the owner's alone",
    );
    f.code(
        &[
            "grants",
            "concede",
            "--tool",
            "claude",
            "--actions",
            "share",
        ],
        2,
        "the owner's alone",
    );
    f.code(
        &["grants", "concede", "--tool", "claude", "--actions", "fly"],
        2,
        "is not an action",
    );
    f.code(
        &["grants", "concede", "--tool", "claude"],
        2,
        "at least one action",
    );
    f.code(
        &[
            "grants",
            "concede",
            "--tool",
            "claude",
            "--host",
            "homun:x",
            "--actions",
            "read",
        ],
        2,
        "cannot be used with",
    );
    f.code(
        &["grants", "concede", "--actions", "read"],
        2,
        "ONE subject",
    );
    f.code(
        &[
            "grants",
            "concede",
            "--host",
            "user@cli",
            "--actions",
            "read",
        ],
        2,
        "a person needs no concession",
    );
    f.code(
        &["grants", "concede", "--tool", "nobody", "--actions", "read"],
        3,
        "no tool is linked",
    );
    f.code(
        &[
            "grants",
            "concede",
            "--tool",
            "claude",
            "--actions",
            "read",
            "--until",
            "soon",
        ],
        2,
        "is not a date",
    );
    f.code(
        &[
            "grants",
            "concede",
            "--tool",
            "claude",
            "--actions",
            "read",
            "--until",
            "+3x",
        ],
        2,
        "is not a duration",
    );
    f.code(
        &["grants", "revoke", "01AAAAAAAAAAAAAAAAAAAAAAAA"],
        3,
        "no concession",
    );
    f.code(&["grants", "tool", "add", "Bad Label"], 2, "label");
    // the words of the user are accepted too, as the acts write them
    let said = f.json(&[
        "grants",
        "concede",
        "--tool",
        "claude",
        "--actions",
        "leggi,proponi",
    ]);
    // in the canonical order of the actions, as every answer
    assert_eq!(said["actions"], serde_json::json!(["read", "propose"]));
}

/// D10 (`human_surfaces_write_human_actors`): every HUMAN surface writes
/// with an actor of the human class — the CLI `user@cli`, the markdown
/// view `user@vault` (a new note from a file, a changed file, a deleted
/// file), the sharing in sync `user@sync` — so the grants judge them as
/// the owner. Before, `cli`, `cli-user` and `vault` were of class AGENT.
#[test]
fn human_surfaces_write_human_actors() {
    let f = Fixture::new();
    let body = f._dir.path().join("n.md");
    std::fs::write(&body, "Ada Lovelace wrote the first algorithm.").unwrap(/* t */);
    f.ok(&[
        "add",
        body.to_str().unwrap(),
        "--source",
        "cli",
        "--confidence",
        "stated",
    ]);
    // the markdown view: a file becomes a note
    let view = f._dir.path().join("vista");
    std::fs::create_dir_all(&view).unwrap(/* t */);
    f.ok(&["vault", "init", view.to_str().unwrap()]);
    std::fs::write(view.join("dalla-vista.md"), "---\ntitle: Dalla vista\n---\nIl testo della vista.\n")
        .unwrap(/* t */);
    f.ok(&["vault", "sync", view.to_str().unwrap()]);
    // the file changes: the note is rewritten from it
    std::fs::write(view.join("dalla-vista.md"), "---\ntitle: Dalla vista\n---\nIl testo cambiato.\n")
        .unwrap(/* t */);
    f.ok(&["vault", "sync", view.to_str().unwrap()]);
    // the file goes: the note is deleted
    std::fs::remove_file(view.join("dalla-vista.md")).unwrap(/* t */);
    f.ok(&["vault", "sync", view.to_str().unwrap(), "--allow-deletions"]);
    // the sharing in sync: the adopt
    f.ok(&["sync", "share", "default"]);

    let cell =
        engramma_core::Cell::open_as_is(&f.root.join("cells/default.sqlite")).unwrap(/* t */);
    let ops = cell.ops().unwrap(/* t */);
    let actors: Vec<(String, String)> = ops
        .iter()
        .map(|o| (o.kind.as_str().to_string(), o.actor.clone()))
        .collect();
    assert!(actors.len() >= 5, "{actors:?}");
    assert!(
        actors.contains(&("init".into(), "user@cli".into())),
        "{actors:?}"
    );
    assert!(
        actors.contains(&("put_note".into(), "user@cli".into())),
        "{actors:?}"
    );
    let vault_puts = actors
        .iter()
        .filter(|(k, a)| k == "put_note" && a != "user@cli")
        .count();
    assert!(
        vault_puts >= 2,
        "a new note and a rewrite from the view: {actors:?}"
    );
    assert!(
        actors
            .iter()
            .all(|(k, a)| k != "put_note" || a == "user@cli" || a == "user@vault"),
        "every put of the view is the person's: {actors:?}"
    );
    assert!(
        actors.contains(&("delete_note".into(), "user@vault".into())),
        "{actors:?}"
    );
    assert!(
        actors.contains(&("adopt".into(), "user@sync".into())),
        "{actors:?}"
    );
    // and the class, as the grants judge it
    for a in ["user@cli", "user@vault", "user@sync"] {
        assert_eq!(
            engramma_core::cell::conflicts::classify_actor(a),
            engramma_core::cell::conflicts::ActorClass::Human
        );
    }
    assert!(cell.verify().unwrap(/* t */).ok());
}
