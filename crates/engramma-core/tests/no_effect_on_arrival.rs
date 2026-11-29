// SPDX-License-Identifier: Apache-2.0

//! v0.6.22: an operation valid where it was written LANDS EVERYWHERE.
//!
//! The state of a copy is a function of the SET of its operations
//! (DESIGN §4.3.1), and an operation that finds another context on
//! arrival — a note another device accepted, a state that moved, an edge
//! already gone — becomes an operation WITHOUT EFFECT: it stays in the
//! log, nothing moves. It is never REFUSED: a refusal leaves two devices
//! with two logs, and `verify` is green on both, because each log
//! verifies against its own replay.
//!
//! On the engine of the v0.6.21 the arrival refused exactly those
//! operations — `apply_*` answers `Invalid`, `Cell::ingest_op` rolls the
//! whole transaction back, the operation never enters that device's log
//! — and the device that wrote it keeps sending it at every sync. The
//! cases below are the class (b) of the phase's inventory (REPORT): each
//! one is two devices written by hand, and each one falls until the
//! correction lands. What every case demands:
//!
//! 1. the arrival lands (`refused` is empty) — the precondition is
//!    checked at CREATION, on the device that writes, with today's error;
//! 2. the two devices hold the same operations and the same state, which
//!    is the state of a copy that received everything in total order,
//!    and `verify` is green on both;
//! 3. the operation loses ONLY the effect the context does not allow,
//!    never the text (the reviewer's rule): a confirm, a status or an
//!    accept that has nothing to move stays without effect; a rewrite
//!    brings its body and keeps the state it finds; a patch lands with
//!    its fields, minus the state the context keeps; an operation with
//!    two halves (a `supersede`, a `decide`, a `revert`) skips the half
//!    the context does not allow and lands the other — the new note of
//!    a supersede is born and lives;
//! 4. a NEW operation of the same kind, written where the context moved,
//!    is refused at creation with today's words — the binding reads them
//!    (`lib.rs`: «the note is not in quarantine», `CONFLICT`).
//!
//! The second group is the class (c): what waits, because its note, its
//! edge or its proposal is not here yet — and the one that did not wait,
//! a `restore` whose photograph had not arrived. Those tests guard the
//! correction: a missing object waits, it never becomes «an operation
//! without effect», and the wait is never mute (`Cell::waiting`, shown
//! by `engramma sync status`).
//!
//! The third group is the same theme on the lapide: a header-only patch
//! or a status that did not see a lapide used to bring the note back on
//! every copy. They follow the rule the body always had — the lapide
//! wins — and what was written over the lapide the writer holds still
//! reopens it. The rule became ONE and exact on the way (the judge of
//! the fleet found three more shapes of the same hole, all already in
//! the v0.6.21): the line a writer must have chained on starts at the
//! NEWEST lapide — a `delete_note`, or the reject of a proposal — never
//! at an older one.

mod common;

use engramma_core::cell::ops::{Op, OpKind};
use engramma_core::cell::proposals::{
    DecisionAction, DecisionInput, ProposalInput, ProposalMode, ProposeContext,
};
use engramma_core::{Cell, CellError, Confidence, NotePatch, Status, Waiting};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use ulid::Ulid;

/// The common stage's fixed clock.
use common::K;

/// Two devices, one cell: the shared init on both, and on A the policy
/// that takes proposals — B receives it. Every clock and every id is
/// chosen by the case (`common::cell_with`): a write at `K + n` sorts,
/// in the total order, after every write at `K + m` with `m < n`,
/// whoever wrote it.
struct Devices {
    a: common::Kept,
    b: common::Kept,
    wa: Arc<AtomicU64>,
    wb: Arc<AtomicU64>,
}

fn two_devices(tag: &str) -> Devices {
    let init = common::shared_init(tag);
    let (a, wa) = common::cell_with(&format!("{tag}a"));
    let (b, wb) = common::cell_with(&format!("{tag}b"));
    for d in [&a, &b] {
        d.ingest_op(&init).expect(/* t */ "the init");
    }
    a.set_policy(serde_json::json!({ "write": "propose" }), "user")
        .expect(/* t */ "the policy");
    assert!(deliver(&a, &b).is_empty(), "the policy lands on B");
    Devices { a, b, wa, wb }
}

/// One delivery, `from` → `to`: everything `from` holds and `to` lacks.
/// Back come the refusals, one line each — empty when all landed.
fn deliver(from: &Cell, to: &Cell) -> Vec<String> {
    let held: BTreeSet<String> = to
        .debug_column("SELECT op_id FROM ops")
        .expect(/* t */ "the log")
        .into_iter()
        .collect();
    let mut refused = Vec::new();
    for op in from.ops().expect(/* t */ "the log") {
        if held.contains(&op.op_id.to_string()) {
            continue;
        }
        if let Err(e) = to.ingest_op(&op) {
            refused.push(format!("`{}` {}: {e}", op.kind.as_str(), op.op_id));
        }
    }
    refused
}

/// A sync of the two devices, both ways; each refusal names its device.
fn sync(d: &Devices) -> Vec<String> {
    let mut out = Vec::new();
    for r in deliver(&d.a, &d.b) {
        out.push(format!("device B refused {r}"));
    }
    for r in deliver(&d.b, &d.a) {
        out.push(format!("device A refused {r}"));
    }
    out
}

fn op_set(c: &Cell) -> BTreeSet<String> {
    c.debug_column("SELECT op_id FROM ops")
        .expect(/* t */ "the log")
        .into_iter()
        .collect()
}

/// The two devices hold ONE state: the same operations, the same
/// replicated state — the state of a copy that received everything in
/// total order — and `verify` green on both.
fn one_state(d: &Devices, what: &str) {
    assert_eq!(
        op_set(&d.a),
        op_set(&d.b),
        "{what}: the two devices hold different sets of operations"
    );
    let da = d.a.replicated_digest().expect(/* t */ "the digest");
    let db = d.b.replicated_digest().expect(/* t */ "the digest");
    assert_eq!(da, db, "{what}: the two devices hold different states");
    let mut union: BTreeMap<String, Op> = BTreeMap::new();
    for op in d.a.ops().expect(/* t */ "the log") {
        union.insert(op.op_id.to_string(), op);
    }
    let mut by_total: Vec<Op> = union.into_values().collect();
    by_total.sort_by(|p, q| p.hlc.cmp(&q.hlc).then(p.op_id.cmp(&q.op_id)));
    let reference = {
        let dir = common::test_dir();
        let cell = Cell::open_bare(&dir.path().join("ref.sqlite")).expect(/* t */ "a copy");
        cell.inject_clock(engramma_core::hlc::HlcClock::new("ref00000000x", || K))
            .expect(/* t */ "the clock");
        for op in &by_total {
            cell.ingest_op(op).unwrap_or_else(|e| {
                panic!(
                    "{what}: the total-order reference refuses `{}` {}: {e}",
                    op.kind.as_str(),
                    op.op_id
                )
            });
        }
        cell.replicated_digest().expect(/* t */ "the digest")
        // `cell` closes first, then its folder goes with it
    };
    assert_eq!(
        reference, da,
        "{what}: the total-order reference disagrees with the devices"
    );
    for (who, c) in [("A", &d.a), ("B", &d.b)] {
        let vr = c.verify().expect(/* t */ "verify");
        assert!(
            vr.ok(),
            "{what}: device {who} fails verify: {:?}",
            vr.mismatch
        );
    }
}

/// The creation-time check stays where it is: `write` is refused with
/// today's words, and nothing is written.
fn refuses_at_creation(
    what: &str,
    c: &Cell,
    write: impl FnOnce() -> Result<(), CellError>,
    words: &str,
) {
    let before = op_set(c).len();
    let err = write().expect_err(/* t */ "the creation refuses it");
    let CellError::Invalid(message) = &err else {
        panic!("{what}: the creation answers {err:?}, not `Invalid`");
    };
    assert!(
        message.contains(words),
        "{what}: the creation says «{message}», not «{words}»"
    );
    assert_eq!(
        op_set(c).len(),
        before,
        "{what}: a refused write writes nothing"
    );
}

fn status(c: &Cell, id: &Ulid) -> String {
    c.debug_column(&format!("SELECT status FROM notes WHERE id = '{id}'"))
        .expect(/* t */ "the read")
        .first()
        .cloned()
        .unwrap_or_else(|| "<no row>".into())
}

fn body(c: &Cell, id: &Ulid) -> String {
    c.debug_column(&format!("SELECT body FROM notes WHERE id = '{id}'"))
        .expect(/* t */ "the read")
        .first()
        .cloned()
        .unwrap_or_default()
}

fn title(c: &Cell, id: &Ulid) -> String {
    c.debug_column(&format!(
        "SELECT COALESCE(title, '<none>') FROM notes WHERE id = '{id}'"
    ))
    .expect(/* t */ "the read")
    .first()
    .cloned()
    .unwrap_or_else(|| "<no row>".into())
}

/// `(status, valid_to)` of a row, as text.
fn validity(c: &Cell, id: &Ulid) -> String {
    c.debug_column(&format!(
        "SELECT status || '/' || COALESCE(valid_to, '<none>') FROM notes WHERE id = '{id}'"
    ))
    .expect(/* t */ "the read")
    .first()
    .cloned()
    .unwrap_or_else(|| "<no row>".into())
}

/// The queue row of a proposal: `state/decision_op`.
fn queue(c: &Cell, id: &Ulid) -> String {
    c.debug_column(&format!(
        "SELECT state || '/' || COALESCE(decision_op, '-') FROM proposals WHERE note_id = '{id}'"
    ))
    .expect(/* t */ "the read")
    .first()
    .cloned()
    .unwrap_or_else(|| "<no row>".into())
}

fn the_op(c: &Cell, kind: OpKind) -> Op {
    c.ops()
        .expect(/* t */ "the log")
        .into_iter()
        .find(|o| o.kind == kind)
        .unwrap_or_else(|| panic!("one `{}` in the log", kind.as_str()))
}

fn count(c: &Cell, sql: &str) -> usize {
    c.debug_column(&format!("SELECT CAST(COUNT(*) AS TEXT) FROM {sql}"))
        .expect(/* t */ "the read")
        .first()
        .and_then(|n| n.parse().ok())
        .unwrap_or(0)
}

fn pending(c: &Cell) -> Vec<String> {
    c.debug_column("SELECT object FROM pending_objects")
        .expect(/* t */ "the read")
}

fn an_accept() -> DecisionInput {
    DecisionInput {
        action: DecisionAction::Accept { edited: None },
        reason: Some("yes".into()),
        review: None,
    }
}

fn a_reject() -> DecisionInput {
    DecisionInput {
        action: DecisionAction::Reject,
        reason: Some("no".into()),
        review: None,
    }
}

fn propose(c: &Cell, id: u32, body: &str, actor: &str) -> Ulid {
    c.propose(
        &ProposalInput {
            note: common::base_note(id, body),
            mode: ProposalMode::New,
            client: Some("test".into()),
            reason: Some("why".into()),
        },
        actor,
        &ProposeContext::default(),
    )
    .expect(/* t */ "the proposal")
    .id
    .expect(/* t */ "the proposed note")
}

/// v0.6.22 (tappa 2, punto 3): the cells of YESTERDAY heal by
/// themselves. Two devices are left as the engine of the v0.6.21 left
/// them at every settle — A confirmed a proposal, B accepted it, and each
/// refused the other's word: two logs, two queues, `verify` green on
/// both. (Before any sync the two logs are exactly those: the refused
/// word is the one that has not travelled.) One sync round, today: both
/// words land, the logs are one, the state is one. No migration, no
/// repair: the refused operation never left the device that wrote it,
/// and the sync sends it again.
#[test]
fn the_two_logs_the_old_engine_left_heal_at_the_next_sync() {
    let d = two_devices("healone");
    d.wa.store(K + 10, Ordering::SeqCst);
    let x = propose(&d.a, 9204, "the proposal", "mcp:a");
    assert!(deliver(&d.a, &d.b).is_empty(), "the proposal lands on B");
    // each device approves, and neither has the other's word
    d.wb.store(K + 20, Ordering::SeqCst);
    let accept =
        d.b.decide(&x, &an_accept(), "user@b")
            .expect(/* t */ "the accept on B");
    d.wa.store(K + 30, Ordering::SeqCst);
    d.a.confirm(&x, "user@a").expect(/* t */ "the confirm on A");
    // the divergence, as it stood: two logs, two queues — and `verify`
    // green on both, since each log replays against itself
    let held_a = op_set(&d.a);
    let held_b = op_set(&d.b);
    assert_ne!(held_a, held_b, "two logs: each lacks the other's word");
    assert!(
        held_a.contains(&the_op(&d.a, OpKind::Confirm).op_id.to_string())
            && !held_b.contains(&the_op(&d.a, OpKind::Confirm).op_id.to_string()),
        "B lacks A's confirm"
    );
    assert!(
        held_b.contains(&accept.to_string()) && !held_a.contains(&accept.to_string()),
        "A lacks B's accept"
    );
    assert_ne!(
        d.a.replicated_digest().expect(/* t */ "the digest"),
        d.b.replicated_digest().expect(/* t */ "the digest"),
        "two states"
    );
    assert_eq!(
        queue(&d.a, &x),
        "pending/-",
        "A: its confirm is no decision"
    );
    assert_eq!(
        queue(&d.b, &x),
        format!("accepted/{accept}"),
        "B: the accept"
    );
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        let vr = c.verify().expect(/* t */ "verify");
        assert!(
            vr.ok(),
            "device {who}: and `verify` saw nothing of it: {:?}",
            vr.mismatch
        );
    }
    // today: one sync round
    let refused = sync(&d);
    assert!(refused.is_empty(), "{}", refused.join("\n"));
    one_state(&d, "the two logs of yesterday");
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        assert_eq!(status(c, &x), "active", "device {who}: out of the queue");
        assert_eq!(
            queue(c, &x),
            format!("accepted/{accept}"),
            "device {who}: by the accept — the confirm promoted nothing"
        );
    }
}

