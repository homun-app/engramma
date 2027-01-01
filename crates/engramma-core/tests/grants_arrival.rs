// SPDX-License-Identifier: Apache-2.0

//! v0.7.0 (tappa 3): **the judgment at arrival** (DESIGN § 8.7). Hand
//! proofs on two devices — the operations travel by `ingest_op`, the acts by
//! the registry's `arrive_rows`, and every cell is opened through the
//! factory, with the root's judge. The properties over generated sets are
//! in `grants_props.rs`; the interruption of the walk is
//! `grants_walk_interrupted.rs` (its injection is an environment variable).

mod common;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use engramma_core::cell::ops::{Op, OpKind, OpParts};
use engramma_core::cell::proposals::{
    DecisionAction, DecisionInput, ProposalInput, ProposalMode, ProposalsFilter,
};
use engramma_core::format::{At, Lang, Note, NoteType};
use engramma_core::grants::{Act, ActBody, Action};
use engramma_core::hlc::{Hlc, HlcClock};
use engramma_core::{
    Cell, CellError, Confidence, DERIVED_RULES, GrantRegistry, PolicyHandle, RootCells, Status,
    Subject, ToolKey,
};
use serde_json::json;
use time::OffsetDateTime;

use common::TestDevice;

/// The wall clock of the roots, set by hand.
const T0: u64 = 1_800_400_000_000;

fn clock(wall: &Arc<AtomicU64>) -> impl Fn() -> u64 + Send + Sync + use<> {
    let w = Arc::clone(wall);
    move || w.load(Ordering::SeqCst)
}

/// One device: a root with its registry, a cell `p` under the root's judge
/// (through the factory), and a clock the test moves.
struct Device {
    name: String,
    _dir: tempfile::TempDir,
    wall: Arc<AtomicU64>,
    registry: Arc<Mutex<GrantRegistry>>,
    handle: Arc<PolicyHandle>,
    cell: Cell,
}

impl Device {
    fn new(name: &str) -> Self {
        let dir = common::test_dir();
        let wall = Arc::new(AtomicU64::new(T0));
        let registry = Arc::new(Mutex::new(
            GrantRegistry::open_with_clock(dir.path(), clock(&wall)).unwrap(/* t */),
        ));
        let load = {
            let registry = Arc::clone(&registry);
            move || registry.lock().unwrap(/* t */).policy()
        };
        let handle = Arc::new(
            PolicyHandle::with_clock(&dir.path().join("grants.db"), load, clock(&wall))
                .unwrap(/* t */),
        );
        let cells = RootCells::new(dir.path(), handle.as_judge());
        std::fs::create_dir_all(dir.path().join("cells")).unwrap(/* t */);
        let cell = cells.open_bare(&cells.path("p")).unwrap(/* t */);
        cell.inject_clock(HlcClock::new(format!("{name}000000000x"), clock(&wall)))
            .unwrap(/* t */);
        Self {
            name: name.to_string(),
            _dir: dir,
            wall,
            registry,
            handle,
            cell,
        }
    }

    fn at(&self, ms: u64) {
        self.wall.store(ms, Ordering::SeqCst);
    }

    fn with_registry<T>(&self, f: impl FnOnce(&mut GrantRegistry) -> T) -> T {
        let mut r = self.registry.lock().unwrap(/* t */);
        let out = f(&mut r);
        drop(r);
        self.handle.mark_dirty();
        out
    }

    fn open_the_era(&self, device: &TestDevice) {
        self.with_registry(|r| r.open_the_era(device).unwrap(/* t */));
        self.cell.follow_grants().unwrap(/* t */);
    }

    fn link(&self, label: &str, device: &TestDevice) -> ToolKey {
        self.with_registry(|r| r.link_tool(label, "stdio", None, None, device).unwrap(/* t */))
    }

    fn append(&self, body: ActBody, device: &TestDevice) -> Act {
        let act = self.with_registry(|r| r.append(body, device).unwrap(/* t */));
        self.cell.follow_grants().unwrap(/* t */);
        act
    }

    fn acts(&self) -> Vec<Act> {
        self.with_registry(|r| r.acts().unwrap(/* t */))
    }

    /// The acts of another device arrive (the session: the devices, then
    /// the grants, BEFORE the cells): the cell follows them.
    fn receive(&self, acts: &[Act], members: &common::LiveDevices) {
        self.with_registry(|r| r.arrive_rows(&acts.iter().map(act_row).collect::<Vec<_>>(), members).unwrap(/* t */));
        self.cell.follow_grants().unwrap(/* t */);
    }

    /// The operations of `other` arrive, one by one, as a session delivers them.
    fn ingest_from(&self, other: &Device) {
        for op in other.cell.ops().unwrap(/* t */) {
            self.cell.ingest_op(&op).unwrap(/* t */);
        }
    }

    fn body_of(&self, id: &ulid::Ulid) -> String {
        self.cell
            .debug_column(&format!("SELECT body FROM notes WHERE id = '{id}'"))
            .unwrap(/* t */)
            .first()
            .cloned()
            .unwrap_or_else(|| "<no row>".into())
    }

    /// How many `supersedes` rows name `id` as the new side.
    fn supersedes_of(&self, id: &ulid::Ulid) -> usize {
        self.cell
            .debug_column(&format!(
                "SELECT CAST(COUNT(*) AS TEXT) FROM supersedes WHERE new_id = '{id}'"
            ))
            .unwrap(/* t */)
            .first()
            .and_then(|s| s.parse().ok())
            .unwrap_or(0)
    }

    fn status(&self, id: &ulid::Ulid) -> String {
        self.cell
            .debug_column(&format!("SELECT status FROM notes WHERE id = '{id}'"))
            .unwrap(/* t */)
            .first()
            .cloned()
            .unwrap_or_else(|| "<no row>".into())
    }

    /// The pending queue: `(note id, reason)`.
    fn queue(&self) -> Vec<(String, String)> {
        self.cell
            .proposals(&ProposalsFilter {
                state: Some(engramma_core::ProposalState::Pending),
                by: None,
                since: None,
                until: None,
            })
            .unwrap(/* t */)
            .into_iter()
            .map(|p| (p.id.to_string(), p.reason.unwrap_or_default()))
            .collect()
    }

    fn digest(&self) -> String {
        self.cell.replicated_digest().unwrap(/* t */)
    }

