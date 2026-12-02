// SPDX-License-Identifier: Apache-2.0

//! v0.6 (P1): the convergence property — the state of a copy is a function
//! of the SET of operations it holds, never of the order they arrived in.
//! Two devices write concurrent patches from the same base; two fresh
//! copies receive everything, each in a different order; the replicated
//! state digest of the two copies must be the SAME, and the same a copy
//! that received the operations in total order would produce. This is the
//! property every rule of P1 serves; it starts red (today the last
//! operation to ARRIVE wins) and stays in the suite forever.

use engramma_core::cell::ops::Op;
use engramma_core::format::{At, Note, NoteType};
use engramma_core::{Cell, Confidence, NotePatch, Status};
use std::collections::BTreeMap;
use time::OffsetDateTime;
use ulid::Ulid;

// v0.6.5 (E4): the model and the judge live in `common`, shared with the
// deterministic scenarios
mod common;
use common::{
    FleetModel, actor_of_hash, classify, judge_no_text_lost, middle_replaced, read_of_shown,
    shown_body_hash_of,
};
use engramma_core::cell::conflicts::ActorClass;
// v0.6.14 (N3): `current` is a trait method of the value trees
use proptest::strategy::ValueTree as _;

/// v0.6.14 (N3): a runner seeded by the property's OWN seed. The body of
/// every property takes that one seed and derives its inputs from it
/// through the same strategies the property always drew — so a failing
/// seed replays in ONE case (`scripts/seme-sul-tag.sh <proprietà> <seme>
/// <tag>`), on any tree that holds the body.
fn seeded_runner(seed: u64) -> proptest::test_runner::TestRunner {
    // ChaCha (the default) wants a 32-byte seed: the u64 is laid four times
    let block = seed.to_le_bytes();
    let mut bytes = [0_u8; 32];
    for k in 0..4 {
        bytes[k * 8..k * 8 + 8].copy_from_slice(&block);
    }
    proptest::test_runner::TestRunner::new_with_rng(
        proptest::test_runner::Config::default(),
        proptest::test_runner::TestRng::from_seed(
            proptest::test_runner::RngAlgorithm::default(),
            &bytes,
        ),
    )
}

fn now() -> At {
    At(OffsetDateTime::from_unix_timestamp(1_810_000_000).unwrap(/* fixed */))
}

fn base_note(id: u32, body: &str) -> Note {
    Note {
        id: Ulid::from_string(&format!("01{}{:08}", "0".repeat(16), id))
            .unwrap(/* test-only: valid Crockford */),
        note_type: NoteType::Fact,
        title: None,
        body: body.to_string(),
        tags: vec![],
        scope: None,
        lang: None,
        source: String::new(),
        confidence: Confidence::Stated,
        status: Status::Active,
        valid_from: None,
        valid_to: None,
        supersedes: vec![],
        created_at: now(),
        updated_at: now(),
        extensions: vec![],
    }
}

/// A copy and the folder that holds its file. Fields drop in declaration
/// order: the cell closes first, then the folder goes with it (a leaked
/// folder per copy was ~15k folders per convergence run).
struct Kept {
    cell: Cell,
    _dir: tempfile::TempDir,
}

impl std::ops::Deref for Kept {
    type Target = Cell;
    fn deref(&self) -> &Cell {
        &self.cell
    }
}

/// A fresh copy that ingests `ops` in the given order: a bare file, the
/// shared `init` first, then the rest as it arrives.
fn copy_of(name: &str, ops: &[Op]) -> Kept {
    let dir = common::test_dir();
    let cell = Cell::open_bare(&dir.path().join(format!("{name}.sqlite"))).unwrap(/* test-only */);
    for op in ops {
        assert!(
            cell.ingest_op(op).unwrap(/* test-only */),
            "op {} must be new to copy {name}",
            op.op_id
        );
    }
    Kept { cell, _dir: dir }
}

/// The union of two cells' logs, deduplicated by op_id, keeping the first
/// occurrence (the fields that matter — content_hash, base, payload — are
/// the same on every copy by construction).
fn union_logs(a: &[Op], b: &[Op]) -> BTreeMap<String, Op> {
    let mut out: BTreeMap<String, Op> = BTreeMap::new();
    for op in a.iter().chain(b.iter()) {
        out.entry(op.op_id.to_string())
            .or_insert_with(|| op.clone());
    }
    out
}

/// Two devices write CONCURRENT patches — the same `base`, the note as each
/// of them had applied it — and two fresh copies receive the union, each in
/// a different arrival order. Their replicated state must converge: same
/// digest, whatever order the operations landed in.
#[test]
fn concurrent_patches_converge_on_every_copy() {
    // A creates the cell and writes one note
    let dir_a = common::test_dir();
    let a = Cell::create_unjudged(&dir_a.path().join("a.sqlite"), "conv", "device-a")
        .unwrap(/* test-only */);
    let note = base_note(1, "il corpo iniziale");
    let id = note.id;
    a.put_note(&note, "device-a").unwrap(/* test-only */);

    // B is a copy of A at this point: same init, same put
    let first: Vec<Op> = a.ops().unwrap(/* test-only */);
    let b = copy_of("b", &first);

    // both write a patch FROM THE SAME BASE (each had applied exactly the
    // put when it wrote)
    a.patch_note(
        &id,
        &NotePatch {
            body: Some("il corpo scritto da A".into()),
            ..Default::default()
        },
        "device-a",
    )
    .unwrap(/* test-only */);
    b.patch_note(
        &id,
        &NotePatch {
            body: Some("il corpo scritto da B".into()),
            ..Default::default()
        },
        "device-b",
    )
    .unwrap(/* test-only */);

    // the two concurrent patches carry the same base
    let ops_a = a.ops().unwrap(/* test-only */);
    let ops_b = b.ops().unwrap(/* test-only */);
    let patch_a = ops_a
        .iter()
        .find(|o| o.kind.as_str() == "patch_note")
        .unwrap(/* test-only: A wrote one */);
    let patch_b = ops_b
        .iter()
        .find(|o| o.kind.as_str() == "patch_note")
        .unwrap(/* test-only: B wrote one */);
    assert!(
        patch_a.base.is_some() && patch_a.base == patch_b.base,
        "the two patches must be concurrent (same base): {:?} vs {:?}",
        patch_a.base,
        patch_b.base
    );

    // two fresh copies receive the SAME union in opposite orders
    let union = union_logs(&ops_a, &ops_b);
    assert_eq!(union.len(), 4, "init, put, and two patches");
    let mut order_x: Vec<Op> = union.values().cloned().collect();
    order_x.sort_by(|p, q| p.hlc.cmp(&q.hlc).then(p.op_id.cmp(&q.op_id)));
    let mut order_y: Vec<Op> = order_x.clone();
    // the two patches swap: everything else keeps its place
    let px = order_x
        .iter()
        .position(|o| o.op_id == patch_a.op_id)
        .unwrap(/* test-only */);
    let py = order_x
        .iter()
        .position(|o| o.op_id == patch_b.op_id)
        .unwrap(/* test-only */);
    order_y.swap(px, py);
    let ids_x: Vec<String> = order_x.iter().map(|o| o.op_id.to_string()).collect();
    let ids_y: Vec<String> = order_y.iter().map(|o| o.op_id.to_string()).collect();
    assert_ne!(ids_x, ids_y, "the two orders must differ");

    let x = copy_of("x", &order_x);
    let y = copy_of("y", &order_y);
    let dx = x.replicated_digest().unwrap(/* test-only */);
    let dy = y.replicated_digest().unwrap(/* test-only */);
    assert_eq!(
        dx, dy,
        "two copies of the same op SET must hold the same replicated state"
    );

    // a duplicate delivery changes nothing: ingest is idempotent by op_id
    for op in &order_x {
        let fresh = x.ingest_op(op).unwrap(/* test-only */);
        assert!(!fresh, "op {} was already held", op.op_id);
    }
    assert_eq!(
        x.replicated_digest().unwrap(/* test-only */),
        dx,
        "a duplicate delivery must not move the state"
    );

    // a partition: a copy that sees one patch BEFORE the put it leans on
    // holds it pending, and converges when the rest arrives
    let patch_of = |who: &str| -> Op {
        union
            .values()
            .find(|o| {
                o.kind.as_str() == "patch_note"
                    && o.body
                        .as_ref()
                        .and_then(|b| b.get("set"))
                        .and_then(|s| s.get("body"))
                        .and_then(serde_json::Value::as_str)
                        .is_some_and(|t| t.contains(who))
            })
            .cloned()
            .unwrap(/* test-only */)
    };
    let put = union
        .values()
        .find(|o| o.kind.as_str() == "put_note")
        .cloned()
        .unwrap(/* test-only */);
    let init = union
        .values()
        .find(|o| o.kind.as_str() == "init")
        .cloned()
        .unwrap(/* test-only */);
    let dir_z = common::test_dir();
    let z = Cell::open_bare(&dir_z.path().join("z.sqlite")).unwrap(/* test-only */);
    z.ingest_op(&init).unwrap(/* test-only */);
    z.ingest_op(&patch_of("da A")).unwrap(/* test-only */);
    // the patch waits: its note is not here yet
    assert!(
        z.debug_column("SELECT CAST(COUNT(*) AS TEXT) FROM notes")
            .unwrap(/* test-only */)
            .first()
            .is_some_and(|n| n == "0"),
        "a patch before its put materializes nothing"
    );
    z.ingest_op(&put).unwrap(/* test-only */);
    z.ingest_op(&patch_of("da B")).unwrap(/* test-only */);
    assert_eq!(
        z.replicated_digest().unwrap(/* test-only */),
        dx,
        "the partitioned copy converges when the rest arrives"
    );
}

/// Two devices write concurrent patches; the copies that receive the union
/// in opposite orders must agree on EVERYTHING the conflict rules produce:
/// the original note holds the WINNER's body, and the loser survives as a
/// CONFLICT COPY — an active note with the deterministic id, the tag
/// `conflitto` and an edge to the original, identical on every copy.
#[test]
fn the_losing_body_becomes_a_conflict_copy() {
    let dir_a = common::test_dir();
    let a = Cell::create_unjudged(&dir_a.path().join("a.sqlite"), "conv", "device-a")
        .unwrap(/* test-only */);
    let note = base_note(7, "il corpo iniziale");
    let id = note.id;
    a.put_note(&note, "device-a").unwrap(/* test-only */);
    let first: Vec<Op> = a.ops().unwrap(/* test-only */);
    let b = copy_of("b", &first);
    a.patch_note(
        &id,
        &NotePatch {
            body: Some("il corpo scritto da A".into()),
            ..Default::default()
        },
        "device-a",
    )
    .unwrap(/* test-only */);
    b.patch_note(
        &id,
        &NotePatch {
            body: Some("il corpo scritto da B".into()),
            ..Default::default()
        },
        "device-b",
    )
    .unwrap(/* test-only */);
    let union = union_logs(
        &a.ops().unwrap(/* test-only */),
        &b.ops().unwrap(/* test-only */),
    );
    let mut by_total: Vec<Op> = union.values().cloned().collect();
    by_total.sort_by(|p, q| p.hlc.cmp(&q.hlc).then(p.op_id.cmp(&q.op_id)));
    let patch_of = |needle: &str| -> usize {
        by_total
            .iter()
            .position(|o| {
                o.kind.as_str() == "patch_note"
                    && o.body
                        .as_ref()
                        .and_then(|bd| bd.get("set"))
                        .and_then(|s| s.get("body"))
                        .and_then(serde_json::Value::as_str)
                        .is_some_and(|t| t.contains(needle))
            })
            .unwrap(/* test-only */)
    };
    let mut order_x = by_total.clone();
    let mut order_y = by_total.clone();
    let (px, py) = (patch_of("da A"), patch_of("da B"));
    order_x.swap(px, py);
    order_y.swap(px, py); // the opposite order, twice
    let x = copy_of("x", &order_x);
    let y = copy_of("y", &order_y);
    assert_eq!(
        x.replicated_digest().unwrap(/* test-only */),
        y.replicated_digest().unwrap(/* test-only */),
        "the conflict rules must be a function of the set"
    );

    // the winner is the LAST body write in total order; the loser's body
    // survives in the copy
    let winner = if px < py { "da B" } else { "da A" };
    let loser = if px < py { "da A" } else { "da B" };
    for cell in [&x, &y] {
        let original = cell.get(&id).unwrap(/* test-only */);
        assert!(
            original.body.contains(winner),
            "the original holds the winner's body: {}",
            original.body
        );
        // the conflict copy: an ACTIVE note with the loser's body, the tag,
        // and an edge to the original
        let copies: Vec<String> = cell
            .debug_column(&format!(
                "SELECT n.id || ' | ' || n.body || ' | ' || n.status FROM notes n
                 JOIN note_tags t ON t.note_id = n.id
                 WHERE t.tag = 'conflitto' AND n.id != '{}'",
                id
            ))
            .unwrap(/* test-only */);
        // the original itself may carry the tag? no: only copies do
        assert_eq!(copies.len(), 1, "one conflict copy: {copies:?}");
        assert!(
            copies[0].contains(loser),
            "the copy holds the loser's body: {copies:?}"
        );
        // v0.6.4 (D2): `device-*` actors are agents — the loser's copy is
        // born in QUARANTINE, in the queue, not active. The copy itself,
        // its tag, its body and its deterministic id are as v0.6 had them.
        assert!(
            copies[0].contains("quarantined"),
            "an agent's copy is born in quarantine: {copies:?}"
        );
        let copy_id = copies[0].split(" | ").next().unwrap(/* test-only */).to_string();
        let edge: Vec<String> = cell
            .debug_column(&format!(
                "SELECT src || ' ' || rel || ' ' || dst FROM edges
                 WHERE note_id = '{copy_id}'"
            ))
            .unwrap(/* test-only */);
        assert!(
            edge.iter().any(|e| e.contains(&id.to_string())),
            "the copy declares an edge to the original: {edge:?}"
        );
    }
    // and the copy id is the same on both copies of the cell
    let id_of = |cell: &Cell| -> String {
        cell.debug_column(
            "SELECT n.id FROM notes n JOIN note_tags t ON t.note_id = n.id
             WHERE t.tag = 'conflitto'",
        )
        .unwrap(/* test-only */)[0]
            .clone()
    };
    assert_eq!(
        id_of(&x),
        id_of(&y),
        "the conflict copy's id is deterministic"
    );
}

/// A tombstone written concurrently with an unseen modification wins; a
/// modification whose base IS the tombstone (the writer had seen it)
/// reopens the note.
#[test]
fn a_tombstone_wins_over_an_unseen_modification() {
    let dir_a = common::test_dir();
    let a = Cell::create_unjudged(&dir_a.path().join("a.sqlite"), "conv", "device-a")
        .unwrap(/* test-only */);
    let note = base_note(9, "il corpo iniziale");
    let id = note.id;
    a.put_note(&note, "device-a").unwrap(/* test-only */);
    let first: Vec<Op> = a.ops().unwrap(/* test-only */);
    let b = copy_of("b", &first);

    // A deletes; B (having seen only the put) patches — concurrent
    a.delete_note(&id, "device-a").unwrap(/* test-only */);
    b.patch_note(
        &id,
        &NotePatch {
            body: Some("il corpo scritto da B senza vedere la lapide".into()),
            ..Default::default()
        },
        "device-b",
    )
    .unwrap(/* test-only */);
    let union = union_logs(
        &a.ops().unwrap(/* test-only */),
        &b.ops().unwrap(/* test-only */),
    );
    let mut by_total: Vec<Op> = union.values().cloned().collect();
    by_total.sort_by(|p, q| p.hlc.cmp(&q.hlc).then(p.op_id.cmp(&q.op_id)));
    let x = copy_of("x", &by_total);
    let mut order_y = by_total.clone();
    // deliver the patch FIRST (out of order), then the delete
    let pp = order_y
        .iter()
        .position(|o| o.kind.as_str() == "patch_note")
        .unwrap(/* test-only */);
    let dd = order_y
        .iter()
        .position(|o| o.kind.as_str() == "delete_note")
        .unwrap(/* test-only */);
    order_y.swap(pp, dd);
    let y = copy_of("y", &order_y);
    assert_eq!(
        x.replicated_digest().unwrap(/* test-only */),
        y.replicated_digest().unwrap(/* test-only */)
    );
    for cell in [&x, &y] {
        let n = cell.get(&id).unwrap(/* test-only */);
        assert_eq!(
            n.status,
            Status::Deleted,
            "the tombstone wins over an unseen modification"
        );
    }

    // a modification that SAW the tombstone (its base is the delete)
    // reopens the note — device B syncs the delete, then patches
    let c = copy_of("c", &by_total);
    c.patch_note(
        &id,
        &NotePatch {
            body: Some("il corpo scritto dopo la lapide".into()),
            ..Default::default()
        },
        "device-b",
    )
    .unwrap(/* test-only */);
    let reopened = c.get(&id).unwrap(/* test-only */);
    assert_eq!(
        reopened.status,
        Status::Active,
        "a patch whose base is the tombstone reopens the note"
    );
    assert!(reopened.body.contains("dopo la lapide"));
}

/// The purge dominates everything, whichever side of the partition it lands
/// on: the note does not materialize, every operation of the note is stored
/// REDACTED when it arrives after the purge (its body never touches the
/// disk of this copy), its conflict copies are purged too, and two copies
/// that received the same set in opposite orders converge.
#[test]
fn the_purge_dominates_whatever_the_arrival_order() {
    let dir_a = common::test_dir();
    let a = Cell::create_unjudged(&dir_a.path().join("a.sqlite"), "conv", "device-a")
        .unwrap(/* test-only */);
    let note = base_note(11, "il segreto da dimenticare");
    let id = note.id;
    a.put_note(&note, "device-a").unwrap(/* test-only */);
    let first: Vec<Op> = a.ops().unwrap(/* test-only */);
    let b = copy_of("b", &first);

    // A purges; concurrently B patches — and B's patch must never be stored
    // in the clear anywhere the purge has already arrived
    a.purge(&id, "oblio", "device-a").unwrap(/* test-only */);
    b.patch_note(
        &id,
        &NotePatch {
            body: Some("il segreto riscritto da B".into()),
            ..Default::default()
        },
        "device-b",
    )
    .unwrap(/* test-only */);

    let union = union_logs(
        &a.ops().unwrap(/* test-only */),
        &b.ops().unwrap(/* test-only */),
    );
    let mut by_total: Vec<Op> = union.values().cloned().collect();
    by_total.sort_by(|p, q| p.hlc.cmp(&q.hlc).then(p.op_id.cmp(&q.op_id)));
    // one copy receives the purge FIRST, the other the patch first
    let purge_pos = by_total
        .iter()
        .position(|o| o.kind.as_str() == "purge")
        .unwrap(/* test-only */);
    let patch_pos = by_total
        .iter()
        .position(|o| o.kind.as_str() == "patch_note")
        .unwrap(/* test-only */);
    // one copy receives the total order, the other the two swapped
    let order_x = by_total.clone(); // total order (purge before or after the patch by hlc)
    let mut order_y = by_total.clone(); // the opposite delivery of the two
    order_y.swap(purge_pos, patch_pos);
    let x = copy_of("x", &order_x);
    let y = copy_of("y", &order_y);

    // the note is GONE on both copies, whatever the arrival order
    for cell in [&x, &y] {
        assert!(
            matches!(
                cell.get(&id),
                Err(engramma_core::CellError::NoteNotFound(_))
            ),
            "the purged note does not materialize"
        );
        // the body of the note is nowhere in the copy's files — the main
        // database AND the WAL (recent arrivals live there)
        let mut text = String::new();
        for suffix in ["-wal", ""] {
            let mut p = dir_of(cell);
            p.as_mut_os_string().push(suffix);
            if let Ok(bytes) = std::fs::read(&p) {
                text.push_str(&String::from_utf8_lossy(&bytes));
            }
        }
        assert!(
            !text.contains("il segreto"),
            "the purged text must not survive in the copy's files"
        );
        // every op of the purged note that arrived after the purge is
        // stored REDACTED: its body never touched this copy's disk
        let rows = cell
            .debug_column(&format!(
                "SELECT kind || ' ' || (p.body IS NULL) FROM ops o
                 LEFT JOIN op_payloads p ON p.op_id = o.op_id
                 WHERE o.op_id IN (SELECT op_id FROM op_objects WHERE object = 'note:{id}')
                 ORDER BY o.seq"
            ))
            .unwrap(/* test-only */);
        assert!(
            rows.iter()
                .all(|r| r.ends_with(" 1") || r.starts_with("purge")),
            "the ops of the purged note are skeletons: {rows:?}"
        );
    }
    assert_eq!(
        x.replicated_digest().unwrap(/* test-only */),
        y.replicated_digest().unwrap(/* test-only */),
        "the purge dominates on every copy of the same set"
    );
}

/// Where this cell's file lives (the test's copy_of leaks its tempdir on
/// purpose; the file sits next to the cell name).
fn dir_of(cell: &Cell) -> std::path::PathBuf {
    let mut p = cell.file_path().to_path_buf();
    p.set_extension("sqlite");
    p
}