// ---------------------------------------------------------------------------
// (b) `confirm` — over a note that is not in quarantine there
// (`apply_confirm`: «note {id} is not quarantined; nothing to confirm»).
// A confirm promotes; where the note is already out of the queue —
// accepted, rejected, promoted by another hand — there is nothing to
// promote.
// ---------------------------------------------------------------------------

/// The case the phase is about: two devices approve the same proposal,
/// one with `confirm` and the other with `decide`. The accept comes
/// first in the total order; the confirm, written where the note was
/// still in the queue, finds it active.
#[test]
fn a_confirm_after_an_accept_lands_without_effect() {
    let d = two_devices("cfmacc");
    d.wa.store(K + 10, Ordering::SeqCst);
    let x = propose(&d.a, 9201, "the proposal", "mcp:a");
    assert!(deliver(&d.a, &d.b).is_empty(), "the proposal lands on B");
    // B accepts; A has not seen it, and there the note is still in the
    // queue: A confirms
    d.wb.store(K + 20, Ordering::SeqCst);
    let accept =
        d.b.decide(&x, &an_accept(), "user@b")
            .expect(/* t */ "the accept on B: the proposal is in the queue");
    d.wa.store(K + 30, Ordering::SeqCst);
    d.a.confirm(&x, "user@a").expect(
        /* t */ "the confirm on A: the note is in quarantine here",
    );
    let refused = sync(&d);
    assert!(
        refused.is_empty(),
        "an operation valid where it was written lands on the other device:\n{}",
        refused.join("\n")
    );
    one_state(&d, "a confirm after an accept");
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        assert_eq!(
            status(c, &x),
            "active",
            "device {who}: the note is out of the queue"
        );
        assert_eq!(
            queue(c, &x),
            format!("accepted/{accept}"),
            "device {who}: the decision is the accept's — the confirm promoted nothing"
        );
    }
    refuses_at_creation(
        "a second confirm over an active note",
        &d.a,
        || d.a.confirm(&x, "user@a"),
        "is not quarantined",
    );
}

/// A confirm that arrives after a reject: the lapide stands.
#[test]
fn a_confirm_after_a_reject_lands_without_effect() {
    let d = two_devices("cfmrej");
    d.wa.store(K + 10, Ordering::SeqCst);
    let x = propose(&d.a, 9202, "the proposal", "mcp:a");
    assert!(deliver(&d.a, &d.b).is_empty(), "the proposal lands on B");
    d.wb.store(K + 20, Ordering::SeqCst);
    let reject =
        d.b.decide(&x, &a_reject(), "user@b")
            .expect(/* t */ "the reject on B: the proposal is in the queue");
    d.wa.store(K + 30, Ordering::SeqCst);
    d.a.confirm(&x, "user@a").expect(
        /* t */ "the confirm on A: the note is in quarantine here",
    );
    let refused = sync(&d);
    assert!(
        refused.is_empty(),
        "an operation valid where it was written lands on the other device:\n{}",
        refused.join("\n")
    );
    one_state(&d, "a confirm after a reject");
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        assert_eq!(status(c, &x), "deleted", "device {who}: the lapide stands");
        assert_eq!(
            queue(c, &x),
            format!("rejected/{reject}"),
            "device {who}: the reject is the decision"
        );
    }
    refuses_at_creation(
        "a confirm over a lapide",
        &d.a,
        || d.a.confirm(&x, "user@a"),
        "is not quarantined",
    );
}

/// Two hands confirm the same proposal. The first in the total order
/// promotes it; the second stays in the log as the record of a hand that
/// saw the note in the queue.
#[test]
fn a_second_confirm_lands_without_effect() {
    let d = two_devices("duecfm");
    d.wa.store(K + 10, Ordering::SeqCst);
    let x = propose(&d.a, 9203, "the proposal", "mcp:a");
    assert!(deliver(&d.a, &d.b).is_empty(), "the proposal lands on B");
    d.wa.store(K + 20, Ordering::SeqCst);
    d.a.confirm(&x, "user@a").expect(/* t */ "the confirm on A");
    d.wb.store(K + 30, Ordering::SeqCst);
    d.b.confirm(&x, "user@b").expect(
        /* t */ "the confirm on B: the note is in quarantine here",
    );
    let refused = sync(&d);
    assert!(
        refused.is_empty(),
        "an operation valid where it was written lands on the other device:\n{}",
        refused.join("\n")
    );
    one_state(&d, "two confirms of one proposal");
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        assert_eq!(
            status(c, &x),
            "active",
            "device {who}: the note is out of the queue"
        );
        // a confirm is not a decision: the queue keeps its row, pending
        assert_eq!(
            queue(c, &x),
            "pending/-",
            "device {who}: the queue row is the propose's"
        );
    }
    refuses_at_creation(
        "a third confirm over an active note",
        &d.b,
        || d.b.confirm(&x, "user@b"),
        "is not quarantined",
    );
}

// ---------------------------------------------------------------------------
// (b) `set_status` — to `active` over a note that is `external` there
// (`apply_set_status`: «an `external` note reaches `active` only through
// `confirm`»).
// ---------------------------------------------------------------------------

/// A makes the note `external` (it stays in quarantine there); B, which
/// has not seen it, activates the note — stated, on B.
#[test]
fn a_status_to_active_over_an_external_note_lands_without_effect() {
    let d = two_devices("staext");
    let mut n = common::base_note(9211, "a note");
    n.status = Status::Quarantined;
    d.wa.store(K + 10, Ordering::SeqCst);
    d.a.put_note(&n, "user@a").expect(/* t */ "the note");
    assert!(deliver(&d.a, &d.b).is_empty(), "the note lands on B");
    d.wa.store(K + 20, Ordering::SeqCst);
    d.a.patch_note(
        &n.id,
        &NotePatch {
            confidence: Some(Confidence::External),
            ..Default::default()
        },
        "user@a",
    )
    .expect(/* t */ "the note becomes external");
    d.wb.store(K + 30, Ordering::SeqCst);
    d.b.set_status(&n.id, Status::Active, "user@b")
        .expect(/* t */ "on B the note is stated: the status moves");
    let refused = sync(&d);
    assert!(
        refused.is_empty(),
        "an operation valid where it was written lands on the other device:\n{}",
        refused.join("\n")
    );
    one_state(&d, "a status to active over an external note");
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        assert_eq!(
            status(c, &n.id),
            "quarantined",
            "device {who}: an external note leaves the queue only through `confirm`"
        );
    }
    refuses_at_creation(
        "a status to active over an external note",
        &d.b,
        || d.b.set_status(&n.id, Status::Active, "user@b"),
        "reaches `active` only through `confirm`",
    );
}

// ---------------------------------------------------------------------------
// (b) `put` — a rewrite over a state that moved (`apply_put`: «a rewrite
// preserves the note's state»). The other doors to the same words: a
// rewrite concurrent with a `supersede` of the note, with the accept or
// the revert of a proposal.
// ---------------------------------------------------------------------------

/// A quarantines the note; B, which has not seen it, rewrites the text.
/// The rewrite is the body's: it lands, and keeps the state it finds —
/// a rewrite preserves the note's state, says its own contract
/// (docs/node.md), and a body write never vanishes (`no_body_text_is_lost`).
#[test]
fn a_rewrite_after_the_note_moved_lands_and_keeps_the_state() {
    let d = two_devices("putquar");
    let n = common::base_note(9221, "the first body");
    d.wa.store(K + 10, Ordering::SeqCst);
    d.a.put_note(&n, "user@a").expect(/* t */ "the note");
    assert!(deliver(&d.a, &d.b).is_empty(), "the note lands on B");
    d.wa.store(K + 20, Ordering::SeqCst);
    d.a.set_status(&n.id, Status::Quarantined, "user@a")
        .expect(/* t */ "the note goes to quarantine on A");
    d.wb.store(K + 30, Ordering::SeqCst);
    let mut rewritten = n.clone();
    rewritten.body = "rewritten on B".into();
    d.b.put_note(&rewritten, "user@b")
        .expect(/* t */ "on B the note is active: the rewrite is valid");
    let refused = sync(&d);
    assert!(
        refused.is_empty(),
        "an operation valid where it was written lands on the other device:\n{}",
        refused.join("\n")
    );
    one_state(&d, "a rewrite after the note moved to quarantine");
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        assert_eq!(
            status(c, &n.id),
            "quarantined",
            "device {who}: the state is the lifecycle's"
        );
        assert_eq!(
            body(c, &n.id),
            "rewritten on B",
            "device {who}: the text is the rewrite's"
        );
    }
    refuses_at_creation(
        "a rewrite that asks for another state",
        &d.b,
        || d.b.put_note(&rewritten, "user@b"),
        "a rewrite preserves",
    );
}

// ---------------------------------------------------------------------------
// (b) the row's own rules (`write_note`), reached from `patch`: «an
// `external` note can only be `quarantined`» and «a `superseded` note
// must have `valid_to`».
// ---------------------------------------------------------------------------

/// A confirms an external note; B, which has not seen it, retouches the
/// title of the note — in quarantine, there. The patch lands with its
/// title and keeps the state it finds: a confirmed note stays confirmed.
#[test]
fn a_patch_after_the_confirm_of_an_external_note_lands_with_its_text() {
    let d = two_devices("paxcfm");
    let mut e = common::base_note(9231, "from the web");
    e.confidence = Confidence::External;
    e.status = Status::Quarantined;
    d.wa.store(K + 10, Ordering::SeqCst);
    d.a.put_note(&e, "user@a").expect(/* t */ "the note");
    assert!(deliver(&d.a, &d.b).is_empty(), "the note lands on B");
    d.wa.store(K + 20, Ordering::SeqCst);
    d.a.confirm(&e.id, "user@a")
        .expect(/* t */ "the confirm on A");
    d.wb.store(K + 30, Ordering::SeqCst);
    d.b.patch_note(
        &e.id,
        &NotePatch {
            title: Some(Some("the title from B".into())),
            ..Default::default()
        },
        "user@b",
    )
    .expect(
        /* t */ "on B the note is in quarantine: the patch is valid",
    );
    let refused = sync(&d);
    assert!(
        refused.is_empty(),
        "an operation valid where it was written lands on the other device:\n{}",
        refused.join("\n")
    );
    one_state(&d, "a patch after the confirm of an external note");
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        assert_eq!(
            status(c, &e.id),
            "active",
            "device {who}: the confirm stands"
        );
        assert_eq!(
            title(c, &e.id),
            "the title from B",
            "device {who}: the text lands — the patch keeps the state, never loses its own"
        );
    }
    refuses_at_creation(
        "a patch over a confirmed external note",
        &d.b,
        || {
            d.b.patch_note(
                &e.id,
                &NotePatch {
                    title: Some(Some("once more".into())),
                    ..Default::default()
                },
                "user@b",
            )
        },
        "can only be `quarantined`",
    );
}

/// A closes the note with a supersede; B, which has not seen it, clears
/// the note's `valid_to`. The patch lands with its fields; the closing is
/// the state's, and it stays.
#[test]
fn a_patch_that_clears_valid_to_over_a_closed_note_lands_without_effect() {
    let d = two_devices("paxvt");
    let n = common::base_note(9241, "a note");
    d.wa.store(K + 10, Ordering::SeqCst);
    d.a.put_note(&n, "user@a").expect(/* t */ "the note");
    assert!(deliver(&d.a, &d.b).is_empty(), "the note lands on B");
    d.wa.store(K + 20, Ordering::SeqCst);
    d.a.supersede(
        &n.id,
        &common::base_note(9242, "the new one"),
        None,
        "user@a",
    )
    .expect(/* t */ "the supersede on A");
    d.wb.store(K + 30, Ordering::SeqCst);
    d.b.patch_note(
        &n.id,
        &NotePatch {
            valid_to: Some(None),
            ..Default::default()
        },
        "user@b",
    )
    .expect(/* t */ "on B the note is active: the patch is valid");
    let refused = sync(&d);
    assert!(
        refused.is_empty(),
        "an operation valid where it was written lands on the other device:\n{}",
        refused.join("\n")
    );
    one_state(&d, "a patch that clears valid_to over a closed note");
    let closed = validity(&d.a, &n.id);
    assert!(
        closed.starts_with("superseded/"),
        "A: the note is closed: {closed}"
    );
    assert!(
        !closed.ends_with("<none>"),
        "A: a closed note keeps its closing: {closed}"
    );
    assert_eq!(validity(&d.b, &n.id), closed, "B: the same closing");
    refuses_at_creation(
        "a patch that clears the closing of a closed note",
        &d.b,
        || {
            d.b.patch_note(
                &n.id,
                &NotePatch {
                    valid_to: Some(None),
                    ..Default::default()
                },
                "user@b",
            )
        },
        "must have `valid_to`",
    );
}