    /// The state is a function of the operations and of the acts: the
    /// reconstruction equals the copy, and the audit is green.
    fn is_whole(&self) {
        let (rebuilt, _) = self.cell.rematerialize_for_test().unwrap(/* t */);
        assert_eq!(
            rebuilt,
            self.digest(),
            "{}: the copy equals its reconstruction",
            self.name
        );
        let report = self.cell.verify().unwrap(/* t */);
        assert!(
            report.ok(),
            "{}: verify is green — {:?}",
            self.name,
            report.mismatch
        );
    }
}

fn act_row(a: &Act) -> serde_json::Value {
    json!({
        "id": a.id,
        "hlc": a.hlc.to_string(),
        "body": serde_json::to_value(&a.body).unwrap(/* t */),
        "by": a.by,
        "sig": a.sig,
    })
}

fn note(body: &str) -> Note {
    let t = At(OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap(/* t */));
    Note {
        id: engramma_core::id::new_ulid().unwrap(/* t */),
        note_type: NoteType::Fact,
        title: None,
        body: body.to_string(),
        tags: vec![],
        scope: None,
        lang: Some(Lang::It),
        source: "test".into(),
        confidence: Confidence::Stated,
        status: Status::Active,
        valid_from: None,
        valid_to: None,
        supersedes: vec![],
        created_at: t,
        updated_at: t,
        extensions: vec![],
    }
}

fn concedi(subject: &str, cell: Option<&str>, actions: &[Action]) -> ActBody {
    ActBody::Concedi {
        subject: subject.to_string(),
        cell: cell.map(str::to_string),
        actions: actions.to_vec(),
        until_ms: None,
        seen: vec![],
        answers: None,
        note: String::new(),
    }
}

fn accepted() -> DecisionInput {
    DecisionInput {
        action: DecisionAction::Accept { edited: None },
        reason: Some("detto".into()),
        review: None,
    }
}

/// A hand-minted id: the instant, and 80 bits of the actor's hash.
fn hand_id(ms: u64, actor: &str) -> ulid::Ulid {
    let h = blake3::hash(actor.as_bytes());
    let bytes = h.as_bytes();
    let mut randomness: u128 = 0;
    for x in &bytes[..10] {
        randomness = (randomness << 8) | u128::from(*x);
    }
    ulid::Ulid::from_parts(ms, randomness)
}

/// The hands of the engine and of a tool, as operations the test mints by
/// hand and lets arrive.
fn op_at(
    device: &Device,
    ms: u64,
    kind: OpKind,
    actor: &str,
    note_id: Option<ulid::Ulid>,
    body: serde_json::Value,
) -> Op {
    let salt = blake3::hash(
        format!(
            "{}/{kind:?}/{actor}",
            note_id.map(|n| n.to_string()).unwrap_or_default()
        )
        .as_bytes(),
    );
    engramma_core::cell::ops::make_op(OpParts {
        op_id: hand_id(ms, actor),
        hlc: Hlc {
            physical_ms: ms,
            counter: 0,
            node: format!("{}000000000x", device.name),
        },
        actor: actor.to_string(),
        kind,
        note_id,
        base: None,
        body,
        salt: salt.as_bytes()[..16].to_vec(),
        device: None,
        sig: None,
    })
    .unwrap(/* t */)
}

// ---------------------------------------------------------------------------
// a revoca reaches the device that stayed offline
// ---------------------------------------------------------------------------

/// A tool holds `scrivi`; the person restricts it to `proponi` while the
/// other device is offline. There the tool keeps writing — granted, by the
/// set it holds. When the restriction arrives, the writes it made after it,
/// in the total order, are **proposals in quarantine**: the queue says why,
/// the person decides, and the device that wrote them and the one that
/// receives them hold the same state.
#[test]
fn a_revoked_writes_lose_their_effect_when_the_revoca_arrives() {
    let owner = TestDevice::new();
    let a = Device::new("a");
    let b = Device::new("b");
    a.open_the_era(&owner);
    let tool = a.link("t1", &owner);
    a.at(T0 + 1);
    let granted = a.append(
        concedi(&tool.id, Some("p"), &[Action::Scrivi, Action::Proponi]),
        &owner,
    );
    let members = common::LiveDevices(vec![owner.id.clone()]);
    b.receive(&a.acts(), &members);
    // the person's note, on both
    let n0 = note("della persona");
    a.cell.put_note(&n0, "user@cli").unwrap(/* t */);
    b.ingest_from(&a);
    // the tool writes on b, granted: two notes
    b.at(T0 + 2);
    let (uno, due) = (note("uno"), note("due"));
    b.cell.put_note(&uno, &tool.actor).unwrap(/* t */);
    b.cell.put_note(&due, &tool.actor).unwrap(/* t */);
    a.ingest_from(&b);
    assert_eq!(a.status(&uno.id), "active");
    assert_eq!(a.status(&due.id), "active");
    // the person restricts the tool to `proponi`, at T0+10: b is offline
    a.at(T0 + 10);
    a.append(
        ActBody::Restringi {
            subject: tool.id.clone(),
            cell: Some("p".into()),
            grant: Some(granted.id.clone()),
            actions: vec![Action::Proponi],
            until_ms: None,
            note: String::new(),
        },
        &owner,
    );
    // the past did not change: the two writes are before the restriction
    assert_eq!(a.status(&uno.id), "active");
    assert_eq!(a.status(&due.id), "active");
    // b writes on — its clock past the restriction, its set without it:
    // two new notes, and a REWRITE of its own first one
    b.at(T0 + 11);
    let (tre, quattro) = (note("tre"), note("quattro"));
    b.cell.put_note(&tre, &tool.actor).unwrap(/* t */);
    b.cell.put_note(&quattro, &tool.actor).unwrap(/* t */);
    let mut rewritten = note("uno riscritto dopo");
    rewritten.id = uno.id;
    b.cell.put_note(&rewritten, &tool.actor).unwrap(/* t */);
    assert_eq!(b.status(&tre.id), "active");
    assert_eq!(b.body_of(&uno.id), "uno riscritto dopo");
    // the restriction reaches b: its two writes become proposals
    b.receive(&a.acts(), &members);
    assert_eq!(
        b.status(&tre.id),
        "quarantined",
        "a write after the restriction, with proponi, is a proposal"
    );
    assert_eq!(b.status(&quattro.id), "quarantined");
    assert_eq!(b.status(&uno.id), "active", "the writes before it stay");
    // the rewrite is NOT a proposal (a note that lives is not reborn): it
    // is without effect — the note keeps the text it had — and the queue
    // holds the two births alone
    assert_eq!(
        b.body_of(&uno.id),
        "uno",
        "a rewrite the tool could not land does not become a proposal: the note keeps its text"
    );
    assert_eq!(b.queue().len(), 2, "{:?}", b.queue());
    let queue = b.queue();
    assert_eq!(queue.len(), 2, "{queue:?}");
    assert!(
        queue
            .iter()
            .all(|(_, r)| r.contains("concession absent or revoked")),
        "{queue:?}"
    );
    // a receives b's operations: judged at arrival, the same state
    a.ingest_from(&b);
    assert_eq!(a.status(&tre.id), "quarantined");
    assert_eq!(a.status(&quattro.id), "quarantined");
    assert_eq!(
        a.digest(),
        b.digest(),
        "the writer and the receiver converge"
    );
    a.is_whole();
    b.is_whole();
    // the text never left the log: the person's note and the tool's five
    // writes are all there, three of them without the effect they were
    // written with
    assert_eq!(a.cell.ops().unwrap(/* t */).len(), 6);
    // the person decides: one accepted, one rejected — on a, and b follows
    a.cell.decide(&tre.id, &accepted(), "user@cli").unwrap(/* t */);
    a.cell
        .decide(
            &quattro.id,
            &DecisionInput {
                action: DecisionAction::Reject,
                reason: Some("falso".into()),
                review: None,
            },
            "user@cli",
        )
        .unwrap(/* t */);
    assert_eq!(a.status(&tre.id), "active");
    assert_eq!(a.status(&quattro.id), "deleted");
    b.ingest_from(&a);
    assert_eq!(b.status(&tre.id), "active");
    assert_eq!(b.status(&quattro.id), "deleted");
    assert!(b.queue().is_empty());
    assert_eq!(a.digest(), b.digest());
    a.is_whole();
    b.is_whole();
    // from now on the tool proposes, on both: a write is refused at creation
    let err = b.cell.put_note(&note("cinque"), &tool.actor).unwrap_err();
    assert!(
        matches!(
            err,
            CellError::NotGranted {
                has_proponi: true,
                ..
            }
        ),
        "{err:?}"
    );
}

