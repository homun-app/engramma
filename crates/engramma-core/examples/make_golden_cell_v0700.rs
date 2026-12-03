// SPDX-License-Identifier: Apache-2.0

//! v0.7.0 (the fine fase): the GOLDEN CELL WITH CONCESSIONS, written by
//! THIS engine (rules 13) for every engine to come. Run it on this base
//! with
//!
//! ```sh
//! cargo run -p engramma-core --example make_golden_cell_v0700 -- <outdir>
//! ```
//!
//! and it writes `tests/golden/v0700.sqlite`: a cell as the v0.7.0 leaves
//! it under the grants (DESIGN § 8.7). The person's notes; an host actor's,
//! under the basic concession of «personale libero»; a linked tool's notes
//! written while it held `write`; and what the same tool wrote on a device
//! that stayed **offline** after the person restricted it to `propose` and
//! then revoked it — judged, on the copy that receives them, by the
//! concessions in force at each operation's instant:
//!
//! - a write made between the two acts, when `propose` was in force:
//!   a **proposal in quarantine** (the person accepted it: the note is
//!   active, the queue row says who decided);
//! - a correction made then: a **proposal in mode `supersede`** (it waits;
//!   the old side is active);
//! - a patch and a delete made then: **without effect** (the text is in the
//!   log, the notes are as they were);
//! - two writes made after the revoca in the total order, when nothing was
//!   in force: **without effect**, and no row.
//!
//! The projection of the acts travels IN the cell (`grant_acts`,
//! `meta.grants_*`): the audit of the file alone replays the same state, on
//! every engine to come. Every clock and every mint is injected and the
//! device key is fixed: two runs produce the same logical state (the FACTS
//! the golden test checks, not the file bytes — the ids of the acts and of
//! the tool are born random). Synthetic data, never real.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use engramma_core::cell::ops::{OpKind, OpParts, Signer, make_op};
use engramma_core::cell::proposals::{DecisionAction, DecisionInput};
use engramma_core::format::{At, Note, NoteType};
use engramma_core::grants::registry::Members;
use engramma_core::grants::{Act, ActBody, Action};
use engramma_core::hlc::{Hlc, HlcClock};
use engramma_core::{
    Cell, CellError, Confidence, DERIVED_RULES, GrantRegistry, NotePatch, PolicyHandle, RootCells,
    Status,
};
use time::OffsetDateTime;
use ulid::Ulid;

/// The fixed «now» of the whole build: every HLC is chosen by the script.
const K: u64 = 1_800_400_000_000;

fn now() -> At {
    At(OffsetDateTime::from_unix_timestamp(1_810_000_000).unwrap(/* fixed */))
}

fn nid(i: u32) -> Ulid {
    Ulid::from_string(&format!("01{}{:08}", "0".repeat(16), i)).unwrap(/* valid Crockford */)
}

fn note(id: u32, body: &str, actor: &str) -> Note {
    let mut n = Note {
        id: nid(id),
        note_type: NoteType::Fact,
        title: Some(format!("la nota {id}")),
        body: body.to_string(),
        tags: vec![format!("oro/{id}")],
        scope: None,
        lang: None,
        source: actor.to_string(),
        confidence: Confidence::Stated,
        status: Status::Active,
        valid_from: None,
        valid_to: None,
        supersedes: vec![],
        created_at: now(),
        updated_at: now(),
        extensions: vec![],
    };
    if actor.starts_with("mcp:") {
        // what the assistant infers is `inferred`, never `stated`
        n.confidence = Confidence::Inferred;
    }
    n
}

// ---------------------------------------------------------------------------
// the person's device: a fixed key, so two runs sign alike
// ---------------------------------------------------------------------------

struct Device(ed25519_dalek::SigningKey);

impl Device {
    fn new() -> Self {
        Self(ed25519_dalek::SigningKey::from_bytes(&[7_u8; 32]))
    }

