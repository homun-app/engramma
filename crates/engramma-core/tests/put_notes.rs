// SPDX-License-Identifier: Apache-2.0

//! v0.6.21 (F3): `Cell::put_notes` — a lot of notes in ONE transaction, the
//! backfill of a history (Homun's `backfillStory`: ten thousand messages,
//! one `put` at a time today).
//!
//! The contract is `put`'s for every note of the lot: a deterministic id, a
//! note that exists is rewritten and never duplicated, one operation per
//! note with its own identity. An invalid note fails the WHOLE lot and
//! nothing is written; the error says which note it was. An id the lot
//! carries twice refuses it too: one id, one writing.
//!
//! And the property «a lot equals the sequence of its `put`»: two cells
//! with the same init and the same clock, a signer armed on both, one fed
//! the lot, the other the same notes one at a time — the same state, the
//! same `verify`, the same log (one name for both cells: the mint gives
//! the same ids and the same salts, and the clock the same HLCs). Behind
//! the lot, a past where some notes carry a conflict: another device
//! wrote them at the same time.

use common::{K, base_note, cell_with, shared_init};
use engramma_core::cell::ops::{Op, OpKind, OpParts, Signer, make_op};
use engramma_core::format::{Note, Status};
use engramma_core::hlc::Hlc;
use engramma_core::{CellError, PutReport};
use proptest::prelude::*;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use ulid::Ulid;

mod common;

/// A note of the lot: `id` names it, the body and the tags vary.
fn lot_note(id: u32, body: &str, tags: &[&str]) -> Note {
    let mut note = base_note(id, body);
    note.tags = tags.iter().map(|t| t.to_string()).collect();
    note
}

fn how_many_notes(cell: &engramma_core::Cell) -> usize {
    cell.debug_column("SELECT id FROM notes")
        .expect(/* t */ "the notes")
        .len()
}

fn how_many_ops(cell: &engramma_core::Cell) -> usize {
    cell.ops().expect(/* t */ "the log").len()
}

/// The version of a note, as the cell holds it (the core's `Note` does
/// not carry it; the binding's view does).
fn version_of(cell: &engramma_core::Cell, id: &Ulid) -> i64 {
    cell.debug_column(&format!(
        "SELECT CAST(version AS TEXT) FROM notes WHERE id = '{id}'"
    ))
    .expect(/* t */ "the version")
    .first()
    .and_then(|v| v.parse().ok())
    .expect(/* t */ "the note is there")
}

/// A deterministic test signer (the one of `identity.rs`): a MAC of the
/// device key over the message, enough to see that an operation of a lot
/// is signed like one of the sequence.
struct FakeSigner {
    key: [u8; 32],
}

impl Signer for FakeSigner {
    fn device_id(&self) -> String {
        "fake".into()
    }
    fn sign(&self, msg: &[u8]) -> String {
        let mut h = blake3::Hasher::new();
        h.update(b"fake-signer");
        h.update(&self.key);
        h.update(msg);
        h.finalize().to_hex().to_string()
    }
    fn verify(device: &str, _msg: &[u8], _sig: &str) -> bool
    where
        Self: Sized,
    {
        device == "fake"
    }
}

fn armed(cell: &engramma_core::Cell) {
    cell.set_signer(Arc::new(FakeSigner { key: [7_u8; 32] }))
        .expect(/* t */ "the signer");
}

/// Two cells with the same init, a hand-set clock and the signer armed.
/// The SAME name for both: the cells live in two folders, and the name
/// drives the clock's node and the mint — so the two mint the same ids
/// and the same salts, operation for operation, and their digests compare.
fn two_cells(tag: &str) -> (common::Kept, common::Kept) {
    let init = shared_init(tag);
    let (a, wa) = cell_with(tag);
    let (b, wb) = cell_with(tag);
    a.ingest_op(&init).expect(/* t */ "init");
    b.ingest_op(&init).expect(/* t */ "init");
    armed(&a);
    armed(&b);
    wa.store(K + 1, Ordering::SeqCst);
    wb.store(K + 1, Ordering::SeqCst);
    (a, b)
}

fn the_cell_verifies(cell: &engramma_core::Cell) {
    let report = cell.verify().expect(/* t */ "verify");
    assert!(report.ok(), "{:?}", report.mismatch);
}