/// A correction the tool wrote OFFLINE, after the person restricted it to
/// `proponi` (the fine fase; found by the golden cell `v0700`). On the
/// copy that receives it after the acts it is a proposal in mode
/// `supersede`: the old side does not close and no `supersedes` row is
/// born. On the device that wrote it — granted, by the set it held — it
/// HAD closed the old side and written the row: when the acts arrive the
/// walk must take the row back, or the two copies hold two states (the
/// row stayed: the old side's replay skipped a write the grants turn
/// into a proposal, and nothing took back what its first application
/// wrote). The patch and the delete of the same device are here too: the
/// family of a stale set's writes, on one state.
#[test]
fn a_correction_written_offline_closes_nobody_when_the_acts_arrive() {
    let owner = TestDevice::new();
    let a = Device::new("a");
    let b = Device::new("b");
    a.open_the_era(&owner);
    let tool = a.link("t1", &owner);
    a.at(T0 + 1);
    let granted = a.append(
        concedi(
            &tool.id,
            Some("p"),
            &[Action::Scrivi, Action::Proponi, Action::Cancella],
        ),
        &owner,
    );
    let members = common::LiveDevices(vec![owner.id.clone()]);
    b.receive(&a.acts(), &members);
    // the tool writes on b, granted: the old side of the correction to come
    b.at(T0 + 2);
    let old = note("la prima");
    b.cell.put_note(&old, &tool.actor).unwrap(/* t */);
    a.ingest_from(&b);
    // the person restricts the tool to `proponi`, at T0+10: b is offline
    a.at(T0 + 10);
    a.append(
        ActBody::Restringi {
            subject: tool.id.clone(),
            cell: Some("p".into()),
            grant: Some(granted.id.clone()),
            actions: vec![Action::Proponi],
            until_ms: None,
            note: String::new(),
        },
        &owner,
    );
    // b corrects its own note, patches it and deletes it: all land there
    b.at(T0 + 11);
    let newer = note("la prima, corretta");
    b.cell.supersede(&old.id, &newer, None, &tool.actor).unwrap(/* t */);
    b.at(T0 + 12);
    b.cell
        .patch_note(
            &old.id,
            &engramma_core::NotePatch {
                body: Some("la prima, cambiata".into()),
                ..Default::default()
            },
            &tool.actor,
        )
        .unwrap(/* t */);
    b.at(T0 + 13);
    b.cell.delete_note(&old.id, &tool.actor).unwrap(/* t */);
    assert_eq!(b.status(&old.id), "deleted");
    assert_eq!(
        b.supersedes_of(&newer.id),
        1,
        "the row was written where it landed"
    );
    // a receives b's operations: judged at arrival, under the acts a holds
    a.ingest_from(&b);
    assert_eq!(
        a.status(&newer.id),
        "quarantined",
        "the correction is a proposal"
    );
    assert_eq!(
        a.status(&old.id),
        "active",
        "the old side does not close; the patch and the delete are without effect"
    );
    assert_eq!(a.body_of(&old.id), "la prima");
    assert_eq!(a.supersedes_of(&newer.id), 0, "no row was born");
    assert_eq!(a.queue().len(), 1, "{:?}", a.queue());
    // the acts reach b: the same state, by the same function — the row
    // its first application wrote goes with the closing it was the work of
    b.receive(&a.acts(), &members);
    assert_eq!(b.status(&newer.id), "quarantined");
    assert_eq!(b.status(&old.id), "active");
    assert_eq!(b.body_of(&old.id), "la prima");
    assert_eq!(
        b.supersedes_of(&newer.id),
        0,
        "the device that wrote the correction takes its row back"
    );
    assert_eq!(b.queue().len(), 1, "{:?}", b.queue());
    assert_eq!(
        a.digest(),
        b.digest(),
        "the writer and the receiver converge"
    );
    a.is_whole();
    b.is_whole();
    // the person accepts the correction: now the old side closes, on both
    a.cell.decide(&newer.id, &accepted(), "user@cli").unwrap(/* t */);
    b.ingest_from(&a);
    for d in [&a, &b] {
        assert_eq!(d.status(&newer.id), "active");
        assert_eq!(d.status(&old.id), "superseded");
        assert_eq!(d.supersedes_of(&newer.id), 1, "{}", d.name);
    }
    assert_eq!(a.digest(), b.digest());
    a.is_whole();
    b.is_whole();
}

