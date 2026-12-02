// SPDX-License-Identifier: Apache-2.0

//! v0.6.22 (tappa 3): the rebuild of the projection SURVIVES an
//! interruption. One transaction per note: a rebuild that stops leaves
//! every note either as it was or whole, never halfway; the row of `meta`
//! is written LAST, so a stopped rebuild is simply done again — the
//! relaunch finishes the work, and what was already whole is rebuilt
//! again for nothing.
//!
//! In a binary of its own: the injection is an environment variable, read
//! once at the start of the rebuild (the discipline of the repair's own,
//! `ENGRAMMA_TEST_REPAIR_STOP_AFTER`), and no other test may be opening a
//! cell for writing while it is set.

mod common;

use engramma_core::Cell;
use std::path::Path;
use ulid::Ulid;

const STOP_AFTER: &str = "ENGRAMMA_TEST_CATCH_UP_STOP_AFTER";

fn status_of(cell: &Cell, id: &Ulid) -> String {
    cell.debug_column(&format!("SELECT status FROM notes WHERE id = '{id}'"))
        .expect(/* t */ "the read")
        .first()
        .cloned()
        .unwrap_or_else(|| "<no row>".into())
}

/// The rows an older engine would leave under `ids`, and no row saying
/// under which rules the state was derived.
fn leave_an_old_row(path: &Path, ids: &[Ulid]) {
    let conn = rusqlite::Connection::open(path).expect(/* t */ "the file");
    for id in ids {
        conn.execute(
            "UPDATE notes SET status = 'active' WHERE id = ?1",
            [id.to_string()],
        )
        .expect(/* t */ "the old row");
    }
    conn.execute("DELETE FROM meta WHERE key = 'derived_rules'", [])
        .expect(/* t */ "no row");
}

/// Open for writing with the rebuild stopped after `n` notes.
fn open_stopping_after(path: &Path, n: usize) -> Cell {
    // SAFETY: the injection is read once, at the rebuild's start, and
    // this is the only test of this binary
    unsafe {
        std::env::set_var(STOP_AFTER, n.to_string());
    }
    let opened = Cell::open_unjudged(path);
    unsafe {
        std::env::remove_var(STOP_AFTER);
    }
    opened.expect(/* t */ "opens for writing")
}

#[test]
fn an_interrupted_rebuild_leaves_every_note_whole_and_the_relaunch_ends_clean() {
    let dir = common::test_dir();
    let path = dir.path().join("celle.sqlite");
    let shapes = common::cell_with_the_lapide_shapes(&path);
    assert_eq!(shapes.under_a_lapide.len(), 3, "three notes under a lapide");
    // the walk takes every note, in order of id: the five of the shapes
    // are notes 1 to 5 — the lapide nothing follows, the note with no
    // lapide, then the three under a lapide
    let all: Vec<Ulid> = (1..=5_u32)
        .map(|i| {
            Ulid::from_string(&format!("01{}{i:08}", "0".repeat(16)))
                .expect(/* ours */ "the id of a note of the shapes")
        })
        .collect();
    assert_eq!(
        &all[2..],
        shapes.under_a_lapide.as_slice(),
        "the notes under a lapide are the last three"
    );
    leave_an_old_row(&path, &shapes.under_a_lapide);

    // the interruption: four notes rebuilt — two of the three that waited
    // — the fifth as it was
    let stopped = open_stopping_after(&path, 4);
    assert_eq!(
        status_of(&stopped, &all[2]),
        "deleted",
        "the third is whole"
    );
    assert_eq!(
        status_of(&stopped, &all[3]),
        "deleted",
        "the fourth is whole"
    );
    assert_eq!(
        status_of(&stopped, &all[4]),
        "active",
        "the fifth waits, untouched"
    );
    // the row is written LAST: nothing says the cell is up to date
    let vr = stopped.verify().expect(/* t */ "verify");
    assert!(vr.awaits_catch_up(), "the row was not written yet");
    assert!(!vr.ok(), "and the audit still sees the note that waits");
    drop(stopped);

    // the relaunch — interrupted again, after the last note and BEFORE
    // the row: every note whole, and still the cell awaits
    let stopped = open_stopping_after(&path, 5);
    for id in &shapes.under_a_lapide {
        assert_eq!(status_of(&stopped, id), "deleted", "whole");
    }
    assert!(
        stopped.verify().expect(/* t */ "verify").awaits_catch_up(),
        "the row still not written: the work will be done again, for nothing"
    );
    drop(stopped);

    // the relaunch ends clean
    let cell = Cell::open_unjudged(&path).expect(/* t */ "opens for writing");
    let vr = cell.verify().expect(/* t */ "verify");
    assert!(vr.ok(), "{:?}", vr.mismatch);
    assert!(!vr.awaits_catch_up());
    let (rebuilt, _) = cell.rematerialize_for_test().expect(/* t */ "the oracle");
    assert_eq!(
        cell.replicated_digest().expect(/* t */ "the digest"),
        rebuilt
    );
    drop(cell);
    // and from there nothing is left to do
    assert_eq!(
        Cell::open_unjudged(&path)
            .expect(/* t */ "opens again")
            .catch_up()
            .expect(/* t */ "nothing to do"),
        0
    );
}