// ---------------------------------------------------------------------------
// (b) the row's own rules, reached from `supersede`: the OLD side of the
// operation is a closing, and an external note does not close. The
// operation has two halves: the new note is its own content, and lives.
// ---------------------------------------------------------------------------

/// A makes the note `external`; B, which has not seen it, corrects the
/// note with a new one.
#[test]
fn a_supersede_over_an_external_note_keeps_its_new_note_and_closes_nothing() {
    let d = two_devices("supext");
    let n = common::base_note(9251, "a note");
    d.wa.store(K + 10, Ordering::SeqCst);
    d.a.put_note(&n, "user@a").expect(/* t */ "the note");
    assert!(deliver(&d.a, &d.b).is_empty(), "the note lands on B");
    d.wa.store(K + 20, Ordering::SeqCst);
    d.a.patch_note(
        &n.id,
        &NotePatch {
            confidence: Some(Confidence::External),
            ..Default::default()
        },
        "user@a",
    )
    .expect(/* t */ "the note becomes external");
    d.wb.store(K + 30, Ordering::SeqCst);
    let m = common::base_note(9252, "the correction");
    d.b.supersede(&n.id, &m, None, "user@b").expect(
        /* t */ "on B the note is stated: the supersede is valid",
    );
    let refused = sync(&d);
    assert!(
        refused.is_empty(),
        "an operation valid where it was written lands on the other device:\n{}",
        refused.join("\n")
    );
    one_state(&d, "a supersede over an external note");
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        assert_eq!(
            status(c, &m.id),
            "active",
            "device {who}: the new note is its own content: it lives"
        );
        assert_eq!(
            status(c, &n.id),
            "quarantined",
            "device {who}: an external note does not close"
        );
        assert_eq!(
            count(c, &format!("supersedes WHERE old_id = '{}'", n.id)),
            0,
            "device {who}: no closing, no row"
        );
    }
    refuses_at_creation(
        "a supersede over an external note",
        &d.a,
        || {
            d.a.supersede(&n.id, &common::base_note(9253, "once more"), None, "user@a")
        },
        "can only be `quarantined`",
    );
}

// ---------------------------------------------------------------------------
// (b) the proposals: `apply_propose` («the proposal note already
// exists») and `apply_decide` («note {id} is not a proposal»). Two
// devices reach them only by giving a note the same id — the fleet's
// generator does (`the_fleet_with_decisions_converges`), a client by
// restoring a backup beside its source.
// ---------------------------------------------------------------------------

/// Two devices propose a note with the same id. The first in the total
/// order is the note; the second is the record of a proposal that never
/// had a note.
#[test]
fn a_second_proposal_of_the_same_id_lands_without_effect() {
    let d = two_devices("duepro");
    d.wa.store(K + 10, Ordering::SeqCst);
    let x = propose(&d.a, 9261, "the proposal of A", "mcp:a");
    d.wb.store(K + 20, Ordering::SeqCst);
    let y = propose(&d.b, 9261, "the proposal of B", "mcp:b");
    assert_eq!(x, y, "the same id on both devices");
    let refused = sync(&d);
    assert!(
        refused.is_empty(),
        "an operation valid where it was written lands on the other device:\n{}",
        refused.join("\n")
    );
    one_state(&d, "two proposals with the same id");
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        assert_eq!(
            body(c, &x),
            "the proposal of A",
            "device {who}: the first proposal in total order is the note"
        );
        assert_eq!(status(c, &x), "quarantined", "device {who}: in the queue");
    }
    refuses_at_creation(
        "a proposal over an existing id",
        &d.b,
        || {
            d.b.propose(
                &ProposalInput {
                    note: common::base_note(9261, "once more"),
                    mode: ProposalMode::New,
                    client: None,
                    reason: None,
                },
                "mcp:b",
                &ProposeContext::default(),
            )
            .map(|_| ())
        },
        "already exists",
    );
}

/// A writes a plain note; B, which has not seen it, gives a proposal the
/// same id and accepts it. There the decision finds no proposal to
/// decide. On the engine of the v0.6.21 this case falls one step before
/// the decision — the proposal itself is refused (the case above) — and
/// the decision's door opens exactly when that one closes.
#[test]
fn a_decision_over_a_note_that_is_no_proposal_there_lands_without_effect() {
    let d = two_devices("decnop");
    d.wa.store(K + 10, Ordering::SeqCst);
    d.a.put_note(&common::base_note(9271, "the plain note"), "user@a")
        .expect(/* t */ "the note");
    d.wb.store(K + 20, Ordering::SeqCst);
    let x = propose(&d.b, 9271, "the proposal of B", "mcp:b");
    d.wb.store(K + 30, Ordering::SeqCst);
    d.b.decide(&x, &an_accept(), "user@b")
        .expect(/* t */ "the accept on B: there the note is a proposal");
    let refused = sync(&d);
    assert!(
        refused.is_empty(),
        "an operation valid where it was written lands on the other device:\n{}",
        refused.join("\n")
    );
    one_state(&d, "a decision over a note that is no proposal there");
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        assert_eq!(
            body(c, &x),
            "the plain note",
            "device {who}: the first write in total order is the note"
        );
        assert_eq!(
            status(c, &x),
            "active",
            "device {who}: a plain, active note"
        );
        assert_eq!(
            queue(c, &x),
            "<no row>",
            "device {who}: no queue row was ever due"
        );
    }
    refuses_at_creation(
        "a decision over a note that is no proposal",
        &d.a,
        || d.a.decide(&x, &an_accept(), "user@a").map(|_| ()),
        "is not a proposal",
    );
}

/// A proposal is in the bin on B — deleted there — and A, which did
/// not see it, accepts it. The proposal does not move: the lapide wins.
/// It used to be refused (`the edited proposal cannot be a tombstone`,
/// read on a row that carried no edit at all), and the arrival with it.
#[test]
fn an_accept_over_a_proposal_in_the_bin_lands_without_effect() {
    let d = two_devices("accbin");
    d.wa.store(K + 10, Ordering::SeqCst);
    let x = propose(&d.a, 9205, "the proposal", "mcp:a");
    assert!(deliver(&d.a, &d.b).is_empty(), "the proposal lands on B");
    d.wb.store(K + 20, Ordering::SeqCst);
    d.b.delete_note(&x, "user@b")
        .expect(/* t */ "the lapide on B");
    d.wa.store(K + 30, Ordering::SeqCst);
    d.a.decide(&x, &an_accept(), "user@a").expect(
        /* t */ "the accept on A: there the proposal is in the queue",
    );
    let refused = sync(&d);
    assert!(refused.is_empty(), "{}", refused.join("\n"));
    one_state(&d, "an accept over a proposal in the bin");
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        assert_eq!(status(c, &x), "deleted", "device {who}: the lapide stands");
        assert_eq!(
            queue(c, &x),
            "pending/-",
            "device {who}: the accept decided nothing"
        );
        assert_eq!(
            c.debug_column("SELECT CAST(COUNT(*) AS TEXT) FROM decisions")
                .expect(/* t */ "the registry")
                .first()
                .map(String::as_str),
            Some("0"),
            "device {who}: and left no row in the registry"
        );
    }
    // …and the creation check is where it was: an accept over a lapide
    // is refused, with today's words
    refuses_at_creation(
        "an accept over a proposal in the bin",
        &d.b,
        || d.b.decide(&x, &an_accept(), "user@b").map(|_| ()),
        "cannot be a tombstone",
    );
}

/// The same accept, on a proposal that has a TARGET. The proposal does
/// not move — and its target closes, as the target of every accept
/// does: each half reads its own object, never the other's row. A copy
/// that rematerializes the target ALONE holds the proposal's row from
/// another time — the seed `11895058361907748327` of
/// `purge_takes_only_its_family` found it: a reject written later had
/// left that row deleted, and the accept that came first closed
/// nothing, on that copy only. One rule on every scope.
#[test]
fn an_accept_over_a_proposal_in_the_bin_closes_its_target_on_every_copy() {
    let d = two_devices("accbint");
    d.wa.store(K + 10, Ordering::SeqCst);
    let n = common::base_note(9206, "the body");
    d.a.put_note(&n, "user@a").expect(/* t */ "the note");
    d.wa.store(K + 15, Ordering::SeqCst);
    let x =
        d.a.propose(
            &ProposalInput {
                note: common::base_note(9207, "the correction"),
                mode: ProposalMode::Supersede(n.id),
                client: Some("test".into()),
                reason: Some("why".into()),
            },
            "mcp:a",
            &ProposeContext::default(),
        )
        .expect(/* t */ "the proposal")
        .id
        .expect(/* t */ "the proposed note");
    assert!(
        deliver(&d.a, &d.b).is_empty(),
        "the note and the proposal land on B"
    );
    d.wb.store(K + 20, Ordering::SeqCst);
    d.b.delete_note(&x, "user@b")
        .expect(/* t */ "the lapide on B");
    d.wa.store(K + 30, Ordering::SeqCst);
    d.a.decide(&x, &an_accept(), "user@a").expect(
        /* t */ "the accept on A: there the proposal is in the queue",
    );
    let refused = sync(&d);
    assert!(refused.is_empty(), "{}", refused.join("\n"));
    one_state(&d, "an accept over a proposal in the bin, with a target");
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        assert_eq!(
            status(c, &x),
            "deleted",
            "device {who}: the lapide stands on the proposal"
        );
        assert_eq!(
            queue(c, &x),
            "pending/-",
            "device {who}: the accept decided nothing"
        );
        assert_eq!(
            status(c, &n.id),
            "superseded",
            "device {who}: the target closes — its own half"
        );
    }
}

// ---------------------------------------------------------------------------
// (c) what WAITS, because what it leans on is not here yet: the note, the
// proposal, the edge — and, from this phase, the VERSION a `restore`
// names, whose photograph another operation took. The engine used to
// answer `VersionNotFound` and the arrival refused the restore: it landed
// only at the delivery after. Now it waits like the others — and a wait
// is never mute (`Cell::waiting`, which `engramma sync status` shows).
// ---------------------------------------------------------------------------

/// B receives the second patch of a note, then a restore of version 2 —
/// whose photograph the FIRST patch took, and the first patch is not
/// here. The restore waits; with the first patch the note replays whole.
#[test]
fn a_restore_waits_for_the_photograph_of_its_version() {
    let d = two_devices("reswait");
    let n = common::base_note(9281, "v1");
    d.wa.store(K + 10, Ordering::SeqCst);
    d.a.put_note(&n, "user@a").expect(/* t */ "the note");
    assert!(deliver(&d.a, &d.b).is_empty(), "the note lands on B");
    d.wa.store(K + 20, Ordering::SeqCst);
    d.a.patch_note(
        &n.id,
        &NotePatch {
            body: Some("v2".into()),
            ..Default::default()
        },
        "user@a",
    )
    .expect(
        /* t */ "the second version: the patch photographs version 1",
    );
    d.wa.store(K + 30, Ordering::SeqCst);
    d.a.patch_note(
        &n.id,
        &NotePatch {
            body: Some("v3".into()),
            ..Default::default()
        },
        "user@a",
    )
    .expect(
        /* t */ "the third version: the patch photographs version 2",
    );
    d.wa.store(K + 40, Ordering::SeqCst);
    d.a.restore(&n.id, 2, "user@a").expect(
        /* t */ "the restore of version 2: its base is the second patch",
    );
    let ops = d.a.ops().expect(/* t */ "the log");
    let of = |kind: OpKind, at: u64| {
        ops.iter()
            .find(|o| o.kind == kind && o.hlc.physical_ms == K + at)
            .cloned()
            .unwrap_or_else(|| panic!("`{}` at K + {at}", kind.as_str()))
    };
    let (first, second, restore) = (
        of(OpKind::PatchNote, 20),
        of(OpKind::PatchNote, 30),
        of(OpKind::Restore, 40),
    );
    // out of order: the second patch parks (its base is not here), the
    // restore does not (its base — the second patch — is in the log)
    assert!(
        d.b.ingest_op(&second)
            .expect(/* t */ "the second patch lands and waits"),
        "new to B"
    );
    let landed = d.b.ingest_op(&restore).expect(
        /* t */
        "a restore whose version is not here WAITS: it is stored, like a patch before its put",
    );
    assert!(landed, "the restore is new to B");
    assert_eq!(
        pending(&d.b),
        vec![format!("note:{}", n.id)],
        "the note waits for the first patch"
    );
    // …and the wait is not mute: the cell says what waits, and since when
    assert_eq!(
        d.b.waiting().expect(/* t */ "what waits"),
        vec![Waiting {
            object: format!("note:{}", n.id),
            since_op: restore.op_id.to_string(),
        }],
        "`sync status` reads this: an operation waits for what it leans on"
    );
    assert_eq!(body(&d.b, &n.id), "v1", "for now B shows the first version");
    // the first patch arrives: the note replays whole, the restore with it
    assert!(
        d.b.ingest_op(&first)
            .expect(/* t */ "the first patch lands"),
        "new to B"
    );
    let refused = sync(&d);
    assert!(refused.is_empty(), "{}", refused.join("\n"));
    one_state(&d, "a restore that waited for its photograph");
    assert_eq!(
        body(&d.a, &n.id),
        "v2",
        "A: the restore brought version 2 back"
    );
    assert_eq!(body(&d.b, &n.id), "v2", "B: the same");
    assert!(
        d.b.waiting().expect(/* t */ "what waits").is_empty(),
        "nothing waits any more"
    );
}