/// A SHARED cell compacts only under the STABLE FRONTIER: the deepest seq
/// every live device has confirmed holding. Above it the payloads stay —
/// someone could still ask for them — and when every device has confirmed,
/// the cut reaches the head again.
#[test]
fn a_shared_cell_compacts_only_under_the_stable_frontier() {
    let dir = common::test_dir();
    let cell = Cell::create_unjudged(&dir.path().join("f.sqlite"), "conv", "device-a")
        .unwrap(/* test-only */);
    for i in 1..=3_u32 {
        cell.put_note(&base_note(i, &format!("nota {i} della frontiera")), "device-a")
            .unwrap(/* test-only */);
    }
    cell.mark_shared().unwrap(/* test-only */);
    // the laptop synced when the log was four ops tall
    let acked = cell.record_session_ack("portatile").unwrap(/* test-only */);
    assert_eq!(acked, 4, "init + three puts");
    // three more ops arrive; the Mac syncs NOW, the laptop did not
    for i in 4..=6_u32 {
        cell.put_note(&base_note(i, &format!("nota {i} della frontiera")), "device-a")
            .unwrap(/* test-only */);
    }
    cell.record_session_ack("mac").unwrap(/* test-only */);
    let head: i64 = cell
        .debug_column("SELECT CAST(MAX(seq) AS TEXT) FROM ops")
        .unwrap(/* test-only */)[0]
        .parse()
        .unwrap(/* test-only */);
    assert_eq!(head, 7);
    assert_eq!(
        cell.stable_frontier().unwrap(/* test-only */),
        4,
        "the frontier is the OLDEST device's ack"
    );
    cell.compact(head, &engramma_core::cell::CompactOptions::default())
        .unwrap(/* test-only */);
    // the payloads BELOW the frontier are gone, those above stay
    let payloads_above: Vec<String> = cell
        .debug_column("SELECT CAST(o.seq AS TEXT) FROM ops o
             JOIN op_payloads p ON p.op_id = o.op_id WHERE o.seq > 4 ORDER BY o.seq")
        .unwrap(/* test-only */);
    assert_eq!(
        payloads_above.len(),
        usize::try_from(head - 4).unwrap(/* test-only */),
        "the tail keeps its payloads"
    );
    let cut: i64 = cell
        .debug_column("SELECT CAST(COALESCE(MAX(seq),0) AS TEXT) FROM snapshots")
        .unwrap(/* test-only */)[0]
        .parse()
        .unwrap(/* test-only */);
    assert_eq!(cut, 4, "the checkpoint sits at the frontier, not the head");
    assert!(cell.verify().unwrap(/* test-only */).ok());
    // the laptop catches up: the frontier reaches the head, the next
    // compaction cuts there
    cell.record_session_ack("portatile").unwrap(/* test-only */);
    assert_eq!(cell.stable_frontier().unwrap(/* test-only */), head);
    cell.compact(head, &engramma_core::cell::CompactOptions::default())
        .unwrap(/* test-only */);
    assert!(cell.verify().unwrap(/* test-only */).ok());
}

/// The `adopt` root covers the unsigned era identically on every copy:
/// whatever order the operations arrived in, the Merkle root over their
/// content hashes is the same, and a copy that receives the adopt records
/// the root of exactly the set it holds.
#[test]
fn the_adopt_root_covers_the_unsigned_era_identically_on_every_copy() {
    let dir_a = common::test_dir();
    let a = Cell::create_unjudged(&dir_a.path().join("a.sqlite"), "conv", "device-a")
        .unwrap(/* test-only */);
    for i in 1..=3_u32 {
        a.put_note(&base_note(i, &format!("nota {i} dell'era senza firma")), "device-a")
            .unwrap(/* test-only */);
    }
    let pre: Vec<Op> = a.ops().unwrap(/* test-only */);
    // two copies receive the same set in opposite orders
    let mut reversed: Vec<Op> = pre.clone();
    reversed.reverse();
    let x = copy_of("x", &pre);
    let y = copy_of("y", &reversed);

    // the root over each copy's own set is the same
    let root_of = |cell: &Cell| -> String {
        let mut hashes: Vec<String> = cell
            .debug_column("SELECT content_hash FROM ops")
            .unwrap(/* test-only */);
        engramma_core::cell::ops::merkle_root(&mut hashes)
    };
    assert_eq!(root_of(&a), root_of(&x));
    assert_eq!(
        root_of(&x),
        root_of(&y),
        "the root ignores the arrival order"
    );

    // A adopts; the copies receive the adopt; every copy records the root
    // of exactly the set it holds
    a.adopt_log("device-a").unwrap(/* test-only */);
    let adopt: Vec<Op> = a
        .ops()
        .unwrap(/* test-only */)
        .into_iter()
        .filter(|o| o.kind.as_str() == "adopt")
        .collect();
    assert_eq!(adopt.len(), 1);
    for cell in [&x, &y] {
        cell.ingest_op(&adopt[0]).unwrap(/* test-only */);
        let recorded = cell
            .debug_column("SELECT value FROM meta WHERE key = 'adopted_root'")
            .unwrap(/* test-only */);
        // the root of the era BELOW the adopt (the adopt covers what
        // came before it, not itself)
        let mut hashes: Vec<String> = cell
            .debug_column("SELECT content_hash FROM ops WHERE kind != 'adopt'")
            .unwrap(/* test-only */);
        let expected = engramma_core::cell::ops::merkle_root(&mut hashes);
        assert_eq!(recorded, vec![expected]);
        assert!(cell.verify().unwrap(/* test-only */).ok());
    }
}

// ---------------------------------------------------------------------------
// the full convergence property (P1.7): 2–4 devices write concurrently and
// sync through random deliveries — duplicates, partitions, whole
// exchanges — and when everything has reached everyone, every copy holds
// the same replicated state, which is also the state of a copy that
// received the same set in total order.
// ---------------------------------------------------------------------------

use proptest::prelude::*;

/// The vocabulary a device can write. Every op goes through the public API
/// of that device's own copy: its base is whatever THAT device had applied,
/// so concurrency emerges from the delivery order, not from construction.
enum Write {
    Put,
    Patch,
    Delete,
    Supersede,
    Link,
    Unlink,
    Propose,
    Decide,
    Purge,
    /// v0.6.4: delete an OPEN COPY the device can see — the witness (a)
    /// of a resolution
    CloseCopy,
    /// v0.6.21 (tappa 4): the decisions, for the property of the fast path
    /// — a reject, the revert of a decision, a status, a confirm, and a
    /// hand patching the body of a lapide the device holds
    Reject,
    Revert,
    SetStatus,
    Confirm,
    PatchLapide,
}

/// v0.6.21 (tappa 4): what a human hand decides — the input of a reject.
fn a_reject() -> engramma_core::cell::proposals::DecisionInput {
    engramma_core::cell::proposals::DecisionInput {
        action: engramma_core::cell::proposals::DecisionAction::Reject,
        reason: Some("no".into()),
        review: None,
    }
}

/// … and of an accept.
fn an_accept() -> engramma_core::cell::proposals::DecisionInput {
    engramma_core::cell::proposals::DecisionInput {
        action: engramma_core::cell::proposals::DecisionAction::Accept { edited: None },
        reason: Some("va bene".into()),
        review: None,
    }
}

/// v0.6.22: one arrival the engine refused — a device, the operation, and
/// the engine's word.
struct Refusal {
    device: usize,
    kind: &'static str,
    op_id: Ulid,
    word: String,
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        if n == 0 {
            return 0;
        }
        self.next() % n
    }
}

/// v0.6.4: the actor of one write — both classes, so the fleet hunts
/// the human-before-agent rule. Two hands in five are human.
fn actor_of(dev: usize, rng: &mut Rng) -> String {
    match rng.below(5) {
        0 => "user".into(),
        1 => format!("user@mcp:etichetta-{dev}"),
        _ => format!("device-{dev}"),
    }
}

/// The open copies a device SEES (visible ones — those with a notes row).
fn open_copies_of(cell: &Cell) -> Vec<(Ulid, Ulid)> {
    cell.conflicts()
        .unwrap_or_default()
        .into_iter()
        .filter(|c| c.visible)
        .map(|c| (c.copy_id, c.original_id))
        .collect()
}

/// One simulated cell fleet. Each device holds its own copy; writes go
/// through the public API; deliveries carry the sender's operations.
struct Fleet {
    cells: Vec<Cell>,
    notes: Vec<Ulid>,
    edges: Vec<String>,
    proposals: Vec<Ulid>,
    /// v0.6.21 (tappa 4): the decision operations the fleet took — what
    /// a revert leans on.
    decisions: Vec<Ulid>,
    /// v0.6.21 (tappa 4): many proposals, from many devices — they take
    /// their ids from a room of their own (two devices proposing with the
    /// same count would name the same note)
    many_proposals: bool,
    /// v0.6.21 (tappa 4): the operations a sync REFUSED on arrival, counted
    /// — where the decisions travel, an operation valid where it was
    /// written can be refused on another device (a confirm over a note
    /// that is not quarantined there). v0.6.22: it counts every delivery
    /// of the rounds, and the property with the decisions demands zero.
    refused: std::cell::Cell<usize>,
    /// v0.6.22: WHAT was refused — device, kind, op and the engine's word,
    /// one per refused delivery — so a red says which operations never
    /// landed (`Fleet::refusals_report`).
    refusals: std::cell::RefCell<Vec<Refusal>>,
    /// v0.6.22 (tappa 4): the LOCAL body writes that answered Ok and did
    /// not LAND — right after the write, on the device that wrote it,
    /// the body written is neither the note's nor an open copy's. Always
    /// a defect: the second defect of the refusal-as-lapide was mute
    /// (`verify` green, one state on every device), and only a hand test
    /// saw it (`Fleet::the_body_write_landed`). v0.6.23: and an AGENT's
    /// write over the human head that is not the NOTE's body
    /// (`Fleet::the_agent_over_the_human_head_is_the_note`).
    vanished: std::cell::RefCell<Vec<String>>,
    /// v0.6.5 (E4): the model — what each author had in front of them.
    /// OUTSIDE the cells: the judge's own truth, never the engine's.
    model: FleetModel,
    /// the folders of `cells`: declared last, so they go after the cells
    _dirs: Vec<tempfile::TempDir>,
}

