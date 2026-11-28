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
        let cell = Cell::open(&path).expect(/* t */ "opens for writing");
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
    drop(Cell::open(&path).expect(/* t */ "the first open"));
    let after_the_first = bytes_of(&path);
    let cell = Cell::open(&path).expect(/* t */ "the second open");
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
    let cell = Cell::create(&dir.path().join("nuova.sqlite"), "nuova", "t")
        .expect(/* t */ "the cell");
    let vr = cell.verify().expect(/* t */ "verify");
    assert!(vr.ok(), "{:?}", vr.mismatch);
    assert_eq!(vr.derived_with_rules, DERIVED_RULES);
    assert!(!vr.awaits_catch_up());
    assert_eq!(cell.catch_up().expect(/* t */ "nothing to do"), 0);
}

/// The rebuild takes EVERY note of the cell — not the notes of a shape:
/// the selection by shape is the code where two defects of the phase
/// were born, and one rule less is one rule less to keep right (the
/// reviewer's decision). So even a row no shape would have named — a
/// lapide nothing follows, left `active` by an older engine — is healed.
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
    let cell = Cell::open(&path).expect(/* t */ "opens for writing");
    whole(&cell);
}