// ---------------------------------------------------------------------------
// (c) what waits, today: the object the operation leans on is not here
// yet. Green on the engine of the v0.6.21, and they must stay green:
// a missing note, edge or proposal WAITS — the correction must never
// turn a wait into «an operation without effect».
// ---------------------------------------------------------------------------

/// A patch arrives before its put.
#[test]
fn a_patch_before_its_put_waits_and_lands_with_it() {
    let d = two_devices("patwait");
    let n = common::base_note(9291, "v1");
    d.wa.store(K + 10, Ordering::SeqCst);
    d.a.put_note(&n, "user@a").expect(/* t */ "the note");
    d.wa.store(K + 20, Ordering::SeqCst);
    d.a.patch_note(
        &n.id,
        &NotePatch {
            body: Some("v2".into()),
            ..Default::default()
        },
        "user@a",
    )
    .expect(/* t */ "the patch");
    let (put, patch) = (
        the_op(&d.a, OpKind::PutNote),
        the_op(&d.a, OpKind::PatchNote),
    );
    assert!(
        d.b.ingest_op(&patch).expect(/* t */ "the patch is stored"),
        "new to B"
    );
    assert_eq!(status(&d.b, &n.id), "<no row>", "no note yet");
    assert_eq!(
        pending(&d.b),
        vec![format!("note:{}", n.id)],
        "the note waits"
    );
    // …and the wait is not mute: the cell says what waits, and since when
    assert_eq!(
        d.b.waiting().expect(/* t */ "what waits"),
        vec![Waiting {
            object: format!("note:{}", n.id),
            since_op: patch.op_id.to_string(),
        }],
        "`sync status` reads this"
    );
    assert!(
        d.b.ingest_op(&put).expect(/* t */ "the put lands"),
        "new to B"
    );
    let refused = sync(&d);
    assert!(refused.is_empty(), "{}", refused.join("\n"));
    one_state(&d, "a patch before its put");
    assert_eq!(body(&d.b, &n.id), "v2", "B: the patch landed with the note");
    assert!(pending(&d.b).is_empty(), "nothing waits any more");
}

/// A decision arrives before its proposal.
#[test]
fn a_decision_before_its_proposal_waits_and_lands_with_it() {
    let d = two_devices("decwait");
    d.wa.store(K + 10, Ordering::SeqCst);
    let x = propose(&d.a, 9292, "the proposal", "mcp:a");
    d.wa.store(K + 20, Ordering::SeqCst);
    let accept =
        d.a.decide(&x, &an_accept(), "user@a")
            .expect(/* t */ "the accept");
    let (proposal, decide) = (the_op(&d.a, OpKind::Propose), the_op(&d.a, OpKind::Decide));
    assert_eq!(
        decide.op_id, accept,
        "the decide op is the one `decide` returned"
    );
    assert!(
        d.b.ingest_op(&decide)
            .expect(/* t */ "the decision is stored"),
        "new to B"
    );
    assert_eq!(status(&d.b, &x), "<no row>", "no note yet");
    assert_eq!(queue(&d.b, &x), "<no row>", "no queue row yet");
    assert_eq!(
        pending(&d.b),
        vec![format!("note:{x}")],
        "the proposal waits"
    );
    assert!(
        d.b.ingest_op(&proposal)
            .expect(/* t */ "the proposal lands"),
        "new to B"
    );
    let refused = sync(&d);
    assert!(refused.is_empty(), "{}", refused.join("\n"));
    one_state(&d, "a decision before its proposal");
    assert_eq!(
        status(&d.b, &x),
        "active",
        "B: the decision landed with the proposal"
    );
    assert_eq!(
        queue(&d.b, &x),
        format!("accepted/{accept}"),
        "B: the queue says who decided"
    );
    assert!(pending(&d.b).is_empty(), "nothing waits any more");
}

/// A link arrives before the notes it cites.
#[test]
fn a_link_before_its_notes_waits_and_lands_with_them() {
    let d = two_devices("lnkwait");
    let (n, m) = (
        common::base_note(9293, "one"),
        common::base_note(9294, "the other"),
    );
    d.wa.store(K + 10, Ordering::SeqCst);
    d.a.put_note(&n, "user@a").expect(/* t */ "the note");
    d.wa.store(K + 20, Ordering::SeqCst);
    d.a.put_note(&m, "user@a").expect(/* t */ "the note");
    d.wa.store(K + 30, Ordering::SeqCst);
    let edge =
        d.a.link(
            &engramma_core::cell::EdgeInput {
                src: format!("note:{}", n.id),
                rel: "vicino".into(),
                dst: format!("note:{}", m.id),
                note_id: Some(n.id),
                valid_from: None,
                valid_to: None,
                confidence: Confidence::Stated,
            },
            "user@a",
        )
        .expect(/* t */ "the link");
    let ops = d.a.ops().expect(/* t */ "the log");
    let link = ops
        .iter()
        .find(|o| o.kind == OpKind::Link)
        .expect(/* t */ "the link op");
    assert!(
        d.b.ingest_op(link).expect(/* t */ "the link is stored"),
        "new to B"
    );
    assert_eq!(count(&d.b, "edges"), 0, "no edge yet");
    assert_eq!(
        pending(&d.b),
        vec![format!("edge:{edge}")],
        "the edge waits"
    );
    for op in ops.iter().filter(|o| o.kind == OpKind::PutNote) {
        assert!(d.b.ingest_op(op).expect(/* t */ "a note lands"), "new to B");
    }
    let refused = sync(&d);
    assert!(refused.is_empty(), "{}", refused.join("\n"));
    one_state(&d, "a link before its notes");
    assert_eq!(
        count(&d.b, &format!("edges WHERE id = '{edge}'")),
        1,
        "B: the edge landed with its notes"
    );
    assert!(pending(&d.b).is_empty(), "nothing waits any more");
}

/// Two devices remove the same edge. The second unlink finds no edge: it
/// is stored and waits (the edge object goes pending, as a patch before
/// its put) — it is never refused.
#[test]
fn an_unlink_of_an_edge_already_gone_is_never_refused() {
    let d = two_devices("unlwait");
    let (n, m) = (
        common::base_note(9295, "one"),
        common::base_note(9296, "the other"),
    );
    d.wa.store(K + 10, Ordering::SeqCst);
    d.a.put_note(&n, "user@a").expect(/* t */ "the note");
    d.wa.store(K + 20, Ordering::SeqCst);
    d.a.put_note(&m, "user@a").expect(/* t */ "the note");
    d.wa.store(K + 30, Ordering::SeqCst);
    let edge =
        d.a.link(
            &engramma_core::cell::EdgeInput {
                src: format!("note:{}", n.id),
                rel: "vicino".into(),
                dst: format!("note:{}", m.id),
                note_id: Some(n.id),
                valid_from: None,
                valid_to: None,
                confidence: Confidence::Stated,
            },
            "user@a",
        )
        .expect(/* t */ "the link");
    assert!(deliver(&d.a, &d.b).is_empty(), "the link lands on B");
    d.wa.store(K + 40, Ordering::SeqCst);
    d.a.unlink(&edge, "user@a")
        .expect(/* t */ "the unlink on A");
    d.wb.store(K + 50, Ordering::SeqCst);
    d.b.unlink(&edge, "user@b").expect(
        /* t */ "the unlink on B: there the edge is still there",
    );
    let refused = sync(&d);
    assert!(refused.is_empty(), "{}", refused.join("\n"));
    one_state(&d, "two unlinks of one edge");
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        assert_eq!(count(c, "edges"), 0, "device {who}: the edge is gone");
        // the edge is not on its way: the second unlink waits for nothing
        assert!(pending(c).is_empty(), "device {who}: nothing waits");
    }
    // …and the creation check is where it was
    refuses_at_creation(
        "an unlink of an edge that is gone",
        &d.a,
        || d.a.unlink(&edge, "user@a"),
        "not found",
    );
}

// ---------------------------------------------------------------------------
// The same theme on the LAPIDE (v0.6.22, the reviewer's call): a
// header-only patch or a status that did not see a lapide used to bring
// the note back on every copy — one state everywhere, `verify` green,
// nothing to see it. The lapide rule (DESIGN §4.3.1) says the lapide
// beats every modification except one whose base it is, and a BODY write
// that did not see it was held, exactly so (`TombstoneOutcome::Wins`).
// A header-only patch is not a body write (v0.6.4, D1), it skipped the
// rule, and `apply_patch` reopened whatever lapide it found; a status
// wrote over it. From here both ask the lapide, as the body does.
// ---------------------------------------------------------------------------

/// A deletes the note; B, which has not seen the lapide, retouches the
/// title. The patch lands and stays in the log; the note stays in the bin.
#[test]
fn a_header_patch_after_a_lapide_it_did_not_see_is_held() {
    let d = two_devices("lappat");
    let n = common::base_note(9297, "the body");
    d.wa.store(K + 10, Ordering::SeqCst);
    d.a.put_note(&n, "user@a").expect(/* t */ "the note");
    assert!(deliver(&d.a, &d.b).is_empty(), "the note lands on B");
    d.wa.store(K + 20, Ordering::SeqCst);
    d.a.delete_note(&n.id, "user@a")
        .expect(/* t */ "the lapide on A");
    d.wb.store(K + 30, Ordering::SeqCst);
    d.b.patch_note(
        &n.id,
        &NotePatch {
            title: Some(Some("the title from B".into())),
            ..Default::default()
        },
        "user@b",
    )
    .expect(/* t */ "on B the note is alive: the patch is valid");
    let refused = sync(&d);
    assert!(refused.is_empty(), "{}", refused.join("\n"));
    one_state(&d, "a header patch after a lapide it did not see");
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        assert_eq!(
            status(c, &n.id),
            "deleted",
            "device {who}: the lapide beats a modification that did not see it"
        );
        assert_eq!(
            title(c, &n.id),
            "il titolo di partenza",
            "device {who}: the note keeps the title it had in the bin"
        );
        // the patch is in the log: it stayed, without effect
        assert_eq!(
            c.ops()
                .expect(/* t */ "the log")
                .iter()
                .filter(|o| o.kind == OpKind::PatchNote)
                .count(),
            1,
            "device {who}: the patch is in the log"
        );
    }
    // the way out of the bin is the one it always was — see the test below
}

/// A deletes the note; B, which has not seen the lapide, asks a status
/// for it — a status that moved nothing where it was written, since the
/// note was alive and active there.
#[test]
fn a_status_after_a_lapide_it_did_not_see_is_held() {
    let d = two_devices("lapsta");
    let n = common::base_note(9298, "the body");
    d.wa.store(K + 10, Ordering::SeqCst);
    d.a.put_note(&n, "user@a").expect(/* t */ "the note");
    assert!(deliver(&d.a, &d.b).is_empty(), "the note lands on B");
    d.wa.store(K + 20, Ordering::SeqCst);
    d.a.delete_note(&n.id, "user@a")
        .expect(/* t */ "the lapide on A");
    d.wb.store(K + 30, Ordering::SeqCst);
    d.b.set_status(&n.id, Status::Active, "user@b")
        .expect(/* t */ "on B the note is alive: the status is valid");
    let refused = sync(&d);
    assert!(refused.is_empty(), "{}", refused.join("\n"));
    one_state(&d, "a status after a lapide it did not see");
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        assert_eq!(
            status(c, &n.id),
            "deleted",
            "device {who}: a status that did not see the lapide does not bring the note back"
        );
    }
}

/// The way out of the bin is the one it always was: a status — or a
/// header patch — written where the lapide is HELD. Its base is the
/// lapide: the writer saw it.
#[test]
fn a_status_written_over_the_lapide_the_writer_holds_reopens_the_note() {
    let d = two_devices("lapout");
    let n = common::base_note(9299, "the body");
    d.wa.store(K + 10, Ordering::SeqCst);
    d.a.put_note(&n, "user@a").expect(/* t */ "the note");
    assert!(deliver(&d.a, &d.b).is_empty(), "the note lands on B");
    d.wa.store(K + 20, Ordering::SeqCst);
    d.a.delete_note(&n.id, "user@a")
        .expect(/* t */ "the lapide on A");
    assert!(
        deliver(&d.a, &d.b).is_empty(),
        "the lapide lands on B: both hold the note in the bin"
    );
    // A takes the note out of the bin: the status leans on the lapide
    d.wa.store(K + 30, Ordering::SeqCst);
    d.a.set_status(&n.id, Status::Active, "user@a")
        .expect(/* t */ "the status over the lapide A holds");
    let refused = sync(&d);
    assert!(refused.is_empty(), "{}", refused.join("\n"));
    one_state(&d, "a status written over the lapide the writer holds");
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        assert_eq!(status(c, &n.id), "active", "device {who}: the note is back");
    }
    // …and a header patch over the lapide does the same
    d.wb.store(K + 40, Ordering::SeqCst);
    d.b.delete_note(&n.id, "user@b")
        .expect(/* t */ "the lapide on B");
    assert!(deliver(&d.b, &d.a).is_empty(), "the lapide lands on A");
    d.wb.store(K + 50, Ordering::SeqCst);
    d.b.patch_note(
        &n.id,
        &NotePatch {
            title: Some(Some("back from the bin".into())),
            ..Default::default()
        },
        "user@b",
    )
    .expect(/* t */ "the header patch over the lapide B holds");
    let refused = sync(&d);
    assert!(refused.is_empty(), "{}", refused.join("\n"));
    one_state(
        &d,
        "a header patch written over the lapide the writer holds",
    );
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        assert_eq!(
            status(c, &n.id),
            "active",
            "device {who}: the note is back again"
        );
        assert_eq!(
            title(c, &n.id),
            "back from the bin",
            "device {who}: with its new title"
        );
    }
}