impl Fleet {
    fn write(&mut self, dev: usize, w: &Write, rng: &mut Rng) {
        let cell = &self.cells[dev];
        let pick = |pool: &[Ulid], rng: &mut Rng| -> Option<Ulid> {
            pool.get(rng.below(pool.len() as u64) as usize).copied()
        };
        match w {
            Write::Put => {
                let i = self.notes.len() as u32 + 1;
                let body = format!(
                    "nota {i} scritta da {dev}\n{}\nfine",
                    ["gatto", "tonno", "treno", "orto"][rng.below(4) as usize]
                );
                let n = base_note(90 + i, &body);
                self.notes.push(n.id);
                if cell.put_note(&n, &actor_of(dev, rng)).is_ok() {
                    self.the_body_write_landed(dev, &n.id, &body, "a put");
                }
                self.model
                    .record(dev, cell, &n.id, vec![(String::new(), None)]);
            }
            Write::Patch => {
                // v0.6.5 (E4): the RETOUCH — one patch action in three,
                // when THIS device still holds an unsynced body write,
                // spends itself on a title-only patch over that note
                // (the bots' habit: the body first, the title some
                // actions later, before anything syncs). Under the old
                // base rule the retouch is newer than every concurrent
                // word, and the next writer leans on it — the
                // reviewer's R4, clocks and all
                if rng.below(3) == 0
                    && let Some(idx) = self.model.unsynced.iter().rposition(|(d, _)| *d == dev)
                {
                    let (_, note) = self.model.unsynced.remove(idx);
                    let _ = cell.patch_note(
                        &note,
                        &NotePatch {
                            title: Some(Some(format!("il titolo ritoccato da {dev}"))),
                            ..Default::default()
                        },
                        &actor_of(dev, rng),
                    );
                    // the body write the retouch leans above
                    let body_op = self
                        .model
                        .writes
                        .iter()
                        .filter(|(_, (n, _, _, _))| *n == note)
                        .max_by(|a, b| a.1.3.cmp(&b.1.3))
                        .map(|(id, _)| id.clone());
                    if let Some(op) = body_op {
                        self.model.r4_bursts += 1;
                        self.model.r4_ops.push(op);
                    }
                    return;
                }
                // the notes THIS device holds (a patch on a note it
                // does not hold is a usage error that rolls back — the
                // writer must have seen the note), the OLDEST few, so
                // devices that synced COLLIDE on them between
                // deliveries: the fleet needs real concurrency or it
                // hunts nothing (six copies in a thousand fleets,
                // before this)
                let own: Vec<Ulid> = cell
                    .debug_column(
                        "SELECT id FROM notes WHERE status != 'deleted'
                         ORDER BY created_at, id LIMIT 5",
                    )
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|id| Ulid::from_string(&id).ok())
                    .collect();
                let Some(id) = own.get(rng.below(own.len() as u64) as usize).copied() else {
                    return;
                };
                // the hand merge: when this device SEES an open copy,
                // half the patches take the copy's body and append a
                // line of its own — over a middle-line change that
                // CONTAINS the loser, the diff3 closes the copy
                if rng.below(2) == 0 {
                    let seen = open_copies_of(cell);
                    // v0.6.5 (E4): one write in three with a copy in view
                    // IGNORES it — a plain read-modify on the ORIGINAL
                    // (the user who never opens the side panel: Homun's
                    // most common hand). Under the old base rule this is
                    // the R4 closer; the judge must watch it
                    if !seen.is_empty() && rng.below(3) == 0 {
                        let (.., original) = seen[rng.below(seen.len() as u64) as usize];
                        let read = read_of_shown(cell, &original);
                        let body_visible = cell.get(&original).map(|n| n.body).unwrap_or_default();
                        let token = ["rosso", "blu", "verde", "giallo"][rng.below(4) as usize];
                        let rewritten = middle_replaced(&body_visible, dev, token);
                        let actor = actor_of(dev, rng);
                        if cell
                            .patch_note(
                                &original,
                                &NotePatch {
                                    body: Some(rewritten.clone()),
                                    ..Default::default()
                                },
                                &actor,
                            )
                            .is_ok()
                        {
                            self.the_body_write_landed(dev, &original, &rewritten, "a patch");
                            // v0.6.23: and the stricter case, when it is one
                            self.the_agent_over_the_human_head_is_the_note(
                                dev,
                                &original,
                                &rewritten,
                                &actor,
                                read[0].1.as_deref(),
                                "a patch over the copy it ignores",
                            );
                        }
                        self.model.record(dev, cell, &original, read);
                        return;
                    }
                    if let Some((copy, _)) = seen.get(rng.below(seen.len() as u64) as usize)
                        && let Ok(detail) = cell.conflict(copy)
                        && let Some(copy_body) = detail.copy_body.clone()
                        && let Some(original) =
                            seen.iter().find(|(c, _)| c == copy).map(|(_, o)| *o)
                    {
                        // v0.6.5 (E4): the merge author had TWO texts in
                        // front of them — the copy they opened (whose
                        // lines they merge in) and the note on their
                        // screen. The model records the get on the note
                        // being PATCHED (the task's own parenthetical):
                        // that is what the base leans on, and what the
                        // judge calls seen
                        // the author of a merge reads TWO texts: the note
                        // on their screen AND the copy they are merging
                        let note_read = read_of_shown(cell, &original);
                        let copy_read = {
                            let hash = cell
                                .debug_column(&format!(
                                    "SELECT o.content_hash FROM ops o
                                     JOIN conflict_copies cc ON cc.loser_op = o.op_id
                                     WHERE cc.copy_id = '{copy}'"
                                ))
                                .unwrap_or_default()
                                .into_iter()
                                .next();
                            vec![(copy_body.clone(), hash)]
                        };
                        let merged = format!("{}\nfuso da {dev}", copy_body);
                        let actor = actor_of(dev, rng);
                        if cell
                            .patch_note(
                                &original,
                                &NotePatch {
                                    body: Some(merged.clone()),
                                    ..Default::default()
                                },
                                &actor,
                            )
                            .is_ok()
                        {
                            self.the_body_write_landed(dev, &original, &merged, "the hand merge");
                            // v0.6.23: the note on the screen is the word the
                            // merge leans on — the copy is the other text
                            self.the_agent_over_the_human_head_is_the_note(
                                dev,
                                &original,
                                &merged,
                                &actor,
                                note_read[0].1.as_deref(),
                                "the hand merge",
                            );
                        }
                        let mut reads = note_read;
                        reads.extend(copy_read);
                        self.model.record(dev, cell, &original, reads);
                        return;
                    }
                }
                // a header-only patch in one write of four: the title
                // moves, the body never does
                if rng.below(4) == 0 {
                    let _ = cell.patch_note(
                        &id,
                        &NotePatch {
                            title: Some(Some(format!("il titolo di {dev} su {id}"))),
                            ..Default::default()
                        },
                        &actor_of(dev, rng),
                    );
                    return;
                }
                // v0.6.5 (E4): the body write READS FIRST — half the
                // writes change a middle line of the body THIS device
                // shows (what Homun's agents do: they edit what they
                // see), half rewrite the fixed shape (the imports)
                let actor = actor_of(dev, rng);
                let token = ["rosso", "blu", "verde", "giallo"][rng.below(4) as usize];
                let (body, read) = if rng.below(2) == 0 {
                    let seen = cell.get(&id).map(|n| n.body).unwrap_or_default();
                    let rewritten = middle_replaced(&seen, dev, token);
                    let read_hash = shown_body_hash_of(cell, &id, &seen);
                    // R1: an agent leaning on a body a HUMAN hand wrote
                    if classify(&actor) == ActorClass::Agent
                        && read_hash
                            .as_ref()
                            .and_then(|h| actor_of_hash(cell, h))
                            .is_some_and(|a| classify(&a) == ActorClass::Human)
                    {
                        self.model.r1_agent_on_human += 1;
                    }
                    (rewritten, (seen, read_hash))
                } else {
                    // the import-shaped rewrite: the writer may not have
                    // READ the body, but it WAS on their screen — the
                    // device shows the note (E1's own premise) — and the
                    // model records what a `get` would have answered
                    let on_screen = cell.get(&id).map(|n| n.body).unwrap_or_default();
                    let on_screen_hash = shown_body_hash_of(cell, &id, &on_screen);
                    let fixed = format!("prima riga\ncorpo di {dev} su {id}: {token}\nterza riga");
                    (fixed, (on_screen, on_screen_hash))
                };
                if cell
                    .patch_note(
                        &id,
                        &NotePatch {
                            body: Some(body.clone()),
                            ..Default::default()
                        },
                        &actor,
                    )
                    .is_ok()
                {
                    self.the_body_write_landed(dev, &id, &body, "a patch of the body");
                    // v0.6.23: and the stricter case, when it is one — the
                    // shape the counter above counts (R1)
                    self.the_agent_over_the_human_head_is_the_note(
                        dev,
                        &id,
                        &body,
                        &actor,
                        read.1.as_deref(),
                        "a patch of the body",
                    );
                }
                let _written_id = self.model.record(dev, cell, &id, vec![read]);
            }
            Write::CloseCopy => {
                let seen = open_copies_of(cell);
                if seen.is_empty() {
                    // no copy in THIS device's view: the dice were spent,
                    // write a patch instead (the case fires where copies
                    // ARE visible, or the fleet never exercises it)
                    self.write(dev, &Write::Patch, rng);
                    return;
                }
                let (copy, _) = seen[rng.below(seen.len() as u64) as usize];
                let _ = cell.delete_note(&copy, &actor_of(dev, rng));
            }
            Write::Delete => {
                if let Some(id) = pick(&self.notes, rng) {
                    let _ = cell.delete_note(&id, &actor_of(dev, rng));
                }
            }
            Write::Supersede => {
                if let Some(old) = pick(&self.notes, rng) {
                    let i = self.notes.len() as u32 + 1;
                    let mut n = base_note(90 + i, &format!("la verità nuova di {dev}"));
                    n.valid_from = Some(engramma_core::format::Validity(now().get().date(), None));
                    let _ = cell.supersede(&old, &n, None, &actor_of(dev, rng));
                    self.notes.push(n.id);
                    self.model
                        .record(dev, cell, &n.id, vec![(String::new(), None)]);
                }
            }
            Write::Link => {
                if let Some(a) = pick(&self.notes, rng)
                    && let Some(b) = pick(&self.notes, rng)
                {
                    let edge = engramma_core::cell::EdgeInput {
                        src: format!("note:{a}"),
                        rel: "vicino".into(),
                        dst: format!("note:{b}"),
                        note_id: Some(a),
                        valid_from: None,
                        valid_to: None,
                        confidence: engramma_core::Confidence::Stated,
                    };
                    if let Ok(id) = cell.link(&edge, &actor_of(dev, rng)) {
                        self.edges.push(id);
                    }
                }
            }
            Write::Unlink => {
                if !self.edges.is_empty() {
                    let idx = rng.below(self.edges.len() as u64) as usize;
                    let id = self.edges[idx].clone();
                    let _ = cell.unlink(&id, &actor_of(dev, rng));
                }
            }
            Write::Propose => {
                // the number of the proposed note: the fleet's count of
                // notes in the classic stream (one proposal, in the tail),
                // the count of proposals where they are many (tappa 4)
                let k = if self.many_proposals {
                    9000 + self.proposals.len() as u32 + 1
                } else {
                    90 + self.notes.len() as u32 + 1
                };
                let out = cell.propose(
                    &engramma_core::cell::proposals::ProposalInput {
                        note: base_note(k, &format!("la proposta di {dev}")),
                        mode: engramma_core::cell::proposals::ProposalMode::New,
                        client: Some("test".into()),
                        reason: Some("perché".into()),
                    },
                    &format!("device-{dev}"),
                    &engramma_core::cell::proposals::ProposeContext::default(),
                );
                if let Ok(out) = out
                    && let Some(id) = out.id
                {
                    self.proposals.push(id);
                    self.model
                        .record(dev, cell, &id, vec![(String::new(), None)]);
                }
            }
            Write::Decide => {
                if let Some(id) = pick(&self.proposals, rng)
                    && let Ok(op) = cell.decide(&id, &an_accept(), &format!("device-{dev}"))
                {
                    self.decisions.push(op);
                }
            }
            Write::Reject => {
                if let Some(id) = pick(&self.proposals, rng)
                    && let Ok(op) = cell.decide(&id, &a_reject(), &format!("user@{dev}"))
                {
                    self.decisions.push(op);
                }
            }
            Write::Revert => {
                if let Some(op) = pick(&self.decisions, rng) {
                    let _ = cell.revert_decision(&op, "ripensato", &format!("user@{dev}"));
                }
            }
            Write::SetStatus | Write::Confirm => {
                let mut pool = self.notes.clone();
                pool.extend(self.proposals.iter().copied());
                if let Some(id) = pick(&pool, rng) {
                    if matches!(w, Write::SetStatus) {
                        let status = if rng.below(2) == 0 {
                            engramma_core::format::Status::Quarantined
                        } else {
                            engramma_core::format::Status::Active
                        };
                        let _ = cell.set_status(&id, status, &actor_of(dev, rng));
                    } else {
                        let _ = cell.confirm(&id, &actor_of(dev, rng));
                    }
                }
            }
            Write::PatchLapide => {
                // a hand over a lapide the device holds: the body of a
                // deleted note, patched. v0.6.22 (tappa 5): EVERY deleted
                // note is in the pool — the judge of the local write has
                // no exception. Two shapes meet it. An ordinary lapide
                // (the note's own `delete_note`): the hand that holds it
                // reopens the note, and the judge asks its due. A REFUSED
                // proposal (its lapide is the refusal; the revert reopens
                // it): there the write is refused at creation, by name —
                // never Ok without landing. `write_body` holds the two to
                // exactly that: a deleted note answers one of them, and
                // nothing else.
                let lapidi: Vec<Ulid> = cell
                    .debug_column(
                        "SELECT id FROM notes WHERE status = 'deleted'
                         ORDER BY id LIMIT 5",
                    )
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|id| Ulid::from_string(&id).ok())
                    .collect();
                if let Some(id) = pick(&lapidi, rng) {
                    self.write_body(
                        dev,
                        &id,
                        &format!("il corpo riscritto su una lapide da {dev}"),
                        &actor_of(dev, rng),
                        "a body write over a lapide the device holds",
                    );
                }
            }
            Write::Purge => {
                if let Some(id) = pick(&self.notes, rng) {
                    let _ = cell.purge(&id, "oblio", &actor_of(dev, rng));
                }
            }
        }
    }

    /// Deliver from `from` to `to`: every operation the sender holds and the
    /// receiver does not. `fraction` < 1 models a partition (a partial
    /// delivery); a second pass completes it later.
    fn deliver(&self, from: usize, to: usize, fraction: u64, rng: &mut Rng) {
        let sender_ops = self.cells[from].ops().unwrap(/* test-only */);
        let held: std::collections::HashSet<String> = self.cells[to]
            .debug_column("SELECT op_id FROM ops")
            .unwrap(/* test-only */)
            .into_iter()
            .collect();
        let missing: Vec<Op> = sender_ops
            .into_iter()
            .filter(|op| !held.contains(&op.op_id.to_string()))
            .collect();
        // fraction 4+ delivers everything; 0..3 delivers roughly a quarter
        // each — a partition that a later pass completes
        let take = if fraction >= 4 {
            missing.len()
        } else {
            (missing.len() * fraction as usize / 4).min(missing.len())
        };
        // deliver a random subset of size `take`
        let mut idx: Vec<usize> = (0..missing.len()).collect();
        // deterministic shuffle
        for i in (1..idx.len()).rev() {
            let j = rng.below((i + 1) as u64) as usize;
            idx.swap(i, j);
        }
        for &i in idx.iter().take(take) {
            // an ingest of an op already held is a DUPLICATE: harmless
            self.arrive(to, &missing[i]);
        }
    }

    /// v0.6.22: one delivery, never a `let _`. An operation the engine
    /// REFUSES on arrival is counted and recorded: the rounds used to drop
    /// the refusal in silence, and the settle — where the panic was — met
    /// it again only if the context had not changed meanwhile. An
    /// operation valid where it was written lands everywhere, whatever
    /// the device it reaches holds: a refusal is a fleet that does not
    /// converge, and the properties with the decisions read this count.
    fn arrive(&self, to: usize, op: &Op) -> bool {
        match self.cells[to].ingest_op(op) {
            Ok(fresh) => fresh,
            Err(e) => {
                self.refused.set(self.refused.get() + 1);
                self.refusals.borrow_mut().push(Refusal {
                    device: to,
                    kind: op.kind.as_str(),
                    op_id: op.op_id,
                    word: e.to_string(),
                });
                false
            }
        }
    }

    /// v0.6.22: the refusals as a red prints them — one line per refused
    /// operation and device, with how many deliveries met it (a partial
    /// delivery meets the same refusal again at every round).
    fn refusals_report(&self) -> String {
        let mut lines: BTreeMap<(Ulid, String, usize), (String, usize)> = BTreeMap::new();
        for r in self.refusals.borrow().iter() {
            let line = lines
                .entry((r.op_id, r.word.clone(), r.device))
                .or_insert_with(|| (r.kind.to_string(), 0));
            line.1 += 1;
        }
        lines
            .into_iter()
            .map(|((op_id, word, device), (kind, n))| {
                let times = if n == 1 {
                    String::new()
                } else {
                    format!(" ({n} deliveries)")
                };
                format!("device {device} refused `{kind}` {op_id}{times}: {word}")
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
    /// v0.6.22 (tappa 4): THE JUDGE OF THE LOCAL WRITE. A write the
    /// device itself made, that answered Ok, must be visible on that
    /// device the moment after: the body a `put` or a `patch` wrote is
    /// the body of the note — or of an OPEN copy of it, when the
    /// derivation moves a losing text there — never nowhere. The engine
    /// derives `verify` from its own rules: a wrong rule that holds a
    /// write leaves one state on every device and a green audit, and
    /// only this judge — which asks what the writer wrote, not what the
    /// engine derived — sees it.
    fn the_body_write_landed(&self, dev: usize, id: &Ulid, written: &str, what: &str) {
        let cell = &self.cells[dev];
        let shown = cell.get(id).map(|n| n.body).unwrap_or_default();
        if shown == written {
            return;
        }
        let in_an_open_copy = cell
            .conflicts()
            .map(|open| {
                open.iter().any(|c| {
                    c.original_id == *id && cell.get(&c.copy_id).is_ok_and(|n| n.body == written)
                })
            })
            .unwrap_or(false);
        if in_an_open_copy {
            return;
        }
        self.vanished.borrow_mut().push(format!(
            "device {dev}, {what} on {id}: the body written is nowhere on the device — \
             the note shows «{shown}»"
        ));
    }

    /// v0.6.23 (tappa 1): THE AGENT OVER THE HUMAN HEAD — the case the judge
    /// above carries from this phase. That judge accepts a write whose text
    /// lands in an OPEN copy; from here that is not enough when the writer
    /// is an AGENT and the text it had in front of them — the body the note
    /// showed, the word the derivation lends as `base` (`over`: the op
    /// whose text it was) — is a HUMAN hand's. Such a write is the body of
    /// the NOTE the moment after, never a copy's: it leans on the strongest
    /// word of its line, and nothing concurrent is stronger than what that
    /// word had already beaten. On the engine of the v0.6.22 the conflict
    /// is computed again over the head's own class alone: the agent's write
    /// loses the weight of the human word it leans on, and the note goes
    /// back to a hand that word had beaten (the defect `13103449842763331214`
    /// declares, `open-defects.txt`; by hand in
    /// `the_declared_defect_of_v0622_an_agent_write_over_the_human_line`).
    /// A write that landed in a copy is recorded here; one that landed
    /// nowhere is recorded by both judges.
    fn the_agent_over_the_human_head_is_the_note(
        &self,
        dev: usize,
        id: &Ulid,
        written: &str,
        actor: &str,
        over: Option<&str>,
        what: &str,
    ) {
        if classify(actor) != ActorClass::Agent {
            return;
        }
        // nothing shown to lean on (a note just born, a lapide): not the case
        let Some(over) = over else {
            return;
        };
        let cell = &self.cells[dev];
        let Some(human) = actor_of_hash(cell, over) else {
            return;
        };
        if classify(&human) != ActorClass::Human {
            return;
        }
        let shown = cell.get(id).map(|n| n.body).unwrap_or_default();
        if shown == written {
            return;
        }
        self.vanished.borrow_mut().push(format!(
            "device {dev}, {what} on {id} by {actor}: an agent's write over the human head \
             (the body by {human}) is not the note — the note shows «{shown}»"
        ));
    }

    /// A local body write through the public API, judged as it answers.
    /// v0.6.22 (tappa 5): over a lapide the device holds, a body write
    /// answers one of two things — Ok, and the judge asks that it landed;
    /// or the refusal BY NAME of a refused proposal. Anything else falls
    /// here: an Ok that lands nowhere (the mute defect) is the judge's,
    /// and another error over a deleted note is nobody's.
    fn write_body(&self, dev: usize, id: &Ulid, body: &str, actor: &str, what: &str) {
        let cell = &self.cells[dev];
        let written = cell.patch_note(
            id,
            &NotePatch {
                body: Some(body.to_string()),
                ..Default::default()
            },
            actor,
        );
        match written {
            Ok(()) => self.the_body_write_landed(dev, id, body, what),
            Err(engramma_core::CellError::ProposalRejected { .. }) => {}
            Err(e) => panic!(
                "{what} on {id} (device {dev}): a deleted note answers Ok or the \
                 refusal of a refused proposal, not {e:?}"
            ),
        }
    }

    /// What the judge of the local write recorded, one line each.
    fn vanished_report(&self) -> String {
        self.vanished.borrow().join("\n")
    }

    /// v0.6.21 (tappa 4): a sync that STOPS midway — a prefix of the
    /// operations the receiver lacks, in the sender's order (the session
    /// interrupted: what came first lands, the rest waits).
    fn deliver_prefix(&self, from: usize, to: usize, rng: &mut Rng) {
        let sender_ops = self.cells[from].ops().unwrap(/* test-only */);
        let held: std::collections::HashSet<String> = self.cells[to]
            .debug_column("SELECT op_id FROM ops")
            .unwrap(/* test-only */)
            .into_iter()
            .collect();
        let missing: Vec<Op> = sender_ops
            .into_iter()
            .filter(|op| !held.contains(&op.op_id.to_string()))
            .collect();
        // at least one, never all: a prefix that ended before the end
        let take = (rng.below(missing.len() as u64) as usize).saturating_add(1);
        for op in missing.iter().take(take) {
            self.arrive(to, op);
        }
    }

    /// v0.6.21 (tappa 4): a DECISION on a device — for the property of the
    /// fast path, whose stories had the proposals and their decisions only
    /// in the tail, after every delivery. Nine stories: a proposal; an
    /// accept; a reject; the revert of a decision; a status; a confirm; a
    /// hand patching the body of a lapide it holds; the hunt's seed as a
    /// chain (a proposal, rejected, the reject reverted, accepted, and a
    /// body patch over it); and the hunt's shape whole — a proposal
    /// rejected here, delivered whole to another device, the revert and
    /// the accept written here afterwards, and there a hand patching the
    /// rejected note before they land.
    ///
    /// v0.6.22 (tappa 2): a tenth — THE LAPIDE AGAINST A HAND THAT DID NOT
    /// SEE IT. One device deletes a note; another, which still holds it
    /// alive, retouches its header or its status; nothing travels yet.
    /// On the engine of the v0.6.21 the second write brought the note
    /// back on every copy (the lapide rule covered the body alone); the
    /// judge `judge_the_lapide` reads the end of the story.
    fn decision_round(&mut self, dev: usize, rng: &mut Rng, partial_to: &mut Option<usize>) {
        match rng.below(10) {
            0 => self.write(dev, &Write::Propose, rng),
            1 => self.write(dev, &Write::Decide, rng),
            2 => self.write(dev, &Write::Reject, rng),
            3 => self.write(dev, &Write::Revert, rng),
            4 => self.write(dev, &Write::SetStatus, rng),
            5 => self.write(dev, &Write::Confirm, rng),
            6 => self.write(dev, &Write::PatchLapide, rng),
            7 => {
                let before = self.proposals.len();
                self.write(dev, &Write::Propose, rng);
                if self.proposals.len() == before {
                    return;
                }
                let id = *self.proposals.last().expect(/* t */ "pushed");
                let human = format!("user@{dev}");
                let cell = &self.cells[dev];
                if let Ok(reject) = cell.decide(&id, &a_reject(), &human) {
                    self.decisions.push(reject);
                    let _ = cell.revert_decision(&reject, "ripensato", &human);
                }
                let _ = cell.decide(&id, &an_accept(), &human);
                let _ = cell.patch_note(
                    &id,
                    &NotePatch {
                        body: Some(format!("il corpo corretto da {dev}")),
                        ..Default::default()
                    },
                    &human,
                );
            }
            8 => {
                let before = self.proposals.len();
                self.write(dev, &Write::Propose, rng);
                if self.proposals.len() == before {
                    return;
                }
                let id = *self.proposals.last().expect(/* t */ "pushed");
                let human = format!("user@{dev}");
                let rejected = self.cells[dev].decide(&id, &a_reject(), &human).ok();
                if let Some(reject) = rejected {
                    self.decisions.push(reject);
                }
                let n = self.cells.len();
                if n < 2 {
                    return;
                }
                let to = (dev + 1 + rng.below((n - 1) as u64) as usize) % n;
                // everything the writer holds lands there — the proposal
                // and the reject included
                self.deliver(dev, to, 4, rng);
                // the story goes on where it was written, and nothing of
                // it travels
                let cell = &self.cells[dev];
                if let Some(reject) = rejected {
                    let _ = cell.revert_decision(&reject, "ripensato", &human);
                }
                let _ = cell.decide(&id, &an_accept(), &human);
                // and there a hand patches the rejected note
                let landed = self.cells[to]
                    .debug_column(&format!("SELECT status FROM notes WHERE id = '{id}'"))
                    .unwrap_or_default()
                    == vec!["deleted".to_string()];
                if landed {
                    let _ = self.cells[to].patch_note(
                        &id,
                        &NotePatch {
                            body: Some(format!(
                                "il corpo corretto da {to}, che ha visto solo il rifiuto"
                            )),
                            ..Default::default()
                        },
                        &format!("prop:user-{to}"),
                    );
                    *partial_to = Some(to);
                }
            }
            // v0.6.22 (tappa 2): THE LAPIDE AGAINST A HAND THAT DID NOT SEE
            // IT — one device deletes a note, another (which still holds it
            // alive) retouches its header or asks a status for it, and
            // nothing travels: the two words meet at the next sync
            9 => {
                let n = self.cells.len();
                if n < 2 {
                    return;
                }
                let alive_on = |c: &Cell| -> Vec<Ulid> {
                    c.debug_column("SELECT id FROM notes WHERE status != 'deleted' ORDER BY id")
                        .unwrap_or_default()
                        .into_iter()
                        .filter_map(|id| Ulid::from_string(&id).ok())
                        .collect()
                };
                let alive = alive_on(&self.cells[dev]);
                if alive.is_empty() {
                    return;
                }
                let id = alive[rng.below(alive.len() as u64) as usize];
                // the fleet's writes ignore their errors (see `write`)
                if self.cells[dev]
                    .delete_note(&id, &actor_of(dev, rng))
                    .is_err()
                {
                    return;
                }
                let hand = (dev + 1 + rng.below((n - 1) as u64) as usize) % n;
                if !alive_on(&self.cells[hand]).contains(&id) {
                    return;
                }
                if rng.below(2) == 0 {
                    let _ = self.cells[hand].patch_note(
                        &id,
                        &NotePatch {
                            title: Some(Some(format!("the title from {hand}"))),
                            ..Default::default()
                        },
                        &actor_of(hand, rng),
                    );
                } else {
                    let status = if rng.below(2) == 0 {
                        engramma_core::format::Status::Quarantined
                    } else {
                        engramma_core::format::Status::Active
                    };
                    let _ = self.cells[hand].set_status(&id, status, &actor_of(hand, rng));
                }
            }
            // `below(10)` answers 0..=9: nothing else exists
            _ => {}
        }
    }

    /// Full sync: the union of everyone's operations, pushed to everyone,
    /// until nothing new flows.
    fn settle(&self) {
        loop {
            let mut union: std::collections::BTreeMap<String, Op> =
                std::collections::BTreeMap::new();
            for cell in &self.cells {
                for op in cell.ops().unwrap(/* test-only */) {
                    union.insert(op.op_id.to_string(), op);
                }
            }
            let mut moved = false;
            for cell in &self.cells {
                let held: std::collections::HashSet<String> = cell
                    .debug_column("SELECT op_id FROM ops")
                    .unwrap(/* test-only */)
                    .into_iter()
                    .collect();
                for op in union.values() {
                    if held.contains(&op.op_id.to_string()) {
                        continue;
                    }
                    match cell.ingest_op(op) {
                        Ok(true) => moved = true,
                        Ok(false) => {}
                        // v0.6.22: the panic is back, for EVERY fleet. The
                        // counter of the v0.6.21 (tappa 4) tolerated, in the
                        // fleets with the decisions, what the engine refused
                        // at the settle — and the tolerance hid a fleet whose
                        // devices held different logs
                        Err(e) => panic!("the fleet's sync refuses an operation: {e}"),
                    }
                }
            }
            if !moved {
                return;
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]
    #[test]
    fn the_fleet_converges(seed in any::<u64>()) {
        the_fleet_converges_body(seed)?;
    }
}

// ---------------------------------------------------------------------------
// v0.6.1 (P0): the fleet is DETERMINISTIC from its seed — the clock base is
// a constant, op ids and salts come from an injected mint keyed on the seed,
// so a saved case writes byte for byte the same op set on every rerun. (The
// v0.6 test froze the wall clock AT RUN TIME and minted random ULIDs: a
// failing seed reran a DIFFERENT case, and that is how a convergence defect
// passed for green.)
// ---------------------------------------------------------------------------

/// The fleet's frozen clock base (2027-01-15T00:00:00Z): near enough to now
/// to be honest, constant so a saved case reproduces. Every clock in the
/// fleet derives from it, so no real wall time enters any operation.
const FLEET_BASE_MS: u64 = 1_800_000_000_000;

/// One device's deterministic mint stream: op ids and payload salts, keyed
/// on the seed and the device, so the same inputs mint the same operations
/// in the same order, forever.
struct SeedMint {
    seed: u64,
    dev: usize,
    n: u64,
}

impl SeedMint {
    fn next(&mut self) -> (Ulid, [u8; 16]) {
        self.n += 1;
        let h =
            blake3::hash(format!("fleet/{}/mint/{}/{}", self.seed, self.dev, self.n).as_bytes());
        let b = h.as_bytes();
        let mut randomness: u128 = 0;
        for x in &b[..10] {
            randomness = (randomness << 8) | u128::from(*x);
        }
        let op_id = Ulid::from_parts(FLEET_BASE_MS, randomness);
        let mut salt = [0_u8; 16];
        salt.copy_from_slice(&b[10..26]);
        (op_id, salt)
    }
}

/// Run one whole fleet from `(seed, devices, rounds)`: the deterministic
/// twin of the old inline body. A rerun with the same inputs writes the
/// same op set byte for byte (clock base, mints and picks all keyed on the
/// seed).
fn fleet_run(seed: u64, devices: u32, rounds: u32) -> Fleet {
    let mut runner = FleetRunner::new(seed, devices);
    runner.rounds(rounds);
    runner.finish();
    runner.fleet
}

/// v0.6.4: the fleet, one ROUND at a time — the monotonicity property
/// needs to look at the state between rounds. The rng stream is exactly
/// `fleet_run`'s: `new`, `rounds`, `finish` in order.
struct FleetRunner {
    fleet: Fleet,
    rng: Rng,
    n: usize,
    round: u64,
    /// v0.6.21 (tappa 4): the decisions in the rounds — the property of
    /// the fast path alone turns them on; every other property keeps the
    /// stream it always had
    decisions: bool,
    /// the device that received PART of a story in the last round
    partial_to: Option<usize>,
}

impl FleetRunner {
    fn new(seed: u64, devices: u32) -> Self {
        let rng = Rng(seed | 1);
        let n = devices as usize;
        // device 0 is born bare and takes the shared init, minted here — the
        // init's op id, salt and cell id come from the seed stream like every
        // other mint (a Cell::create would mint from the process CSPRNG and
        // break the reproduction)
        let dir0 = common::test_dir();
        let a = Cell::open_bare(&dir0.path().join("fleet0.sqlite")).unwrap(/* test-only */);
        let mut mint0 = SeedMint { seed, dev: 0, n: 0 };
        let (cell_id, _) = mint0.next();
        let (op_id, salt) = mint0.next();
        let node0 = "d0000000000x".to_string();
        a.inject_clock(engramma_core::hlc::HlcClock::new(
            node0.clone(),
            move || FLEET_BASE_MS,
        ))
        .unwrap(/* test-only */);
        let init = engramma_core::cell::ops::make_op(engramma_core::cell::ops::OpParts {
            op_id,
            hlc: engramma_core::hlc::Hlc {
                physical_ms: FLEET_BASE_MS,
                counter: 0,
                node: node0,
            },
            actor: "device-0".into(),
            kind: engramma_core::cell::ops::OpKind::Init,
            note_id: None,
            base: None,
            body: serde_json::json!({ "cell_id": cell_id.to_string(), "name": "conv" }),
            salt: salt.to_vec(),
            device: None,
            sig: None,
        })
        .unwrap(/* test-only */);
        a.ingest_op(&init).unwrap(/* test-only */);
        let mut cells = vec![a];
        let mut dirs = vec![dir0];
        for d in 1..n {
            let dir = common::test_dir();
            let cell = Cell::open_bare(&dir.path().join(format!("fleet{d}.sqlite")))
                .unwrap(/* test-only */);
            dirs.push(dir);
            cells.push(cell);
        }
        // deterministic time and deterministic mints, one of each per device
        use std::sync::Arc;
        use std::sync::Mutex;
        use std::sync::atomic::{AtomicU64, Ordering};
        for (d, cell) in cells.iter().enumerate() {
            let tick = Arc::new(AtomicU64::new(0));
            let now = Arc::clone(&tick);
            let node = format!("d{d:011}x");
            cell.inject_clock(engramma_core::hlc::HlcClock::new(node, move || {
                FLEET_BASE_MS + now.fetch_add(1, Ordering::SeqCst) * 7 + d as u64 * 3
            }))
            .unwrap(/* test-only */);
            // v0.6.22 (tappa 5): device 0's stream starts AFTER the two
            // mints its init took above (the cell id, the init's op id —
            // the same stream). It used to start at zero: the SECOND local
            // operation of device 0 was minted with the init's own op id,
            // the insert failed (`UNIQUE constraint failed: ops.op_id`),
            // and the arms that read an `Err` as «nothing happened»
            // dropped it. No story of the fleet ever held device 0's second
            // write — the judge of the local write found it, asking what
            // a deleted note answers.
            let mint = Arc::new(Mutex::new(SeedMint {
                seed,
                dev: d,
                n: if d == 0 { 2 } else { 0 },
            }));
            cell.inject_minter(Arc::new(move || {
                let (id, salt) = mint.lock().map_err(|_| {
                    engramma_core::CellError::Db("fleet mint poisoned".into())
                })?.next();
                Ok((id, salt))
            }))
            .unwrap(/* test-only */);
        }
        let fleet = Fleet {
            cells,
            notes: Vec::new(),
            edges: Vec::new(),
            proposals: Vec::new(),
            decisions: Vec::new(),
            many_proposals: false,
            refused: std::cell::Cell::new(0),
            refusals: std::cell::RefCell::new(Vec::new()),
            vanished: std::cell::RefCell::new(Vec::new()),
            model: FleetModel::default(),
            _dirs: dirs,
        };
        fleet
            .cells[0]
            .set_policy(serde_json::json!({ "write": "propose" }), "device-0")
            .unwrap(/* test-only */);
        Self {
            fleet,
            rng,
            n,
            round: 0,
            decisions: false,
            partial_to: None,
        }
    }

    /// v0.6.21 (tappa 4): the fleet with the DECISIONS in its rounds. Every
    /// device takes proposals from the start (the policy of device 0
    /// travels only with the first sync).
    fn with_decisions(seed: u64, devices: u32) -> Self {
        let mut runner = Self::new(seed, devices);
        runner.decisions = true;
        runner.fleet.many_proposals = true;
        for (d, cell) in runner.fleet.cells.iter().enumerate().skip(1) {
            let _ = cell.set_policy(serde_json::json!({ "write": "propose" }), &format!("u{d}"));
        }
        runner
    }

    /// One round. v0.6.4: the schedule is PHASED — four write rounds
    /// with no delivery in between (the devices drift apart, concurrent
    /// branches GROW from stale heads), then one full sync round where
    /// every pair delivers everything. The pairwise sprinkling of the
    /// old fleet converged every branch before a conflict could ever be
    /// SEEN: the copies appeared only at the final settle, and the
    /// windows the conflict cases need (a merge, a close) never opened.
    fn one_round(&mut self) {
        let n = self.n;
        self.round += 1;
        self.partial_to = None;
        if self.round.is_multiple_of(5) {
            // the sync round: everything flows, nothing stays unsynced
            self.fleet.model.unsynced.clear();
            for from in 0..n {
                for to in 0..n {
                    if from != to {
                        self.fleet.deliver(from, to, 4, &mut self.rng);
                    }
                }
            }
            return;
        }
        // v0.6.21 (tappa 4): with the decisions on, one round in four is one
        if self.decisions && self.rng.below(4) == 0 {
            let dev = self.rng.below(n as u64) as usize;
            self.fleet
                .decision_round(dev, &mut self.rng, &mut self.partial_to);
            return;
        }
        match self.rng.below(3) {
            0 | 1 => {
                // a device writes
                let dev = self.rng.below(n as u64) as usize;
                let w = match self.rng.below(10) {
                    0 | 1 => Write::Put,
                    2 | 3 => Write::Patch,
                    4 => Write::Delete,
                    5 => Write::Supersede,
                    6 => Write::Link,
                    7 | 8 => Write::Unlink,
                    // v0.6.4: two writes in ten close a copy. The close
                    // comes from a device that SEES one (the window is
                    // short — the fleet's own traffic closes copies fast,
                    // each closure a descendant witness at work); when
                    // nobody does, the round spends itself on a patch
                    _ => {
                        let seers: Vec<usize> = (0..n)
                            .filter(|d| !open_copies_of(&self.fleet.cells[*d]).is_empty())
                            .collect();
                        if seers.is_empty() {
                            self.fleet.write(dev, &Write::Patch, &mut self.rng);
                        } else {
                            let d = seers[self.rng.below(seers.len() as u64) as usize];
                            self.fleet.write(d, &Write::CloseCopy, &mut self.rng);
                        }
                        return;
                    }
                };
                self.fleet.write(dev, &w, &mut self.rng);
            }
            // the sync rounds carry the deliveries now; write rounds
            // also sometimes move ONE op across (a straggler)
            _ => {
                let from = self.rng.below(n as u64) as usize;
                let to = self.rng.below(n as u64) as usize;
                if from != to {
                    if self.decisions && self.rng.below(2) == 0 {
                        // the interrupted sync, too
                        self.fleet.deliver_prefix(from, to, &mut self.rng);
                    } else {
                        self.fleet.deliver(from, to, 0, &mut self.rng);
                    }
                    self.partial_to = Some(to);
                }
            }
        }
    }

    fn rounds(&mut self, rounds: u32) {
        for _ in 0..rounds {
            self.one_round();
        }
    }

    /// The tail `fleet_run` always ran: the queue, the decision, the
    /// purge, and two settles.
    fn finish(&mut self) {
        let n = self.n;
        let dev = self.rng.below(n as u64) as usize;
        self.fleet.write(dev, &Write::Propose, &mut self.rng);
        self.fleet.settle();
        let dev = self.rng.below(n as u64) as usize;
        self.fleet.write(dev, &Write::Decide, &mut self.rng);
        if self.rng.below(2) == 0 && !self.fleet.notes.is_empty() {
            let dev = self.rng.below(n as u64) as usize;
            self.fleet.write(dev, &Write::Purge, &mut self.rng);
        }
        self.fleet.settle();
    }
}

// ---------------------------------------------------------------------------
// v0.6.3 (C1): the conflict copy is a function of the SET — the reviewer's
// witnesses, the minimal sequence behind them, and the differential oracle
// (every copy equals its own reconstruction from the log).
// ---------------------------------------------------------------------------

/// The reviewer's witnesses (v0.6.3, C1), deterministic: two fleets the
/// convergence property found diverging — same op COUNT on both copies, but
/// one holds a conflict copy the other does not derive. They must converge,
/// and every copy must equal its own reconstruction from the log.
#[test]
fn the_witness_fleets_converge() {
    for &(seed, devices, rounds) in &[
        (7348206116156780080_u64, 2_u32, 19_u32),
        (7729712691107302376_u64, 2_u32, 25_u32),
    ] {
        let fleet = fleet_run(seed, devices, rounds);
        let digests: Vec<String> = fleet
            .cells
            .iter()
            .map(|c| c.replicated_digest().unwrap(/* t */))
            .collect();
        assert!(
            digests.iter().all(|d| *d == digests[0]),
            "seed {seed} did not converge: {digests:?}"
        );
        for cell in &fleet.cells {
            let (rebuilt, _) = cell.rematerialize_for_test().unwrap(/* t */);
            assert_eq!(
                cell.replicated_digest().unwrap(/* t */),
                rebuilt,
                "seed {seed}: a copy disagrees with its own reconstruction"
            );
        }
    }
}

/// The MINIMAL arrival sequence behind the witnesses (v0.6.3, C1), built by
/// hand so every clock and base is exact. Six body writes on one note, in
/// total order P < Z < H < E < T < W with Z and H concurrent (same base P):
///
/// - the writer's copy receives T BEFORE H: T parks (its base is not here),
///   and H's arrival replays {P, Z, H, E, T} — the winner is T (base H) and
///   E sits between H and T, so E becomes a conflict copy. Correct for THAT
///   set.
/// - then the writer writes W ITSELF (`patch_note`, base T: the newest op
///   in its log): in the final set the winner is W and its losers are
///   EMPTY — the copy of E must GO. The local write path never re-derived
///   the conflict set, and the copy stayed forever on the writing device
///   while every copy that received W as an arrival dropped it: the
///   divergence of the witnesses.
#[test]
fn a_local_write_rederives_the_conflict_set() {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, Mutex};

    const K: u64 = 1_800_500_000_000;
    let note = base_note(51, "il corpo iniziale");
    let id = note.id;

    // a cell with a hand-set wall clock and a deterministic mint
    let cell_with = |name: &str| -> (Kept, Arc<AtomicU64>) {
        let wall = Arc::new(AtomicU64::new(K));
        let dir = common::test_dir();
        let cell = Cell::open_bare(&dir.path().join(format!("{name}.sqlite"))).unwrap(/* t */);
        let w = Arc::clone(&wall);
        cell.inject_clock(engramma_core::hlc::HlcClock::new(
            format!("{name}000000000x"),
            move || w.load(Ordering::SeqCst),
        ))
        .unwrap(/* t */);
        let n = Arc::new(Mutex::new(0_u64));
        let tag = name.to_string();
        cell.inject_minter(Arc::new(move || {
            let mut g = n.lock().map_err(|_| engramma_core::CellError::Db("mint".into()))?;
            *g += 1;
            let h = blake3::hash(format!("min/{tag}/{}", *g).as_bytes());
            let b = h.as_bytes();
            let mut randomness: u128 = 0;
            for x in &b[..10] {
                randomness = (randomness << 8) | u128::from(*x);
            }
            let op_id = Ulid::from_parts(K, randomness);
            let mut salt = [0_u8; 16];
            salt.copy_from_slice(&b[10..26]);
            Ok((op_id, salt))
        }))
        .unwrap(/* t */);
        (Kept { cell, _dir: dir }, wall)
    };

    // one shared init, hand-minted (a Cell::create would mint from the
    // process CSPRNG)
    let init = {
        let h = blake3::hash(b"min/c1/init");
        let b = h.as_bytes();
        let mut randomness: u128 = 0;
        for x in &b[..10] {
            randomness = (randomness << 8) | u128::from(*x);
        }
        let cell_id = Ulid::from_parts(K, randomness);
        let mut salt = [0_u8; 16];
        salt.copy_from_slice(&b[10..26]);
        engramma_core::cell::ops::make_op(engramma_core::cell::ops::OpParts {
            op_id: cell_id,
            hlc: engramma_core::hlc::Hlc {
                physical_ms: K - 1,
                counter: 0,
                node: "b00000000000x".into(),
            },
            actor: "device-b".into(),
            kind: engramma_core::cell::ops::OpKind::Init,
            note_id: None,
            base: None,
            body: serde_json::json!({ "cell_id": cell_id.to_string(), "name": "conv" }),
            salt: salt.to_vec(),
            device: None,
            sig: None,
        })
        .unwrap(/* t */)
    };

    let (b, wb) = cell_with("b");
    let (a, wa) = cell_with("a");
    b.ingest_op(&init).unwrap(/* t */);
    a.ingest_op(&init).unwrap(/* t */);

    let copies_of = |cell: &Cell| -> usize {
        cell.debug_column(
            "SELECT CAST(COUNT(*) AS TEXT) FROM notes n JOIN note_tags t ON t.note_id = n.id
             WHERE t.tag = 'conflitto'",
        )
        .unwrap(/* t */)[0]
            .parse()
            .unwrap(/* t */)
    };

    // P: B creates the note; A receives it
    wb.store(K + 1, Ordering::SeqCst);
    b.put_note(&note, "device-b").unwrap(/* t */);
    let ops_b0: Vec<Op> = b.ops().unwrap(/* t */);
    let p = ops_b0
        .iter()
        .find(|o| o.kind.as_str() == "put_note")
        .unwrap(/* t */)
        .clone();
    a.ingest_op(&p).unwrap(/* t */);

    // Z (B, base P), then H (A, base P): concurrent
    wb.store(K + 2, Ordering::SeqCst);
    b.patch_note(
        &id,
        &NotePatch { body: Some("il corpo di B in Z".into()), ..Default::default() },
        "device-b",
    )
    .unwrap(/* t */);
    wa.store(K + 3, Ordering::SeqCst);
    a.patch_note(
        &id,
        &NotePatch { body: Some("il corpo di A in H".into()), ..Default::default() },
        "device-a",
    )
    .unwrap(/* t */);

    // E (B, base Z), then T (A, base H)
    wb.store(K + 4, Ordering::SeqCst);
    b.patch_note(
        &id,
        &NotePatch { body: Some("il corpo di B in E".into()), ..Default::default() },
        "device-b",
    )
    .unwrap(/* t */);
    wa.store(K + 5, Ordering::SeqCst);
    a.patch_note(
        &id,
        &NotePatch { body: Some("il corpo di A in T".into()), ..Default::default() },
        "device-a",
    )
    .unwrap(/* t */);

    // B receives T first (it parks: H is not here), then H — the replay of
    // {P, Z, H, E, T} makes E the loser of T
    let ops_a: Vec<Op> = a.ops().unwrap(/* t */);
    let patches_a: Vec<&Op> = ops_a
        .iter()
        .filter(|o| o.kind.as_str() == "patch_note")
        .collect();
    assert_eq!(patches_a.len(), 2, "A wrote H and T");
    let (h_op, t_op) = if patches_a[0].hlc < patches_a[1].hlc {
        (patches_a[0], patches_a[1])
    } else {
        (patches_a[1], patches_a[0])
    };
    b.ingest_op(t_op).unwrap(/* t */);
    b.ingest_op(h_op).unwrap(/* t */);
    assert_eq!(
        copies_of(&b),
        1,
        "H's arrival replayed {{P, Z, H, E, T}}: E is T's loser, the copy is due"
    );

    // W: B writes it ITSELF (base T, the newest op in its log). v0.6.4
    // (D1): W's tips are {W, E} — E is NOT W's ancestor (W descends T, T
    // descends H, H is concurrent with E) — the winner is W (same class,
    // newest), the loser E keeps its DURABLE copy: W does not contain
    // E's body (two different rewrites of the same line), and nothing
    // touched the copy's id. Under v0.6.3 this expectation was 0: the
    // copy closed because the winner moved — the ephemeral-copy defect
    // this phase fixes (the reviewer's witnesses, sequence 2).
    wb.store(K + 6, Ordering::SeqCst);
    b.patch_note(
        &id,
        &NotePatch { body: Some("il corpo di B in W".into()), ..Default::default() },
        "device-b",
    )
    .unwrap(/* t */);
    assert_eq!(
        copies_of(&b),
        1,
        "the local write re-derives the conflict set: E is still a loser, and its copy is durable"
    );

    // fresh copies of the whole set: in total order, and in B's arrival
    // order (W as an ARRIVAL this time) — all three must agree
    let mut union = std::collections::BTreeMap::new();
    for op in b.ops().unwrap(/* t */).iter().chain(a.ops().unwrap(/* t */).iter()) {
        union.insert(op.op_id.to_string(), op.clone());
    }
    let mut by_total: Vec<Op> = union.into_values().collect();
    by_total.sort_by(|p, q| p.hlc.cmp(&q.hlc).then(p.op_id.cmp(&q.op_id)));
    let (c, _) = cell_with("c");
    let mut arrival_order: Vec<Op> = vec![init.clone()];
    for op in b.ops().unwrap(/* t */) {
        if op.op_id != init.op_id {
            arrival_order.push(op);
        }
    }
    let (d, _) = cell_with("d");
    for op in &by_total {
        c.ingest_op(op).unwrap(/* t */);
    }
    // D receives them in B's own arrival order — W as an ARRIVAL, the path
    // that always re-derived
    for op in &arrival_order {
        d.ingest_op(op).unwrap(/* t */);
    }
    let (db, dc, dd) = (
        b.replicated_digest().unwrap(/* t */),
        c.replicated_digest().unwrap(/* t */),
        d.replicated_digest().unwrap(/* t */),
    );
    assert_eq!(db, dc, "the writer's copy equals the total-order reference");
    assert_eq!(
        dc, dd,
        "the arrival-order copy equals the total-order reference"
    );
    assert_eq!(copies_of(&c), 1, "the final set keeps E's durable copy");
    let (rebuilt, _) = b.rematerialize_for_test().unwrap(/* t */);
    assert_eq!(
        db, rebuilt,
        "the writer's copy equals its own reconstruction"
    );
}

// v0.6.3 (C1): the differential oracle — for every fleet, every copy's
// incremental state equals the state rebuilt from the LOG ALONE (one
// materialization per object, the from-set reconstruction). The digest
// first; on divergence the property shows the live dump against the
// rebuilt one.
proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]
    #[test]
    fn every_copy_equals_its_reconstruction(seed in any::<u64>()) {
        every_copy_equals_its_reconstruction_body(seed)?;
    }
}

/// The determinism the v0.6 test only claimed (v0.6.1, P0): the same
/// `(seed, devices, rounds)` writes, byte for byte, the same set of
/// operations — the serialized log of two independent runs is equal. A seed
/// saved by a failing run reproduces exactly the case that failed.
#[test]
fn a_saved_seed_reproduces_the_same_op_set_byte_for_byte() {
    for &(seed, devices, rounds) in &[
        (15951218505961005304_u64, 3_u32, 21_u32),
        (42, 2, 12),
        (0xBEED, 4, 28),
    ] {
        let dump = |_tag: &str| -> String {
            let fleet = fleet_run(seed, devices, rounds);
            let mut out = String::new();
            for (d, cell) in fleet.cells.iter().enumerate() {
                out.push_str(&format!("== device {d} ==\n"));
                for op in cell.ops().unwrap(/* test-only */) {
                    out.push_str(&serde_json::to_string(&op.payload()).unwrap(/* t */));
                    out.push('\n');
                    out.push_str(&op.content_hash);
                    out.push('\n');
                }
            }
            out
        };
        let first = dump("run-1");
        let second = dump("run-2");
        assert_eq!(
            first, second,
            "the same seed must write byte for byte the same op set"
        );
    }
}

#[test]
fn the_watermark_keeps_the_maximum_across_out_of_order_arrivals() {
    let dir_a = common::test_dir();
    let a = Cell::create_unjudged(&dir_a.path().join("a.sqlite"), "conv", "device-a")
        .unwrap(/* test-only */);
    a.put_note(&base_note(21, "prima"), "device-a").unwrap(/* t */);
    a.put_note(&base_note(22, "seconda"), "device-a").unwrap(/* t */);
    let ops = a.ops().unwrap(/* test-only */);
    // deliver in REVERSE: the newer hlc first, the older last
    let mut rev: Vec<Op> = ops.clone();
    rev.reverse();
    let z = copy_of("z", &rev);
    let max = a
        .debug_column("SELECT MAX(hlc) FROM ops")
        .unwrap(/* test-only */)[0]
        .clone();
    let got = z
        .debug_column("SELECT value FROM meta WHERE key = 'hlc'")
        .unwrap(/* test-only */)[0]
        .clone();
    assert_eq!(got, max, "the watermark must hold the maximum ever seen");
    assert!(z.verify().unwrap(/* test-only */).ok());
}

/// The P1 measure: what does ONE rematerialization cost on a note with a
/// hundred versions? The number belongs in the REPORT; the assertion is a
/// generous ceiling, a regression tripwire rather than a promise.
#[test]
fn rematerializing_a_hundred_version_note_stays_cheap() {
    let dir = common::test_dir();
    let a = Cell::create_unjudged(&dir.path().join("m.sqlite"), "conv", "device-a")
        .unwrap(/* test-only */);
    let note = base_note(31, "la nota dalle cento versioni");
    let id = note.id;
    a.put_note(&note, "device-a").unwrap(/* test-only */);
    for i in 1..=100 {
        a.patch_note(
            &id,
            &NotePatch {
                body: Some(format!("versione {i}")), ..Default::default()
            },
            "device-a",
        )
        .unwrap(/* test-only */);
    }
    // a copy that receives everything in REVERSE order rematerializes the
    // note at every arrival: the worst case
    let ops = a.ops().unwrap(/* test-only */);
    let mut rev: Vec<Op> = ops.clone();
    rev.reverse();
    let started = std::time::Instant::now();
    let z = copy_of("m", &rev);
    let elapsed = started.elapsed();
    assert_eq!(
        z.get(&id).unwrap(/* test-only */).body,
        "versione 100",
        "the winner is the last write in total order"
    );
    assert!(z.verify().unwrap(/* test-only */).ok());
    eprintln!("misure P1: 100 versioni consegnate alla rovescia (la peggiore): {elapsed:?}");
    assert!(
        elapsed.as_secs() < 30,
        "a hundred-version rematerialization storm took {elapsed:?}"
    );
}

/// v0.6.1 (P0, found by the three-device CLI test): devices CREATE the
/// same note id concurrently (the same import on two machines) — the puts
/// carry no base (the note does not exist for any author). Every copy
/// must converge, whatever order the puts arrive in, for two, three and
/// four concurrent creations.
#[test]
fn concurrent_creates_of_the_same_note_converge() {
    for n in [2_u32, 3, 4] {
        concurrent_creates_case(n);
    }
}

fn concurrent_creates_case(authors: u32) {
    let dir0 = common::test_dir();
    let seed = Cell::create_unjudged(&dir0.path().join("seed.sqlite"), "conv", "device-0")
        .unwrap(/* t */);
    let note = base_note(41, "il corpo di 0");
    let id = note.id;
    seed.put_note(&note, "device-0").unwrap(/* t */);
    let first: Vec<Op> = seed.ops().unwrap(/* t */);
    // each author writes its own concurrent creation of the SAME id from
    // the same base set
    let mut all: Vec<Op> = first.clone();
    for k in 1..=authors {
        let dir = common::test_dir();
        let cell = Cell::open_bare(&dir.path().join(format!("c{k}.sqlite")))
            .unwrap(/* t */);
        for op in &first {
            cell.ingest_op(op).unwrap(/* t */);
        }
        let mut own = base_note(41, &format!("il corpo concorrente di {k}"));
        own.id = id;
        cell.put_note(&own, &format!("device-{k}")).unwrap(/* t */);
        all.extend(
            cell.ops()
                .unwrap(/* t */)
                .into_iter()
                .filter(|o| !first.iter().any(|f| f.op_id == o.op_id)),
        );
    }
    // total order and its reverse must land on the same state
    let mut x_ops = all.clone();
    x_ops.sort_by(|p, q| p.hlc.cmp(&q.hlc).then(p.op_id.cmp(&q.op_id)));
    let x = copy_of("x", &x_ops);
    let mut y_ops = x_ops.clone();
    y_ops.reverse();
    let y = copy_of("y", &y_ops);
    let dx = x.replicated_digest().unwrap(/* t */);
    let dy = y.replicated_digest().unwrap(/* t */);
    assert_eq!(
        dx, dy,
        "{authors} concurrent creates of the same note converge in any order"
    );
    assert!(x.verify().unwrap(/* t */).ok());
}

// ---------------------------------------------------------------------------
// v0.6.5 (E4): the TEXT judge — every body an author wrote is somewhere:
// the note, an open copy, an operation on the copy's id, or a later
// write that READ it. It watches the TEXT, not the history of the copies.
proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]
    #[test]
    fn no_body_text_is_lost(seed in any::<u64>()) {
        no_body_text_is_lost_body(seed)?;
    }
}

