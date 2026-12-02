// SPDX-License-Identifier: Apache-2.0

//! v0.7.0 (tappa 3): the GOLDEN CELL of the v0.6.24 — written by THAT
//! engine, for the phase that changes the derivation (rules 13). Run it
//! ON THE TAG `v0.6.24-beta.1` with
//!
//! ```sh
//! cargo run -p engramma-core --example make_golden_cell_v0624 -- <outdir>
//! ```
//!
//! and it writes `tests/golden/v0624.sqlite`: an installation as the
//! v0.6.24 left it — the person's notes, an host agent's, the proposals
//! of an MCP tool in the queue (pending, accepted, rejected), a
//! correction, a conflict copy, a lapide — under NO registry of grants
//! (the root did not have one). The test of today opens it through the
//! factory, under the judge: the rows are as the v0.6.24 left them, the
//! cell says it was derived under today's rules, and from now on the
//! grants govern. Every clock and every mint is injected: two runs
//! produce the same logical state (the FACTS the golden test checks, not
//! the file bytes). Synthetic data, never real.

use engramma_core::cell::ops::{OpKind, OpParts, make_op};
use engramma_core::cell::proposals::{
    DecisionAction, DecisionInput, ProposalInput, ProposalMode, ProposeContext,
};
use engramma_core::format::{At, Note, NoteType};
use engramma_core::hlc::{Hlc, HlcClock};
use engramma_core::{Cell, CellError, Confidence, NotePatch, Status};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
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

/// A cell with a hand-set wall and a deterministic mint.
fn golden_cell(name: &str, dir: &Path) -> (Cell, Arc<AtomicU64>) {
    let wall = Arc::new(AtomicU64::new(K));
    let cell = Cell::open_bare(&dir.join(format!("{name}.sqlite"))).unwrap(/* g */);
    let w = Arc::clone(&wall);
    cell.inject_clock(HlcClock::new(format!("{name}000000000x"), move || {
        w.load(Ordering::SeqCst)
    }))
    .unwrap(/* g */);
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
    (cell, wall)
}

/// One shared init, hand-minted.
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