/// A chain of BLIND writes after a lapide: each link leans on the one
/// before, and none saw the lapide. The first is held — and so is
/// every next one: its base is a link that is not on the lapide's line.
/// The line the engine reads starts at the NEWEST lapide; from an older
/// root it ran through whatever chained there, its last blind link
/// became the head, and the next link «saw» a lapide it never saw.
#[test]
fn a_chain_of_blind_writes_after_a_lapide_stays_held() {
    let d = two_devices("lapcat");
    let n = common::base_note(9301, "the body");
    d.wa.store(K + 10, Ordering::SeqCst);
    d.a.put_note(&n, "user@a").expect(/* t */ "the note");
    assert!(deliver(&d.a, &d.b).is_empty(), "the note lands on B");
    d.wa.store(K + 20, Ordering::SeqCst);
    d.a.delete_note(&n.id, "user@a")
        .expect(/* t */ "the lapide on A");
    let a_title = |t: &str| NotePatch {
        title: Some(Some(t.into())),
        ..Default::default()
    };
    for (i, at) in [(1, 30), (2, 40), (3, 50)] {
        d.wb.store(K + at, Ordering::SeqCst);
        d.b.patch_note(&n.id, &a_title(&format!("the title {i} from B")), "user@b")
            .expect(/* t */ "on B the note is alive: the patch is valid");
    }
    d.wb.store(K + 60, Ordering::SeqCst);
    d.b.patch_note(
        &n.id,
        &NotePatch {
            body: Some("the body from B".into()),
            ..Default::default()
        },
        "user@b",
    )
    .expect(/* t */ "the body patch, on the last link");
    let refused = sync(&d);
    assert!(refused.is_empty(), "{}", refused.join("\n"));
    one_state(&d, "a chain of blind writes after a lapide");
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        assert_eq!(status(c, &n.id), "deleted", "device {who}: the lapide wins");
        assert_eq!(
            title(c, &n.id),
            "il titolo di partenza",
            "device {who}: nothing landed"
        );
        assert_eq!(
            body(c, &n.id),
            "the body",
            "device {who}: not the body either"
        );
    }
}

/// A proposal deleted, then refused by a hand that had not seen the
/// delete; a third hand — over the bin it holds, blind to the reject —
/// rewrites the text. Its base IS a lapide, the `delete`'s: not the
/// newest one. The reject stands: the text stays held, the note stays
/// in the bin, and the queue keeps saying «rejected». The body's line
/// used to know `delete_note` alone: the patch reopened the note, active
/// under a rejected proposal.
#[test]
fn a_body_patch_over_a_delete_a_reject_replaced_is_held() {
    let d = two_devices("laprej");
    d.wa.store(K + 10, Ordering::SeqCst);
    let x = propose(&d.a, 9302, "the proposal", "mcp:a");
    assert!(deliver(&d.a, &d.b).is_empty(), "the proposal lands on B");
    d.wa.store(K + 20, Ordering::SeqCst);
    d.a.delete_note(&x, "user@a")
        .expect(/* t */ "the lapide on A");
    // B refuses it — blind to the lapide
    d.wb.store(K + 30, Ordering::SeqCst);
    let reject = d.b.decide(&x, &a_reject(), "user@b").expect(
        /* t */ "the reject on B: there the note is in the queue",
    );
    // A holds the lapide (not the reject) and rewrites the text over it
    d.wa.store(K + 40, Ordering::SeqCst);
    d.a.patch_note(
        &x,
        &NotePatch {
            body: Some("the body written over the lapide".into()),
            ..Default::default()
        },
        "user@a",
    )
    .expect(/* t */ "the body patch over the lapide A holds");
    assert_eq!(
        the_op(&d.a, OpKind::PatchNote).base.as_deref(),
        Some(the_op(&d.a, OpKind::DeleteNote).content_hash.as_str()),
        "the patch leans on the delete — the lapide it saw"
    );
    let refused = sync(&d);
    assert!(refused.is_empty(), "{}", refused.join("\n"));
    one_state(&d, "a body patch over a delete a reject replaced");
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        assert_eq!(status(c, &x), "deleted", "device {who}: the reject stands");
        assert_eq!(
            queue(c, &x),
            format!("rejected/{reject}"),
            "device {who}: the queue says so"
        );
        assert_eq!(
            body(c, &x),
            "the proposal",
            "device {who}: the text stayed held"
        );
    }
}

/// A proposal refused; a hand that did not see the reject retouches the
/// title. The reject is a lapide too: the patch is held.
#[test]
fn a_header_patch_after_a_reject_it_did_not_see_is_held() {
    let d = two_devices("lapref");
    d.wa.store(K + 10, Ordering::SeqCst);
    let x = propose(&d.a, 9303, "the proposal", "mcp:a");
    assert!(deliver(&d.a, &d.b).is_empty(), "the proposal lands on B");
    d.wa.store(K + 20, Ordering::SeqCst);
    let reject =
        d.a.decide(&x, &a_reject(), "user@a")
            .expect(/* t */ "the reject on A");
    d.wb.store(K + 30, Ordering::SeqCst);
    d.b.patch_note(
        &x,
        &NotePatch {
            title: Some(Some("the title from B".into())),
            ..Default::default()
        },
        "user@b",
    )
    .expect(
        /* t */ "on B the proposal is in the queue: the patch is valid",
    );
    let refused = sync(&d);
    assert!(refused.is_empty(), "{}", refused.join("\n"));
    one_state(&d, "a header patch after a reject it did not see");
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        assert_eq!(status(c, &x), "deleted", "device {who}: the reject stands");
        assert_eq!(
            title(c, &x),
            "il titolo di partenza",
            "device {who}: the patch had no effect"
        );
        assert_eq!(
            queue(c, &x),
            format!("rejected/{reject}"),
            "device {who}: the queue"
        );
    }
}

/// v0.6.23: the reject the writer HOLDS — a status over it is REFUSED, by
/// name, on the device that refused and on the one that received the
/// refusal: nothing is written, the proposal stays in the bin, and the
/// row and the queue agree. Until the v0.6.22 it applied («the newest
/// status stands»): the row came out of the bin while the queue kept
/// saying `rejected` — a write stepping over a human decision, and two
/// words that did not say the same thing; this test held that as wanted.
/// Over a refusal nothing comes back by writing: the way back is the
/// revert, and there a status lands.
#[test]
fn a_status_written_over_a_reject_the_writer_holds_is_refused() {
    let d = two_devices("lapres");
    d.wa.store(K + 10, Ordering::SeqCst);
    let x = propose(&d.a, 9304, "the proposal", "mcp:a");
    d.wa.store(K + 20, Ordering::SeqCst);
    let reject =
        d.a.decide(&x, &a_reject(), "user@a")
            .expect(/* t */ "the reject on A");
    assert!(
        deliver(&d.a, &d.b).is_empty(),
        "the reject lands on B: both hold the proposal in the bin"
    );
    // A asks a status for it, over the reject A holds; B, which holds it
    // too, asks another: neither lands
    for status in [Status::Quarantined, Status::Active] {
        refused_by_name(
            &format!(
                "device A: a status `{}` over the reject it holds",
                status.as_str()
            ),
            &d.a,
            || d.a.set_status(&x, status, "user@a"),
            &x,
        );
        refused_by_name(
            &format!(
                "device B: a status `{}` over the reject it holds",
                status.as_str()
            ),
            &d.b,
            || d.b.set_status(&x, status, "user@b"),
            &x,
        );
    }
    let refused = sync(&d);
    assert!(refused.is_empty(), "{}", refused.join("\n"));
    one_state(&d, "a status written over a reject the writer holds");
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        assert_eq!(status(c, &x), "deleted", "device {who}: the refusal stands");
        assert_eq!(
            queue(c, &x),
            format!("rejected/{reject}"),
            "device {who}: the queue says so — and the row agrees"
        );
    }
    // the way back is the revert: the proposal returns to the queue, and
    // there a status lands
    d.wa.store(K + 30, Ordering::SeqCst);
    d.a.revert_decision(&reject, "ripensato", "user@a")
        .expect(/* t */ "the revert");
    assert_eq!(queue(&d.a, &x), "reverted/-", "back in the queue");
    d.wa.store(K + 40, Ordering::SeqCst);
    d.a.set_status(&x, Status::Active, "user@a")
        .expect(/* t */ "after the revert the status lands");
    assert_eq!(status(&d.a, &x), "active");
}

/// A PURE conflict copy lives without operations of its own: the first
/// word written on it has no base to lean on. That word is no
/// pre-v0.6 sequence — in a cell born in the v0.6 it is a hand that saw
/// none of the copy's other words. One device closes the copy, another
/// (blind) asks a status for it: the status sorts after the lapide, and
/// it is held.
#[test]
fn a_status_on_a_pure_conflict_copy_after_its_lapide_is_held() {
    let d = two_devices("lapcpy");
    let n = common::base_note(9305, "the body");
    d.wa.store(K + 10, Ordering::SeqCst);
    d.a.put_note(&n, "agent").expect(/* t */ "the note");
    assert!(deliver(&d.a, &d.b).is_empty(), "the note lands on B");
    // two blind body writes: the older one becomes a conflict copy
    d.wa.store(K + 20, Ordering::SeqCst);
    d.a.patch_note(
        &n.id,
        &NotePatch {
            body: Some("the body from A".into()),
            ..Default::default()
        },
        "agent",
    )
    .expect(/* t */ "the patch on A");
    d.wb.store(K + 30, Ordering::SeqCst);
    d.b.patch_note(
        &n.id,
        &NotePatch {
            body: Some("the body from B".into()),
            ..Default::default()
        },
        "agent",
    )
    .expect(/* t */ "the patch on B");
    let refused = sync(&d);
    assert!(refused.is_empty(), "{}", refused.join("\n"));
    one_state(&d, "two blind body writes");
    let copy =
        d.a.conflicts()
            .expect(/* t */ "the copies")
            .first()
            .expect(/* t */ "a copy is born")
            .copy_id;
    // B closes the copy; A, blind, asks a status for it — after the
    // lapide in the total order
    d.wb.store(K + 40, Ordering::SeqCst);
    d.b.delete_note(&copy, "user@b")
        .expect(/* t */ "the lapide on the copy");
    d.wa.store(K + 50, Ordering::SeqCst);
    d.a.set_status(&copy, Status::Active, "user@a")
        .expect(/* t */ "on A the copy is alive: the status is valid");
    assert!(
        the_op(&d.a, OpKind::SetStatus).base.is_none(),
        "a pure copy gives the first word on it nothing to lean on"
    );
    let refused = sync(&d);
    assert!(refused.is_empty(), "{}", refused.join("\n"));
    one_state(&d, "a status on a pure conflict copy after its lapide");
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        assert_eq!(
            status(c, &copy),
            "deleted",
            "device {who}: the lapide on the copy stands"
        );
    }
}