/// The same family, after a REVOCA and onto a note that LIVES: the tool
/// had written two notes while it held `write`; the person revokes
/// everything while the other device is offline, and there the tool
/// corrects the first note WITH THE SECOND (a supersede onto an existing
/// id closes the old side; the new one keeps its own text). Where it
/// landed, the `supersedes` row was written. When the acts arrive the
/// supersede is WITHOUT EFFECT: the first note is as it was — and the row
/// goes, though the second note lives (the death of a new side takes its
/// rows; a living one needs the old side to take the row back:
/// `material::held_half`).
#[test]
fn a_correction_onto_a_living_note_written_after_a_revoca_leaves_no_row() {
    let owner = TestDevice::new();
    let a = Device::new("a");
    let b = Device::new("b");
    a.open_the_era(&owner);
    let tool = a.link("t1", &owner);
    a.at(T0 + 1);
    let granted = a.append(concedi(&tool.id, Some("p"), &[Action::Scrivi]), &owner);
    let members = common::LiveDevices(vec![owner.id.clone()]);
    b.receive(&a.acts(), &members);
    // the tool writes two notes on b, granted
    b.at(T0 + 2);
    let (old, second) = (note("la prima"), note("la seconda"));
    b.cell.put_note(&old, &tool.actor).unwrap(/* t */);
    b.cell.put_note(&second, &tool.actor).unwrap(/* t */);
    a.ingest_from(&b);
    // the person revokes everything, at T0+10: b is offline
    a.at(T0 + 10);
    a.append(
        ActBody::Revoca {
            subject: tool.id.clone(),
            cell: Some("p".into()),
            grant: Some(granted.id.clone()),
            note: String::new(),
        },
        &owner,
    );
    // on b the tool corrects the first note with the second. Where it
    // lands the old side closes and the row is written; the new side, that
    // lives, keeps its own text (a supersede is not a body write of the
    // new note: the engine's rule on every road, with or without grants)
    b.at(T0 + 11);
    let mut onto = note("la seconda, che corregge la prima");
    onto.id = second.id;
    b.cell.supersede(&old.id, &onto, None, &tool.actor).unwrap(/* t */);
    assert_eq!(b.status(&old.id), "superseded");
    assert_eq!(b.body_of(&second.id), "la seconda");
    assert_eq!(b.supersedes_of(&second.id), 1);
    // a receives it: without effect
    a.ingest_from(&b);
    assert_eq!(a.status(&old.id), "active");
    assert_eq!(a.body_of(&second.id), "la seconda");
    assert_eq!(a.supersedes_of(&second.id), 0);
    assert!(a.queue().is_empty(), "nothing is proposed: no `proponi`");
    // the act reaches b: the same state — the second note lives, and the
    // row of the closing that never happened goes
    b.receive(&a.acts(), &members);
    assert_eq!(b.status(&old.id), "active");
    assert_eq!(b.body_of(&second.id), "la seconda");
    assert_eq!(
        b.supersedes_of(&second.id),
        0,
        "the old side takes the row back though the new side lives"
    );
    assert_eq!(
        a.digest(),
        b.digest(),
        "the writer and the receiver converge"
    );
    a.is_whole();
    b.is_whole();
}

/// A write the grants hold does not bring a note back from the bin (the
/// fine fase; the hunt's seed `13042531078101806576`). The person deletes
/// a note; an agent whose `write` was revoked patches it on a device that
/// has not seen the revoca — granted, there. Where the act is known the
/// patch is without effect, and the note must stay in the bin: in the
/// replay the reopen-over-the-lapide ran BEFORE the grants' word, so a
/// held patch took the note out — `active`, with no decision — and left
/// the text index without its row (`verify` red on every copy). The
/// grants' word comes first, as on the other roads.
#[test]
fn a_held_write_does_not_bring_a_note_back_from_the_bin() {
    let owner = TestDevice::new();
    let a = Device::new("a");
    let b = Device::new("b");
    a.open_the_era(&owner);
    let members = common::LiveDevices(vec![owner.id.clone()]);
    b.receive(&a.acts(), &members);
    // the person's note, on b, carried to a
    b.at(T0 + 2);
    let n = note("della persona");
    b.cell.put_note(&n, "user@cli").unwrap(/* t */);
    a.ingest_from(&b);
    // the person revokes the host actor's `write` on the cell at T0+10:
    // b is offline
    a.at(T0 + 10);
    a.append(
        ActBody::Revoca {
            subject: "homun:story".into(),
            cell: Some("p".into()),
            grant: None,
            note: String::new(),
        },
        &owner,
    );
    // on b: another host actor puts the note in the bin (granted: the
    // basic concession), then homun:story patches it over the lapide —
    // granted by the set b holds: the note comes back, with the new text
    b.at(T0 + 20);
    b.cell.delete_note(&n.id, "cli-x").unwrap(/* t */);
    b.at(T0 + 21);
    b.cell
        .patch_note(
            &n.id,
            &engramma_core::NotePatch {
                body: Some("cambiata sopra la lapide".into()),
                ..Default::default()
            },
            "homun:story",
        )
        .unwrap(/* t */);
    assert_eq!(b.status(&n.id), "active");
    assert_eq!(b.body_of(&n.id), "cambiata sopra la lapide");
    // a receives b's operations after the act: the delete lands, the
    // patch is held — and the note stays in the bin, with its text
    a.ingest_from(&b);
    assert_eq!(
        a.status(&n.id),
        "deleted",
        "a write the grants hold brings nothing back from the bin"
    );
    a.is_whole();
    // a fresh copy that knows the act, in the orders that replay the patch
    let ops = b.cell.ops().unwrap(/* t */);
    for order in [[0, 1, 2], [1, 2, 0], [2, 0, 1]] {
        let x = Device::new("x");
        x.receive(&a.acts(), &members);
        for i in order {
            x.cell.ingest_op(&ops[i]).unwrap(/* t */);
        }
        assert_eq!(x.status(&n.id), "deleted", "order {order:?}");
        assert!(x.queue().is_empty(), "order {order:?}: {:?}", x.queue());
        x.is_whole();
        assert_eq!(x.digest(), a.digest(), "order {order:?}");
    }
    // the act reaches b: the same state, its audit green
    b.receive(&a.acts(), &members);
    assert_eq!(b.status(&n.id), "deleted");
    assert_eq!(
        b.digest(),
        a.digest(),
        "the writer and the receiver converge"
    );
    b.is_whole();
}