// ---------------------------------------------------------------------------
// v0.6.6 (F1): the MONOTONITY property is BACK, next to the text judge —
// the two are not substitutes (one watches the text, the other the
// HISTORY of the copies). `434759c` (E4) had replaced it instead of
// adding its judge alongside, and the v0.6.5 REPORT said «four green
// properties» over three: the inventory of F2 now guards the count. The
// text below is the one `84e9586` (E2) wrote; the engine's own test
// helpers (`conflict_witness_for_test`, `conflict_deserved_for_test`)
// still judge through the derivation's live predicates — the witness
// AFTER the loser in the TOTAL ORDER, the fork at `nca` with both ends
// included — so the property hunts under today's rules unchanged.
// ---------------------------------------------------------------------------

/// The open copies of one device, with the loser op the derivation
/// names (the witness check's key).
fn open_copies_with_loser(cell: &Cell) -> Vec<(Ulid, Ulid, Ulid)> {
    let rows = cell
        .debug_column(
            "SELECT copy_id || ' ' || original_id || ' ' || loser_op FROM conflict_copies
             WHERE open = 1",
        )
        .unwrap(/* test-only */);
    rows.into_iter()
        .filter_map(|row| {
            let mut it = row.split(' ');
            let (Some(c), Some(o), Some(l)) = (it.next(), it.next(), it.next()) else {
                return None;
            };
            Some((
                Ulid::from_string(c).unwrap(/* test-only */),
                Ulid::from_string(o).unwrap(/* test-only */),
                Ulid::from_string(l).unwrap(/* test-only */),
            ))
        })
        .collect()
}

