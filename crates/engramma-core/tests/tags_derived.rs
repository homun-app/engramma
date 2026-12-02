// SPDX-License-Identifier: Apache-2.0

//! v0.6.21 (F2, B): the `tags` table is DERIVED from `note_tags`, and its
//! prune looks at the note whose rows went — never at the whole table.
//!
//! A tag lives in `tags` while a note carries it or a descendant of it
//! (`a/b/c` keeps `a/b` and `a` alive). Until the v0.6.10 rule (J1) every
//! prune compared EVERY tag with EVERY `note_tags` row, with a `LIKE` that
//! no index serves: T × N rows visited, quadratic in a cell where each
//! note has a tag of its own (the story cell of Homun: 2.5 s for one
//! rewrite at 10 000 notes — REPORT, v0.6.21). From here a road that
//! deletes `note_tags` rows prunes the tags THOSE rows carried, and all
//! their prefixes, each with one lookup on `idx_note_tags_tag`.
//!
//! Every road that deletes `note_tags` rows reads them first and prunes
//! what they carried: the reindex of a write, the end of a materialization,
//! the closure of the copies, the purge. The purge and the rewrite stand
//! for the first and the last; a conflict closed by the purge stands for
//! the copies.

mod common;

use common::{K, cell_with, open_copies, shared_init, union};
use engramma_core::Cell;
use engramma_core::cell::ops::Op;
use engramma_core::format::Note;
use std::sync::atomic::Ordering;
use ulid::Ulid;

fn put(cell: &Cell, id: u32, tags: &[&str]) -> Ulid {
    let mut note: Note = common::base_note(id, &format!("il corpo della nota {id}"));
    note.tags = tags.iter().map(|t| t.to_string()).collect();
    cell.put_note(&note, "user").expect(/* test */ "put");
    note.id
}

/// What `tags` holds, in order.
fn tags_of(cell: &Cell) -> Vec<String> {
    cell.debug_column("SELECT name FROM tags ORDER BY name")
        .expect(/* test */ "the tags table")
}

/// The invariant, read from the cell: every tag is carried by a note,
/// exactly or through a descendant.
fn assert_tags_derived(cell: &Cell) {
    let orphans = cell
        .debug_column(
            "SELECT name FROM tags t WHERE NOT EXISTS (
                 SELECT 1 FROM note_tags nt
                 WHERE nt.tag = t.name
                    OR (nt.tag >= t.name || '/' AND nt.tag < t.name || '0'))",
        )
        .expect(/* test */ "the tags table");
    assert!(orphans.is_empty(), "orphan tags: {orphans:?}");
}

/// A carries `a`, B carries `b`; A is purged; back comes `tags`.
fn tags_after_the_purge_of_a(a: &[&str], b: &[&str]) -> Vec<String> {
    let cell = Cell::create_unjudged(&common::test_dir().path().join("tag.sqlite"), "tag", "user")
        .expect(/* test */ "create");
    let a_id = put(&cell, 1, a);
    put(&cell, 2, b);
    cell.purge(&a_id, "test", "user").expect(/* test */ "purge");
    assert_tags_derived(&cell);
    let report = cell.verify().expect(/* test */ "verify");
    assert!(
        report.replay_ok && report.hash_chain_ok && report.fts_ok,
        "the cell still verifies after the purge: {:?}",
        report.mismatch
    );
    tags_of(&cell)
}

#[test]
fn the_purge_takes_the_tags_of_the_note_and_their_prefixes() {
    // `a/b/c` kept `a/b` and `a` alive: with the note gone, nobody does
    assert_eq!(tags_after_the_purge_of_a(&["a/b/c"], &["z"]), ["z"]);
}

#[test]
fn a_prefix_stays_while_another_note_carries_a_child_of_it() {
    // the prefix is treated even when the child below it is another
    // note's: `a` stays, its own line (`a/b`, `a/b/c`) goes
    assert_eq!(
        tags_after_the_purge_of_a(&["a/b/c"], &["a/x"]),
        ["a", "a/x"]
    );
}

#[test]
fn a_prefix_stays_while_another_note_carries_a_deeper_tag() {
    assert_eq!(
        tags_after_the_purge_of_a(&["a/b/c"], &["a/b/y"]),
        ["a", "a/b", "a/b/y"]
    );
}

#[test]
fn the_tag_stays_while_another_note_carries_it() {
    assert_eq!(
        tags_after_the_purge_of_a(&["a/b/c"], &["a/b/c"]),
        ["a", "a/b", "a/b/c"]
    );
}

/// The comparison is the index's: exact. The `LIKE` of the old prune
/// was case-insensitive for ASCII while every other comparison on tags
/// (`note_tags.tag = ?`, the unique `tags.name`) is BINARY — and the
/// from-zero rebuild, which creates a tag only from what a note carries,
/// never has `Arg`. A tag that no note carries, in that exact case,
/// directly or below it, is an orphan.
#[test]
fn a_tag_with_only_another_case_below_it_is_an_orphan() {
    assert_eq!(
        tags_after_the_purge_of_a(&["Arg/x"], &["arg/y"]),
        ["arg", "arg/y"]
    );
}