/// v0.6.22 (tappa 2; the fleet found it past its 512th case, seed
/// `9150555582332980295`): the HEAD of a closed note. A proposal is
/// refused; a third device, which had not seen the refusal, retouches the
/// title — a word the lapide holds. When the refusal reaches that
/// device the proposal is in the bin, and a local write there must lean
/// on the LAPIDE. The head derivation rooted the closed line at every
/// `delete_note` and knew no reject: the note had no head, the local
/// write fell back on «the newest operation» — the retouch —, leaned on
/// it, and applied on the writer ALONE, where every other copy held it:
/// three devices in the bin, the writer's out, and no refusal anywhere.
/// One rule now: the line a closed note leans on is the one
/// `tombstone_rule` judges.
///
/// v0.6.23: the write that leans on that head is a RESTORE — the one
/// local write that still may: a status over the lapide is refused by
/// name now (over a refusal nothing comes back by writing), where it
/// used to take the proposal out of the bin with the queue saying
/// `rejected`. The way back is the revert.
#[test]
fn a_local_write_over_a_reject_leans_on_the_lapide_not_on_a_held_word() {
    let d = two_devices("testa");
    let (c, wc) = common::cell_with("testac");
    d.wa.store(K + 10, Ordering::SeqCst);
    let x = propose(&d.a, 9401, "la proposta di 1", "mcp:a");
    assert!(deliver(&d.a, &d.b).is_empty(), "the proposal lands on B");
    assert!(
        deliver(&d.a, &c).is_empty(),
        "the init, the policy and the proposal land on C"
    );
    // B refuses; C, which did not see it, retouches the title; then the
    // refusal reaches C — out of order there: the proposal goes to the bin
    d.wb.store(K + 20, Ordering::SeqCst);
    let reject =
        d.b.decide(&x, &a_reject(), "user@b")
            .expect(/* t */ "the reject on B")
            .to_string();
    wc.store(K + 30, Ordering::SeqCst);
    c.patch_note(
        &x,
        &NotePatch {
            title: Some(Some("il titolo di 3".into())),
            ..Default::default()
        },
        "user",
    )
    .expect(
        /* t */ "on C the proposal is in the queue: the retouch is valid",
    );
    assert!(deliver(&d.b, &c).is_empty(), "the refusal lands on C");
    assert_eq!(status(&c, &x), "deleted", "C: in the bin, the retouch held");
    let lapide = the_op(&d.b, OpKind::Decide)
        .content_hash
        .get(..8)
        .expect(/* t */ "a hash")
        .to_string();
    let head = |cell: &Cell| -> Option<String> {
        cell.debug_column(&format!(
            "SELECT substr(content_hash, 1, 8) FROM note_heads WHERE note_id = '{x}'"
        ))
        .expect(/* t */ "the head")
        .first()
        .cloned()
    };
    assert_eq!(
        head(&c).as_deref(),
        Some(lapide.as_str()),
        "C: the head of the closed proposal is the lapide — not the retouch it holds"
    );
    // a status over the lapide the writer holds is refused, by name: over
    // a refusal nothing comes back by writing
    refused_by_name(
        "C: a status over the lapide of a refused proposal",
        &c,
        || c.set_status(&x, Status::Active, "user"),
        &x,
    );
    // C, which holds the lapide, restores the first version of the
    // proposal: the restore leans on the LAPIDE — never on the retouch
    wc.store(K + 40, Ordering::SeqCst);
    c.restore(&x, 1, "user")
        .expect(/* t */ "a restore over the lapide the writer holds");
    let restore_op = the_op(&c, OpKind::Restore);
    assert_eq!(
        restore_op.base.as_deref().map(|b| b.get(..8).unwrap_or(b)),
        Some(lapide.as_str()),
        "C: the local write leaned on the lapide"
    );
    assert_eq!(
        title(&c, &x),
        "il titolo di partenza",
        "C: the restore brought the first version back"
    );
    assert_eq!(
        status(&c, &x),
        "deleted",
        "C: and the proposal stays in the bin"
    );
    // everything travels: ONE state on the three devices, `verify` green
    let mut refused = Vec::new();
    for _ in 0..2 {
        for r in deliver(&d.a, &c) {
            refused.push(format!("device C refused {r}"));
        }
        for r in deliver(&d.b, &c) {
            refused.push(format!("device C refused {r}"));
        }
        for r in deliver(&c, &d.a) {
            refused.push(format!("device A refused {r}"));
        }
        for r in deliver(&c, &d.b) {
            refused.push(format!("device B refused {r}"));
        }
    }
    assert!(refused.is_empty(), "{}", refused.join("\n"));
    let digest = d.a.replicated_digest().expect(/* t */ "the digest");
    for (who, cell) in [("A", &d.a), ("B", &d.b), ("C", &c)] {
        assert_eq!(
            cell.replicated_digest().expect(/* t */ "the digest"),
            digest,
            "device {who}: another state"
        );
        assert_eq!(
            status(cell, &x),
            "deleted",
            "device {who}: the refusal stands on every copy"
        );
        assert_eq!(
            queue(cell, &x),
            format!("rejected/{reject}"),
            "device {who}: the queue keeps its word"
        );
        let vr = cell.verify().expect(/* t */ "verify");
        assert!(
            vr.ok(),
            "device {who}: verify sees something: {:?}",
            vr.mismatch
        );
    }
}

/// A proposal that would correct a note, refused. The refusal closes the
/// PROPOSAL; the note it named is not touched — so the refusal is no
/// lapide of the note. v0.6.22 (tappa 4): the rule of the lapide first
/// took it for one, because the refusal stands in the log of both, the
/// proposal and its target. Then the hand that holds the note's own
/// lapide rewrote the body: the rewrite leaned on the refusal and was
/// held — `patch_note` answered Ok, the note stayed in the bin, `verify`
/// stayed green, and every device agreed on a write the writer could
/// not see. The caccia found the twin defect on `export_import_equality`
/// (seed `14431486236926282838`: two rewrites made one after the other
/// became «concurrent», and a copy was born).
#[test]
fn a_refused_proposal_is_no_lapide_of_its_target() {
    let d = two_devices("rifber");
    d.wa.store(K + 10, Ordering::SeqCst);
    let n = common::base_note(9401, "il corpo");
    d.a.put_note(&n, "user@a").expect(/* t */ "the note");
    assert!(deliver(&d.a, &d.b).is_empty(), "the note lands on B");
    // the note goes to the bin; a correction of it is proposed, refused
    d.wa.store(K + 20, Ordering::SeqCst);
    d.a.delete_note(&n.id, "user@a")
        .expect(/* t */ "the lapide on A");
    d.wa.store(K + 30, Ordering::SeqCst);
    let x = propose_a_correction(&d.a, 9402, &n.id, "la correzione", "mcp:a");
    assert!(deliver(&d.a, &d.b).is_empty(), "the proposal lands on B");
    d.wa.store(K + 40, Ordering::SeqCst);
    let reject =
        d.a.decide(&x, &a_reject(), "user@a")
            .expect(/* t */ "the refusal on A")
            .to_string();
    assert_eq!(
        status(&d.a, &n.id),
        "deleted",
        "a refusal does not touch the target"
    );
    // the hand that holds the lapide rewrites the body: the note reopens
    d.wa.store(K + 50, Ordering::SeqCst);
    d.a.patch_note(
        &n.id,
        &NotePatch {
            body: Some("il corpo riscritto".into()),
            ..Default::default()
        },
        "user@a",
    )
    .expect(/* t */ "the rewrite over the lapide the writer holds");
    assert_eq!(
        status(&d.a, &n.id),
        "active",
        "the refusal is no lapide of the target: the note comes back"
    );
    assert_eq!(
        body(&d.a, &n.id),
        "il corpo riscritto",
        "and the body written is the body shown"
    );
    let refused = sync(&d);
    assert!(refused.is_empty(), "{}", refused.join("\n"));
    one_state(&d, "a refused proposal is no lapide of its target");
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        assert_eq!(status(c, &n.id), "active", "device {who}: the note is back");
        assert_eq!(body(c, &n.id), "il corpo riscritto", "device {who}");
        assert_eq!(
            status(c, &x),
            "deleted",
            "device {who}: the proposal is in the bin"
        );
        assert_eq!(
            queue(c, &x),
            format!("rejected/{reject}"),
            "device {who}: the queue says it"
        );
        assert!(
            c.conflicts().expect(/* t */ "the copies").is_empty(),
            "device {who}: no copy of a note rewritten once"
        );
    }
}

/// Two rewrites of a note, one after the other on the same device, with
/// a refused proposal in between: the second saw the first — no copy is
/// born. With the refusal taken for a lapide of the target, the delete
/// written after it leaned on the refusal, the note's chain broke there
/// (the refusal's base is the proposal's), and the two rewrites looked
/// concurrent: the shape of the seed `14431486236926282838`.
#[test]
fn two_rewrites_of_a_note_separated_by_a_refusal_are_no_conflict() {
    let d = two_devices("rifcat");
    d.wa.store(K + 10, Ordering::SeqCst);
    let n = common::base_note(9403, "il corpo");
    d.a.put_note(&n, "user@a").expect(/* t */ "the note");
    assert!(deliver(&d.a, &d.b).is_empty(), "the note lands on B");
    // the first rewrite, over a lapide the writer holds
    d.wa.store(K + 20, Ordering::SeqCst);
    d.a.delete_note(&n.id, "user@a")
        .expect(/* t */ "the lapide");
    d.wa.store(K + 30, Ordering::SeqCst);
    d.a.patch_note(
        &n.id,
        &NotePatch {
            body: Some("il primo corpo riscritto".into()),
            ..Default::default()
        },
        "user@a",
    )
    .expect(/* t */ "the first rewrite");
    // the bin again; a correction proposed and refused; the bin once more
    d.wa.store(K + 40, Ordering::SeqCst);
    d.a.delete_note(&n.id, "user@a")
        .expect(/* t */ "the lapide");
    d.wa.store(K + 50, Ordering::SeqCst);
    let x = propose_a_correction(&d.a, 9404, &n.id, "la correzione", "mcp:a");
    d.wa.store(K + 60, Ordering::SeqCst);
    d.a.decide(&x, &a_reject(), "user@a")
        .expect(/* t */ "the refusal: the proposal is in the queue");
    d.wa.store(K + 70, Ordering::SeqCst);
    d.a.delete_note(&n.id, "user@a")
        .expect(/* t */ "the lapide, over the bin");
    // the second rewrite, over the lapide the writer holds
    d.wa.store(K + 80, Ordering::SeqCst);
    d.a.patch_note(
        &n.id,
        &NotePatch {
            body: Some("il secondo corpo riscritto".into()),
            ..Default::default()
        },
        "user@a",
    )
    .expect(/* t */ "the second rewrite");
    assert_eq!(
        body(&d.a, &n.id),
        "il secondo corpo riscritto",
        "the second rewrite is the body shown"
    );
    assert!(
        d.a.conflicts().expect(/* t */ "the copies").is_empty(),
        "the second rewrite saw the first: no copy {:?}",
        d.a.conflicts().expect(/* t */ "the copies")
    );
    let refused = sync(&d);
    assert!(refused.is_empty(), "{}", refused.join("\n"));
    one_state(&d, "two rewrites separated by a refusal");
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        assert_eq!(status(c, &n.id), "active", "device {who}: the note is back");
        assert_eq!(body(c, &n.id), "il secondo corpo riscritto", "device {who}");
        assert!(
            c.conflicts().expect(/* t */ "the copies").is_empty(),
            "device {who}: no copy"
        );
    }
}

/// A proposal that would correct `target`, in the queue of the cell.
fn propose_a_correction(c: &Cell, id: u32, target: &Ulid, text: &str, actor: &str) -> Ulid {
    c.propose(
        &ProposalInput {
            note: common::base_note(id, text),
            mode: ProposalMode::Supersede(*target),
            client: Some("test".into()),
            reason: Some("why".into()),
        },
        actor,
        &ProposeContext::default(),
    )
    .expect(/* t */ "the proposal")
    .id
    .expect(/* t */ "the proposed note")
}

/// v0.6.22 (tappa 5): a body write on a proposal that was refused is
/// REFUSED AT CREATION, by name. It answered Ok and landed nowhere —
/// the mute defect the judge of the local write exists to forbid. The
/// refusal is the proposal's lapide, and the way back is the revert of
/// that decision (a human's word, never a text): a write does not
/// bring the proposal back, and whoever writes is told so. The same
/// write, written where the proposal was still in the queue, arrives
/// where it was refused and stays in the log without effect: an
/// operation valid where it was written lands everywhere, and the
/// arrival never refuses for the state.
#[test]
fn a_body_write_on_a_refused_proposal_is_refused_by_name() {
    let d = two_devices("rifnom");
    d.wa.store(K + 10, Ordering::SeqCst);
    let x = propose(&d.a, 9901, "the proposal", "mcp:a");
    let title_before = title(&d.a, &x);
    assert!(
        deliver(&d.a, &d.b).is_empty(),
        "the proposal is in the queue on both"
    );
    // A refuses it; B, blind, still holds it in the queue
    d.wa.store(K + 30, Ordering::SeqCst);
    let reject =
        d.a.decide(&x, &a_reject(), "user@a")
            .expect(/* t */ "the refusal on A");
    assert_eq!(
        status(&d.a, &x),
        "deleted",
        "the proposal is in the bin on A"
    );
    // the body write on A: refused, by name — and nothing is written
    let before = op_set(&d.a);
    let err =
        d.a.patch_note(
            &x,
            &NotePatch {
                body: Some("il testo dell'agente".into()),
                ..Default::default()
            },
            "user@a",
        )
        .expect_err(
            /* t */ "a body write on a refused proposal is refused at creation",
        );
    assert!(
        matches!(&err, CellError::ProposalRejected { proposal } if *proposal == x.to_string()),
        "{err}"
    );
    assert!(
        err.to_string().contains(&x.to_string()),
        "the message names the proposal: {err}"
    );
    assert_eq!(op_set(&d.a), before, "a refused write writes nothing");
    // a title in the same patch does not slip through: the write is
    // refused whole
    let err =
        d.a.patch_note(
            &x,
            &NotePatch {
                title: Some(Some("un titolo ritoccato".into())),
                body: Some("il testo dell'agente".into()),
                ..Default::default()
            },
            "user@a",
        )
        .expect_err(/* t */ "a write that carries a body is refused whole");
    assert!(matches!(err, CellError::ProposalRejected { .. }), "{err}");
    assert_eq!(op_set(&d.a), before, "a refused write writes nothing");
    assert_eq!(title(&d.a, &x), title_before, "the title is the proposal's");
    assert_eq!(body(&d.a, &x), "the proposal", "the body is the proposal's");
    assert_eq!(status(&d.a, &x), "deleted");
    assert_eq!(queue(&d.a, &x), format!("rejected/{reject}"));
    // the way back is the revert — a human's word: the proposal returns to
    // the queue, and a write lands
    d.wa.store(K + 50, Ordering::SeqCst);
    let decision = the_op(&d.a, OpKind::Decide).op_id;
    d.a.revert_decision(&decision, "ripensato", "user")
        .expect(/* t */ "the revert");
    assert_eq!(queue(&d.a, &x), "reverted/-", "back in the queue");
    d.wa.store(K + 60, Ordering::SeqCst);
    d.a.patch_note(
        &x,
        &NotePatch {
            body: Some("dopo il revert".into()),
            ..Default::default()
        },
        "user@a",
    )
    .expect(/* t */ "after the revert the write lands");
    assert_eq!(body(&d.a, &x), "dopo il revert");

    // THE ARRIVAL: the same write, written where the proposal was still
    // in the queue — it lands everywhere, and where the proposal was
    // refused it stays in the log without effect. The arrival never
    // refuses for the state.
    let d = two_devices("rifarr");
    d.wa.store(K + 10, Ordering::SeqCst);
    let x = propose(&d.a, 9903, "the proposal", "mcp:a");
    assert!(
        deliver(&d.a, &d.b).is_empty(),
        "the proposal is in the queue on both"
    );
    // A refuses it; B, blind, still holds it in the queue
    d.wa.store(K + 30, Ordering::SeqCst);
    let reject =
        d.a.decide(&x, &a_reject(), "user@a")
            .expect(/* t */ "the refusal on A");
    // B writes the body after the refusal, not having seen it: valid
    // where it is written
    d.wb.store(K + 40, Ordering::SeqCst);
    d.b.patch_note(
        &x,
        &NotePatch {
            body: Some("il testo dell'agente".into()),
            ..Default::default()
        },
        "user@b",
    )
    .expect(/* t */ "on B the proposal is still in the queue");
    // it arrives on A after the refusal: no refusal, no effect — and the
    // log keeps it
    let refused = sync(&d);
    assert!(refused.is_empty(), "{}", refused.join("\n"));
    one_state(&d, "a body write written over the refusal arrives");
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        assert_eq!(status(c, &x), "deleted", "device {who}: the lapide stands");
        assert_eq!(
            body(c, &x),
            "the proposal",
            "device {who}: the arriving write had no effect"
        );
        assert_eq!(
            queue(c, &x),
            format!("rejected/{reject}"),
            "device {who}: the queue says so"
        );
        assert!(
            c.ops()
                .expect(/* t */ "the log")
                .iter()
                .any(|op| op.kind == OpKind::PatchNote),
            "device {who}: the write stayed in the log"
        );
    }
}