/// The purge dominates with a rule of its own (D1.6 has no say there):
/// a purged original takes its copies without a witness.
fn original_purged(cell: &Cell, original: &Ulid) -> bool {
    cell.debug_column(&format!(
        "SELECT CAST(COUNT(*) AS TEXT) FROM ops o
         JOIN op_objects oo ON oo.op_id = o.op_id
         WHERE oo.object = 'note:{original}' AND o.kind = 'purge'"
    ))
    .unwrap_or_default()
    .first()
    .is_some_and(|n| n != "0")
}

/// The lapide closes without a D1.6 witness too — its rule is today's
/// own, kept by this phase (REPORT, «prima della correzione», punto 1):
/// a body write that did not see the delete wins nothing and leaves the
/// tip set; a write the rollback erased is gone; and a tip the lapide
/// held can hand the winnership to a former loser, whose copy closes
/// with it. Wherever the original holds a delete, the conflict set
/// follows the lapide, not the witnesses — the property hunts the
/// derivation on the notes the lapide never touched.
/// The original's derivation row is GONE. Only the purge ever removes
/// the row of a copy that carries operations (every other path keeps it
/// as the note's replay base): its absence says the purge took it — and
/// the purge reaches the copies of copies, transitively.
fn original_row_gone(cell: &Cell, original: &Ulid) -> bool {
    cell.debug_column(&format!(
        "SELECT CAST(COUNT(*) AS TEXT) FROM conflict_copies WHERE original_id = '{original}'"
    ))
    .unwrap_or_default()
    .first()
    .is_some_and(|n| n == "0")
        && cell
            .debug_column(&format!(
                "SELECT CAST(COUNT(*) AS TEXT) FROM ops o
                 JOIN op_objects oo ON oo.op_id = o.op_id
                 WHERE oo.object = 'note:{original}'"
            ))
            .unwrap_or_default()
            .first()
            .is_some_and(|n| n != "0")
}

fn lapide_active(cell: &Cell, original: &Ulid) -> bool {
    cell.debug_column(&format!(
        "SELECT CAST(COUNT(*) AS TEXT) FROM ops o
         JOIN op_objects oo ON oo.op_id = o.op_id
         WHERE oo.object = 'note:{original}' AND o.kind = 'delete_note'"
    ))
    .unwrap_or_default()
    .first()
    .is_some_and(|n| n != "0")
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]
    #[test]
    fn no_copy_closes_without_a_witness(seed in any::<u64>()) {
        no_copy_closes_without_a_witness_body(seed)?;
    }
}

/// v0.6.4 (measurement, `--ignored`): the generator's case frequencies
/// over 1000 fleets — both actor classes, header-only patches, hand
/// merges, deletes on copy ids; and v0.6.5 (E4): the R4 and R1 shapes.
/// The numbers go in the REPORT.
#[test]
#[ignore = "a measurement, not an assertion"]
fn generator_frequencies_1000_fleets() {
    let mut ops = 0_u64;
    let mut human = 0_u64;
    let mut agent = 0_u64;
    let mut header_only = 0_u64;
    let mut hand_merges = 0_u64;
    let mut body_writes = 0_u64;
    let mut copy_deletes = 0_u64;
    let mut open_copies = 0_u64;
    let mut quarantined_copies = 0_u64;
    // v0.6.5 (E4): the R4 and R1 shapes, per 1000 fleets
    let mut r4_bursts = 0_u64;
    let mut r4_lost = 0_u64;
    let mut r1_followups = 0_u64;
    for seed in 0..1000_u64 {
        let fleet = fleet_run(seed, 3, 20);
        r4_bursts += fleet.model.r4_bursts;
        r1_followups += fleet.model.r1_agent_on_human;
        for op in &fleet.model.r4_ops {
            let lost: Vec<String> = fleet.cells[0]
                .debug_column(&format!(
                    "SELECT CAST(COUNT(*) AS TEXT) FROM conflict_copies WHERE loser_op = '{}'",
                    op
                ))
                .unwrap_or_default();
            if lost.first().map(String::as_str) == Some("1") {
                r4_lost += 1;
            }
        }
        for cell in &fleet.cells {
            let rows = cell
                .debug_column(
                    "SELECT o.kind || ' ' || o.actor || ' ' || COALESCE(json_extract(p.body, '$.set.body'), '') FROM ops o
                     LEFT JOIN op_payloads p ON p.op_id = o.op_id",
                )
                .unwrap_or_default();
            for row in &rows {
                let mut it = row.splitn(3, ' ');
                let (kind, actor, body) = (
                    it.next().unwrap_or_default(),
                    it.next().unwrap_or_default(),
                    it.next().unwrap_or_default(),
                );
                ops += 1;
                match classify(actor) {
                    ActorClass::Human => human += 1,
                    ActorClass::Agent => agent += 1,
                }
                if kind == "patch_note" && body.is_empty() {
                    header_only += 1;
                }
                if kind == "patch_note" && body.contains("fuso da ") {
                    hand_merges += 1;
                }
                if matches!(kind, "put_note" | "patch_note") && !body.is_empty() {
                    body_writes += 1;
                }
            }
            copy_deletes += cell
                .debug_column(
                    "SELECT CAST(COUNT(*) AS TEXT) FROM ops o
                     JOIN op_objects oo ON oo.op_id = o.op_id
                     JOIN conflict_copies cc ON cc.copy_id = substr(oo.object, 6)
                     WHERE o.kind = 'delete_note'",
                )
                .unwrap_or_default()
                .first()
                .and_then(|n| n.parse::<u64>().ok())
                .unwrap_or(0);
            open_copies += cell
                .debug_column("SELECT CAST(COUNT(*) AS TEXT) FROM conflict_copies WHERE open = 1")
                .unwrap_or_default()
                .first()
                .and_then(|n| n.parse::<u64>().ok())
                .unwrap_or(0);
            quarantined_copies += cell
                .debug_column(
                    "SELECT CAST(COUNT(*) AS TEXT) FROM notes n JOIN conflict_copies cc ON cc.copy_id = n.id
                     WHERE cc.open = 1 AND n.status = 'quarantined'",
                )
                .unwrap_or_default()
                .first()
                .and_then(|n| n.parse::<u64>().ok())
                .unwrap_or(0);
        }
    }
    eprintln!(
        "frequenze/1000 flotte: operazioni {ops}, umane {human} ({:.1}%), agente {agent} ({:.1}%), \
         scritture corpo {body_writes}, patch sola intestazione {header_only}, fusioni a mano {hand_merges}, \
         delete su copie {copy_deletes}, copie aperte a fine corsa {open_copies}, in quarantena {quarantined_copies}",
        100.0 * human as f64 / ops as f64,
        100.0 * agent as f64 / ops as f64,
    );
    eprintln!(
        "E4/1000 flotte: ritocchi R4 (titolo sopra una scrittura non ancora sincronizzata) {r4_bursts}, \
         di cui il corpo ha perso {r4_lost}, scritture d'agente su corpo umano (R1) {r1_followups}"
    );
}

/// v0.6.14 (N3): the body of `the_fleet_converges` in ONE case — the seed
/// derives every input through the property's own strategies
/// (`seeded_runner`). The property in the `proptest!` block
/// hands its seed to this function; a failing seed replays here.
fn the_fleet_converges_body(seed: u64) -> Result<(), proptest::test_runner::TestCaseError> {
    let mut runner = seeded_runner(seed);
    let (seed, devices, rounds) = ((any::<u64>()), (2_u32..=4), (12_u32..=28))
        .new_tree(&mut runner)
        .expect(/* t */ "the strategy builds its tree")
        .current();
    the_fleet_converges_with(seed, devices, rounds)
}

/// v0.6.14 (N3): the property's story on its inputs EXPLICITLY — the shape
/// it drew until this phase, the one in which its persisted counterexamples
/// and its declared defect were written down. The body above derives the
/// inputs from one seed (so a failing seed replays in one case); this takes
/// them as they are, for the cases history recorded.
fn the_fleet_converges_with(
    seed: u64,
    devices: u32,
    rounds: u32,
) -> Result<(), proptest::test_runner::TestCaseError> {
    let fleet = fleet_run(seed, devices, rounds);
    // every copy holds the same replicated state…
    let digests: Vec<String> = fleet
        .cells
        .iter()
        .map(|c| c.replicated_digest().unwrap(/* test-only */))
        .collect();
    let first = digests[0].clone();
    if !digests.iter().all(|d| *d == first) {
        eprintln!("CASE-FLEET seed {seed} devices {devices} rounds {rounds}");
    }
    prop_assert!(
        digests.iter().all(|d| *d == first),
        "the fleet did not converge: {digests:?}"
    );
    // …and the same state as a copy that received everything in total
    // order
    let mut union: std::collections::BTreeMap<String, Op> = std::collections::BTreeMap::new();
    for cell in &fleet.cells {
        for op in cell.ops().unwrap(/* test-only */) {
            union.insert(op.op_id.to_string(), op);
        }
    }
    let mut by_total: Vec<Op> = union.into_values().collect();
    by_total.sort_by(|p, q| p.hlc.cmp(&q.hlc).then(p.op_id.cmp(&q.op_id)));
    // the reference shares the fleet's frozen clock: the drift cap
    // reads the INJECTED wall, and a bare copy would read the real one
    // (the fleet base is months ahead of it)
    let reference = {
        let dir = common::test_dir();
        let cell = Cell::open_bare(&dir.path().join("ref.sqlite")).unwrap(/* test-only */);
        cell.inject_clock(engramma_core::hlc::HlcClock::new("ref00000000x", || FLEET_BASE_MS))
            .unwrap(/* test-only */);
        for op in &by_total {
            cell.ingest_op(op).unwrap(/* test-only */);
        }
        Kept { cell, _dir: dir }
    };
    prop_assert_eq!(
        reference.replicated_digest().unwrap(/* test-only */),
        first,
        "the total-order reference disagrees with the fleet"
    );
    // one copy's own log still verifies against its own replay
    let vr = fleet.cells[0].verify().unwrap(/* test-only */);
    prop_assert!(vr.ok(), "a converged copy fails verify: {vr:?}");
    // v0.6.22 (tappa 4): and no local write answered Ok without landing
    no_local_write_vanished(&fleet, "the_fleet_converges")
}

// ---------------------------------------------------------------------------
// v0.6.22: THE FLEET WITH THE DECISIONS CONVERGES — AND REFUSES NOTHING.
// The twin of `the_fleet_converges` on the stream of the decisions
// (`FleetRunner::with_decisions`: proposals, accepts, rejects, reverts,
// statuses, confirms, a hand over a lapide, and the syncs that stop
// midway). A property of its own, not a second run inside the classic
// body: `scripts/seme-sul-tag.sh` replays `<name>_body` from the TAG's
// file, and a seed the old body never ran would answer «it does not fall
// on the tag» about a defect that was already there.
//
// The claim, in four demands:
// 1. NO ARRIVAL IS REFUSED — an operation valid where it was written
//    lands on every device, whatever context it finds there (a confirm
//    over a note another device accepted, a status over a note that
//    became external elsewhere, a rewrite over a state that moved):
//    without effect, never refused. The counter `refused` reads the
//    rounds; at the settles the panic of `Fleet::settle` is the demand.
// 2. every device holds the SAME set of operations;
// 3. the same state, which is the state of a copy that received
//    everything in total order;
// 4. `verify` is green on EVERY device.
//
// On the engine of the v0.6.21 the fleet refused: the devices held
// different logs and different queues, and `verify` saw nothing on
// either (`no_effect_on_arrival.rs` has each case by hand, two devices).
// ---------------------------------------------------------------------------
proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]
    #[test]
    fn the_fleet_with_decisions_converges(seed in any::<u64>()) {
        the_fleet_with_decisions_converges_body(seed)?;
    }
}

/// v0.6.22 (tappa 2): THE LAPIDE RULE, read from the set — the judge of
/// the story 9. For every note whose last lapide — a `delete_note`, or
/// the REJECT of a proposal — no later operation SAW, the note is in the
/// bin. «Saw»: an operation's `base` chain passes through that lapide —
/// the writer held it (the engine's own `closed_line`, written here from
/// scratch). A header-only patch or a status that did not see the lapide
/// moves nothing: the lapide wins (DESIGN §4.3.1).
///
/// Outside the rule, by declaration: the operations that are a
/// DECISION or a CLOSING — `decide`, `revert_decision`, and a `supersede`
/// of the note (its old side): they are words on the lifecycle, and
/// this judge does not read them. A `restore` keeps the state it finds;
/// a purged note has no row to read.
/// v0.6.22 (tappa 4): the story of the TARGET of a refused proposal, at
/// the very end of a fleet's story — after every other tail, so that
/// every seed keeps the story it had. A note is written and reaches
/// everyone; a correction of it is proposed and reaches everyone; then
/// ONE device puts the note in the bin, refuses the correction, and
/// rewrites the note's body. The refusal closes the proposal, not the
/// note: the hand holds the note's lapide, and its rewrite must reopen
/// the note — the judge of the local write (`Fleet::write_body`) asks
/// it on that device, the moment after. The lapide rule of the phase
/// first took the refusal for a lapide of the target too: the rewrite
/// leaned on it, was held, and nothing said so — `verify` green, every
/// device agreeing on the note the writer could not see.
fn the_refused_proposal_is_no_lapide_of_its_target(runner: &mut FleetRunner) {
    use engramma_core::cell::proposals::{ProposalInput, ProposalMode, ProposeContext};
    let n = runner.fleet.cells.len();
    let author = runner.rng.below(n as u64) as usize;
    runner.fleet.write(author, &Write::Put, &mut runner.rng);
    runner.fleet.settle();
    let Some(&target) = runner.fleet.notes.last() else {
        return;
    };
    // a correction of the note is proposed, and reaches everyone
    let proposer = runner.rng.below(n as u64) as usize;
    let k = 7000 + runner.fleet.proposals.len() as u32 + 1;
    let proposed = runner.fleet.cells[proposer].propose(
        &ProposalInput {
            note: base_note(k, "la correzione di una nota chiusa"),
            mode: ProposalMode::Supersede(target),
            client: Some("test".into()),
            reason: Some("perché".into()),
        },
        &format!("device-{proposer}"),
        &ProposeContext::default(),
    );
    runner.fleet.settle();
    let Ok(out) = proposed else {
        return;
    };
    let Some(x) = out.id else {
        return;
    };
    // one device closes the note, refuses the correction, and rewrites
    let hand = runner.rng.below(n as u64) as usize;
    let cell = runner.fleet.cells[hand].clone();
    let _ = cell.delete_note(&target, &format!("user@{hand}"));
    let _ = cell.decide(&x, &a_reject(), &format!("user@{hand}"));
    runner.fleet.write_body(
        hand,
        &target,
        &format!("il corpo riscritto dopo il rifiuto da {hand}"),
        &format!("user@{hand}"),
        "a body write over a note whose proposal was refused",
    );
    runner.fleet.settle();
    runner.fleet.settle();
}

/// v0.6.22 (tappa 4): the demand of the judge of the local write, for
/// every fleet property.
fn no_local_write_vanished(
    fleet: &Fleet,
    ctx: &str,
) -> Result<(), proptest::test_runner::TestCaseError> {
    prop_assert!(
        fleet.vanished.borrow().is_empty(),
        "{ctx}: a local write answered Ok and did not land:\n{}",
        fleet.vanished_report()
    );
    Ok(())
}