/// A note whose birth the grants hold, corrected by the person twice — the
/// second correction's new side is that note (the fine fase; the fleet's
/// seed `7082043265737340665`, found by the hunt). The host actor's note
/// is written on a device that has not seen the revoca of its concession,
/// and its instant is after the revoca in the total order: on every copy
/// that knows the act the birth is held, and the person's first correction
/// (whose old side is that note) closes nobody. Where the corrections were
/// written, granted, the first had closed the note and written the
/// `supersedes` row; the second brought the note back as its new side — so
/// when the act arrived and the note was re-derived, no closure was written
/// and the row stayed: the writer held a row its own replay did not, and
/// `verify` was red on it alone. The old side takes the row back at the
/// closing's place, as for a closing the bin holds.
#[test]
fn a_correction_of_a_note_whose_birth_the_grants_hold_leaves_no_stale_row() {
    let owner = TestDevice::new();
    let a = Device::new("a");
    let b = Device::new("b");
    a.open_the_era(&owner);
    let members = common::LiveDevices(vec![owner.id.clone()]);
    b.receive(&a.acts(), &members);
    // the person's note, on b
    b.at(T0 + 2);
    let mine = note("della persona");
    b.cell.put_note(&mine, "user@cli").unwrap(/* t */);
    a.ingest_from(&b);
    // the person revokes the basic concession of the host actors at
    // T0+10: b is offline and holds no word of it
    let basic = a.with_registry(|r| {
        r.set()
            .unwrap(/* t */)
            .grants
            .iter()
            .find(|g| g.subject == Subject::HostAll)
            .map(|g| g.id.clone())
            .expect(/* the era */ "the basic concession")
    });
    a.at(T0 + 10);
    a.append(
        ActBody::Revoca {
            subject: "host:*".into(),
            cell: None,
            grant: Some(basic),
            note: String::new(),
        },
        &owner,
    );
    // on b — its clock past the revoca, its set without it — the host
    // actor writes, granted; then the person corrects that note with their
    // own, and their own with that one: all land there, two rows
    b.at(T0 + 20);
    let held = note("dello strumento");
    b.cell.put_note(&held, "homun:story").unwrap(/* t */);
    b.at(T0 + 21);
    let mut onto = note("della persona, corretta");
    onto.id = mine.id;
    b.cell.supersede(&held.id, &onto, None, "user@cli").unwrap(/* t */);
    b.at(T0 + 22);
    let mut back = note("dello strumento, riscritta");
    back.id = held.id;
    b.cell.supersede(&mine.id, &back, None, "user@cli").unwrap(/* t */);
    assert_eq!(
        b.supersedes_of(&mine.id),
        1,
        "where it landed, the first closed"
    );
    assert_eq!(b.supersedes_of(&held.id), 1);
    // a receives b's operations after the act: the host actor's note was
    // not born (held), so the first correction closes nobody and its row is
    // not born; the second brings the note back as the person wrote it
    a.ingest_from(&b);
    assert_eq!(a.status(&held.id), "active");
    assert_eq!(a.body_of(&held.id), "dello strumento, riscritta");
    assert_eq!(a.status(&mine.id), "superseded");
    assert_eq!(a.supersedes_of(&mine.id), 0, "nothing closed: no row");
    assert_eq!(a.supersedes_of(&held.id), 1);
    a.is_whole();
    // the act reaches b: the same state — the row its first application
    // wrote goes with the closure it was the work of
    b.receive(&a.acts(), &members);
    assert_eq!(b.status(&held.id), "active");
    assert_eq!(b.body_of(&held.id), "dello strumento, riscritta");
    assert_eq!(b.status(&mine.id), "superseded");
    assert_eq!(
        b.supersedes_of(&mine.id),
        0,
        "the device that wrote the corrections takes the stale row back"
    );
    assert_eq!(b.supersedes_of(&held.id), 1);
    assert_eq!(
        a.digest(),
        b.digest(),
        "the writer and the receiver converge"
    );
    a.is_whole();
    b.is_whole();
}

/// The person revokes EVERYTHING a tool holds while the other device is
/// offline. There the tool writes and deletes — granted, by the set it
/// holds. When the revoca arrives, the write is without effect (no row),
/// the deletion too (the note is back), and both devices agree.
#[test]
fn a_late_revoca_silences_the_device_that_wrote() {
    let owner = TestDevice::new();
    let a = Device::new("a");
    let b = Device::new("b");
    a.open_the_era(&owner);
    let tool = a.link("t1", &owner);
    a.at(T0 + 1);
    a.append(
        concedi(
            &tool.id,
            Some("p"),
            &[Action::Scrivi, Action::Cancella, Action::Proponi],
        ),
        &owner,
    );
    let members = common::LiveDevices(vec![owner.id.clone()]);
    b.receive(&a.acts(), &members);
    let n0 = note("della persona");
    a.cell.put_note(&n0, "user@cli").unwrap(/* t */);
    b.ingest_from(&a);
    // b, before the revoca: the tool deletes the person's note
    b.at(T0 + 2);
    b.cell.delete_note(&n0.id, &tool.actor).unwrap(/* t */);
    a.ingest_from(&b);
    assert_eq!(a.status(&n0.id), "deleted");
    // the person revokes the key (every concession, on the cell), at T0+10
    a.at(T0 + 10);
    a.append(
        ActBody::Revoca {
            subject: tool.id.clone(),
            cell: Some("p".into()),
            grant: None,
            note: String::new(),
        },
        &owner,
    );
    // the revoca does not change the past: the deletion stands
    assert_eq!(a.status(&n0.id), "deleted");
    // b writes and deletes on, past the revoca, not knowing it
    b.at(T0 + 11);
    let uno = note("uno");
    b.cell.put_note(&uno, &tool.actor).unwrap(/* t */);
    assert_eq!(b.status(&uno.id), "active");
    b.cell.put_note(&note("della persona due"), "user@cli").unwrap(/* t */);
    let n1 = b.cell.ops().unwrap(/* t */).last().unwrap(/* t */).note_id.unwrap(/* t */);
    b.cell.delete_note(&n1, &tool.actor).unwrap(/* t */);
    assert_eq!(b.status(&n1), "deleted");
    // the revoca reaches b: the write has no row, the deletion no effect
    b.receive(&a.acts(), &members);
    assert_eq!(
        b.status(&uno.id),
        "<no row>",
        "a write after a revoca is without effect"
    );
    assert!(
        b.queue().is_empty(),
        "nothing of it is a proposal: no proponi either"
    );
    assert_eq!(
        b.status(&n1),
        "active",
        "the deletion after the revoca is without effect"
    );
    assert_eq!(b.status(&n0.id), "deleted", "the deletion before it stands");
    a.ingest_from(&b);
    assert_eq!(a.status(&uno.id), "<no row>");
    assert_eq!(a.status(&n1), "active");
    assert_eq!(a.digest(), b.digest());
    a.is_whole();
    b.is_whole();
    // the text stays in the log
    assert!(
        a.cell.ops().unwrap(/* t */).iter().any(|o| o.note_id == Some(uno.id)),
        "the write is in the log, without effect"
    );
}