    fn id(&self) -> String {
        self.0
            .verifying_key()
            .to_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    fn sign(&self, content: &[u8]) -> String {
        use base64ct::{Base64UrlUnpadded as B64, Encoding};
        use ed25519_dalek::Signer as _;
        B64::encode_string(&self.0.sign(content).to_bytes())
    }

    fn verifies(device: &str, content: &[u8], sig: &str) -> bool {
        use base64ct::{Base64UrlUnpadded as B64, Encoding};
        use ed25519_dalek::Verifier;
        let bytes = device.as_bytes();
        if bytes.len() != 64 {
            return false;
        }
        let mut key = [0_u8; 32];
        for (i, chunk) in bytes.chunks(2).enumerate() {
            let (Some(hi), Some(lo)) = (
                (chunk[0] as char).to_digit(16),
                (chunk[1] as char).to_digit(16),
            ) else {
                return false;
            };
            key[i] = ((hi as u8) << 4) | lo as u8;
        }
        let (Ok(sig), Ok(pk)) = (
            B64::decode_vec(sig),
            ed25519_dalek::VerifyingKey::from_bytes(&key),
        ) else {
            return false;
        };
        let Ok(sig) = ed25519_dalek::Signature::from_slice(&sig) else {
            return false;
        };
        pk.verify(content, &sig).is_ok()
    }
}

impl Signer for Device {
    fn device_id(&self) -> String {
        self.id()
    }
    fn sign(&self, msg: &[u8]) -> String {
        Device::sign(self, msg)
    }
    fn verify(device: &str, msg: &[u8], sig: &str) -> bool {
        Device::verifies(device, msg, sig)
    }
}

/// The root's live members: the one device that may sign.
struct Live(String);

impl Members for Live {
    fn is_live(&self, device: &str) -> bool {
        self.0 == device
    }
    fn verifies(&self, device: &str, content: &[u8], sig: &str) -> bool {
        Device::verifies(device, content, sig)
    }
}

// ---------------------------------------------------------------------------
// one device: a root with its registry, the cell `memoria` under the
// root's judge (the factory), a clock and a mint the script sets
// ---------------------------------------------------------------------------

fn clock(wall: &Arc<AtomicU64>) -> impl Fn() -> u64 + Send + Sync + use<> {
    let w = Arc::clone(wall);
    move || w.load(Ordering::SeqCst)
}

struct Side {
    name: &'static str,
    wall: Arc<AtomicU64>,
    registry: Arc<Mutex<GrantRegistry>>,
    handle: Arc<PolicyHandle>,
    cell: Cell,
    path: PathBuf,
}

impl Side {
    fn new(base: &Path, name: &'static str) -> Self {
        let root = base.join(name);
        std::fs::create_dir_all(root.join("cells")).unwrap(/* g */);
        let wall = Arc::new(AtomicU64::new(K));
        let registry = Arc::new(Mutex::new(
            GrantRegistry::open_with_clock(&root, clock(&wall)).unwrap(/* g */),
        ));
        let load = {
            let registry = Arc::clone(&registry);
            move || registry.lock().unwrap(/* g */).policy()
        };
        let handle = Arc::new(
            PolicyHandle::with_clock(&root.join("grants.db"), load, clock(&wall)).unwrap(/* g */),
        );
        let cells = RootCells::new(&root, handle.as_judge());
        let path = cells.path("memoria");
        let cell = cells.open_bare(&path).unwrap(/* g */);
        cell.inject_clock(HlcClock::new(format!("{name}000000000x"), clock(&wall)))
            .unwrap(/* g */);
        // a deterministic mint: every id and salt of a local operation is
        // chosen by the script, not by the machine
        let n = Arc::new(Mutex::new(0_u64));
        let tag = name.to_string();
        cell.inject_minter(Arc::new(move || {
            let mut g = n.lock().map_err(|_| CellError::Db("mint".into()))?;
            *g += 1;
            let h = blake3::hash(format!("oro/{tag}/{}", *g).as_bytes());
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
        .unwrap(/* g */);
        Self {
            name,
            wall,
            registry,
            handle,
            cell,
            path,
        }
    }

    fn at(&self, ms: u64) {
        self.wall.store(ms, Ordering::SeqCst);
    }

    fn with_registry<T>(&self, f: impl FnOnce(&mut GrantRegistry) -> T) -> T {
        let out = f(&mut self.registry.lock().unwrap(/* g */));
        self.handle.mark_dirty();
        out
    }

    fn append(&self, body: ActBody, device: &Device) -> Act {
        let act = self.with_registry(|r| r.append(body, device).unwrap(/* g */));
        self.cell.follow_grants().unwrap(/* g */);
        act
    }

    fn acts(&self) -> Vec<Act> {
        self.with_registry(|r| r.acts().unwrap(/* g */))
    }

    /// The acts of the other device arrive (the session: the devices, then
    /// the grants, BEFORE the cells): the cell follows them.
    fn receive(&self, acts: &[Act], device: &Device) {
        self.with_registry(|r| {
            r.arrive_rows(
                &acts
                    .iter()
                    .map(|a| {
                        serde_json::json!({
                            "id": a.id,
                            "hlc": a.hlc.to_string(),
                            "body": serde_json::to_value(&a.body).unwrap(/* g */),
                            "by": a.by,
                            "sig": a.sig,
                        })
                    })
                    .collect::<Vec<_>>(),
                &Live(device.id()),
            )
            .unwrap(/* g */)
        });
        self.cell.follow_grants().unwrap(/* g */);
    }

    /// The operations of `other` arrive, one by one, as a session delivers them.
    fn ingest_from(&self, other: &Side) {
        for op in other.cell.ops().unwrap(/* g */) {
            self.cell.ingest_op(&op).unwrap(/* g */);
        }
    }

    fn status(&self, id: &Ulid) -> String {
        self.cell
            .debug_column(&format!("SELECT status FROM notes WHERE id = '{id}'"))
            .unwrap(/* g */)
            .first()
            .cloned()
            .unwrap_or_else(|| "<no row>".into())
    }

    fn body_of(&self, id: &Ulid) -> String {
        self.cell
            .debug_column(&format!("SELECT body FROM notes WHERE id = '{id}'"))
            .unwrap(/* g */)
            .first()
            .cloned()
            .unwrap_or_else(|| "<no row>".into())
    }
}

/// One shared init, hand-minted, BELOW the era: it is never judged.
fn shared_init(tag: &str) -> engramma_core::cell::ops::Op {
    let h = blake3::hash(format!("init/{tag}").as_bytes());
    let b = h.as_bytes();
    let mut randomness: u128 = 0;
    for x in &b[..10] {
        randomness = (randomness << 8) | u128::from(*x);
    }
    let cell_id = Ulid::from_parts(K, randomness);
    let mut salt = [0_u8; 16];
    salt.copy_from_slice(&b[10..26]);
    make_op(OpParts {
        op_id: cell_id,
        hlc: Hlc {
            physical_ms: K - 1,
            counter: 0,
            node: "base00000000x".into(),
        },
        actor: "user@cli".into(),
        kind: OpKind::Init,
        note_id: None,
        base: None,
        body: serde_json::json!({ "cell_id": cell_id.to_string(), "name": "memoria" }),
        salt: salt.to_vec(),
        device: None,
        sig: None,
    })
    .unwrap(/* g */)
}

/// The two devices hold one state: on a difference, the lines each side
/// holds alone are printed before the panic — the story is read, not
/// guessed.
fn assert_one_state(a: &Side, b: &Side) {
    let (x, y) = (
        a.cell.replicated_dump().unwrap(/* g */),
        b.cell.replicated_dump().unwrap(/* g */),
    );
    if x != y {
        fn lines(s: &str) -> std::collections::BTreeSet<&str> {
            s.lines().collect()
        }
        let (lx, ly) = (lines(&x), lines(&y));
        eprintln!("--- only on `a` ---");
        lx.difference(&ly).for_each(|l| eprintln!("{l}"));
        eprintln!("--- only on `b` ---");
        ly.difference(&lx).for_each(|l| eprintln!("{l}"));
    }
    assert_eq!(
        a.cell.replicated_digest().unwrap(/* g */),
        b.cell.replicated_digest().unwrap(/* g */),
        "the two devices hold one state"
    );
}

fn main() {
    let out = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "crates/engramma-core/tests/golden".to_string());
    let out = PathBuf::from(out);
    std::fs::create_dir_all(&out).unwrap(/* g */); // the generator is pinned to the v0.7.0: on any other base it would
    // mint a golden of another engine
    assert_eq!(
        DERIVED_RULES, 13,
        "this generator mints the v0.7.0 golden (rules 13); this base has rules {DERIVED_RULES}"
    );
    let work = tempfile::tempdir().unwrap(/* g */);
    let device = Device::new();
    // TWO devices: `a` is the person's, `b` the one that stays offline
    let a = Side::new(work.path(), "a");
    let b = Side::new(work.path(), "b");

    // T0: the era (the basic concession of «libero», on every cell), the
    // tool linked, and its concession — `write`, `propose`, `delete`
    a.at(K);
    a.with_registry(|r| {
        r.open_the_era(&device).unwrap(/* g */);
    });
    let tool =
        a.with_registry(|r| r.link_tool("claude", "manual", None, None, &device).unwrap(/* g */));
    assert_eq!(tool.actor, "mcp:claude");
    a.at(K + 1);
    let granted = a.append(
        ActBody::Concedi {
            subject: tool.id.clone(),
            cell: Some("memoria".into()),
            actions: vec![Action::Scrivi, Action::Proponi, Action::Cancella],
            until_ms: None,
            seen: vec![],
            answers: None,
            note: "per il progetto".into(),
        },
        &device,
    );
    b.receive(&a.acts(), &device);
    let init = shared_init("v0700");
    for side in [&a, &b] {
        side.cell.ingest_op(&init).unwrap(/* g */);
    }

    // the person's note, and the host agent's (the basic concession)
    a.at(K + 2);
    a.cell
        .put_note(&note(1, "Fabio abita a Milano.", "user@cli"), "user@cli")
        .unwrap(/* g */);
    a.at(K + 3);
    a.cell
        .put_note(
            &note(2, "Il progetto Engramma tiene una memoria personale.", "homun:story"),
            "homun:story",
        )
        .unwrap(/* g */);
    b.ingest_from(&a);
    // the tool writes on `b`, granted: two notes
    b.at(K + 4);
    b.cell
        .put_note(
            &note(3, "Fabio ha corso la mezza maratona di Milano.", &tool.actor),
            &tool.actor,
        )
        .unwrap(/* g */);
    b.at(K + 5);
    b.cell
        .put_note(&note(4, "Fabio preferisce il tè al caffè.", &tool.actor), &tool.actor)
        .unwrap(/* g */);
    a.ingest_from(&b);

    // the person restricts the tool to `propose` (K+10), then revokes its
    // concession (K+15): `b` is offline and holds neither act
    a.at(K + 10);
    a.append(
        ActBody::Restringi {
            subject: tool.id.clone(),
            cell: Some("memoria".into()),
            grant: Some(granted.id.clone()),
            actions: vec![Action::Proponi],
            until_ms: None,
            note: "solo proposte".into(),
        },
        &device,
    );
    a.at(K + 15);
    a.append(
        ActBody::Revoca {
            subject: tool.id.clone(),
            cell: Some("memoria".into()),
            grant: Some(granted.id.clone()),
            note: "via".into(),
        },
        &device,
    );

    // on `b` the tool keeps writing — granted, by the set it holds
    // between the two acts: `propose` is in force at these instants
    b.at(K + 11);
    b.cell
        .put_note(&note(5, "Fabio va in bici al lavoro.", &tool.actor), &tool.actor)
        .unwrap(/* g */);
    b.at(K + 12);
    let mut newer = note(6, "Fabio ha corso la maratona di Roma.", &tool.actor);
    newer.supersedes = vec![nid(3)];
    b.cell
        .supersede(&nid(3), &newer, None, &tool.actor)
        .unwrap(/* g */);
    b.at(K + 13);
    b.cell
        .patch_note(
            &nid(4),
            &NotePatch {
                body: Some("Fabio preferisce il caffè al tè.".into()),
                ..Default::default()
            },
            &tool.actor,
        )
        .unwrap(/* g */);
    b.at(K + 14);
    b.cell.delete_note(&nid(4), &tool.actor).unwrap(/* g */);
    // after the revoca in the total order: nothing is in force there
    b.at(K + 16);
    b.cell
        .put_note(&note(7, "Fabio suona la chitarra.", &tool.actor), &tool.actor)
        .unwrap(/* g */);
    b.at(K + 17);
    b.cell
        .patch_note(
            &nid(3),
            &NotePatch {
                body: Some("Fabio ha corso la mezza maratona di Roma.".into()),
                ..Default::default()
            },
            &tool.actor,
        )
        .unwrap(/* g */);
    assert_eq!(
        b.status(&nid(7)),
        "active",
        "on `b`, granted by the set it holds"
    );

    // what `b` wrote reaches `a`: judged at each operation's instant
    a.ingest_from(&b);
    assert_eq!(a.status(&nid(5)), "quarantined", "a proposal in quarantine");
    assert_eq!(a.status(&nid(6)), "quarantined", "the correction waits too");
    assert_eq!(a.status(&nid(3)), "active", "the old side does not close");
    assert_eq!(
        a.body_of(&nid(3)),
        "Fabio ha corso la mezza maratona di Milano.",
        "the later patch is without effect"
    );
    assert_eq!(a.status(&nid(4)), "active", "the delete is without effect");
    assert_eq!(
        a.body_of(&nid(4)),
        "Fabio preferisce il tè al caffè.",
        "and so is the patch"
    );
    assert_eq!(a.status(&nid(7)), "<no row>", "after the revoca: no row");

    // the two acts reach `b`: the same state, by the same function
    b.receive(&a.acts(), &device);
    assert_one_state(&a, &b);
    assert_eq!(b.status(&nid(7)), "<no row>");

    // the person decides the first proposal: the note leaves the quarantine
    a.at(K + 30);
    a.cell
        .decide(
            &nid(5),
            &DecisionInput {
                action: DecisionAction::Accept { edited: None },
                reason: Some("vero".into()),
                review: None,
            },
            "user@cli",
        )
        .unwrap(/* g */);
    assert_eq!(a.status(&nid(5)), "active");
    b.ingest_from(&a);
    assert_one_state(&a, &b);
    // the file: a checkpoint, then the copy under the golden's name
    a.cell.checkpoint().unwrap(/* g */);
    let verify = a.cell.verify().unwrap(/* g */);
    assert!(
        verify.ok() && !verify.grants_owed,
        "the golden verifies on the engine that wrote it: {:?}",
        verify.mismatch
    );
    for side in [&a, &b] {
        let (rebuilt, _) = side.cell.rematerialize_for_test().unwrap(/* g */);
        assert_eq!(
            rebuilt,
            side.cell.replicated_digest().unwrap(/* g */),
            "{}: the copy equals its reconstruction",
            side.name
        );
    }
    let digest = a.cell.replicated_digest().unwrap(/* g */);
    let acts = a
        .cell
        .debug_column("SELECT CAST(COUNT(*) AS TEXT) FROM grant_acts")
        .unwrap(/* g */);
    assert_eq!(
        acts,
        vec!["5".to_string()],
        "the era's concession, the linking, the concession, the restriction, the revoca"
    );
    let pending = a
        .cell
        .debug_column("SELECT 'queue ' || note_id || '|' || mode || '|' || state FROM proposals ORDER BY note_id")
        .unwrap(/* g */);
    assert_eq!(
        pending,
        vec![
            format!("queue {}|new|accepted", nid(5)),
            format!("queue {}|supersede|pending", nid(6)),
        ],
        "one accepted, the correction waiting"
    );
    let golden = out.join("v0700.sqlite");
    std::fs::copy(&a.path, &golden).unwrap(/* g */);
    drop(a);
    drop(b);
    let _ = std::fs::remove_file(out.join("v0700.sqlite-wal"));
    let _ = std::fs::remove_file(out.join("v0700.sqlite-shm"));
    println!("v0700.sqlite written (replicated digest {digest})");
}