fn judge_the_lapide(cell: &Cell, ctx: &str) -> Result<(), proptest::test_runner::TestCaseError> {
    use engramma_core::cell::ops::OpKind;
    let ops = cell.ops().expect(/* t */ "the log");
    let mut by_hash: std::collections::HashMap<&str, &Op> = std::collections::HashMap::new();
    for op in &ops {
        by_hash.insert(op.content_hash.as_str(), op);
    }
    let mut by_note: std::collections::BTreeMap<Ulid, Vec<&Op>> = std::collections::BTreeMap::new();
    for op in &ops {
        if let Some(id) = op.note_id {
            by_note.entry(id).or_default().push(op);
        }
    }
    let statuses: std::collections::HashMap<String, String> = cell
        .debug_column("SELECT id || ' ' || status FROM notes")
        .unwrap_or_default()
        .into_iter()
        .filter_map(|row| {
            row.split_once(' ')
                .map(|(a, b)| (a.to_string(), b.to_string()))
        })
        .collect();
    // v0.6.24: the decisions that close a TARGET, by target (an accept of
    // a correction: `target` in the body)
    let mut closers_of: std::collections::BTreeMap<Ulid, Vec<&Op>> =
        std::collections::BTreeMap::new();
    fn word_in<'a>(op: &'a Op, key: &str) -> Option<&'a str> {
        op.body
            .as_ref()
            .and_then(|b| b.get(key))
            .and_then(serde_json::Value::as_str)
    }
    for op in &ops {
        if op.kind == OpKind::Decide
            && word_in(op, "decision") == Some("accept")
            && let Some(target) = word_in(op, "target")
            && let Ok(target) = Ulid::from_string(target)
        {
            closers_of.entry(target).or_default().push(op);
        }
    }
    for (note, mut note_ops) in by_note {
        if note_ops.iter().any(|o| o.kind == OpKind::Purge) {
            continue;
        }
        note_ops.sort_by(|p, q| p.hlc.cmp(&q.hlc).then(p.op_id.cmp(&q.op_id)));
        // the lapidi, from the set: a `delete_note`, or the REJECT of a
        // proposal that TOOK EFFECT — the queue's state is read here as
        // the engine derives it: a decision over a pending proposal is
        // the effective one, a concurrent one that sorts later is
        // «decisione superata» (no effect, a registry row), and a revert
        // that names the effective decision opens the queue again
        let mut decided: Option<&Op> = None;
        let mut lapidi: Vec<&Op> = Vec::new();
        // v0.6.24: the one later operation that may move the note after a
        // lapide by kind alone — the cancel of the decision that rules the
        // queue, which opens it again (a new decision may follow)
        let mut reopened = false;
        fn word_of<'a>(op: &'a Op, key: &str) -> Option<&'a str> {
            op.body
                .as_ref()
                .and_then(|b| b.get(key))
                .and_then(serde_json::Value::as_str)
        }
        for op in &note_ops {
            match op.kind {
                OpKind::DeleteNote => lapidi.push(op),
                // the first decision over a pending proposal is the
                // effective one; a later one is «decisione superata»
                OpKind::Decide if decided.is_none() => {
                    decided = Some(op);
                    if word_of(op, "decision") == Some("reject") {
                        lapidi.push(op);
                    }
                }
                OpKind::Decide => {}
                // a revert opens the queue again when it names the
                // effective decision
                OpKind::RevertDecision => {
                    let effective = decided.map(|d| d.op_id.to_string());
                    if word_of(op, "decision").is_some_and(|d| Some(d) == effective.as_deref()) {
                        decided = None;
                        reopened = true;
                    }
                }
                _ => {}
            }
        }
        let Some(lapide) = lapidi.last().copied() else {
            continue;
        };
        let after_lapide =
            |o: &Op| o.hlc > lapide.hlc || (o.hlc == lapide.hlc && o.op_id > lapide.op_id);
        let mut after: Vec<&Op> = note_ops
            .iter()
            .filter(|o| after_lapide(o))
            .copied()
            .collect();
        // v0.6.24: the decisions that had THIS note as the TARGET of an
        // accepted correction are filed under their proposal's id — they
        // concern the note all the same, and a closing written over a
        // lapide used to turn the tombstone `superseded` («chi non l'ha
        // vista non la muove», v0.6.22: the rule had never been written for
        // the half that closes). Since the v0.6.24 it is held: the note
        // stays in the bin, and the judge asks it.
        after.extend(
            closers_of
                .get(&note)
                .into_iter()
                .flatten()
                .filter(|o| after_lapide(o)),
        );
        // v0.6.24: a `decide` or a `supersede` after a lapide is no longer
        // a reason to look away — neither reopens it. Only the cancel is.
        if reopened {
            continue;
        }
        // did one of them SEE the lapide? (its base chain passes through it)
        let saw = after.iter().any(|o| {
            let mut cur = o.base.as_deref();
            let mut steps = 0_usize;
            while let Some(hash) = cur {
                if hash == lapide.content_hash {
                    return true;
                }
                cur = by_hash.get(hash).and_then(|seen| seen.base.as_deref());
                steps += 1;
                if steps > ops.len() {
                    break;
                }
            }
            false
        });
        if saw {
            continue;
        }
        let status = statuses
            .get(&note.to_string())
            .map(String::as_str)
            .unwrap_or("<no row>");
        // gone (`<no row>`: a conflict copy whose derivation left) is
        // not alive either
        prop_assert!(
            matches!(status, "deleted" | "<no row>"),
            "{ctx}: note {note} is `{status}` with a lapide ({}) no later operation saw — \
             the lapide wins",
            lapide.op_id
        );
    }
    Ok(())
}

/// v0.6.22: the body of `the_fleet_with_decisions_converges` in ONE case —
/// the seed derives every input through the property's own strategies
/// (`seeded_runner`), the shape of the classic fleet.
fn the_fleet_with_decisions_converges_body(
    seed: u64,
) -> Result<(), proptest::test_runner::TestCaseError> {
    let mut runner = seeded_runner(seed);
    let (seed, devices, rounds) = ((any::<u64>()), (2_u32..=4), (12_u32..=28))
        .new_tree(&mut runner)
        .expect(/* t */ "the strategy builds its tree")
        .current();
    the_fleet_with_decisions_converges_with(seed, devices, rounds)
}

/// v0.6.22: the property's story on its inputs explicit, as the other
/// fleet bodies do (`FleetRunner::with_decisions`'s stream: `new`, the
/// rounds, `finish`).
fn the_fleet_with_decisions_converges_with(
    seed: u64,
    devices: u32,
    rounds: u32,
) -> Result<(), proptest::test_runner::TestCaseError> {
    let ctx = format!(
        "the_fleet_with_decisions_converges (seed {seed}, {devices} devices, {rounds} rounds)"
    );
    let mut runner = FleetRunner::with_decisions(seed, devices);
    runner.rounds(rounds);
    // 1. the rounds: every delivery landed, the partial ones too
    prop_assert_eq!(
        runner.fleet.refused.get(),
        0,
        "{ctx}: the sync refused {n} arrival(s) in the rounds:\n{list}",
        ctx = ctx,
        n = runner.fleet.refused.get(),
        list = runner.fleet.refusals_report()
    );
    // the tail — the queue, the decision, maybe a purge, two settles. A
    // refusal here is the panic of `Fleet::settle`: the same demand
    runner.finish();
    // v0.6.22 (tappa 2): the story the rounds may never meet — under the
    // dente «accetto» 2 048 cases stayed green, and the hand tests were
    // the only witnesses. A proposal is written and reaches everyone;
    // one device puts it in the bin and ANOTHER, which has not seen
    // that, accepts it — nothing travels in between — then two settles.
    // It rides AFTER the tail: every seed keeps the story it had up to
    // here, and gains this one. (The accept lands without effect on the
    // proposal: the lapide wins. It bites when the accept is the later
    // of the two in the total order.)
    let n = devices as usize;
    let author = runner.rng.below(n as u64) as usize;
    runner.fleet.write(author, &Write::Propose, &mut runner.rng);
    runner.fleet.settle();
    if let Some(p) = runner.fleet.proposals.last().copied() {
        let closer = runner.rng.below(n as u64) as usize;
        let _ = runner.fleet.cells[closer].delete_note(&p, &format!("user@{closer}"));
        let other = runner.rng.below(n as u64) as usize;
        let _ = runner.fleet.cells[other].decide(&p, &an_accept(), &format!("device-{other}"));
        runner.fleet.settle();
        runner.fleet.settle();
    }
    // v0.6.22 (tappa 4): the target of a refused proposal, rewritten by
    // the hand that holds its lapide (`the_refused_proposal_is_no_lapide_
    // of_its_target`) — last of all
    the_refused_proposal_is_no_lapide_of_its_target(&mut runner);
    let fleet = &runner.fleet;
    // 2. the same set of operations on every device
    let logs: Vec<std::collections::BTreeSet<String>> = fleet
        .cells
        .iter()
        .map(|c| {
            c.debug_column("SELECT op_id FROM ops")
                .unwrap(/* test-only */)
                .into_iter()
                .collect()
        })
        .collect();
    for (d, log) in logs.iter().enumerate().skip(1) {
        let missing: Vec<&String> = logs[0].difference(log).collect();
        let extra: Vec<&String> = log.difference(&logs[0]).collect();
        prop_assert!(
            missing.is_empty() && extra.is_empty(),
            "{ctx}: device {d} holds another set of operations — it lacks {m} of \
             device 0's ({missing:?}) and holds {e} of its own ({extra:?})",
            ctx = ctx,
            m = missing.len(),
            e = extra.len()
        );
    }
    // 3. the same state on every device…
    let digests: Vec<String> = fleet
        .cells
        .iter()
        .map(|c| c.replicated_digest().unwrap(/* test-only */))
        .collect();
    let first = digests[0].clone();
    prop_assert!(
        digests.iter().all(|d| *d == first),
        "{ctx}: the fleet did not converge: {digests:?}"
    );
    // …which is the state of a copy that received everything in total
    // order (the reference shares the fleet's frozen clock: the drift cap
    // reads the injected wall)
    let mut union: std::collections::BTreeMap<String, Op> = std::collections::BTreeMap::new();
    for cell in &fleet.cells {
        for op in cell.ops().unwrap(/* test-only */) {
            union.insert(op.op_id.to_string(), op);
        }
    }
    let mut by_total: Vec<Op> = union.into_values().collect();
    by_total.sort_by(|p, q| p.hlc.cmp(&q.hlc).then(p.op_id.cmp(&q.op_id)));
    let reference = {
        let dir = common::test_dir();
        let cell = Cell::open_bare(&dir.path().join("ref-decisions.sqlite")).unwrap(/* t */);
        cell.inject_clock(engramma_core::hlc::HlcClock::new("ref00000000x", || FLEET_BASE_MS))
            .unwrap(/* test-only */);
        for op in &by_total {
            cell.ingest_op(op).unwrap_or_else(|e| {
                panic!(
                    "the total-order reference refuses `{}` {}: {e}",
                    op.kind.as_str(),
                    op.op_id
                )
            });
        }
        Kept { cell, _dir: dir }
    };
    prop_assert_eq!(
        reference.replicated_digest().unwrap(/* test-only */),
        first,
        "{ctx}: the total-order reference disagrees with the fleet",
        ctx = ctx
    );
    // 4. verify on EVERY device — a refusal leaves two logs that each
    // verify against their own replay, and nothing else sees them
    for (d, cell) in fleet.cells.iter().enumerate() {
        let vr = cell.verify().unwrap(/* test-only */);
        prop_assert!(vr.ok(), "{ctx}: device {d} fails verify: {vr:?}");
    }
    // v0.6.22 (tappa 2): and the LAPIDE — a hand that did not see it does
    // not bring a deleted note back (the story 9 of `decision_round`)
    for (d, cell) in fleet.cells.iter().enumerate() {
        judge_the_lapide(cell, &format!("{ctx}: device {d}"))?;
    }
    // v0.6.24: and THE QUARANTINE (M3) — from the quarantine one leaves
    // only by a decision, on every device
    for (d, cell) in fleet.cells.iter().enumerate() {
        judge_the_quarantine(cell, &format!("{ctx}: device {d}"))?;
    }
    // v0.6.22 (tappa 4): and no local write answered Ok without landing
    no_local_write_vanished(fleet, &ctx)
}

/// v0.6.24: THE QUARANTINE — M3 (DESIGN § 8.5): from the quarantine one
/// leaves only by a decision. The judge is `common::quarantine_violations`,
/// the same `quarantine_exits_only_by_decision` runs after every
/// operation on one and two cells; here it reads every device at the end
/// of the story. The fleet did not judge it, and the third form of the
/// revert family (declared in the v0.6.23) went through a thousand
/// stories unseen.
///
/// Who decides: ANYONE, here. The fleet decides through the core API,
/// which does not look at the class — its accepts carry `device-<n>`, an
/// agent to the engine — so the class is not this judge's to ask (the
/// surfaces refuse an agent's decision; the single-cell property judges
/// the engine's word on it). What the fleet asks is the structure:
/// nothing leaves the quarantine without an operation of a decision's
/// kind after its last entry, no quarantined proposal is without its
/// queue row, and a cancelled decision stays cancelled.
fn judge_the_quarantine(
    cell: &Cell,
    ctx: &str,
) -> Result<(), proptest::test_runner::TestCaseError> {
    let said = common::quarantine_violations(cell, &|_actor: &str| true);
    prop_assert!(
        said.is_empty(),
        "{ctx}: from the quarantine one leaves only by decision:\n{}",
        said.join("\n")
    );
    Ok(())
}

/// v0.6.22: the seeds this property's history recorded, fixed cases
/// from here (the pattern of `the_fast_path_seeds_stay_green`). Each one
/// replays through the body, as `scripts/seme-sul-tag.sh` does: the red
/// of the tappa 1 and of the tappa 2 (`the_decisions_fleet_red_seeds`),
/// and the seeds that BITE under a dente (`the_decisions_fleet_dente_seeds`,
/// `v0622-dente.sh` in the notes out of the repo: a piece of the
/// correction switched off in a worktree, and the property falls there).
/// Every number here was read from a log or from proptest's own output,
/// never copied by eye — two were, and were wrong.
#[test]
fn the_decisions_fleet_seeds_stay_green() {
    // every seed runs ALONE, inside a catch: a refusal at a settle is a
    // panic inside the body, and one fallen seed must not hide the
    // others — under a dente the report says exactly which ones fell
    let mut cases: Vec<(u64, String)> = the_decisions_fleet_dente_seeds()
        .into_iter()
        .map(|(seed, bites)| (seed, format!("the dente of {bites}")))
        .collect();
    cases.extend(
        the_decisions_fleet_red_seeds()
            .into_iter()
            .map(|seed| (seed, "the red of the phase".to_string())),
    );
    let mut fallen = Vec::new();
    for (seed, why) in &cases {
        let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            the_fleet_with_decisions_converges_body(*seed)
        }));
        let said = match run {
            Ok(Ok(())) => continue,
            Ok(Err(e)) => format!("{e:?}"),
            Err(_) => "a panic in the body — the fleet's settle refused an operation".to_string(),
        };
        fallen.push(format!("  seed {seed} ({why}): {said}"));
    }
    assert!(
        fallen.is_empty(),
        "{} of {} seeds fell:\n{}",
        fallen.len(),
        cases.len(),
        fallen.join("\n")
    );
}

/// v0.6.24: what the judge of M3 found in the fleet at its 161st case of
/// 512 (the CI seed), on the engine of the v0.6.23 — NOT the revert
/// family. The seed `1223680743195100750` (2 devices, 24 rounds), minimum
/// `4313267177894952782`. A proposal is accepted; a hand puts it back in
/// the quarantine (`set_status`); another hand, which has not seen that,
/// deletes it; a hand that holds the lapide rewrites its body — the write
/// reopens the lapide, and `reopen_tombstone` (`cell/ops.rs`) wrote
/// `active`: the quarantine was gone, and nothing after its entry
/// explained it (M3, rule 1). The same in three steps on one device
/// (`tests/proposals.rs`). Now the note comes back to the state it had
/// before the lapide, read in the lapide's own photograph at its place in
/// the replay: in the quarantine. A fixed case from here; under a dente
/// that writes `active` again it falls.
#[test]
fn the_lapide_reopened_writes_active_over_a_quarantine() {
    the_fleet_with_decisions_converges_body(4_313_267_177_894_952_782).expect(
        /* the reopen derives the state before the lapide */ "M3 in the fleet",
    );
}

type FleetBody = fn(u64) -> Result<(), proptest::test_runner::TestCaseError>;

/// v0.6.24: the seeds of the phase's two hunts (`CACCIABASE=5002c76`;
/// `.caccia/20261130-222855`, stopped when its red was read, and
/// `.caccia/20261201-010352`, on the code that fixed it), fixed cases
/// from here — on four properties at once, each alone inside a catch.
/// The second hunt's, `6272777031475219297`: a closing held by the lapide
/// rule (the old note in the bin at its place), whose row the new note's
/// DECLARED list wrote again at every rewrite of the note — the link came
/// back in the reconstruction (`ops::apply_put`).
/// One red of the engine: the new side of a closing still wrote the
/// `supersedes` row, and to know whether the closing had applied it read
/// the old side's photograph — which the rollback of a later lapide
/// overwrites, at the same version (the user deletes the new note,
/// retouches the old one, deletes it without having seen the retouch):
/// three devices without the row, one with it (`10444437632848138666`:
/// the fleet did not converge, a copy differed from its reconstruction).
/// The row is the old side's word alone since (`ops::apply_supersede`).
/// Three reds of the judge, not of the engine: an entry that a lapide
/// beats — a quarantine written where the lapide was not seen, then a
/// write over the lapide that brings the note back as the deleter had it
/// — which the judge of M3 DECLARES (DESIGN § 8.5; `entry_beaten` in the
/// shared judge) but, at the hunt, did not read: the refinement had
/// stayed out of the commits. With it the judge reads the corner.
#[test]
fn the_hunt_seeds_of_v0624_stay_green() {
    let mut fallen = Vec::new();
    for seed in [
        10_444_437_632_848_138_666_u64,
        4_127_274_168_602_749_222,
        4_127_273_922_598_038_512,
        4_127_273_922_597_803_904,
        6_272_777_031_475_219_297,
    ] {
        let bodies: [(&str, FleetBody); 4] = [
            ("the_fleet_converges", the_fleet_converges_body),
            (
                "every_copy_equals_its_reconstruction",
                every_copy_equals_its_reconstruction_body,
            ),
            (
                "the_fleet_with_decisions_converges",
                the_fleet_with_decisions_converges_body,
            ),
            (
                "the_fast_path_equals_the_derivation",
                the_fast_path_equals_the_derivation_body,
            ),
        ];
        for (what, body) in bodies {
            let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                body(seed).unwrap_or_else(|e| panic!("{e:?}"));
            }));
            if run.is_err() {
                fallen.push(format!("  seed {seed}: {what}"));
            }
        }
    }
    assert!(
        fallen.is_empty(),
        "{} of 20 cases fell:\n{}",
        fallen.len(),
        fallen.join("\n")
    );
}

/// The seeds that BITE (v0.6.22, tappe 2, 4 and 5): the minimal failing
/// input of a 2 048-case run of the mutated engine with the generator's
/// seed 20261124 — green on the good code, red with the piece off. Read
/// from the dente's own output, never copied by eye. All of them were read
/// again in tappa 5, on the bench that holds device 0's second write
/// (`Fleet::new`): every seed tells another story since.
fn the_decisions_fleet_dente_seeds() -> Vec<(u64, &'static str)> {
    vec![
        // `confirm`: the refusal of the v0.6.21 back in `apply_confirm`
        (10_170_600_169_052_268_956, "confirm"),
        // `lapide`: a header patch or a status that no longer asks the lapide
        (10_720_226_424_374_139_189, "lapide"),
        // `accetto`: an accept over a proposal in the bin refused again
        (9_396_441_343_043_329_870, "accetto"),
        // `bersaglio` (tappa 4): the refusal a lapide of its target again
        // — the judge of the local write sees the rewrite that never lands.
        // Seed 0: the story falls at the first case
        (0, "bersaglio"),
        // `muto` (tappa 5): the creation answers Ok to a body write on a
        // refused proposal — the write enters the log and never lands
        (1_495_774_915_980_506_753, "muto"),
    ]
}

/// The seeds of the FAST PATH that bite (v0.6.22, tappe 4 and 5; v0.6.23):
/// the minimal failing input of the same runs, read from each dente's own
/// output. `lapide` does not reach this property: its hand never patches
/// a lapide on the fast path's story. v0.6.23, the dente `riga` (the key
/// of today back in `winner_and_candidates`): the story of the agent over
/// the human line closes every fleet, so the property falls at the first
/// case of the CI seed — inner `10393729187455219830` — and shrinks to
/// its minimum, the same `0` as `bersaglio`.
fn the_fast_path_dente_seeds() -> Vec<(u64, &'static str)> {
    vec![
        (0, "bersaglio"),
        (1_495_774_915_980_506_753, "muto"),
        (13_617_514_488_421_854_290, "accetto"),
        (10_170_600_169_052_268_956, "confirm"),
        (0, "riga"),
    ]
}

/// The seeds of the red of this phase (v0.6.22). The tappa 1, on the
/// engine of the v0.6.21: the four the hunt of the v0.6.21 met in
/// `the_fast_path_equals_the_derivation` — the same story of the
/// decisions —, where the settle refused a `confirm` (read from
/// `target/caccia/20261128-075947`, the rows that print `REFUSED on
/// device`); and the minimum of the 128 cases of the CI seed. They were
/// recorded with nine stories in `decision_round`; the tenth (the lapide
/// against a hand that did not see it) redraws their rounds. The tappa
/// 2: the fleet found one more past its 512th case, on the corrected
/// engine — the HEAD of a note closed by a reject leaned on a word the
/// lapide held (`conflicts::visible_head_index`; by hand in
/// `a_local_write_over_a_reject_leans_on_the_lapide_not_on_a_held_word`).
fn the_decisions_fleet_red_seeds() -> Vec<u64> {
    vec![
        18_352_608_293_549_994_975,
        11_978_694_565_083_664_457,
        5_382_033_571_426_912_732,
        5_595_883_564_553_432_155,
        18_352_573_288_727_657_730,
        9_150_555_582_332_980_295,
    ]
}

/// v0.6.14 (N3): the body of `every_copy_equals_its_reconstruction` in ONE case — the seed
/// derives every input through the property's own strategies
/// (`seeded_runner`). The property in the `proptest!` block
/// hands its seed to this function; a failing seed replays here.
fn every_copy_equals_its_reconstruction_body(
    seed: u64,
) -> Result<(), proptest::test_runner::TestCaseError> {
    let mut runner = seeded_runner(seed);
    let (seed, devices, rounds) = ((any::<u64>()), (2_u32..=4), (12_u32..=28))
        .new_tree(&mut runner)
        .expect(/* t */ "the strategy builds its tree")
        .current();
    every_copy_equals_its_reconstruction_with(seed, devices, rounds)
}

/// v0.6.14 (N3): the property's story on its inputs EXPLICITLY — the shape
/// it drew until this phase, the one in which its persisted counterexamples
/// and its declared defect were written down. The body above derives the
/// inputs from one seed (so a failing seed replays in one case); this takes
/// them as they are, for the cases history recorded.
fn every_copy_equals_its_reconstruction_with(
    seed: u64,
    devices: u32,
    rounds: u32,
) -> Result<(), proptest::test_runner::TestCaseError> {
    let fleet = fleet_run(seed, devices, rounds);
    for cell in &fleet.cells {
        let live = cell.replicated_digest().unwrap(/* test-only */);
        let (rebuilt, rebuilt_dump) = cell.rematerialize_for_test().unwrap(/* test-only */);
        if live != rebuilt {
            eprintln!("CASE seed {seed} devices {devices} rounds {rounds}");
        }
        prop_assert_eq!(
            live,
            rebuilt,
            "the incremental state diverged from the reconstruction\n\
             --- live ---\n{}\n--- rebuilt ---\n{}",
            cell.replicated_dump().unwrap(/* test-only */),
            rebuilt_dump
        );
    }
    Ok(())
}