/// An operation arrives BEFORE the act that grants it: it waits without
/// effect. The concession arrives, the cell re-derives, and the operation
/// has its effect — the state is a function of the two sets, whatever
/// arrived first.
#[test]
fn a_late_concedi_gives_the_effect_back() {
    let owner = TestDevice::new();
    let a = Device::new("a");
    let b = Device::new("b");
    a.open_the_era(&owner);
    let members = common::LiveDevices(vec![owner.id.clone()]);
    b.receive(&a.acts(), &members);
    // b links the tool and grants it; the tool writes there
    b.at(T0 + 1);
    let tool = b.link("t1", &owner);
    b.append(concedi(&tool.id, Some("p"), &[Action::Scrivi]), &owner);
    b.at(T0 + 5);
    let uno = note("uno");
    b.cell.put_note(&uno, &tool.actor).unwrap(/* t */);
    // a receives the operation first: nothing names the tool, nothing grants
    // it — the write is without effect
    a.ingest_from(&b);
    assert_eq!(a.status(&uno.id), "<no row>");
    assert!(a.queue().is_empty());
    // then the acts arrive: the cell follows them, and the write lands
    a.receive(&b.acts(), &members);
    assert_eq!(
        a.status(&uno.id),
        "active",
        "the concession gives the effect back"
    );
    assert_eq!(a.digest(), b.digest());
    a.is_whole();
    b.is_whole();
    // and the reverse: a restriction that lands BEFORE the write in the
    // total order — a's clock behind, b offline — takes the effect away on
    // both. a writes it at T0+2: before the write of T0+5
    a.at(T0 + 2);
    let granted = b
        .acts()
        .into_iter()
        .find(|x| matches!(&x.body, ActBody::Concedi { subject, .. } if subject == &tool.id))
        .unwrap(/* the tool's concession, not the era */)
        .id;
    a.append(
        ActBody::Restringi {
            subject: tool.id.clone(),
            cell: Some("p".into()),
            grant: Some(granted),
            actions: vec![],
            until_ms: None,
            note: String::new(),
        },
        &owner,
    );
    assert_eq!(
        a.status(&uno.id),
        "<no row>",
        "the restriction is before the write in the total order: the concession was never in force there"
    );
    b.receive(&a.acts(), &members);
    assert_eq!(
        b.status(&uno.id),
        "<no row>",
        "and on the device that wrote it too"
    );
    assert_eq!(a.digest(), b.digest());
    a.is_whole();
    b.is_whole();
}

// ---------------------------------------------------------------------------
// the engine's hands at arrival
// ---------------------------------------------------------------------------

