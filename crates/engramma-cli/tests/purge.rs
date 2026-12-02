// SPDX-License-Identifier: Apache-2.0

//! v0.4 (P0.1): the CLI's purge and the view's identity. A view nobody can
//! reach keeps the purge pending (exit 5) ONLY when the cell still binds
//! files or conflict copies OF THAT NOTE to THAT view; otherwise there is
//! nothing to delete there and the purge is complete (exit 0). The message
//! names the view and suggests both `vault sync` and `vault unbind`.

mod common;

use std::process::Command;

use engramma_core::format::{At, Lang, Note, NoteType};
use engramma_core::{Cell, Confidence, Status};

fn note(n: u16, body: &str) -> Note {
    let t = time::OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap(/* test-only */);
    Note {
        id: ulid::Ulid::from_string(&format!("01{:024}", n)).unwrap(/* test-only */),
        note_type: NoteType::Fact,
        title: Some(format!("nota {n}")),
        body: body.to_string(),
        tags: vec![],
        scope: None,
        lang: Some(Lang::It),
        source: "user".into(),
        confidence: Confidence::Stated,
        status: Status::Active,
        valid_from: None,
        valid_to: None,
        supersedes: vec![],
        created_at: At(t),
        updated_at: At(t),
        extensions: vec![],
    }
}

struct Fixture {
    dir: tempfile::TempDir,
    root: std::path::PathBuf,
    cell_path: std::path::PathBuf,
}

impl Fixture {
    fn new(notes: u16) -> Self {
        let dir = common::test_dir();
        let root = dir.path().join("root");
        std::fs::create_dir_all(&root).unwrap(/* test-only */);
        let mut plain = Command::new(env!("CARGO_BIN_EXE_engramma"));
        plain.arg("--root").arg(&root).arg("init");
        plain.output().unwrap(/* test-only */);
        let cell_path = root.join("cells/purge-view.sqlite");
        let cell = Cell::create_unjudged(&cell_path, "purge-view", "t").unwrap(/* t */);
        for i in 1..=notes {
            cell.put_note(&note(i, &format!("corpo segreto quokkaviolaceo{i}")), "t")
                .unwrap(/* test-only */);
        }
        drop(cell);
        Fixture {
            dir,
            root,
            cell_path,
        }
    }

    fn cmd(&self) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_engramma"));
        c.arg("--root")
            .arg(&self.root)
            .arg("--cell")
            .arg("purge-view");
        c
    }

    fn bind_view(&self, name: &str) -> std::path::PathBuf {
        let view = self.dir.path().join(name);
        let out = self
            .cmd()
            .arg("vault")
            .arg("init")
            .arg(&view)
            .output()
            .unwrap(/* test-only */);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        view
    }
}

/// Test 1 of the point: the folder moves, a sync from the new place keeps
/// ONE view bound to the NEW root — and the purge that follows exits 0
/// (the view is reachable, the file goes now).
#[test]
fn purge_after_the_view_moved_exits_zero() {
    let fx = Fixture::new(1);
    let view = fx.bind_view("vista");
    let new_place = fx.dir.path().join("nuovo-posto");
    std::fs::rename(&view, &new_place).unwrap(/* test-only */);
    let out = fx
        .cmd()
        .arg("vault")
        .arg("sync")
        .arg(&new_place)
        .output()
        .unwrap(/* test-only */);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    // one view, the new root
    let cell = Cell::open_unjudged(&fx.cell_path).unwrap(/* test-only */);
    let views = cell.vault_views().unwrap(/* test-only */);
    assert_eq!(views.len(), 1, "{views:?}");
    assert!(views[0].root.contains("nuovo-posto"), "{views:?}");
    drop(cell);

    let out = fx
        .cmd()
        .arg("purge")
        .arg("00000001")
        .arg("--reason")
        .arg("oblio")
        .arg("--yes")
        .output()
        .unwrap(/* test-only */);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stdout: {} stderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let mut files = Vec::new();
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap(/* test-only */).flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else {
                out.push(p);
            }
        }
    }
    walk(&new_place, &mut files);
    assert!(
        files
            .iter()
            .all(|p| !p.to_string_lossy().contains("quokkaviolaceo")),
        "the body must not survive the purge: {files:?}"
    );
}