// v0.6.21 (F2, A): «THE FAST PATH AND THE WHOLE DERIVATION GIVE THE SAME
// STATE». From this phase a body write on a note whose operations form
// one chain — the write its tip, nobody waiting, no copy open, no heavy
// operation above the cut — skips the derivation: the outcome is known
// (`conflicts::one_chain_ending_here`). This property is the proof that
// the skip changes nothing: on the fleet's stories (local writes, arrivals
// out of order, open copies and their closures, a purge) every device is
// put, round after round, against the two oracles — its reconstruction
// from the log alone (every object materialized from its whole set, the
// derivation entire) and the replay of the log into a fresh cell. Then,
// on every device, the backfill of Homun: the notes the fleet wrote, each
// one again as it is (the re-index) and once more with another body — a
// local write at a time, the oracles after each.
//
// v0.6.21 (tappa 4): the stories carry the DECISIONS too, in their
// rounds — proposals, accepts, rejects, reverts, statuses, confirms, a
// hand over a lapide — and the syncs that stop midway; and right after a
// partial delivery the device that received part of the story goes
// against its reconstruction. The hunt found the fast path taking a
// write it had never judged (`decide` was not in its black list:
// `the_fast_path_seeds_stay_green` is that seed).
proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]
    #[test]
    fn the_fast_path_equals_the_derivation(seed in any::<u64>()) {
        the_fast_path_equals_the_derivation_body(seed)?;
    }
}

/// v0.6.21 (N3): the body of `the_fast_path_equals_the_derivation` in ONE
/// case — the seed derives every input through the property's own
/// strategies (`seeded_runner`). The property in the `proptest!` block
/// hands its seed to this function; a failing seed replays here.
fn the_fast_path_equals_the_derivation_body(
    seed: u64,
) -> Result<(), proptest::test_runner::TestCaseError> {
    let mut runner = seeded_runner(seed);
    let (seed, devices, rounds) = ((any::<u64>()), (2_u32..=4), (12_u32..=28))
        .new_tree(&mut runner)
        .expect(/* t */ "the strategy builds its tree")
        .current();
    the_fast_path_equals_the_derivation_with(seed, devices, rounds)
}

/// One device against the oracle: its live state — the incremental paths,
/// the fast path included — equals its reconstruction from the log alone
/// (every object materialized from its whole set). With `replay`, the
/// whole log replayed into a fresh cell verifies too: the dear half, kept
/// for the ends of the story.
fn the_derivation_agrees(
    cell: &Cell,
    ctx: &str,
    replay: bool,
) -> Result<(), proptest::test_runner::TestCaseError> {
    let (rebuilt, rebuilt_dump) = cell
        .rematerialize_for_test()
        .expect(/* t */ "a fleet never compacts");
    let live = cell.replicated_digest().expect(/* t */ "the digest");
    if live != rebuilt {
        eprintln!("CASE {ctx}");
    }
    prop_assert_eq!(
        live,
        rebuilt,
        "{}: the live state diverged from its reconstruction\n--- live ---\n{}\n--- rebuilt ---\n{}",
        ctx,
        cell.replicated_dump().expect(/* t */ "the dump"),
        rebuilt_dump
    );
    if replay {
        let report = cell.verify().expect(/* t */ "verify");
        prop_assert!(report.ok(), "{ctx}: verify failed: {:?}", report.mismatch);
    }
    Ok(())
}

/// v0.6.21: the property's story on its inputs explicit, as the other
/// fleet bodies do (`fleet_run`'s stream: `new`, the rounds, `finish`).
fn the_fast_path_equals_the_derivation_with(
    seed: u64,
    devices: u32,
    rounds: u32,
) -> Result<(), proptest::test_runner::TestCaseError> {
    let mut runner = FleetRunner::with_decisions(seed, devices);
    for round in 1..=rounds {
        runner.one_round();
        if round.is_multiple_of(6) {
            for (d, cell) in runner.fleet.cells.iter().enumerate() {
                the_derivation_agrees(
                    cell,
                    &format!("seed {seed} device {d} round {round}"),
                    false,
                )?;
            }
        } else if let Some(to) = runner.partial_to {
            // the device that received PART of a story, before the rest lands
            the_derivation_agrees(
                &runner.fleet.cells[to],
                &format!("seed {seed} device {to} round {round}: a partial delivery"),
                false,
            )?;
        }
    }
    runner.finish();
    for (d, cell) in runner.fleet.cells.iter().enumerate() {
        the_derivation_agrees(cell, &format!("seed {seed} device {d} settled"), true)?;
    }
    // the backfill of Homun on every device: the first notes of the fleet,
    // each one again as it is, and once more with another body
    let notes: Vec<Ulid> = runner.fleet.notes.iter().take(3).copied().collect();
    for d in 0..runner.fleet.cells.len() {
        for (i, id) in notes.iter().enumerate() {
            let cell = runner.fleet.cells[d].clone();
            let Ok(mut note) = cell.get(id) else {
                // purged, or never landed here
                continue;
            };
            let again = note.body.clone();
            if cell.put_note(&note, "user").is_ok() {
                runner
                    .fleet
                    .the_body_write_landed(d, id, &again, "the re-index");
            }
            the_derivation_agrees(
                &cell,
                &format!("seed {seed} device {d} re-index {i}"),
                false,
            )?;
            note.body = format!("{}\nriscritto", note.body);
            let rewritten = note.body.clone();
            if cell.put_note(&note, "user").is_ok() {
                runner
                    .fleet
                    .the_body_write_landed(d, id, &rewritten, "the rewrite");
            }
            let last = d + 1 == runner.fleet.cells.len() && i + 1 == notes.len();
            the_derivation_agrees(&cell, &format!("seed {seed} device {d} rewrite {i}"), last)?;
        }
    }
    // v0.6.22 (tappa 4): the target of a refused proposal, rewritten by
    // the hand that holds its lapide — then every device against its
    // reconstruction, the whole log replayed
    the_refused_proposal_is_no_lapide_of_its_target(&mut runner);
    for (d, cell) in runner.fleet.cells.iter().enumerate() {
        the_derivation_agrees(
            cell,
            &format!("seed {seed} device {d} after the refusal"),
            true,
        )?;
    }
    // v0.6.23 (tappa 1): an agent's write over the human line — the story
    // of the defect the v0.6.22 declared, after every other tail; then the
    // oracles again, and the judges of the local write
    the_agent_write_over_the_human_line_is_the_note(&mut runner);
    for (d, cell) in runner.fleet.cells.iter().enumerate() {
        the_derivation_agrees(
            cell,
            &format!("seed {seed} device {d} after the agent's write"),
            true,
        )?;
    }
    no_local_write_vanished(
        &runner.fleet,
        &format!("the_fast_path_equals_the_derivation (seed {seed})"),
    )
}

/// v0.6.23 (tappa 1): AN AGENT'S WRITE OVER THE HUMAN LINE — the story of
/// the defect the v0.6.22 declared (`13103449842763331214`,
/// `open-defects.txt`; by hand in
/// `the_declared_defect_of_v0622_an_agent_write_over_the_human_line`), at
/// the very end of the fleet's story, after every other tail: every seed
/// keeps what it had, and gains this. A note is written and reaches
/// everyone. TWO HUMAN HANDS race on its body, the same base —
/// `user@mcp:etichetta-{a}` on one device (a human hand through an MCP
/// label: human to the engine) and `user` on another — and the race
/// settles: the later by the clock wins, the other text is an open copy.
/// Then an AGENT, on a device that holds all of it, rewrites the body over
/// the text the note shows — a human's. The judges of the local write ask
/// on the moment (`Fleet::the_body_write_landed`,
/// `Fleet::the_agent_over_the_human_head_is_the_note`): the text written
/// is the body of the note. On the engine of the v0.6.22 it is not: the
/// note goes back to the human hand that had lost, and the agent's text is
/// born in a copy in quarantine — where the judge of the v0.6.22 accepted
/// it. The oracles of the property say nothing here (the wrong state is
/// derived the same way on every device, and `verify` is green): only the
/// judge of the local write sees it.
fn the_agent_write_over_the_human_line_is_the_note(runner: &mut FleetRunner) {
    let n = runner.fleet.cells.len();
    if n < 2 {
        return;
    }
    let author = runner.rng.below(n as u64) as usize;
    runner.fleet.write(author, &Write::Put, &mut runner.rng);
    runner.fleet.settle();
    let Some(&x) = runner.fleet.notes.last() else {
        return;
    };
    // two devices, and both hold the note
    let a = runner.rng.below(n as u64) as usize;
    let mut b = runner.rng.below((n - 1) as u64) as usize;
    if b >= a {
        b += 1;
    }
    let a_body = "prima\nrosso\nterza";
    let b_body = "prima\ngiallo\nterza";
    let of = |text: &str| NotePatch {
        body: Some(text.into()),
        ..Default::default()
    };
    runner.fleet.cells[a]
        .patch_note(&x, &of(a_body), &format!("user@mcp:etichetta-{a}"))
        .expect(/* t */ "the first human hand's write");
    runner.fleet.cells[b]
        .patch_note(&x, &of(b_body), "user")
        .expect(
            /* t */ "the second human hand's write, blind to the first",
        );
    runner.fleet.settle();
    // the race as the engine reads it: the note shows one of the two, and
    // the other is an open copy — nobody saw it
    let hand = runner.rng.below(n as u64) as usize;
    let cell = &runner.fleet.cells[hand];
    let shown = cell.get(&x).map(|note| note.body).unwrap_or_default();
    let over = shown_body_hash_of(cell, &x, &shown);
    assert!(
        [a_body, b_body].contains(&shown.as_str()),
        "the note shows one of the two human hands' texts, not {shown:?}"
    );
    assert!(
        cell.conflicts()
            .unwrap_or_default()
            .iter()
            .any(|c| c.original_id == x),
        "the other human hand's text is an open copy"
    );
    assert!(
        over.as_deref()
            .and_then(|h| actor_of_hash(cell, h))
            .is_some_and(|who| classify(&who) == ActorClass::Human),
        "the text the note shows is a human hand's"
    );
    // the agent, over the human's text
    let written = "prima\nblu\nterza";
    cell.patch_note(&x, &of(written), &format!("device-{hand}"))
        .expect(/* t */ "the agent's write answers Ok");
    runner
        .fleet
        .the_body_write_landed(hand, &x, written, "an agent's write over the human line");
    runner.fleet.the_agent_over_the_human_head_is_the_note(
        hand,
        &x,
        written,
        &format!("device-{hand}"),
        over.as_deref(),
        "an agent's write over the human line",
    );
    runner.fleet.settle();
    runner.fleet.settle();
}

/// v0.6.21 (tappa 4): the hunt's seed `15701806038083772180`, a FIXED CASE
/// of this property — the pattern of `the_revert_family_seeds_stay_green`.
/// The hunt found it in `quarantine_exits_only_by_decision`: on one
/// device, a note born from a proposal was `active` with no decision that
/// explained it. The story, read from the logs. One device proposes (the
/// note is born `quarantined`), rejects, reverts the reject and accepts:
/// there the note is `active`, and the accept says why. The other device
/// is delivered the proposal and the reject only — not the revert, not
/// the accept: for it the reject stands, and the note is `deleted`. And
/// there a hand retouches the rejected note: a LOCAL write, on the device
/// that received part of the story. On the engine of the v0.6.21 the
/// patch leaned on the reject, the operations were ONE chain with the
/// patch as its tip, and the black list of the fast path let `decide`
/// through: the path was taken, the patch reanimated the note, and the
/// live state and the reconstruction disagreed. v0.6.22 (tappa 5): the
/// body write is refused at creation. v0.6.23: the title too — over a
/// refusal that stands nothing can be written, by name; the hand that
/// received half the story has one way back, the revert, once it holds
/// it. So the case holds: nothing lands there, the state as it stands
/// equals its reconstruction, and once everything lands the two devices
/// read the same. (The road the patch used to show — a decision in the
/// log, no fast path — is held by the unit test of the white list,
/// `a_write_after_a_decision_takes_the_derivation`.)
fn the_hunt_seed_15701806038083772180() -> Result<(), proptest::test_runner::TestCaseError> {
    use engramma_core::cell::ops::OpKind;
    use engramma_core::cell::proposals::{
        DecisionAction, DecisionInput, ProposalInput, ProposalMode, ProposeContext,
    };
    let init = common::shared_init("fast-path-seed");
    let (writer, _ww) = common::cell_with("fpsw");
    let (receiver, _rw) = common::cell_with("fpsr");
    writer.ingest_op(&init).expect(/* t */ "init");
    receiver.ingest_op(&init).expect(/* t */ "init");
    // the cell takes proposals (the fleet's own policy)
    writer
        .set_policy(serde_json::json!({ "write": "propose" }), "user")
        .expect(/* t */ "the policy");
    let out = writer
        .propose(
            &ProposalInput {
                note: common::base_note(9301, "la proposta del seme"),
                mode: ProposalMode::New,
                client: Some("test".into()),
                reason: Some("perché".into()),
            },
            "mcp:prop",
            &ProposeContext::default(),
        )
        .expect(/* t */ "the proposal");
    let id = out.id.expect(/* t */ "the proposed note");
    let reject = writer
        .decide(
            &id,
            &DecisionInput {
                action: DecisionAction::Reject,
                reason: Some("no".into()),
                review: None,
            },
            "user@prop",
        )
        .expect(/* t */ "the reject");
    writer
        .revert_decision(&reject, "ripensato", "user@prop")
        .expect(/* t */ "the revert");
    writer
        .decide(
            &id,
            &DecisionInput {
                action: DecisionAction::Accept { edited: None },
                reason: Some("va bene".into()),
                review: None,
            },
            "user@prop",
        )
        .expect(/* t */ "the accept");
    // the partial delivery: the proposal and the reject
    let ops = writer.ops().expect(/* t */ "the log");
    let proposal = ops.iter().find(|o| o.kind == OpKind::Propose);
    let reject_op = ops.iter().find(|o| o.op_id == reject);
    for op in [proposal, reject_op].into_iter().flatten() {
        receiver.ingest_op(op).expect(/* t */ "the arrival");
    }
    assert_eq!(
        receiver
            .debug_column(&format!("SELECT status FROM notes WHERE id = '{id}'"))
            .expect(/* t */ "the status"),
        vec!["deleted".to_string()],
        "for the receiver the reject stands"
    );
    let log_of = |c: &Cell| -> usize {
        c.debug_column("SELECT op_id FROM ops")
            .expect(/* t */ "the log")
            .len()
    };
    let before = log_of(&receiver);
    // and there a hand retouches the rejected note: nothing lands. The
    // body — and the title too (v0.6.23) — is refused at creation, by
    // name: over a refusal that stands there is no way back by writing
    let held = |patch: &NotePatch| -> engramma_core::CellError {
        receiver.patch_note(&id, patch, "prop:user").expect_err(
            /* t */ "a write on a refused proposal is refused at creation",
        )
    };
    let err = held(&NotePatch {
        body: Some("il corpo corretto da chi ha visto solo il rifiuto".into()),
        ..Default::default()
    });
    assert!(
        matches!(err, engramma_core::CellError::ProposalRejected { .. }),
        "{err}"
    );
    let err = held(&NotePatch {
        title: Some(Some(
            "il titolo ritoccato da chi ha visto solo il rifiuto".into(),
        )),
        ..Default::default()
    });
    assert!(
        matches!(err, engramma_core::CellError::ProposalRejected { .. }),
        "{err}"
    );
    assert_eq!(log_of(&receiver), before, "a refused write writes nothing");
    assert_eq!(
        receiver
            .debug_column(&format!("SELECT status FROM notes WHERE id = '{id}'"))
            .expect(/* t */ "the status"),
        vec!["deleted".to_string()],
        "the refusal stands: the proposal is in the bin"
    );
    assert_eq!(
        receiver
            .debug_column(&format!(
                "SELECT state FROM proposals WHERE note_id = '{id}'"
            ))
            .expect(/* t */ "the queue"),
        vec!["rejected".to_string()],
        "and the queue says so"
    );
    the_derivation_agrees(
        &receiver,
        "seed 15701806038083772180: the receiver saw the proposal and the reject, and wrote nothing",
        true,
    )?;
    // then everything else lands, on both sides, and the two devices
    // read the same
    for op in writer.ops().expect(/* t */ "the log") {
        let _ = receiver.ingest_op(&op);
    }
    for op in receiver.ops().expect(/* t */ "the log") {
        let _ = writer.ingest_op(&op);
    }
    the_derivation_agrees(&receiver, "seed 15701806038083772180: settled", true)?;
    the_derivation_agrees(&writer, "seed 15701806038083772180: the writer", true)
}

/// v0.6.21 (tappa 4): the seeds of this property that history recorded,
/// fixed cases from here (the pattern of `the_revert_family_seeds_stay_green`).
#[test]
fn the_fast_path_seeds_stay_green() {
    the_hunt_seed_15701806038083772180().expect(/* t */ "the hunt's seed stays green");
    // v0.6.22 (tappe 4 and 5): the dente seeds of this property — the
    // judge of the local write falls on each (read from the dente's output)
    for (seed, dente) in the_fast_path_dente_seeds() {
        the_fast_path_equals_the_derivation_body(seed).unwrap_or_else(|e| {
            panic!("the_fast_path_equals_the_derivation (seed {seed}, the dente of {dente}): {e:?}")
        });
    }
}

/// v0.6.14 (N3): the body of `no_body_text_is_lost` in ONE case — the seed
/// derives every input through the property's own strategies
/// (`seeded_runner`). The property in the `proptest!` block
/// hands its seed to this function; a failing seed replays here.
fn no_body_text_is_lost_body(seed: u64) -> Result<(), proptest::test_runner::TestCaseError> {
    let mut runner = seeded_runner(seed);
    let (seed, devices, rounds) = ((any::<u64>()), (2_u32..=4), (12_u32..=28))
        .new_tree(&mut runner)
        .expect(/* t */ "the strategy builds its tree")
        .current();
    no_body_text_is_lost_with(seed, devices, rounds)
}

/// v0.6.14 (N3): the property's story on its inputs EXPLICITLY — the shape
/// it drew until this phase, the one in which its persisted counterexamples
/// and its declared defect were written down. The body above derives the
/// inputs from one seed (so a failing seed replays in one case); this takes
/// them as they are, for the cases history recorded.
fn no_body_text_is_lost_with(
    seed: u64,
    devices: u32,
    rounds: u32,
) -> Result<(), proptest::test_runner::TestCaseError> {
    let mut runner = FleetRunner::new(seed, devices);
    let mut saved: Vec<std::collections::HashSet<String>> = runner
        .fleet
        .cells
        .iter()
        .map(|_| std::collections::HashSet::new())
        .collect();
    for r in 0..rounds {
        runner.one_round();
        let cell_refs: Vec<&Cell> = runner.fleet.cells.iter().collect();
        if let Err(why) = judge_no_text_lost(
            &cell_refs,
            &runner.fleet.model,
            &mut saved,
            &format!("seed {seed} dev {devices} rounds {rounds} r{r}"),
        ) {
            prop_assert!(false, "{why}");
        }
    }
    runner.finish();
    let cell_refs: Vec<&Cell> = runner.fleet.cells.iter().collect();
    if let Err(why) = judge_no_text_lost(
        &cell_refs,
        &runner.fleet.model,
        &mut saved,
        &format!("seed {seed} dev {devices} rounds {rounds} tail"),
    ) {
        prop_assert!(false, "{why}");
    };
    Ok(())
}

/// v0.6.14 (N3): the body of `no_copy_closes_without_a_witness` in ONE case — the seed
/// derives every input through the property's own strategies
/// (`seeded_runner`). The property in the `proptest!` block
/// hands its seed to this function; a failing seed replays here.
fn no_copy_closes_without_a_witness_body(
    seed: u64,
) -> Result<(), proptest::test_runner::TestCaseError> {
    let mut runner = seeded_runner(seed);
    let (seed, devices, rounds) = ((any::<u64>()), (2_u32..=4), (12_u32..=28))
        .new_tree(&mut runner)
        .expect(/* t */ "the strategy builds its tree")
        .current();
    no_copy_closes_without_a_witness_with(seed, devices, rounds)
}

