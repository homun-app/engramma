// SPDX-License-Identifier: Apache-2.0

//! v0.6.22 (tappa 3): the derived state is a PROJECTION of the log under
//! the rules of a version (DESIGN § 4.3.1, D4). When the rules change, a
//! cell that an older engine derived keeps rows the new replay would not
//! write. A row of `meta` says with WHICH rules the state was derived;
//! the first open for writing rebuilds what the change touched — one
//! transaction per note, the row last — and an audit never writes:
//! `verify` says the cell awaits the rebuild, instead of a mute red.
//! (The interruption is `catch_up_interrupted.rs`, in a binary of its own:
//! its injection is an environment variable.)
//!
//! The golden cell `tests/golden/v0621-lapide.sqlite` was written by the
//! engine of the v0.6.21 (`0c087f8`; synthetic notes only): a proposal
//! refused on one device, retitled on another that had not seen the
//! refusal. That engine left it `active`, `verify` green; the rules of
//! today keep it in the bin.

mod common;

use engramma_core::{Cell, DERIVED_RULES};
use std::path::{Path, PathBuf};
use ulid::Ulid;

fn golden() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/v0621-lapide.sqlite")
}

/// The golden, copied into a folder of ours (the folder goes with the test).
fn a_copy(dir: &tempfile::TempDir) -> PathBuf {
    let path = dir.path().join("v0621-lapide.sqlite");
    std::fs::copy(golden(), &path).expect(/* t */ "the copy");
    path
}

fn bytes_of(path: &Path) -> String {
    blake3::hash(&std::fs::read(path).expect(/* t */ "the file"))
        .to_hex()
        .to_string()
}

fn status_of(cell: &Cell, id: &Ulid) -> String {
    cell.debug_column(&format!("SELECT status FROM notes WHERE id = '{id}'"))
        .expect(/* t */ "the read")
        .first()
        .cloned()
        .unwrap_or_else(|| "<no row>".into())
}

/// The proposal of the golden.
fn the_proposal() -> Ulid {
    Ulid::from_string("01000000000000000000000002").expect(/* t */ "the golden's own id")
}

/// An audit of the cell an old engine left sees the old rows, says that
/// the cell awaits the rebuild, and writes nothing.
#[test]
fn an_audit_of_the_old_engine_cell_says_it_awaits_the_rebuild_and_writes_nothing() {
    let dir = common::test_dir();
    let path = a_copy(&dir);
    let before = bytes_of(&path);
    {
        let cell = Cell::open_as_is(&path).expect(/* t */ "opens as it is");
        let vr = cell.verify().expect(/* t */ "verify");
        assert!(
            !vr.ok(),
            "the rows are the old engine's: the audit sees it ({:?})",
            vr.mismatch
        );
        assert!(
            vr.awaits_catch_up(),
            "and it says WHY, not a mute red: {:?}",
            vr.mismatch
        );
        assert_eq!(
            vr.derived_with_rules, 0,
            "no row: never derived under a numbered rules version"
        );
        assert_eq!(
            status_of(&cell, &the_proposal()),
            "active",
            "the row is the one the old engine left"
        );
    }
    assert_eq!(bytes_of(&path), before, "an audit writes nothing");
}

/// The first open for writing rebuilds it: the lapide wins, the audit is
/// green, and the state is the whole replay's.
#[test]
fn the_first_open_for_writing_rebuilds_it_and_the_audit_is_green() {
    let dir = common::test_dir();
    let path = a_copy(&dir);
    {
        let cell = Cell::open_unjudged(&path).expect(/* t */ "opens for writing");
        assert_eq!(
            status_of(&cell, &the_proposal()),
            "deleted",
            "the lapide wins: the proposal is back in the bin"
        );
        let vr = cell.verify().expect(/* t */ "verify");
        assert!(vr.ok(), "after the rebuild: {:?}", vr.mismatch);
        assert_eq!(vr.derived_with_rules, DERIVED_RULES);
        assert!(!vr.awaits_catch_up());
        let (rebuilt, _) = cell.rematerialize_for_test().expect(/* t */ "the oracle");
        assert_eq!(
            cell.replicated_digest().expect(/* t */ "the digest"),
            rebuilt,
            "the state is the whole replay's"
        );
    }
    // …and an audit opened as it is agrees
    let cell = Cell::open_as_is(&path).expect(/* t */ "opens as it is");
    let vr = cell.verify().expect(/* t */ "verify");
    assert!(vr.ok(), "{:?}", vr.mismatch);
    assert!(!vr.awaits_catch_up());
}