/// v0.6.23: a word the engines up to the v0.6.22 could write over a
/// refusal — hand-minted, as an old device wrote it: nothing here can
/// write it any more. `base` is the operation it leans on, `ms` its place
/// in the total order.
fn an_old_engine_word(
    x: Ulid,
    tag: &str,
    ms: u64,
    kind: OpKind,
    base: String,
    set: serde_json::Value,
) -> Op {
    let h = blake3::hash(format!("old-engine/{tag}").as_bytes());
    let b = h.as_bytes();
    let mut randomness: u128 = 0;
    for byte in &b[..10] {
        randomness = (randomness << 8) | u128::from(*byte);
    }
    let mut salt = [0_u8; 16];
    salt.copy_from_slice(&b[10..26]);
    let at = engramma_core::format::At(
        time::OffsetDateTime::from_unix_timestamp((K / 1000) as i64).expect(/* t */ "a date"),
    )
    .to_db_string();
    let mut body = serde_json::json!({ "id": x.to_string(), "updated_at": at });
    for (k, v) in set.as_object().expect(/* t */ "an object") {
        body[k] = v.clone();
    }
    engramma_core::cell::ops::make_op(engramma_core::cell::ops::OpParts {
        op_id: Ulid::from_parts(K, randomness),
        hlc: engramma_core::hlc::Hlc {
            physical_ms: ms,
            counter: 0,
            node: "old0000000000x".into(),
        },
        actor: "device-old".into(),
        kind,
        note_id: Some(x),
        base: Some(base),
        body,
        salt: salt.to_vec(),
        device: None,
        sig: None,
    })
    .expect(/* t */ "a well-formed operation")
}

/// The refusal by name: the write answers `ProposalRejected` with the
/// proposal's id, and writes nothing.
fn refused_by_name(what: &str, c: &Cell, write: impl FnOnce() -> Result<(), CellError>, x: &Ulid) {
    let before = op_set(c);
    let err = match write() {
        Ok(()) => panic!("{what}: the write answered Ok — it must be refused at creation"),
        Err(e) => e,
    };
    assert!(
        matches!(&err, CellError::ProposalRejected { proposal } if *proposal == x.to_string()),
        "{what}: {err}"
    );
    assert_eq!(op_set(c), before, "{what}: a refused write writes nothing");
}

/// v0.6.23 (tappa 1): the BROTHER of the agent over the human line (REPORT
/// v0.6.22, «Da non dimenticare», 2; `open-defects.txt`). A header-only
/// patch, or a status, written over the reject the writer HOLDS, answers
/// Ok and brings the row of a REFUSED proposal out of the bin — `active`,
/// or `quarantined` — while the queue keeps saying `rejected`: a write of
/// whoever holds the refusal steps over a human decision, and the row and
/// the queue disagree. It is not mute (`verify` is green: the state is the
/// one the rule derives), and two tests of the v0.6.22 hold it as wanted
/// (`a_status_written_over_a_reject_the_writer_holds_applies`, the end of
/// `a_local_write_over_a_reject_leans_on_the_lapide_not_on_a_held_word`).
/// **Red on the engine of the v0.6.22.**
///
/// The demand: over a refusal nothing comes back by writing. At creation
/// the write is refused by name (`ProposalRejected`; `PROPOSAL_REJECTED`
/// in the binding: the same code for two shapes more), whoever writes; on
/// arrival, and in the replay, it stays in the log without effect — the
/// engines up to the v0.6.22 wrote such words, and they answered Ok where
/// they were written. The way back is the revert of the decision, which
/// returns the proposal to the queue: there a write lands.
#[test]
fn a_header_write_on_a_refused_proposal_is_refused_by_name() {
    // THE CREATION: both devices hold the refusal
    let d = two_devices("rifint");
    d.wa.store(K + 10, Ordering::SeqCst);
    let x = propose(&d.a, 9905, "the proposal", "mcp:a");
    let title_before = title(&d.a, &x);
    assert!(
        deliver(&d.a, &d.b).is_empty(),
        "the proposal is in the queue on both"
    );
    d.wa.store(K + 30, Ordering::SeqCst);
    let reject =
        d.a.decide(&x, &a_reject(), "user@a")
            .expect(/* t */ "the refusal on A");
    assert!(
        deliver(&d.a, &d.b).is_empty(),
        "the refusal lands on B: both hold the proposal in the bin"
    );
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        // a header-only patch over the reject the writer holds: an agent's
        refused_by_name(
            &format!("device {who}: a header patch on a refused proposal"),
            c,
            || {
                c.patch_note(
                    &x,
                    &NotePatch {
                        title: Some(Some("un titolo ritoccato".into())),
                        ..Default::default()
                    },
                    "mcp:a",
                )
            },
            &x,
        );
        // a status — the way out of the bin for a deleted note is no way
        // out of a refusal: not `active`, and not `quarantined` either
        for status in [Status::Active, Status::Quarantined] {
            refused_by_name(
                &format!(
                    "device {who}: a status `{}` on a refused proposal",
                    status.as_str()
                ),
                c,
                || c.set_status(&x, status, "user"),
                &x,
            );
        }
        assert_eq!(
            title(c, &x),
            title_before,
            "device {who}: the title is the proposal's"
        );
        assert_eq!(
            status(c, &x),
            "deleted",
            "device {who}: the proposal stays in the bin"
        );
        assert_eq!(
            queue(c, &x),
            format!("rejected/{reject}"),
            "device {who}: the queue says so — and the row agrees"
        );
    }
    // the way back is the revert: the proposal returns to the queue, and a
    // header write lands
    d.wa.store(K + 50, Ordering::SeqCst);
    let decision = the_op(&d.a, OpKind::Decide).op_id;
    d.a.revert_decision(&decision, "ripensato", "user@a")
        .expect(/* t */ "the revert");
    assert_eq!(queue(&d.a, &x), "reverted/-", "back in the queue");
    d.wa.store(K + 60, Ordering::SeqCst);
    d.a.patch_note(
        &x,
        &NotePatch {
            title: Some(Some("il titolo dopo il revert".into())),
            ..Default::default()
        },
        "mcp:a",
    )
    .expect(/* t */ "after the revert the header write lands");
    assert_eq!(title(&d.a, &x), "il titolo dopo il revert");

    // THE ARRIVAL: the same words, as the engines up to the v0.6.22 wrote
    // them — over the refusal, leaning on it, where they answered Ok: a
    // title over the refusal, then a status over the title. They reach a
    // device that holds the refusal: no refusal, no effect — and the log
    // keeps them.
    let d = two_devices("rifinarr");
    d.wa.store(K + 10, Ordering::SeqCst);
    let x = propose(&d.a, 9906, "the proposal", "mcp:a");
    assert!(
        deliver(&d.a, &d.b).is_empty(),
        "the proposal is in the queue on both"
    );
    d.wa.store(K + 30, Ordering::SeqCst);
    let reject =
        d.a.decide(&x, &a_reject(), "user@a")
            .expect(/* t */ "the refusal on A");
    assert!(deliver(&d.a, &d.b).is_empty(), "the refusal lands on B");
    let title_before = title(&d.b, &x);
    let refusal = the_op(&d.a, OpKind::Decide).content_hash;
    let title_word = an_old_engine_word(
        x,
        "title",
        K + 40,
        OpKind::PatchNote,
        refusal,
        serde_json::json!({ "set": { "title": "il titolo di ieri" } }),
    );
    let status_word = an_old_engine_word(
        x,
        "status",
        K + 41,
        OpKind::SetStatus,
        title_word.content_hash.clone(),
        serde_json::json!({ "status": "active" }),
    );
    for word in [&title_word, &status_word] {
        d.b.ingest_op(word).unwrap_or_else(|e| {
            panic!(
                "the arrival of a `{}` never refuses for the state: {e}",
                word.kind.as_str()
            )
        });
    }
    let refused = sync(&d);
    assert!(refused.is_empty(), "{}", refused.join("\n"));
    one_state(&d, "a header word written over the refusal arrives");
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        assert_eq!(
            status(c, &x),
            "deleted",
            "device {who}: the refusal stands — the words had no effect"
        );
        assert_eq!(
            title(c, &x),
            title_before,
            "device {who}: the title did not move"
        );
        assert_eq!(
            queue(c, &x),
            format!("rejected/{reject}"),
            "device {who}: the queue says so"
        );
        let kept: usize = c
            .ops()
            .expect(/* t */ "the log")
            .iter()
            .filter(|op| {
                op.note_id == Some(x) && matches!(op.kind, OpKind::PatchNote | OpKind::SetStatus)
            })
            .count();
        assert_eq!(kept, 2, "device {who}: the two words stayed in the log");
    }
}