#[test]
fn a_lot_writes_every_note_with_an_operation_of_its_own() {
    let (a, b) = two_cells("lot-nuove");
    let lot = [
        lot_note(1, "alpha", &["x"]),
        lot_note(2, "beta", &["y"]),
        lot_note(3, "gamma", &[]),
    ];
    let report = a.put_notes(&lot, "user").expect(/* t */ "the lot");
    assert_eq!(
        report,
        PutReport {
            notes: 3,
            created: 3,
            rewritten: 0
        }
    );
    // one operation per note, signed, as three `put` would write
    let ops = a.ops().expect(/* t */ "the log");
    assert_eq!(ops.len(), how_many_ops(&b) + 3);
    assert!(ops.iter().skip(1).all(|op| op.sig.is_some()));
    for note in &lot {
        let read = a.get(&note.id).expect(/* t */ "the note is there");
        assert_eq!(read.body, note.body);
        assert_eq!(version_of(&a, &note.id), 1);
    }
    the_cell_verifies(&a);
}

#[test]
fn a_lot_rewrites_and_never_duplicates() {
    let (a, _) = two_cells("lot-riscritture");
    let first = [lot_note(1, "alpha", &["x"]), lot_note(2, "beta", &[])];
    a.put_notes(&first, "user").expect(/* t */ "the first lot");
    let again = [
        lot_note(1, "alpha due", &["x", "z"]),
        lot_note(2, "beta due", &[]),
        lot_note(3, "gamma", &[]),
    ];
    let report = a.put_notes(&again, "user").expect(/* t */ "the second lot");
    assert_eq!(
        report,
        PutReport {
            notes: 3,
            created: 1,
            rewritten: 2
        }
    );
    assert_eq!(how_many_notes(&a), 3, "no duplicate was born");
    assert_eq!(a.get(&first[0].id).expect(/* t */ "1").body, "alpha due");
    assert_eq!(version_of(&a, &first[0].id), 2);
    assert_eq!(a.get(&first[1].id).expect(/* t */ "2").body, "beta due");
    assert_eq!(version_of(&a, &first[1].id), 2);
    the_cell_verifies(&a);
}

/// v0.6.21, tappa 3: a lot that carries an id twice is REFUSED, whole —
/// the error names the id and the two positions, and nothing is written.
/// Such a lot could not keep `put`'s contract: the second writing is one
/// operation on a note the first one just created, and the note would
/// keep what the lot decides, not what the caller wrote second. The same
/// id in TWO lots is a rewrite, as `put` writes it.
#[test]
fn an_id_twice_in_a_lot_refuses_the_lot_and_nothing_is_written() {
    let (a, _) = two_cells("lot-doppia");
    let good = lot_note(1, "alpha", &[]);
    a.put_note(&good, "user")
        .expect(/* t */ "one note, to count from");
    let notes_before = how_many_notes(&a);
    let ops_before = how_many_ops(&a);
    // the positions count from 1: here the second and the fourth
    let lot = [
        lot_note(2, "gamma", &[]),
        lot_note(3, "beta", &[]),
        lot_note(4, "delta", &[]),
        lot_note(3, "beta di nuovo", &[]),
    ];
    let err = a
        .put_notes(&lot, "user")
        .expect_err(/* t */ "the lot fails");
    let CellError::Invalid(said) = &err else {
        panic!("the refusal is Invalid: {err:?}");
    };
    assert_eq!(
        said,
        &format!("note {} is in the lot twice: positions 2 and 4", lot[1].id)
    );
    assert_eq!(how_many_notes(&a), notes_before, "nothing was written");
    assert_eq!(how_many_ops(&a), ops_before, "not an operation");
    the_cell_verifies(&a);
    // the same id in two lots is a rewrite, as `put` writes it
    a.put_notes(&[lot_note(2, "gamma", &[])], "user")
        .expect(/* t */ "the first lot");
    let report = a
        .put_notes(&[lot_note(2, "gamma due", &[])], "user")
        .expect(/* t */ "the second lot");
    assert_eq!(report.rewritten, 1);
    assert_eq!(a.get(&lot[0].id).expect(/* t */ "2").body, "gamma due");
    the_cell_verifies(&a);
}

#[test]
fn an_invalid_note_fails_the_whole_lot_and_nothing_is_written() {
    let (a, _) = two_cells("lot-invalida");
    let good = lot_note(1, "alpha", &[]);
    a.put_note(&good, "user")
        .expect(/* t */ "one note, to count from");
    let notes_before = how_many_notes(&a);
    let ops_before = how_many_ops(&a);
    let mut bad = lot_note(2, "beta", &[]);
    bad.status = Status::Deleted;
    let lot = [lot_note(3, "gamma", &[]), bad, lot_note(4, "delta", &[])];
    let err = a
        .put_notes(&lot, "user")
        .expect_err(/* t */ "the lot fails");
    let said = err.to_string();
    assert!(
        said.contains(&lot[1].id.to_string()),
        "the error names the note at fault: {said}"
    );
    assert!(
        !said.contains(&lot[0].id.to_string()) && !said.contains(&lot[2].id.to_string()),
        "and not another: {said}"
    );
    assert_eq!(how_many_notes(&a), notes_before, "nothing was written");
    assert_eq!(how_many_ops(&a), ops_before, "not an operation");
    the_cell_verifies(&a);
}