fn main() {
    let out = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "crates/engramma-core/tests/golden".to_string());
    let out = PathBuf::from(out);
    std::fs::create_dir_all(&out).unwrap(/* g */);
    // the generator is pinned to the v0.6.24: on any other base it would
    // mint a golden of another engine
    assert_eq!(
        engramma_core::DERIVED_RULES,
        12,
        "this generator mints the v0.6.24 golden (rules 12); this base has rules {}",
        engramma_core::DERIVED_RULES
    );
    let work = std::env::temp_dir().join(format!("engramma-oro-v0624-{}", std::process::id()));
    std::fs::remove_dir_all(&work).ok();
    std::fs::create_dir_all(&work).unwrap(/* g */);
    let init = shared_init("v0624");

    // TWO devices, so the conflict is born the true way
    let (a, wall_a) = golden_cell("a", &work);
    let (b, wall_b) = golden_cell("b", &work);
    for cell in [&a, &b] {
        cell.ingest_op(&init).unwrap(/* g */);
    }
    // what `a` holds reaches `b`, one operation at a time (a session)
    let sync = |a: &Cell, b: &Cell| {
        for op in a.ops().unwrap(/* g */) {
            b.ingest_op(&op).unwrap(/* g */);
        }
    };
    let mut tick = 0_u64;
    let mut next = |wall: &Arc<AtomicU64>| {
        tick += 1;
        wall.store(K + tick, Ordering::SeqCst);
    };

    // the person opens the cell to proposals
    next(&wall_a);
    a.set_policy(serde_json::json!({ "write": "propose" }), "user@cli")
        .unwrap(/* g */);

    // the person's facts
    for (i, body) in [
        "Fabio abita a Milano.",
        "Fabio parla inglese e francese.",
        "Il gatto di Fabio si chiama Otto.",
    ]
    .into_iter()
    .enumerate()
    {
        next(&wall_a);
        a.put_note(&note(1 + i as u32, body, "user@cli"), "user@cli")
            .unwrap(/* g */);
    }
    // the host agent's notes (Homun's story, before the registry existed)
    for (i, body) in [
        "Fabio ha corso la mezza maratona di Milano.",
        "Il progetto Engramma tiene una memoria personale.",
    ]
    .into_iter()
    .enumerate()
    {
        next(&wall_a);
        a.put_note(&note(4 + i as u32, body, "homun:story"), "homun:story")
            .unwrap(/* g */);
    }
    sync(&a, &b);

    // a correction by the host agent: note 11 corrects note 1
    next(&wall_a);
    let mut newer = note(11, "Fabio abita a Roma.", "homun:story");
    newer.supersedes = vec![nid(1)];
    a.supersede(&nid(1), &newer, None, "homun:story").unwrap(/* g */);

    // the MCP tool's proposals: three pending, one accepted, one rejected
    for (i, body) in [
        "Fabio preferisce il tè al caffè.",
        "Fabio va in bici al lavoro.",
        "La sorella di Fabio vive a Torino.",
        "Fabio ha visitato Lisbona nel 2024.",
        "Fabio suona la chitarra.",
    ]
    .into_iter()
    .enumerate()
    {
        next(&wall_a);
        let outcome = a
            .propose(
                &ProposalInput {
                    note: note(12 + i as u32, body, "mcp:claude"),
                    mode: ProposalMode::New,
                    client: Some("claude-desktop 1.2".into()),
                    reason: Some("l'utente l'ha detto".into()),
                },
                "mcp:claude",
                &ProposeContext::default(),
            )
            .unwrap(/* g */);
        let id = outcome.id.expect(/* g */ "a queued proposal");
        if i == 3 {
            // the person accepts the fourth
            next(&wall_a);
            a.decide(
                &id,
                &DecisionInput {
                    action: DecisionAction::Accept { edited: None },
                    reason: Some("vero".into()),
                    review: None,
                },
                "user@cli",
            )
            .unwrap(/* g */);
        }
        if i == 4 {
            // and rejects the fifth
            next(&wall_a);
            a.decide(
                &id,
                &DecisionInput {
                    action: DecisionAction::Reject,
                    reason: Some("non è così".into()),
                    review: None,
                },
                "user@cli",
            )
            .unwrap(/* g */);
        }
    }

    // the lapide: the person deletes the host agent's note 5
    next(&wall_a);
    a.delete_note(&nid(5), "user@cli").unwrap(/* g */);
    sync(&a, &b);

    // the conflict: a and b patch note 2 from the same base, each on its
    // own clock; the copy is born where the two writes meet
    next(&wall_a);
    a.patch_note(
        &nid(2),
        &NotePatch {
            body: Some("Fabio parla inglese, francese e spagnolo.".into()),
            ..Default::default()
        },
        "user@cli",
    )
    .unwrap(/* g */);
    wall_b.store(K + 500, Ordering::SeqCst);
    b.patch_note(
        &nid(2),
        &NotePatch {
            body: Some("Fabio parla inglese e un po' di francese.".into()),
            ..Default::default()
        },
        "homun:bot-7",
    )
    .unwrap(/* g */);
    sync(&a, &b);
    sync(&b, &a);
    sync(&a, &b);

    // the file: a checkpoint, then the copy under the golden's name
    a.checkpoint().unwrap(/* g */);
    let verify = a.verify().unwrap(/* g */);
    assert!(
        verify.ok(),
        "the golden verifies on the engine that wrote it: {:?}",
        verify.mismatch
    );
    let digest = a.replicated_digest().unwrap(/* g */);
    assert_eq!(
        b.replicated_digest().unwrap(/* g */),
        digest,
        "the two devices hold one state"
    );
    // three proposals wait in the queue — and the CONFLICT COPY of the
    // agent's patch, which is born in the queue too (v0.6.4): four rows
    assert_eq!(
        a.debug_column("SELECT CAST(COUNT(*) AS TEXT) FROM proposals WHERE state = 'pending'")
            .unwrap(/* g */),
        vec!["4".to_string()],
        "three proposals and the agent's conflict copy wait in the queue"
    );
    drop(a);
    drop(b);
    std::fs::copy(work.join("a.sqlite"), out.join("v0624.sqlite")).unwrap(/* g */);
    let _ = std::fs::remove_file(out.join("v0624.sqlite-wal"));
    let _ = std::fs::remove_file(out.join("v0624.sqlite-shm"));
    std::fs::remove_dir_all(&work).ok();
    println!("v0624.sqlite written (replicated digest {digest})");
}