/// v0.6.23 (tappa 1): THE ROAD AROUND the refusal by name. A `delete_note`
/// over a proposal that is already in the bin — a redundant delete by
/// whoever holds the refusal, or a blind one from a device that had not
/// seen it — becomes the NEWEST lapide. From there the refusal of the
/// v0.6.22 is gone: over that delete every write lands again, the body's
/// included. A body patch, a title, a status: all answer Ok, the row comes
/// out of the bin, and the queue still says `rejected` — on every device
/// after the sync, `verify` green. **Red on the engine of the v0.6.22.**
///
/// The demand: a refusal is the lapide of its proposal FOR AS LONG AS IT
/// STANDS — whatever lapide was written after it. The newest lapide is not
/// the question; the decision is: while the effective decision on the
/// proposal is a reject that nothing annulled, every write that asks the
/// lapide is held (at creation: refused by name; on arrival: without
/// effect). The way back is the revert
/// (`a_word_the_refusal_holds_does_not_stand_in_the_way_of_the_revert`).
#[test]
fn a_delete_over_a_refused_proposal_leaves_the_writes_refused() {
    // ONE DEVICE: the refusal, then a delete over the bin
    let d = two_devices("rifdel");
    d.wa.store(K + 10, Ordering::SeqCst);
    let x = propose(&d.a, 9907, "the proposal", "mcp:a");
    assert!(
        deliver(&d.a, &d.b).is_empty(),
        "the proposal is in the queue on both"
    );
    d.wa.store(K + 30, Ordering::SeqCst);
    let reject =
        d.a.decide(&x, &a_reject(), "user@a")
            .expect(/* t */ "the refusal on A");
    d.wa.store(K + 40, Ordering::SeqCst);
    d.a.delete_note(&x, "user@a")
        .expect(/* t */ "a lapide is always allowed, over the bin too");
    assert_eq!(
        the_op(&d.a, OpKind::DeleteNote).base.as_deref(),
        Some(the_op(&d.a, OpKind::Decide).content_hash.as_str()),
        "the delete leans on the refusal: its author holds it"
    );
    let before = op_set(&d.a);
    refused_by_name(
        "over the delete that follows a refusal, the BODY write",
        &d.a,
        || {
            d.a.patch_note(
                &x,
                &NotePatch {
                    body: Some("il testo dell'agente".into()),
                    ..Default::default()
                },
                "mcp:a",
            )
        },
        &x,
    );
    refused_by_name(
        "over the delete that follows a refusal, a header patch",
        &d.a,
        || {
            d.a.patch_note(
                &x,
                &NotePatch {
                    title: Some(Some("un titolo ritoccato".into())),
                    ..Default::default()
                },
                "mcp:a",
            )
        },
        &x,
    );
    refused_by_name(
        "over the delete that follows a refusal, a status",
        &d.a,
        || d.a.set_status(&x, Status::Active, "user@a"),
        &x,
    );
    assert_eq!(op_set(&d.a), before, "nothing was written");
    assert_eq!(status(&d.a, &x), "deleted", "the proposal stays in the bin");
    assert_eq!(
        queue(&d.a, &x),
        format!("rejected/{reject}"),
        "and the queue says so"
    );

    // TWO DEVICES: A refuses; B, blind, deletes. Both hold the refusal AND
    // the delete: whoever holds the delete writes a status over it
    let d = two_devices("rifdue");
    d.wa.store(K + 10, Ordering::SeqCst);
    let x = propose(&d.a, 9908, "the proposal", "mcp:a");
    assert!(
        deliver(&d.a, &d.b).is_empty(),
        "the proposal is in the queue on both"
    );
    d.wa.store(K + 30, Ordering::SeqCst);
    let reject =
        d.a.decide(&x, &a_reject(), "user@a")
            .expect(/* t */ "the refusal on A");
    d.wb.store(K + 40, Ordering::SeqCst);
    d.b.delete_note(&x, "user@b")
        .expect(/* t */ "B, blind to the refusal, deletes");
    let refused = sync(&d);
    assert!(refused.is_empty(), "{}", refused.join("\n"));
    one_state(&d, "a refusal, then a blind delete");
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        assert_eq!(status(c, &x), "deleted", "device {who}: in the bin");
        assert_eq!(
            queue(c, &x),
            format!("rejected/{reject}"),
            "device {who}: the queue says so"
        );
        refused_by_name(
            &format!("device {who}: a status over the delete that follows a refusal"),
            c,
            || c.set_status(&x, Status::Active, "user"),
            &x,
        );
        refused_by_name(
            &format!("device {who}: a header patch over the delete that follows a refusal"),
            c,
            || {
                c.patch_note(
                    &x,
                    &NotePatch {
                        title: Some(Some("un titolo ritoccato".into())),
                        ..Default::default()
                    },
                    "mcp:a",
                )
            },
            &x,
        );
        assert_eq!(status(c, &x), "deleted", "device {who}: still in the bin");
    }

    // THE ARRIVAL: the words an engine up to the v0.6.22 wrote after the
    // delete — a body over the delete, a title over the body, a status over
    // the title. They reach a device that holds the refusal and the delete:
    // no refusal, no effect, and the log keeps them.
    let lapide = the_op(&d.a, OpKind::DeleteNote).content_hash;
    let body_word = an_old_engine_word(
        x,
        "body",
        K + 50,
        OpKind::PatchNote,
        lapide,
        serde_json::json!({ "set": { "body": "il testo di ieri" } }),
    );
    let title_word = an_old_engine_word(
        x,
        "title",
        K + 51,
        OpKind::PatchNote,
        body_word.content_hash.clone(),
        serde_json::json!({ "set": { "title": "il titolo di ieri" } }),
    );
    let status_word = an_old_engine_word(
        x,
        "status",
        K + 52,
        OpKind::SetStatus,
        title_word.content_hash.clone(),
        serde_json::json!({ "status": "active" }),
    );
    for word in [&body_word, &title_word, &status_word] {
        d.b.ingest_op(word).unwrap_or_else(|e| {
            panic!(
                "the arrival of a `{}` never refuses for the state: {e}",
                word.kind.as_str()
            )
        });
    }
    let refused = sync(&d);
    assert!(refused.is_empty(), "{}", refused.join("\n"));
    one_state(
        &d,
        "words written over the delete that follows a refusal arrive",
    );
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        assert_eq!(
            status(c, &x),
            "deleted",
            "device {who}: the refusal stands — the words had no effect"
        );
        assert_eq!(
            body(c, &x),
            "the proposal",
            "device {who}: the body is the proposal's"
        );
        assert_eq!(
            title(c, &x),
            "il titolo di partenza",
            "device {who}: the title is the proposal's"
        );
        assert_eq!(
            queue(c, &x),
            format!("rejected/{reject}"),
            "device {who}: the queue says so"
        );
    }
}

/// v0.6.23 (tappa 1): THE WAY BACK. `revert_decision` is refused whenever
/// ANY operation touched the proposal after the decision — and among those
/// operations are the words the refusal HELD: a body, a title or a status
/// written on a device that had not seen the refusal, arrived after it,
/// landed nowhere (green: `a_header_patch_after_a_reject_it_did_not_see_
/// is_held`). On the engine of the v0.6.22 such a proposal can neither be
/// written (`PROPOSAL_REJECTED`) nor annulled (`Conflict`): the way back
/// the v0.6.22 promised is closed, exactly where an older engine wrote
/// over a refusal. The same for a `delete_note` over the bin. And the
/// header patch of today, which lands, closes it too.
/// **Red on the engine of the v0.6.22.**
///
/// The demand: nothing that had no effect stands in the way of the revert.
/// The words a standing refusal holds, and a lapide over its bin, do not
/// count among the later operations of a REFUSED proposal: the revert
/// goes, the proposal returns to the queue, and a write lands. What moved
/// the proposal still blocks, as ever (a `restore`).
#[test]
fn a_word_the_refusal_holds_does_not_stand_in_the_way_of_the_revert() {
    // A refuses; B, which still holds the proposal in the queue, writes a
    // body, a title and a status — valid where they are written
    let d = two_devices("rifrev");
    d.wa.store(K + 10, Ordering::SeqCst);
    let x = propose(&d.a, 9909, "the proposal", "mcp:a");
    assert!(
        deliver(&d.a, &d.b).is_empty(),
        "the proposal is in the queue on both"
    );
    d.wa.store(K + 30, Ordering::SeqCst);
    let reject =
        d.a.decide(&x, &a_reject(), "user@a")
            .expect(/* t */ "the refusal on A");
    d.wb.store(K + 40, Ordering::SeqCst);
    d.b.patch_note(
        &x,
        &NotePatch {
            body: Some("il testo scritto alla cieca".into()),
            ..Default::default()
        },
        "mcp:b",
    )
    .expect(/* t */ "on B the proposal is still in the queue");
    d.wb.store(K + 41, Ordering::SeqCst);
    d.b.patch_note(
        &x,
        &NotePatch {
            title: Some(Some("il titolo scritto alla cieca".into())),
            ..Default::default()
        },
        "mcp:b",
    )
    .expect(/* t */ "on B the proposal is still in the queue");
    d.wb.store(K + 42, Ordering::SeqCst);
    d.b.set_status(&x, Status::Active, "mcp:b")
        .expect(/* t */ "on B the proposal is still in the queue");
    // everything travels: the words are held on both — no effect
    let refused = sync(&d);
    assert!(refused.is_empty(), "{}", refused.join("\n"));
    one_state(&d, "blind words arrive after the refusal");
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        assert_eq!(status(c, &x), "deleted", "device {who}: the refusal stands");
        assert_eq!(
            body(c, &x),
            "the proposal",
            "device {who}: the words had no effect"
        );
        assert_eq!(
            queue(c, &x),
            format!("rejected/{reject}"),
            "device {who}: the queue says so"
        );
    }
    // the revert goes: the words had no effect, there is nothing to land over
    d.wa.store(K + 60, Ordering::SeqCst);
    d.a.revert_decision(&reject, "ripensato", "user@a")
        .expect(/* t */ "the way back is the revert, held words or not");
    assert_eq!(queue(&d.a, &x), "reverted/-", "back in the queue");
    d.wa.store(K + 70, Ordering::SeqCst);
    d.a.patch_note(
        &x,
        &NotePatch {
            body: Some("dopo il revert".into()),
            ..Default::default()
        },
        "mcp:a",
    )
    .expect(/* t */ "after the revert the write lands");
    let refused = sync(&d);
    assert!(refused.is_empty(), "{}", refused.join("\n"));
    one_state(&d, "the revert over held words");
    for who in ["A", "B"] {
        let c = if who == "A" { &d.a } else { &d.b };
        assert_eq!(
            queue(c, &x),
            "reverted/-",
            "device {who}: the queue says the decision was annulled"
        );
        assert_eq!(
            body(c, &x),
            "dopo il revert",
            "device {who}: the write after the revert is the body"
        );
    }

    // a lapide over the bin is no obstacle either — its own, redundant
    let d = two_devices("rifrevd");
    d.wa.store(K + 10, Ordering::SeqCst);
    let x = propose(&d.a, 9910, "the proposal", "mcp:a");
    assert!(
        deliver(&d.a, &d.b).is_empty(),
        "the proposal is in the queue on both"
    );
    d.wa.store(K + 30, Ordering::SeqCst);
    let reject =
        d.a.decide(&x, &a_reject(), "user@a")
            .expect(/* t */ "the refusal on A");
    d.wa.store(K + 40, Ordering::SeqCst);
    d.a.delete_note(&x, "user@a")
        .expect(/* t */ "the delete over the bin");
    d.wa.store(K + 60, Ordering::SeqCst);
    d.a.revert_decision(&reject, "ripensato", "user@a").expect(
        /* t */ "a lapide over the bin does not stand in the way",
    );
    assert_eq!(queue(&d.a, &x), "reverted/-", "back in the queue");
}

/// v0.6.22 (tappa 5): a write on an OPEN copy whose original is in the
/// bin LANDS, and takes the copy. The copy is hidden — the bin's read
/// rule (v0.6.9) — but a hand that writes on it makes the copy a note
/// of its own: nothing held, nothing to refuse. (The judge of the local
/// write carried an exception for «a copy that follows its original's
/// lapide»: no such shape exists — 8 192 cases of the fleet found none,
/// and a refusal here would shut the road by which a copy is taken.) A
/// copy deleted by its own hand is an ordinary lapide: who holds it
/// reopens it.
#[test]
fn a_write_on_an_open_copy_under_its_lapide_lands_and_takes_the_copy() {
    let d = two_devices("copia");
    let n = common::base_note(9951, "prima\nseconda\nterza");
    d.wa.store(K + 10, Ordering::SeqCst);
    d.a.put_note(&n, "homun:user").expect(/* t */ "the note");
    assert!(deliver(&d.a, &d.b).is_empty(), "the note lands on B");
    // two blind body writes of a human hand: the older one becomes a copy
    d.wa.store(K + 20, Ordering::SeqCst);
    d.a.patch_note(
        &n.id,
        &NotePatch {
            body: Some("prima\nmanopola smeraldo\nterza".into()),
            ..Default::default()
        },
        "homun:user",
    )
    .expect(/* t */ "the write on A");
    d.wb.store(K + 30, Ordering::SeqCst);
    d.b.patch_note(
        &n.id,
        &NotePatch {
            body: Some("prima\nocchiello turchino\nterza".into()),
            ..Default::default()
        },
        "homun:user",
    )
    .expect(/* t */ "the write on B");
    assert!(sync(&d).is_empty());
    one_state(&d, "two blind body writes");
    let copy =
        d.a.conflicts()
            .expect(/* t */ "the copies")
            .first()
            .expect(/* t */ "a copy is born")
            .copy_id;
    assert_eq!(
        status(&d.a, &copy),
        "active",
        "a human hand's copy is alive"
    );
    // the original goes to the bin: the copy is hidden with it
    d.wa.store(K + 40, Ordering::SeqCst);
    d.a.delete_note(&n.id, "homun:user")
        .expect(/* t */ "the lapide on the original");
    assert!(sync(&d).is_empty());
    assert_eq!(status(&d.a, &n.id), "deleted");
    assert_eq!(
        status(&d.a, &copy),
        "active",
        "the row of the copy is alive…"
    );
    assert!(
        d.a.get(&copy).is_err(),
        "…and hidden: the copy is in the bin with its original"
    );
    assert!(!d.a.note_ids().expect(/* t */ "the ids").contains(&copy));
    // the write lands, and takes the copy: from here it is a note of its own
    d.wa.store(K + 50, Ordering::SeqCst);
    d.a.patch_note(
        &copy,
        &NotePatch {
            body: Some("la copia presa".into()),
            ..Default::default()
        },
        "homun:user",
    )
    .expect(/* t */ "the write on the copy lands");
    assert_eq!(
        d.a.get(&copy)
            .expect(/* t */ "the copy is a living note")
            .body,
        "la copia presa"
    );
    assert!(d.a.note_ids().expect(/* t */ "the ids").contains(&copy));
    assert_eq!(
        status(&d.a, &n.id),
        "deleted",
        "the original stays in the bin"
    );
    assert!(sync(&d).is_empty());
    one_state(&d, "the copy is taken");
    assert_eq!(
        d.b.get(&copy).expect(/* t */ "on B too").body,
        "la copia presa"
    );
    // a copy deleted by its own hand is an ordinary lapide: who holds it
    // reopens it
    d.wa.store(K + 60, Ordering::SeqCst);
    d.a.delete_note(&copy, "homun:user")
        .expect(/* t */ "the lapide on the copy");
    assert_eq!(status(&d.a, &copy), "deleted");
    d.wa.store(K + 70, Ordering::SeqCst);
    d.a.patch_note(
        &copy,
        &NotePatch {
            body: Some("la copia riaperta".into()),
            ..Default::default()
        },
        "homun:user",
    )
    .expect(
        /* t */ "the hand that holds the lapide reopens the copy",
    );
    assert_eq!(status(&d.a, &copy), "active");
    assert_eq!(
        d.a.get(&copy).expect(/* t */ "visible").body,
        "la copia riaperta"
    );
}