#[test]
fn an_empty_lot_writes_nothing() {
    let (a, _) = two_cells("lot-vuota");
    let ops_before = how_many_ops(&a);
    let report = a.put_notes(&[], "user").expect(/* t */ "nothing");
    assert_eq!(report, PutReport::default());
    assert_eq!(how_many_ops(&a), ops_before);
}

/// The lot's shape: how many notes of the pool are already there, which
/// of them carry a CONFLICT (another device wrote them at the same time),
/// and the lot itself — `(id, body, with a tag)` for every note of it,
/// each id once (a lot that carries an id twice is refused:
/// `an_id_twice_in_a_lot_refuses_the_lot_and_nothing_is_written`).
type LotInput = (usize, Vec<bool>, Vec<(u32, u8, bool)>);

/// The lot's shape for a seed: a pool of ids (so the lot mixes creations
/// and rewrites), bodies and tags from a small set, and a past where some
/// notes forked — a forked note is the one whose visible head is not its
/// newest operation, the shape a derivation at the end has to get right.
/// The ids are drawn with replacement and the first drawing of each one
/// stays, so the lot comes in any order and any size.
fn a_lot() -> impl Strategy<Value = LotInput> {
    (
        0_usize..6,
        prop::collection::vec(any::<bool>(), 0..6),
        prop::collection::vec((1_u32..13, 0_u8..4, any::<bool>()), 1..40).prop_map(|drawn| {
            let mut ids: Vec<u32> = Vec::new();
            drawn
                .into_iter()
                .filter(|(id, _, _)| {
                    if ids.contains(id) {
                        false
                    } else {
                        ids.push(*id);
                        true
                    }
                })
                .collect()
        }),
    )
}

/// Another device's writing of note `i`, concurrent with its first one:
/// the same base (none — it did not see the first), its own clock and
/// its own hand-minted identity, unsigned like the suite's init.
fn the_other_device_writes(i: u32) -> Op {
    let h = blake3::hash(format!("fork/{i}").as_bytes());
    let b = h.as_bytes();
    let mut randomness: u128 = 0;
    for x in &b[..10] {
        randomness = (randomness << 8) | u128::from(*x);
    }
    let mut salt = [0_u8; 16];
    salt.copy_from_slice(&b[10..26]);
    let note = base_note(i, &format!("il corpo concorrente di {i}"));
    make_op(OpParts {
        op_id: Ulid::from_parts(K + 10 * i as u64 + 5, randomness),
        hlc: Hlc {
            physical_ms: K + 10 * i as u64 + 5,
            counter: 0,
            node: "b00000000000x".into(),
        },
        actor: "device-b".into(),
        kind: OpKind::PutNote,
        note_id: Some(note.id),
        base: None,
        body: serde_json::json!({ "note": note.to_json() }),
        salt: salt.to_vec(),
        device: None,
        sig: None,
    })
    .expect(/* t */ "the concurrent writing")
}

/// The lot as notes.
fn notes_of(lot: &[(u32, u8, bool)]) -> Vec<Note> {
    lot.iter()
        .map(|&(id, body, tag)| {
            lot_note(
                id,
                &format!("il corpo {id} numero {body}"),
                if tag { &["x"] } else { &[] },
            )
        })
        .collect()
}

/// Where an operation's `base` points in its own log: the index of the
/// operation whose `content_hash` it names (`None` for no base).
fn base_positions(ops: &[Op]) -> Vec<Option<usize>> {
    ops.iter()
        .map(|op| {
            op.base
                .as_ref()
                .and_then(|b| ops.iter().position(|o| o.content_hash == *b))
        })
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]
    #[test]
    fn a_lot_equals_the_sequence_of_its_puts(seed in any::<u64>()) {
        a_lot_equals_the_sequence_of_its_puts_body(seed)?;
    }
}