/// The same rule where "what the note carries" usually changes: a rewrite
/// that drops a tag. Its old tag is nobody's now. And a later purge of the
/// note must not leave it behind: the purge redacts the log, the from-zero
/// replay never creates that tag again, and `verify` compares the two.
#[test]
fn a_rewrite_that_drops_a_tag_prunes_it() {
    let cell = Cell::create_unjudged(&common::test_dir().path().join("tag.sqlite"), "tag", "user")
        .expect(/* test */ "create");
    let id = put(&cell, 1, &["x", "a/b/c"]);
    put(&cell, 1, &["y"]);
    assert_tags_derived(&cell);
    assert_eq!(tags_of(&cell), ["y"]);
    cell.purge(&id, "test", "user").expect(/* test */ "purge");
    let report = cell.verify().expect(/* test */ "verify");
    assert!(
        report.replay_ok,
        "the cell verifies after the purge: {:?}",
        report.mismatch
    );
    assert_eq!(tags_of(&cell), Vec::<String>::new());
}

/// The closure of the copies is one of the roads the hunt's seed of J1
/// found: a copy's rows die with its original, and the tags only the copy
/// carried would stay behind. Two devices: B (an agent) and A (a human,
/// later) rewrite the same note with a tag of their own; the human's write
/// wins, the agent's copy is open with ITS tag and `conflitto`. The purge
/// of the original takes the family — and nobody's tags with it.
#[test]
fn the_purge_of_an_original_takes_the_tags_of_its_copy() {
    let init = shared_init("tag-copia");
    let (a, wa) = cell_with("a");
    let (b, wb) = cell_with("b");
    a.ingest_op(&init).expect(/* t */ "init");
    b.ingest_op(&init).expect(/* t */ "init");
    let note = common::base_note(1, "alpha\nbeta\ngamma");
    let id = note.id;

    wa.store(K + 1, Ordering::SeqCst);
    a.put_note(&note, "user").expect(/* t */ "the put");
    let put: Vec<Op> = a
        .ops()
        .expect(/* t */ "the log")
        .into_iter()
        .filter(|o| o.kind.as_str() == "put_note")
        .collect();
    b.ingest_op(&put[0]).expect(/* t */ "the put arrives");

    let mut agent = note.clone();
    agent.body = "alpha\nX\ngamma".into();
    agent.tags = vec!["b/tag".into()];
    wb.store(K + 2, Ordering::SeqCst);
    b.put_note(&agent, "homun:bot-7")
        .expect(/* t */ "the agent writes");
    let mut human = note.clone();
    human.body = "il corpo della mano umana".into();
    human.tags = vec!["a/tag".into()];
    wa.store(K + 3, Ordering::SeqCst);
    a.put_note(&human, "user")
        .expect(/* t */ "the human writes");
    for op in &union(&a, &b) {
        a.ingest_op(op).expect(/* t */ "sync");
        b.ingest_op(op).expect(/* t */ "sync");
    }
    assert_eq!(open_copies(&a, &id).len(), 1, "the agent's copy is open");
    assert_eq!(tags_of(&a), ["a", "a/tag", "b", "b/tag", "conflitto"]);

    a.purge(&id, "test", "user").expect(/* t */ "the purge");
    assert_tags_derived(&a);
    assert_eq!(tags_of(&a), Vec::<String>::new());
    let report = a.verify().expect(/* t */ "verify");
    assert!(
        report.replay_ok,
        "the cell verifies after the purge: {:?}",
        report.mismatch
    );
}

/// The end of a materialization: the live state showed one write's tags,
/// and the replay lands on another. A deletes the note; B, that has not
/// seen the delete, rewrites it with a tag of its own; the delete reaches
/// B after that write — it is not the newest operation of the note any
/// more, so B rematerializes it: the tombstone wins over a write that did
/// not see it, and the note lands on the state at the delete. The tag of
/// the write the live state carried would stay behind.
#[test]
fn a_materialization_that_lands_on_another_state_prunes_the_tags_of_the_old() {
    let init = shared_init("tag-materializza");
    let (a, wa) = cell_with("a");
    let (b, wb) = cell_with("b");
    a.ingest_op(&init).expect(/* t */ "init");
    b.ingest_op(&init).expect(/* t */ "init");
    let note = common::base_note(1, "alpha\nbeta\ngamma");
    let id = note.id;

    wa.store(K + 1, Ordering::SeqCst);
    a.put_note(&note, "user").expect(/* t */ "the put");
    let put: Vec<Op> = a
        .ops()
        .expect(/* t */ "the log")
        .into_iter()
        .filter(|o| o.kind.as_str() == "put_note")
        .collect();
    b.ingest_op(&put[0]).expect(/* t */ "the put arrives");

    // A deletes; B, unaware, rewrites with a tag of its own
    wa.store(K + 2, Ordering::SeqCst);
    a.delete_note(&id, "user").expect(/* t */ "the delete");
    let mut rewrite = note.clone();
    rewrite.body = "il corpo riscritto".into();
    rewrite.tags = vec!["y".into()];
    wb.store(K + 3, Ordering::SeqCst);
    b.put_note(&rewrite, "user").expect(/* t */ "the rewrite");
    assert_eq!(tags_of(&b), ["y"]);

    // the delete reaches B after the rewrite: not the newest, it
    // rematerializes the note — and the tombstone wins
    let delete: Vec<Op> = a
        .ops()
        .expect(/* t */ "the log")
        .into_iter()
        .filter(|o| o.kind.as_str() == "delete_note")
        .collect();
    b.ingest_op(&delete[0]).expect(/* t */ "the delete arrives");
    assert_eq!(
        tags_of(&b),
        Vec::<String>::new(),
        "the tag of a state nobody shows any more"
    );
    assert_tags_derived(&b);
    let report = b.verify().expect(/* t */ "verify");
    assert!(
        report.replay_ok,
        "the cell verifies after the materialization: {:?}",
        report.mismatch
    );
}