/// The second open touches nothing: the file is the same, byte for byte.
#[test]
fn the_second_open_touches_nothing() {
    let dir = common::test_dir();
    let path = a_copy(&dir);
    drop(Cell::open_unjudged(&path).expect(/* t */ "the first open"));
    let after_the_first = bytes_of(&path);
    let cell = Cell::open_unjudged(&path).expect(/* t */ "the second open");
    assert_eq!(
        cell.catch_up().expect(/* t */ "nothing to do"),
        0,
        "nothing was left to rebuild"
    );
    assert!(cell.verify().expect(/* t */ "verify").ok());
    drop(cell);
    assert_eq!(bytes_of(&path), after_the_first, "the file did not move");
}

/// A cell born today is derived under today's rules from its first breath.
#[test]
fn a_cell_born_today_never_awaits() {
    let dir = common::test_dir();
    let cell = Cell::create_unjudged(&dir.path().join("nuova.sqlite"), "nuova", "t")
        .expect(/* t */ "the cell");
    let vr = cell.verify().expect(/* t */ "verify");
    assert!(vr.ok(), "{:?}", vr.mismatch);
    assert_eq!(vr.derived_with_rules, DERIVED_RULES);
    assert!(!vr.awaits_catch_up());
    assert_eq!(cell.catch_up().expect(/* t */ "nothing to do"), 0);
}

/// The rebuild takes EVERY note of the cell that is a projection of its
/// own operations — not the notes of a shape: the selection by shape is
/// the code where two defects of the phase were born, and one rule less
/// is one rule less to keep right (the reviewer's decision). So even a
/// row no shape would have named — a lapide nothing follows, left
/// `active` by an older engine — is healed.
#[test]
fn the_rebuild_takes_every_note_of_the_cell() {
    let dir = common::test_dir();
    let path = dir.path().join("celle.sqlite");
    let shapes = common::cell_with_the_lapide_shapes(&path);
    let notes_of = |cell: &Cell| -> usize {
        cell.debug_column("SELECT CAST(COUNT(*) AS TEXT) FROM notes")
            .expect(/* t */ "the count")[0]
            .parse()
            .expect(/* t */ "a number")
    };
    let leave_an_old_row = |ids: &[Ulid]| {
        // the rows an older engine would leave, and no row saying under
        // which rules the state was derived (the golden cell holds the
        // real ones; here the shape is what matters)
        let conn = rusqlite::Connection::open(&path).expect(/* t */ "the file");
        for id in ids {
            conn.execute(
                "UPDATE notes SET status = 'active' WHERE id = ?1",
                [id.to_string()],
            )
            .expect(/* t */ "the old row");
        }
        conn.execute("DELETE FROM meta WHERE key = 'derived_rules'", [])
            .expect(/* t */ "no row");
    };
    let whole = |cell: &Cell| {
        let vr = cell.verify().expect(/* t */ "verify");
        assert!(vr.ok(), "{:?}", vr.mismatch);
        assert!(!vr.awaits_catch_up());
        let (rebuilt, _) = cell.rematerialize_for_test().expect(/* t */ "the oracle");
        assert_eq!(
            cell.replicated_digest().expect(/* t */ "the digest"),
            rebuilt
        );
    };
    // today's engine, before any old row: nothing awaits
    let cell = Cell::open_as_is(&path).expect(/* t */ "as it is");
    let every = notes_of(&cell);
    assert_eq!(every, 5, "the five notes of the shapes");
    let vr = cell.verify().expect(/* t */ "verify");
    assert!(vr.ok() && !vr.awaits_catch_up(), "{vr:?}");
    drop(cell);
    // an old row under EVERY note: the three under a lapide, the lapide
    // nothing follows, the note with no lapide. The work asked by hand
    // takes them all — and heals the one no shape would have named
    leave_an_old_row(&[
        shapes.under_a_lapide[0],
        shapes.under_a_lapide[1],
        shapes.under_a_lapide[2],
        shapes.in_the_bin_only,
        shapes.no_lapide,
    ]);
    let cell = Cell::open_as_is(&path).expect(/* t */ "as it is");
    assert_eq!(
        cell.catch_up().expect(/* t */ "the rebuild"),
        every,
        "every note of the cell, one after the other"
    );
    for id in &shapes.under_a_lapide {
        assert_eq!(
            status_of(&cell, id),
            "deleted",
            "under a lapide: in the bin"
        );
    }
    assert_eq!(
        status_of(&cell, &shapes.in_the_bin_only),
        "deleted",
        "a lapide nothing follows, left alive by an older engine: healed too"
    );
    assert_eq!(
        status_of(&cell, &shapes.no_lapide),
        "active",
        "no lapide: its true state, rebuilt"
    );
    whole(&cell);
    // …and the first open for writing is that same work
    drop(cell);
    leave_an_old_row(&shapes.under_a_lapide);
    let cell = Cell::open_unjudged(&path).expect(/* t */ "opens for writing");
    whole(&cell);
}