/// `engramma:repair` lands only in the form `repair()` writes — a `put_note`
/// — and `reviewer:<x>` only a `decide` where the policy of the cell at
/// that HLC says `auto` with `x`: a delete or a status in the repair's name,
/// a write in the reviewer's name, a decision under another policy or
/// another reviewer, are without effect.
#[test]
fn engine_hands_at_arrival() {
    let owner = TestDevice::new();
    let a = Device::new("a");
    a.open_the_era(&owner);
    a.at(T0 + 1);
    a.cell.set_policy(json!({"write": "auto", "reviewer": "r"}), "user@cli").unwrap(/* t */);
    let tool = a.link("t1", &owner);
    a.append(concedi(&tool.id, Some("p"), &[Action::Proponi]), &owner);
    a.at(T0 + 2);
    // the repair's put lands; its delete and status do not
    let moved = note("spostata");
    a.cell
        .ingest_op(&op_at(&a, T0 + 2, OpKind::PutNote, "engramma:repair", Some(moved.id), json!({"note": moved.to_json()})))
        .unwrap(/* t */);
    assert_eq!(a.status(&moved.id), "active");
    let held_delete = op_at(
        &a,
        T0 + 3,
        OpKind::DeleteNote,
        "engramma:repair",
        Some(moved.id),
        json!({"deleted_at": "2027-01-01T00:00:00Z"}),
    );
    a.cell.ingest_op(&held_delete).unwrap(/* t */);
    assert_eq!(
        a.status(&moved.id),
        "active",
        "a delete in the repair's name is without effect"
    );
    let held_status = op_at(
        &a,
        T0 + 4,
        OpKind::SetStatus,
        "engramma:repair",
        Some(moved.id),
        json!({"status": "quarantined", "updated_at": "2027-01-01T00:00:00Z"}),
    );
    a.cell.ingest_op(&held_status).unwrap(/* t */);
    assert_eq!(
        a.status(&moved.id),
        "active",
        "a status in the repair's name is without effect"
    );
    // the reviewer decides inside its fence: `auto` with `r`
    a.at(T0 + 5);
    let first = a
        .cell
        .propose(
            &ProposalInput {
                note: note("prima"),
                mode: ProposalMode::New,
                client: None,
                reason: None,
            },
            &tool.actor,
            &engramma_core::cell::proposals::ProposeContext::default(),
        )
        .unwrap(/* t */);
    let first_id = first.id.unwrap(/* t */);
    let decide = |ms: u64, who: &str, proposal: ulid::Ulid| {
        op_at(
            &a,
            ms,
            OpKind::Decide,
            who,
            Some(proposal),
            json!({
                "proposal": proposal.to_string(),
                "decision": "accept",
                "reason": "detto",
                "edited": null,
                "target": null,
                "review": null,
                "decided_at": "2027-01-01T00:00:00Z",
            }),
        )
    };
    a.cell.ingest_op(&decide(T0 + 6, "reviewer:r", first_id)).unwrap(/* t */);
    assert_eq!(
        a.status(&first_id),
        "active",
        "the reviewer's decision lands inside its fence"
    );
    // inside its fence the hand is a `decide` ALONE: a write in that name,
    // under the very policy that lets it decide, is without effect
    let forged = note("scritta nel nome del revisore");
    a.cell
        .ingest_op(&op_at(&a, T0 + 7, OpKind::PutNote, "reviewer:r", Some(forged.id), json!({"note": forged.to_json()})))
        .unwrap(/* t */);
    assert_eq!(
        a.status(&forged.id),
        "<no row>",
        "a write in the reviewer's name is without effect"
    );
    // another reviewer, under the same policy: without effect
    a.at(T0 + 7);
    let second = a
        .cell
        .propose(
            &ProposalInput {
                note: note("seconda"),
                mode: ProposalMode::New,
                client: None,
                reason: None,
            },
            &tool.actor,
            &engramma_core::cell::proposals::ProposeContext::default(),
        )
        .unwrap(/* t */);
    let second_id = second.id.unwrap(/* t */);
    a.cell.ingest_op(&decide(T0 + 8, "reviewer:other", second_id)).unwrap(/* t */);
    assert_eq!(
        a.status(&second_id),
        "quarantined",
        "another reviewer decides nothing"
    );
    // the policy comes down to `propose`: from then on the reviewer decides
    // nothing either
    a.at(T0 + 9);
    a.cell.set_policy(json!({"write": "propose"}), "user@cli").unwrap(/* t */);
    a.at(T0 + 10);
    let third = a
        .cell
        .propose(
            &ProposalInput {
                note: note("terza"),
                mode: ProposalMode::New,
                client: None,
                reason: None,
            },
            &tool.actor,
            &engramma_core::cell::proposals::ProposeContext::default(),
        )
        .unwrap(/* t */);
    let third_id = third.id.unwrap(/* t */);
    a.cell.ingest_op(&decide(T0 + 11, "reviewer:r", third_id)).unwrap(/* t */);
    assert_eq!(
        a.status(&third_id),
        "quarantined",
        "outside its fence the reviewer decides nothing"
    );
    // the queue holds the two the machine did not decide
    assert_eq!(a.queue().len(), 2, "{:?}", a.queue());
    // and the state is a function of the log: reconstruction and audit
    a.is_whole();
    assert_eq!(
        a.cell.ops().unwrap(/* t */).iter().filter(|o| o.actor.starts_with("reviewer:") || o.actor == "engramma:repair").count(),
        7,
        "every hand is in the log, with or without effect"
    );
}

// ---------------------------------------------------------------------------
// the past keeps its effect
// ---------------------------------------------------------------------------

/// A cell written before the registry existed keeps every row as it was:
/// the era opens, nothing below it is judged, and a revoca from now on
/// changes nothing of the past — only the next write of the agent is
/// refused.
#[test]
fn the_past_keeps_its_effect() {
    let dir = common::test_dir();
    let root = dir.path();
    // a cell of before: an agent wrote under no judge
    let path = root.join("cells").join("p.sqlite");
    std::fs::create_dir_all(root.join("cells")).unwrap(/* t */);
    let before = Cell::create_unjudged(&path, "p", "user@cli").unwrap(/* t */);
    let (uno, due) = (note("uno"), note("due"));
    before.put_note(&uno, "homun:bot-7").unwrap(/* t */);
    before.put_note(&due, "homun:bot-7").unwrap(/* t */);
    drop(before);
    // what the engine of before left: every note's state and text, every
    // queue row — the rows, not the digest (the projection of the grants
    // is about to enter `meta`, and rightly moves the digest)
    let rows_of = |cell: &Cell| {
        let mut rows = cell
            .debug_column("SELECT id || '|' || status || '|' || body FROM notes ORDER BY id")
            .unwrap(/* t */);
        rows.extend(
            cell.debug_column("SELECT note_id || '|' || state FROM proposals ORDER BY note_id")
                .unwrap(/* t */),
        );
        rows
    };
    let rows_before = rows_of(&Cell::open_as_is(&path).unwrap(/* t */));
    // the root gets its registry (the era, today) and the cell opens
    // through the factory: the rules are today's, nothing below the era
    // is judged, and the rows are the ones the engine of before wrote
    let wall = Arc::new(AtomicU64::new(T0));
    let device = TestDevice::new();
    let mut registry = GrantRegistry::open_with_clock(root, clock(&wall)).unwrap(/* t */);
    registry.open_the_era(&device).unwrap(/* t */);
    let registry = Arc::new(Mutex::new(registry));
    let load = {
        let registry = Arc::clone(&registry);
        move || registry.lock().unwrap(/* t */).policy()
    };
    let handle = Arc::new(
        PolicyHandle::with_clock(&root.join("grants.db"), load, clock(&wall)).unwrap(/* t */),
    );
    let cell = RootCells::new(root, handle.as_judge()).open(&path).unwrap(/* t */);
    assert_eq!(
        cell.meta().unwrap(/* t */).get("derived_rules").map(String::as_str),
        Some(&*DERIVED_RULES.to_string()),
        "the cell says it was derived under today's rules ({DERIVED_RULES})"
    );
    assert_eq!(rows_of(&cell), rows_before, "the past is as it was");
    assert_eq!(
        cell.debug_column("SELECT status FROM notes ORDER BY id").unwrap(/* t */),
        vec!["active", "active"]
    );
    // the person switches to «gestisci i permessi»: the past does not move
    wall.store(T0 + 1, Ordering::SeqCst);
    let basic = registry
        .lock()
        .unwrap(/* t */)
        .set()
        .unwrap(/* t */)
        .grants
        .iter()
        .find(|g| g.subject == Subject::HostAll)
        .map(|g| g.id.clone())
        .expect(/* the era */ "the basic concession");
    registry
        .lock()
        .unwrap(/* t */)
        .append(
            ActBody::Revoca {
                subject: "host:*".into(),
                cell: None,
                grant: Some(basic),
                note: String::new(),
            },
            &device,
        )
        .unwrap(/* t */);
    handle.mark_dirty();
    cell.follow_grants().unwrap(/* t */);
    assert_eq!(
        rows_of(&cell),
        rows_before,
        "and a revoca from now on moves nothing of it"
    );
    let err = cell.put_note(&note("tre"), "homun:bot-7").unwrap_err();
    assert!(matches!(err, CellError::NotGranted { .. }), "{err:?}");
    cell.put_note(&note("della persona"), "user@cli").unwrap(/* t */);
    assert!(cell.verify().unwrap(/* t */).ok());
}