/// v0.6.14 (N3): the body of `a_lot_equals_the_sequence_of_its_puts` in ONE
/// case — the seed derives every input through the property's own
/// strategies (`seeded_runner`). The property in the `proptest!` block
/// hands its seed to this function; a failing seed replays here.
fn a_lot_equals_the_sequence_of_its_puts_body(
    seed: u64,
) -> Result<(), proptest::test_runner::TestCaseError> {
    let mut runner = seeded_runner(seed);
    let (past, forked, lot) = a_lot()
        .boxed()
        .new_tree(&mut runner)
        .expect(/* t */ "the strategy builds its tree")
        .current();
    the_lot_equals_the_sequence(past, &forked, &notes_of(&lot))
}

/// The property on its inputs: the first `past` notes of the pool are
/// already there (written one at a time on both cells, and some of them
/// forked by another device's concurrent writing); A takes the lot, B
/// the same notes one at a time.
fn the_lot_equals_the_sequence(
    past: usize,
    forked: &[bool],
    lot: &[Note],
) -> Result<(), proptest::test_runner::TestCaseError> {
    // the same name for both (see `two_cells`): the lot and the sequence
    // mint the same ids, so the two logs are the same register
    let (a, wa) = cell_with("seq");
    let (b, wb) = cell_with("seq");
    let init = shared_init("lot-sequenza");
    a.ingest_op(&init).expect(/* t */ "init");
    b.ingest_op(&init).expect(/* t */ "init");
    armed(&a);
    armed(&b);
    for i in 1..=past {
        let note = lot_note(i as u32, &format!("il corpo {i} di prima"), &[]);
        wa.store(K + 10 * i as u64, Ordering::SeqCst);
        wb.store(K + 10 * i as u64, Ordering::SeqCst);
        a.put_note(&note, "user").expect(/* t */ "the past, on A");
        b.put_note(&note, "user").expect(/* t */ "the past, on B");
        if forked.get(i - 1).copied().unwrap_or(false) {
            let other = the_other_device_writes(i as u32);
            a.ingest_op(&other).expect(/* t */ "the fork, on A");
            b.ingest_op(&other).expect(/* t */ "the fork, on B");
        }
    }
    // the same wall for the lot and for the sequence: every operation
    // ticks the clock once
    wa.store(K + 1_000, Ordering::SeqCst);
    wb.store(K + 1_000, Ordering::SeqCst);
    let report = a.put_notes(lot, "user").expect(/* t */ "the lot");
    prop_assert_eq!(report.notes, lot.len());
    for note in lot {
        b.put_note(note, "user").expect(/* t */ "the sequence");
    }
    // the state
    prop_assert_eq!(
        a.replicated_digest().expect(/* t */ "A"),
        b.replicated_digest().expect(/* t */ "B"),
        "the lot and the sequence left two states"
    );
    for cell in [&a, &b] {
        let report = cell.verify().expect(/* t */ "verify");
        prop_assert!(report.ok(), "verify: {:?}", report.mismatch);
    }
    // the log: the same operations — the ids and the salts are the same
    // here (one mint for both) — and the same chain of bases
    let ops_a = a.ops().expect(/* t */ "A");
    let ops_b = b.ops().expect(/* t */ "B");
    prop_assert_eq!(ops_a.len(), ops_b.len(), "as many operations");
    for (x, y) in ops_a.iter().zip(&ops_b) {
        prop_assert_eq!(x.kind.as_str(), y.kind.as_str());
        prop_assert_eq!(&x.actor, &y.actor);
        prop_assert_eq!(x.note_id, y.note_id);
        prop_assert_eq!(&x.hlc, &y.hlc, "one tick per operation, on both");
        prop_assert_eq!(&x.device, &y.device, "the same author");
        prop_assert_eq!(&x.body, &y.body, "the payload is the same");
        // signed alike: the `Init` and the other device's hand-minted
        // writings are unsigned by construction, the armed signer's are not
        prop_assert_eq!(x.sig.is_some(), y.sig.is_some(), "signed alike");
    }
    // the lot's own operations are the last of the log, and every one
    // carries its signature — one identity and one signature per note
    let own = &ops_a[ops_a.len() - lot.len()..];
    prop_assert!(
        own.iter().all(|op| op.sig.is_some()),
        "an operation of the lot is signed"
    );

    prop_assert_eq!(
        base_positions(&ops_a),
        base_positions(&ops_b),
        "the bases name the same operations"
    );
    prop_assert!(
        ops_a
            .iter()
            .all(|op| matches!(op.kind, OpKind::Init | OpKind::PutNote)),
        "nothing else was written"
    );
    Ok(())
}

/// The suite's deterministic runner (v0.6.14, N3): the seed alone drives
/// every strategy, so a failing seed replays in one case.
fn seeded_runner(seed: u64) -> proptest::test_runner::TestRunner {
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