/// v0.6.14 (N3): the property's story on its inputs EXPLICITLY — the shape
/// it drew until this phase, the one in which its persisted counterexamples
/// and its declared defect were written down. The body above derives the
/// inputs from one seed (so a failing seed replays in one case); this takes
/// them as they are, for the cases history recorded.
fn no_copy_closes_without_a_witness_with(
    seed: u64,
    devices: u32,
    rounds: u32,
) -> Result<(), proptest::test_runner::TestCaseError> {
    let mut runner = FleetRunner::new(seed, devices);
    let mut prev: Vec<Vec<(Ulid, Ulid, Ulid)>> = runner
        .fleet
        .cells
        .iter()
        .map(open_copies_with_loser)
        .collect();
    // v0.6.5 (E2): the reopen ledger — for every copy that closed,
    // whether its close had a WITNESS and whether the set still
    // DESERVED it. A copy open at round r+1 that was closed at r is
    // a failure unless it closed undeserved (the winner-following
    // rebirth: the filters and the winner's ancestry are the one
    // closure and reopening that follow the winner — DESIGN § 4.3).
    // A WITNESSED close never reopens: the witness is an existence,
    // and with E2's fork it is monotone in the set.
    let mut closed_at: Vec<std::collections::HashMap<Ulid, (bool, bool)>> = runner
        .fleet
        .cells
        .iter()
        .map(|_| std::collections::HashMap::new())
        .collect();
    for _ in 0..rounds {
        runner.one_round();
        let now: Vec<Vec<(Ulid, Ulid, Ulid)>> = runner
            .fleet
            .cells
            .iter()
            .map(open_copies_with_loser)
            .collect();
        for (dev, (was, is)) in prev.iter().zip(&now).enumerate() {
            let held: std::collections::HashSet<Ulid> = is.iter().map(|(c, _, _)| *c).collect();
            for (copy, original, loser) in was {
                if held.contains(copy) {
                    continue;
                }
                // admitted without a D1.6 witness: the purge and the
                // lapide (their own rules), and a set that no longer
                // DESERVES the copy (a graph an out-of-order arrival
                // completed made the loser the winner, or an ancestor
                // of it — the text lives in the note itself).
                // v0.6.8 (H4): the witness is the REFERENCE's word —
                // the rule of DESIGN § 4.3 written from scratch in
                // `common`, its diff3 is diffy's — and the engine must
                // AGREE with it: a disagreement fails here, with the
                // case, before any monotonicity is judged
                let witnessed = common::reference_witness(
                    &runner.fleet.cells[dev],
                    original,
                    &loser.to_string(),
                )
                .unwrap_or(false);
                let engine = runner.fleet.cells[dev]
                    .conflict_witness_for_test(original, loser)
                    .unwrap_or(false);
                prop_assert!(
                    witnessed == engine,
                    "seed {seed}: copy {copy} — the engine and the reference \
                     disagree on the witness (engine {engine}, reference {witnessed})"
                );
                let deserved = runner.fleet.cells[dev]
                    .conflict_deserved_for_test(original, loser)
                    .unwrap_or(true);
                prop_assert!(
                    witnessed
                        || original_purged(&runner.fleet.cells[dev], original)
                        || lapide_active(&runner.fleet.cells[dev], original)
                        || !deserved,
                    "seed {seed}: copy {copy} closed without a witness"
                );
                closed_at[dev].insert(*copy, (witnessed, deserved));
            }
            // absent → present (v0.6.5, E2): a closed copy that is
            // open again — only a winner-following rebirth may come
            // back; a witnessed close never does. v0.6.7 (G2): the
            // v0.6.6 lapide exception is GONE from this direction.
            // The witness no longer depends on the lapide — a write
            // the lapide beat still attests what its author saw — so
            // a set can only grow into having a witness, never out
            // of one: the rebirth the exception used to absolve (the
            // hunt of v0.6.6, seed 3753902730771729170) is a defect
            // now, and the copies of a deleted note are the bin's
            // hidden contents anyway. The close direction keeps its
            // own lapide clause (the lapide as dominance, the
            // v0.6.5 rule).
            for (copy, _original, _) in is {
                if let Some((witnessed_close, deserved_close)) = closed_at[dev].remove(copy) {
                    prop_assert!(
                        !witnessed_close && !deserved_close,
                        "seed {seed}: copy {copy} reopened — it closed \
                         witnessed ({witnessed_close}) or deserved ({deserved_close})"
                    );
                }
            }
        }
        prev = now;
    }
    // the tail (propose, decide, maybe purge, settles) closes copies
    // too — the purge by its own dominance, the rest by witness
    runner.finish();
    let now: Vec<Vec<(Ulid, Ulid, Ulid)>> = runner
        .fleet
        .cells
        .iter()
        .map(open_copies_with_loser)
        .collect();
    for (dev, (was, is)) in prev.iter().zip(&now).enumerate() {
        let held: std::collections::HashSet<Ulid> = is.iter().map(|(c, _, _)| *c).collect();
        for (copy, original, loser) in was {
            if held.contains(copy) {
                continue;
            }
            // v0.6.8 (H4): the reference judges the tail too, and the
            // engine must agree with it
            let witnessed =
                common::reference_witness(&runner.fleet.cells[dev], original, &loser.to_string())
                    .unwrap_or(false);
            let engine = runner.fleet.cells[dev]
                .conflict_witness_for_test(original, loser)
                .unwrap_or(false);
            prop_assert!(
                witnessed == engine,
                "seed {seed}: copy {copy} — the engine and the reference \
                 disagree on the witness in the tail (engine {engine}, reference {witnessed})"
            );
            prop_assert!(
                witnessed
                    || original_purged(&runner.fleet.cells[dev], original)
                    || original_row_gone(&runner.fleet.cells[dev], original)
                    || lapide_active(&runner.fleet.cells[dev], original)
                    || !runner.fleet.cells[dev]
                        .conflict_deserved_for_test(original, loser)
                        .unwrap_or(true),
                "seed {seed}: copy {copy} closed in the tail without a witness"
            );
        }
    }
    Ok(())
}

/// v0.6.14 (N3): the counterexamples proptest persisted while the fleet
/// properties drew `(seed, devices, rounds)` separately. Their `cc` lines
/// left `convergence.proptest-regressions` — a single seed would decode
/// them into cases that never happened — and stay here instead, written
/// out, replayed through the four bodies: the same memory, readable. (The
/// declared open defect is NOT among them: its seeds never entered the
/// file — see `the_declared_defect_of_the_bin`, ignored, below.)
#[test]
fn the_regressions_of_the_tuple_era_stay_green() {
    let cases: [(u64, u32, u32); 36] = [
        (1036082753074772072, 2, 12),
        (11109694715156990406, 2, 22),
        (7136779684692326282, 2, 18),
        (6576849743356389508, 3, 24),
        (4534801786712046430, 3, 22),
        (13869188100963222214, 2, 18),
        (14335429117429864748, 2, 21),
        (12313477229222461014, 2, 28),
        (14236341178258306056, 2, 22),
        (6463025515774629240, 2, 16),
        (17094079269045823814, 3, 27),
        (16888028934669089344, 2, 19),
        (8354786356070561648, 3, 16),
        (8148618087815055854, 2, 14),
        (1631101431298205084, 2, 24),
        (1181958738532265110, 3, 23),
        (3808346592130930526, 3, 16),
        (10782023552461549766, 3, 23),
        (12328535914020248362, 4, 25),
        (1421488054822918858, 4, 17),
        (15192944291106605994, 4, 23),
        (3806138527623646080, 3, 21),
        (4946564889653177402, 3, 26),
        (9942741803736828218, 4, 24),
        (15949736314113672176, 3, 21),
        (3142143418041393536, 3, 12),
        (18395765411331687066, 4, 14),
        (704511004447704616, 2, 13),
        (3753902730771729170, 4, 20),
        (11196124333436581516, 3, 20),
        (2788425701518801064, 4, 24),
        (6770163031176974400, 3, 13),
        (3695505122594015908, 2, 27),
        (9683753651273141986, 4, 21),
        (16743842670308237750, 2, 21),
        (16078125341432563140, 3, 22),
    ];
    for (seed, devices, rounds) in cases {
        the_fleet_converges_with(seed, devices, rounds)
            .unwrap_or_else(|e| panic!("the_fleet_converges ({seed}, {devices}, {rounds}): {e:?}"));
        every_copy_equals_its_reconstruction_with(seed, devices, rounds)
            .unwrap_or_else(|e| panic!("every_copy… ({seed}, {devices}, {rounds}): {e:?}"));
        no_copy_closes_without_a_witness_with(seed, devices, rounds)
            .unwrap_or_else(|e| panic!("no_copy… ({seed}, {devices}, {rounds}): {e:?}"));
        no_body_text_is_lost_with(seed, devices, rounds)
            .unwrap_or_else(|e| panic!("no_body_text… ({seed}, {devices}, {rounds}): {e:?}"));
    }
}

/// v0.6.14 (N3): the defect the suite declared OPEN since the v0.6.8 — «una
/// perdita di testo esposta dal cestino» — is CLOSED, and nobody had
/// noticed for five phases: the recorded case was never replayed. With
/// the bodies taking one seed, the declared seeds (which were the first
/// element of a `(seed, devices, rounds)` triple) stopped meaning
/// anything on their own — so the triples were recovered on the tag of
/// the declaration and replayed tag by tag (`_with`, the explicit twin
/// of the body):
///
/// | tag | `6467221993839934612` (3 dispositivi, 18 giri) | `9368190224066329310` (2 dispositivi, 28 giri) |
/// |---|---|---|
/// | fase-v0.6.8 | CADE | CADE |
/// | fase-v0.6.9 … fase-v0.6.13 | passa | passa |
///
/// It stopped falling with the v0.6.9 and stayed «declared» because the
/// hunts never met it again (five at 20 000 cases) and nothing replayed
/// the record. The cause was not diagnosed here: closing it is not this
/// phase's work. The two cases are a fixed regression, as the seeds of
/// the v0.6.12 became with the v0.6.13; `open-defects.txt` is gone with
/// the last row, as its gate prescribed.
#[test]
fn the_declared_defect_of_v068_stays_closed() {
    no_body_text_is_lost_with(6_467_221_993_839_934_612, 3, 18).expect(
        /* t */ "«la perdita di testo esposta dal cestino» resta chiusa (v0.6.9)",
    );
    no_body_text_is_lost_with(9_368_190_224_066_329_310, 2, 28).expect(
        /* t */ "«la perdita di testo esposta dal cestino» resta chiusa (v0.6.9)",
    );
}

/// v0.6.23 (tappa 1): the defect the v0.6.22 DECLARED OPEN on the seed
/// `13103449842763331214` of `the_fast_path_equals_the_derivation`
/// (`open-defects.txt`; REPORT v0.6.22, «Da non dimenticare») — by hand, on
/// the public API, a test of the suite since this phase (while the defect
/// was only declared it ran `--ignored`). **It is red on the engine of the
/// v0.6.22**: the correction is the phase's.
///
/// The story, as the engine reads it. A note is born from a proposal the
/// user accepts. TWO HUMAN HANDS race on the body, the same base:
/// `user@mcp:…` on device 0 — a human hand through an MCP label: `user@` is
/// human to the engine, so the first race is decided by the CLOCK, not by
/// the class — and `user` on device 1, a little later. The later wins; the
/// other text lives in an open copy. Then an AGENT (`device-0`) rewrites the
/// body leaning on the visible head, the human's text it reads. The write
/// answers Ok, and the conflict is computed again:
///
/// | write | who | class | base | what it is, after the agent's write |
/// |---|---|---|---|---|
/// | R | `user@mcp:etichetta-0` | human | the accept | a head: key (human, K+100) |
/// | H | `user` | human | the accept | no head any more — N descends from it |
/// | N | `device-0` | agent | H | a head: key (agent, K+200) |
///
/// The key of a head reads the author of the HEAD alone (`conflicts::key_of`):
/// N carries nothing of H, the human word it leans on, and R — the hand H
/// had beaten — beats it by class. So the note goes back to R; N's text is
/// born in a copy in quarantine; H's text, the winner a moment before, is in
/// no note and in no copy (its copy is closed by the witness «N saw it»);
/// `verify` is green: the wrong state is the one the rule derives. In the
/// fleet (the declared seed) the new text is not even in a copy: it equals
/// the body at the fork, and the filters of the birth drop it.
///
/// The demand (the rule the phase proposes): a head is as strong as the
/// strongest word of its line, below the fork with its rival — N beats R
/// because H beats R. So the agent's write over the human line is the body
/// of the note; R's text, which nobody saw, is still an open copy; H's text
/// stays in the register (`history` lists it: the agent read it and wrote
/// on — the sequential edit of R1, not a loss). The same on every device.
#[test]
fn the_declared_defect_of_v0622_an_agent_write_over_the_human_line() {
    use engramma_core::cell::proposals::{DecisionInput, ProposalInput, ProposalMode};
    use std::sync::atomic::Ordering;
    const K: u64 = common::K;
    const HUMAN: &str = "prima\ngiallo\nterza";
    const OTHER_HAND: &str = "prima\nrosso\nterza";
    const AGENT: &str = "prima\nblu\nterza";
    let init = common::shared_init("v0622-agent-over-human");
    let (c0, w0) = common::cell_with("aoh0");
    let (c1, w1) = common::cell_with("aoh1");
    let (c2, w2) = common::cell_with("aoh2");
    let cells = [c0.clone(), c1.clone(), c2.clone()];
    for c in &cells {
        c.ingest_op(&init).expect(/* t */ "the init");
    }
    let settle = || {
        for _ in 0..2 {
            for a in 0..3 {
                for b in 0..3 {
                    if a != b {
                        let held: std::collections::BTreeSet<String> = cells[b]
                            .debug_column("SELECT op_id FROM ops")
                            .expect(/* t */ "the log")
                            .into_iter()
                            .collect();
                        for op in cells[a].ops().expect(/* t */ "the log") {
                            if !held.contains(&op.op_id.to_string()) {
                                cells[b]
                                    .ingest_op(&op)
                                    .unwrap_or_else(|e| panic!("ingest {:?}: {e}", op.kind));
                            }
                        }
                    }
                }
            }
        }
    };
    let patch = |c: &Cell, x: &Ulid, text: &str, actor: &str| {
        c.patch_note(
            x,
            &NotePatch {
                body: Some(text.into()),
                ..Default::default()
            },
            actor,
        )
        .expect(/* t */ "the write answers Ok")
    };
    // the bodies of the open copies of `x`, as a read by id sees them
    let open_bodies = |c: &Cell, x: &Ulid| -> Vec<String> {
        c.conflicts()
            .expect(/* t */ "the copies")
            .iter()
            .filter(|info| info.original_id == *x)
            .filter_map(|info| c.conflict(&info.copy_id).ok())
            .filter_map(|d| d.copy_body)
            .collect()
    };
    // the note is born from a proposal the user accepts
    w2.store(K + 10, Ordering::SeqCst);
    c2.set_policy(serde_json::json!({ "write": "propose" }), "user")
        .expect(/* t */ "the policy");
    w2.store(K + 20, Ordering::SeqCst);
    let x = c2
        .propose(
            &ProposalInput {
                note: common::base_note(7781, "la proposta"),
                mode: ProposalMode::New,
                client: Some("test".into()),
                reason: Some("perché".into()),
            },
            "mcp:prop",
            &engramma_core::cell::proposals::ProposeContext::default(),
        )
        .expect(/* t */ "the proposal")
        .id
        .expect(/* t */ "the proposed note");
    w2.store(K + 30, Ordering::SeqCst);
    c2.decide(
        &x,
        &DecisionInput {
            action: engramma_core::cell::proposals::DecisionAction::Accept { edited: None },
            reason: None,
            review: None,
        },
        "user@2",
    )
    .expect(/* t */ "the accept");
    settle();
    // two HUMAN hands race on the body, the same base: one through an MCP
    // label (device 0), one plain (device 1) — the later by the clock wins
    w0.store(K + 100, Ordering::SeqCst);
    patch(&c0, &x, OTHER_HAND, "user@mcp:etichetta-0");
    w1.store(K + 110, Ordering::SeqCst);
    patch(&c1, &x, HUMAN, "user");
    settle();
    assert_eq!(
        c0.get(&x).expect(/* t */ "the note").body,
        HUMAN,
        "the later human hand wins: the note shows the human's text"
    );
    assert!(
        open_bodies(&c0, &x).iter().any(|b| b == OTHER_HAND),
        "the other human hand's text is an open copy: {:?}",
        open_bodies(&c0, &x)
    );
    // an AGENT rewrites the body leaning on the human's text (the visible
    // head): the write answers Ok
    w0.store(K + 200, Ordering::SeqCst);
    patch(&c0, &x, AGENT, "device-0");
    // THE DEMAND: the agent's write over the human line is the note — the
    // text it leans on was the strongest word of its line
    let shown = c0.get(&x).expect(/* t */ "the note").body;
    let copies = open_bodies(&c0, &x);
    assert!(
        shown == AGENT,
        "the agent's write over the human line is not the body of the note: \
         the note shows {shown:?}, the copies hold {copies:?}"
    );
    assert!(
        copies.iter().any(|b| b == OTHER_HAND),
        "the human hand nobody saw keeps its open copy: {copies:?}"
    );
    // and after the sync, on every device, with `verify` green
    settle();
    for (d, c) in cells.iter().enumerate() {
        assert_eq!(
            c.get(&x).expect(/* t */ "the note").body,
            AGENT,
            "device {d}: the note shows the agent's write"
        );
        assert!(
            open_bodies(c, &x).iter().any(|b| b == OTHER_HAND),
            "device {d}: the other human hand's text is an open copy: {:?}",
            open_bodies(c, &x)
        );
        assert!(
            c.verify().expect(/* t */ "verify").ok(),
            "device {d}: verify sees something: {:?}",
            c.verify().expect(/* t */ "verify").mismatch
        );
    }
    // the human's text the agent built on stays in the register
    assert!(
        c0.history(&x)
            .expect(/* t */ "the history")
            .iter()
            .any(|e| e.note.body == HUMAN),
        "history lists the human's text the agent built on"
    );
}

/// v0.6.23 (tappa 1): the case that tells rule (B) from rule (A) — green
/// on the engine of the v0.6.22, and it must STAY green under the
/// correction. A human writes twice on one line (H2, then H); another human
/// hand, on another device, writes Y blind to H — newer than H by the
/// clock; and an agent writes X over H, before Y lands. Two demands.
///
/// 1. Right after X, on the device that wrote it: the note shows X — an
///    agent's write over the human head is the note (the case the judge
///    `Fleet::the_agent_over_the_human_head_is_the_note` carries).
/// 2. After the sync: Y wins. Y is a HUMAN word newer than every human word
///    on X's line — D2: the human hand beats the agent, even when the
///    agent's write is later by the clock. X's text is an open copy, in
///    quarantine; H's text is in the register (X's author read it).
///
/// A class read from the head's line UP TO THE FORK WITH ITS RIVAL (rule
/// (A)) makes X human by inheritance from H — and, newer than Y by the
/// clock, the winner: an agent's word over a human word newer than the one
/// it leans on. A head as strong as the STRONGEST word of its line (rule
/// (B), the rule the phase proposes) keeps X as strong as H — and Y beats H.
#[test]
fn a_newer_human_word_beats_an_agent_follow_up_on_an_older_one() {
    use std::sync::atomic::Ordering;
    const K: u64 = common::K;
    const H2: &str = "prima\nrosso\nterza";
    const H: &str = "prima\ngiallo\nterza";
    const Y: &str = "prima\nverde\nterza";
    const X: &str = "prima\nblu\nterza";
    let init = common::shared_init("v0623-newer-human-word");
    let (c0, w0) = common::cell_with("nhw0");
    let (c1, w1) = common::cell_with("nhw1");
    let cells = [c0.clone(), c1.clone()];
    for c in &cells {
        c.ingest_op(&init).expect(/* t */ "the init");
    }
    let settle = || {
        for _ in 0..2 {
            for (a, b) in [(0, 1), (1, 0)] {
                let held: std::collections::BTreeSet<String> = cells[b]
                    .debug_column("SELECT op_id FROM ops")
                    .expect(/* t */ "the log")
                    .into_iter()
                    .collect();
                for op in cells[a].ops().expect(/* t */ "the log") {
                    if !held.contains(&op.op_id.to_string()) {
                        cells[b]
                            .ingest_op(&op)
                            .unwrap_or_else(|e| panic!("ingest {:?}: {e}", op.kind));
                    }
                }
            }
        }
    };
    let patch = |c: &Cell, x: &Ulid, text: &str, actor: &str| {
        c.patch_note(
            x,
            &NotePatch {
                body: Some(text.into()),
                ..Default::default()
            },
            actor,
        )
        .expect(/* t */ "the write answers Ok")
    };
    let open_bodies = |c: &Cell, x: &Ulid| -> Vec<String> {
        c.conflicts()
            .expect(/* t */ "the copies")
            .iter()
            .filter(|info| info.original_id == *x)
            .filter_map(|info| c.conflict(&info.copy_id).ok())
            .filter_map(|d| d.copy_body)
            .collect()
    };
    w0.store(K + 10, Ordering::SeqCst);
    let n = common::base_note(7782, "il corpo");
    c0.put_note(&n, "user").expect(/* t */ "the note");
    settle();
    // the human writes twice on one line
    w0.store(K + 20, Ordering::SeqCst);
    patch(&c0, &n.id, H2, "user");
    settle();
    w0.store(K + 30, Ordering::SeqCst);
    patch(&c0, &n.id, H, "user");
    // another human hand, on device 1, blind to H: newer than H by the clock
    w1.store(K + 40, Ordering::SeqCst);
    patch(&c1, &n.id, Y, "user");
    // the agent, on device 0, over H — before Y lands
    w0.store(K + 50, Ordering::SeqCst);
    patch(&c0, &n.id, X, "device-0");
    assert_eq!(
        c0.get(&n.id).expect(/* t */ "the note").body,
        X,
        "right after the agent's write over the human head the note shows it"
    );
    // after the sync: the newer human word wins, the agent's text is a copy
    settle();
    for (d, c) in cells.iter().enumerate() {
        assert_eq!(
            c.get(&n.id).expect(/* t */ "the note").body,
            Y,
            "device {d}: a human word newer than every human word of the agent's line wins"
        );
        assert!(
            open_bodies(c, &n.id).iter().any(|b| b == X),
            "device {d}: the agent's text is an open copy: {:?}",
            open_bodies(c, &n.id)
        );
        assert!(
            c.verify().expect(/* t */ "verify").ok(),
            "device {d}: verify sees something: {:?}",
            c.verify().expect(/* t */ "verify").mismatch
        );
    }
}