/// A memory is imported in a root that existed before its last operations.
/// What the tool wrote on the old computer keeps the effect it had there —
/// granted, turned into a proposal, or held — whatever the new root says of
/// a tool with the same name; what is written from there on is judged by the
/// new root. And no act of the old registry is in the file.
#[test]
fn an_imported_memory_keeps_the_effect_its_operations_had() {
    let owner = TestDevice::new();
    let a = Device::new("a");
    let b = Device::new("b");
    // the new root is there first: its era is before everything below
    b.at(T0);
    b.open_the_era(&owner);
    a.at(T0 + 1);
    a.open_the_era(&owner);
    a.cell.set_policy(json!({"write": "propose"}), "user@cli").unwrap(/* t */);
    let tool = a.link("t1", &owner);
    let write = a.append(
        concedi(
            &tool.id,
            Some("p"),
            &[Action::Leggi, Action::Scrivi, Action::Cancella],
        ),
        &owner,
    );
    a.at(T0 + 2);
    let written = note("scritta dallo strumento");
    let thrown = note("buttata dallo strumento");
    a.cell.put_note(&written, &tool.actor).unwrap(/* t */);
    a.cell.put_note(&thrown, "user@cli").unwrap(/* t */);
    a.cell.delete_note(&thrown.id, &tool.actor).unwrap(/* t */);
    // from here the tool may only propose
    a.at(T0 + 3);
    a.append(
        ActBody::Revoca {
            subject: tool.id.clone(),
            cell: Some("p".into()),
            grant: Some(write.id),
            note: String::new(),
        },
        &owner,
    );
    a.append(
        concedi(&tool.id, Some("p"), &[Action::Leggi, Action::Proponi]),
        &owner,
    );
    a.at(T0 + 4);
    let proposed = a
        .cell
        .propose(
            &ProposalInput {
                note: note("proposta e accettata"),
                mode: ProposalMode::New,
                reason: None,
                client: None,
            },
            &tool.actor,
            &engramma_core::cell::proposals::ProposeContext::default(),
        )
        .unwrap(/* t */)
        .id
        .unwrap(/* t */);
    a.cell.decide(&proposed, &accepted(), "user@cli").unwrap(/* t */);
    // and two writes of a device that did not know it
    let waiting = note("finita in coda");
    let frontmatter = |n: &Note| json!({"note": n.to_json()});
    a.at(T0 + 6);
    a.cell
        .ingest_op(&op_at(&a, T0 + 5, OpKind::PutNote, &tool.actor, Some(waiting.id), frontmatter(&waiting)))
        .unwrap(/* t */);
    a.cell
        .ingest_op(&op_at(
            &a,
            T0 + 6,
            OpKind::DeleteNote,
            &tool.actor,
            Some(written.id),
            json!({"id": written.id.to_string(), "updated_at": "2027-01-15T00:00:00Z"}),
        ))
        .unwrap(/* t */);
    a.is_whole();
    let seen = |d: &Device| [written.id, thrown.id, proposed, waiting.id].map(|id| d.status(&id));
    assert_eq!(seen(&a), ["active", "deleted", "active", "quarantined"]);

    let travel = |from: &Cell, name: &str| {
        let file = a._dir.path().join(name);
        from.copy_to(&file).unwrap(/* t */);
        assert_eq!(
            engramma_core::cell::transfer::foreign_matter(&file, "p").unwrap(/* t */),
            None
        );
        let bytes = std::fs::read(&file).unwrap(/* t */);
        for act in a.acts() {
            for secret in [&act.id, &act.sig] {
                assert!(
                    !bytes.windows(secret.len()).any(|w| w == secret.as_bytes()),
                    "an act of the old computer is in the file"
                );
            }
        }
        file
    };
    let file = travel(&a.cell, "one.sqlite");
    b.at(T0 + 20);
    b.cell.replace_untouched(&file).unwrap(/* t */);
    assert_eq!(seen(&b), seen(&a));
    // a tool with the same name, that here may only read
    let here = b.link("t1", &owner);
    assert_eq!(here.actor, tool.actor);
    b.append(concedi(&here.id, Some("p"), &[Action::Leggi]), &owner);
    b.at(T0 + 21);
    b.cell.put_note(&note("dopo"), "user@cli").unwrap(/* t */);
    assert_eq!(seen(&b), seen(&a));
    b.is_whole();
    // the new root judges from there on
    assert!(matches!(
        b.cell.put_note(&note("non concessa"), &here.actor),
        Err(CellError::NotGranted { .. })
    ));
    let late = note("arrivata dopo");
    b.cell
        .ingest_op(&op_at(&b, T0 + 22, OpKind::PutNote, &here.actor, Some(late.id), frontmatter(&late)))
        .unwrap(/* t */);
    assert_eq!(b.status(&late.id), "<no row>");
    b.is_whole();
    assert!(
        b.cell.mark_shared().is_err(),
        "another device would judge it again"
    );

    // and once more, from there to a third computer
    let c = Device::new("c");
    c.open_the_era(&owner);
    c.at(T0 + 30);
    c.cell.replace_untouched(&travel(&b.cell, "two.sqlite")).unwrap(/* t */);
    c.link("t1", &owner);
    c.cell.follow_grants().unwrap(/* t */);
    assert_eq!(c.status(&late.id), "<no row>");
    assert_eq!(seen(&c), seen(&a));
    c.is_whole();
}