/// Two kinds of row are NO projection of their own operations, and the
/// rebuild never touches them. (1) A PHANTOM — a living row under a
/// purged id, written by the v0.6.7/v0.6.8 engines: `verify` names it
/// and `repair` moves its content under a new id, the explicit step
/// (v0.6.10, J2: a diagnosis must never destroy); a rebuild that
/// materialized it would erase the user's text. (2) A conflict COPY:
/// its state is the projection of ANOTHER note's operations (plus a few
/// of its own, over that base), and its original's rebuild rewrites it
/// as ever — materialized by its own id, on a cell an older engine
/// compacted, it came back with an empty body. The step asked BY HAND
/// (`rederive_notes`) carries the same rule: one text decides for both
/// roads. The fixtures are the goldens of those engines.
#[test]
fn the_rebuild_never_touches_a_phantom_nor_a_conflict_copy() {
    let golden = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let copy_golden = |dir: &tempfile::TempDir, name: &str| -> PathBuf {
        for entry in std::fs::read_dir(&golden)
            .expect(/* t */ "the goldens")
            .flatten()
        {
            let f = entry.file_name().to_string_lossy().into_owned();
            if f.starts_with(&format!("{name}.sqlite"))
                || (f.starts_with("b-snap-") && f.ends_with(".sqlite"))
                || (f.starts_with(&format!("{name}-snap-")) && f.ends_with(".sqlite"))
            {
                std::fs::copy(entry.path(), dir.path().join(&f)).expect(/* t */ "the copy");
            }
        }
        dir.path().join(format!("{name}.sqlite"))
    };
    // (1) the phantom: the cell of the v0.6.8 engine with a put after a purge
    {
        let dir = common::test_dir();
        let path = copy_golden(&dir, "v068-put-after-purge");
        let phantom = Ulid::from_string(&format!("01{}{:08}", "0".repeat(16), 895))
            .expect(/* fixture */ "the phantom's id");
        let cell = Cell::open_unjudged(&path).expect(/* t */ "opens for writing");
        assert!(
            cell.note_ids_all()
                .expect(/* t */ "the notes")
                .contains(&phantom),
            "the first open for writing leaves the phantom where it is"
        );
        let vr = cell.verify().expect(/* t */ "verify");
        assert!(
            vr.phantom_purged.contains(&phantom.to_string()),
            "and the audit still names it: {:?}",
            vr.phantom_purged
        );
        assert!(!vr.awaits_catch_up(), "the cell is up to date all the same");
        assert_eq!(
            cell.rederive_notes(&[phantom]).expect(/* t */ "by hand"),
            0,
            "the step by hand skips a phantom: nothing to rebuild"
        );
        assert!(
            cell.note_ids_all()
                .expect(/* t */ "the notes")
                .contains(&phantom),
            "and the phantom is still there, named by the audit"
        );
        let repaired = cell.repair().expect(/* t */ "the explicit step");
        assert_eq!(repaired.moved.len(), 1, "one phantom, moved by the repair");
        assert_eq!(
            repaired.moved[0].0,
            phantom.to_string(),
            "the content lives under a new id — by the repair, never by the rebuild"
        );
    }
    // (2) the conflict copies: the goldens with copies (an open one and
    // a quarantined one), compacted by older engines
    let copies = |cell: &Cell| -> Vec<String> {
        cell.debug_column(
            "SELECT cc.copy_id || ' ' || COALESCE(n.body, '<no row>')
             FROM conflict_copies cc
             LEFT JOIN notes n ON n.id = cc.copy_id
             ORDER BY cc.copy_id",
        )
        .expect(/* t */ "the copies")
    };
    let ids_of = |cell: &Cell| -> Vec<Ulid> {
        cell.debug_column("SELECT id FROM notes ORDER BY id")
            .expect(/* t */ "the ids")
            .into_iter()
            .map(|id| Ulid::from_string(&id).expect(/* fixture */ "an id"))
            .collect()
    };
    let copy_ids_of = |cell: &Cell| -> Vec<Ulid> {
        cell.debug_column("SELECT copy_id FROM conflict_copies ORDER BY copy_id")
            .expect(/* t */ "the copies")
            .into_iter()
            .map(|id| Ulid::from_string(&id).expect(/* fixture */ "an id"))
            .collect()
    };
    for name in ["v068", "v0613", "v0617"] {
        let dir = common::test_dir();
        let path = copy_golden(&dir, name);
        let cell = Cell::open_as_is(&path).expect(/* t */ "as it is");
        let before = copies(&cell);
        assert_eq!(before.len(), 2, "{name}: the golden holds two copies");
        assert!(
            before
                .iter()
                .all(|c| c.split_once(' ').is_some_and(|(_, b)| !b.is_empty())),
            "{name}: with their bodies: {before:?}"
        );
        // by hand, BEFORE the walk: the copies are skipped, a note of the
        // cell is rebuilt (the rule keeps something, it is not «nothing»)
        let a_note = ids_of(&cell)
            .into_iter()
            .find(|id| !copy_ids_of(&cell).contains(id))
            .expect(/* fixture */ "a note that is no copy");
        assert_eq!(
            cell.rederive_notes(&[a_note]).expect(/* t */ "by hand"),
            1,
            "{name}: a note named by hand is rebuilt"
        );
        assert_eq!(
            cell.rederive_notes(&copy_ids_of(&cell))
                .expect(/* t */ "by hand"),
            0,
            "{name}: the step by hand skips the copies: nothing to rebuild"
        );
        assert_eq!(before, copies(&cell), "{name}: and they are as they were");
        assert!(
            cell.catch_up().expect(/* t */ "the rebuild") > 0,
            "{name}: the rebuild took the other notes"
        );
        assert_eq!(
            before,
            copies(&cell),
            "{name}: a copy is the projection of its original: it stays as it was"
        );
        let vr = cell.verify().expect(/* t */ "verify");
        assert!(vr.ok(), "{name} after the rebuild: {:?}", vr.mismatch);
    }
}