/// Test 2: the folder is gone for good, `vault unbind` detaches the view —
/// the purge that follows is COMPLETE (exit 0): nothing of the note is
/// bound to a view the engine cannot reach. v0.4.1 (P2.9): the short id of
/// a view is its LAST 8 characters (the random part — the first 8 are the
/// timestamp, and two views minted minutes apart share them).
#[test]
fn purge_after_unbind_exits_zero() {
    let fx = Fixture::new(1);
    let view = fx.bind_view("vista");
    let vid = {
        let cell = Cell::open_unjudged(&fx.cell_path).unwrap(/* t */);
        cell.vault_views().unwrap(/* t */)[0].view_id.clone()
    };
    std::fs::remove_dir_all(&view).unwrap(/* test-only */);
    let out = fx
        .cmd()
        .arg("vault")
        .arg("unbind")
        .arg(&vid[vid.len() - 8..])
        .output()
        .unwrap(/* test-only */);
    assert!(
        out.status.success(),
        "unbind by the last 8: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("unbound:"),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );

    let out = fx
        .cmd()
        .arg("purge")
        .arg("00000001")
        .arg("--reason")
        .arg("oblio")
        .arg("--yes")
        .output()
        .unwrap(/* test-only */);
    assert_eq!(
        out.status.code(),
        Some(0),
        "nothing of the note is bound to any view: stdout {} stderr {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Test 3: the folder is unreachable AND the cell still binds the note's
/// file to that view — exit 5, and the message names the view (its root)
/// with both ways out: `sync` and `unbind`. Test 4 in the same world: a
/// note with NO file in that view purges completely (exit 0) even though
/// the folder is away.
#[test]
fn unreachable_view_holding_the_note_exits_five_and_names_itself() {
    let fx = Fixture::new(1);
    let view = fx.bind_view("vista");
    // note 2 is born AFTER the view was bound: nothing of it is there
    let n2 = note(2, "corpo quokkaviolaceo2 mai esportato");
    let cell = Cell::open_unjudged(&fx.cell_path).unwrap(/* test-only */);
    cell.put_note(&n2, "t").unwrap(/* test-only */);
    drop(cell);

    let away = fx.dir.path().join("away");
    std::fs::rename(&view, &away).unwrap(/* test-only */);

    let out = fx
        .cmd()
        .arg("purge")
        .arg("00000001")
        .arg("--reason")
        .arg("oblio")
        .arg("--yes")
        .output()
        .unwrap(/* test-only */);
    assert_eq!(
        out.status.code(),
        Some(5),
        "stdout: {} stderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let err = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(err.contains("view"), "says it is a view: {err}");
    assert!(err.contains("vault sync"), "suggests the sync: {err}");
    assert!(err.contains("unbind"), "suggests the unbind: {err}");

    // test 4 in the same world: note 2 has NO file in that view — its
    // purge is complete even though the folder is away
    let out = fx
        .cmd()
        .arg("purge")
        .arg("00000002")
        .arg("--reason")
        .arg("oblio")
        .arg("--yes")
        .output()
        .unwrap(/* test-only */);
    assert_eq!(
        out.status.code(),
        Some(0),
        "nothing of note 2 lives in that view: stdout {} stderr {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// verifica v0.5.2: the `[s/N]` prompts read a LINE. With `read_to_string`
/// a human at a terminal typed `s` + Enter and the command waited for an
/// end-of-file that a terminal never sends.
#[test]
fn the_purge_prompt_answers_to_one_line() {
    use std::io::Write as _;
    let fx = Fixture::new(1);
    let mut child = fx
        .cmd()
        .arg("purge")
        .arg("00000001")
        .arg("--reason")
        .arg("oblio")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap(/* test-only */);
    let mut stdin = child.stdin.take().unwrap(/* test-only */);
    stdin.write_all(b"s\n").unwrap(/* test-only */);
    stdin.flush().unwrap(/* test-only */);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let status = loop {
        if let Some(st) = child.try_wait().unwrap(/* test-only */) {
            break Some(st);
        }
        if std::time::Instant::now() > deadline {
            break None;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    if status.is_none() {
        let _ = child.kill();
        panic!("`purge` waits for the end of stdin instead of the answer line");
    }
    drop(stdin);
    assert_eq!(status.and_then(|s| s.code()), Some(0));
    let cell = Cell::open_unjudged(&fx.cell_path).unwrap(/* test-only */);
    assert!(
        cell.get(&ulid::Ulid::from_string(&format!("01{:024}", 1)).unwrap(/* t */))
            .is_err(),
        "purged"
    );
}

/// v0.6.19 (F2.3): the confirmations read `y` and `yes` — the output is
/// English — and still `s`, for who has scripts or habits with the beta.
/// Anything else is a no.
#[test]
fn the_confirmation_accepts_y_yes_and_still_s() {
    use std::io::Write as _;
    for (n, answer, purged) in [
        (2, "y\n", true),
        (3, "yes\n", true),
        (4, "s\n", true),
        (5, "n\n", false),
    ] {
        let fx = Fixture::new(n);
        let mut child = fx
            .cmd()
            .arg("purge")
            .arg(format!("{n:08}"))
            .arg("--reason")
            .arg("oblio")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap(/* test-only */);
        let mut stdin = child.stdin.take().unwrap(/* test-only */);
        stdin.write_all(answer.as_bytes()).unwrap(/* test-only */);
        stdin.flush().unwrap(/* test-only */);
        // the pipe stays OPEN, like a terminal
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let status = loop {
            if let Some(st) = child.try_wait().unwrap(/* test-only */) {
                break Some(st);
            }
            if std::time::Instant::now() > deadline {
                break None;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        };
        drop(stdin);
        let status = status.unwrap_or_else(|| {
            let _ = child.kill();
            panic!("`purge` waits for the end of stdin instead of the answer line")
        });
        assert_eq!(status.code(), Some(0), "answer {answer:?}");
        let stdout =
            String::from_utf8_lossy(&child.wait_with_output().unwrap(/* t */).stdout).to_string();
        assert!(stdout.contains("[y/N]"), "the prompt says [y/N]: {stdout}");
        assert!(
            !stdout.contains("[s/N]"),
            "the prompt is not [s/N] anymore: {stdout}"
        );
        let cell = Cell::open_unjudged(&fx.cell_path).unwrap(/* test-only */);
        assert_eq!(
            cell.get(&ulid::Ulid::from_string(&format!("01{:024}", n)).unwrap(/* t */))
                .is_err(),
            purged,
            "answer {answer:?}"
        );
    }
}
