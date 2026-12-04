// SPDX-License-Identifier: Apache-2.0

//! v0.7.0 (the corrective step): a GOLDEN CELL of the v0.6.24 WITH THE
//! STALE ROW — written by THAT engine, for the correction that changes
//! the derivation inside the rules 13. Run it ON THE TAG `v0.6.24-beta.1`
//! with
//!
//! ```sh
//! cargo run -p engramma-core --example make_golden_cell_v0624_chiusura -- <outdir>
//! ```
//!
//! and it writes `tests/golden/v0624-chiusura.sqlite` and its copy file
//! `v0624-chiusura-snap-5.sqlite`: the story of the declared defect of
//! that phase (the hunt's seed `16922671521162889620`), by hand. A note
//! is closed by an accepted correction; the compaction falls on the
//! closing, with its copy file; above the cut the person puts the note in
//! quarantine — the closing stays, its closer lives — and then purges the
//! correction. The v0.6.24 leaves the note `quarantined` with the closing
//! of a note that no longer exists, and its own `verify` is red: the file
//! the purge scrubbed says another word. That red is the point: the test
//! of today opens the cell AS IT IS (the audit names the stale row), then
//! for writing — the first open rebuilds every note under rules 13 — and
//! the closing is gone, the person's word stays, `verify` is green.
//! Synthetic data, never real.

use engramma_core::cell::CompactOptions;
use engramma_core::cell::proposals::{
    DecisionAction, DecisionInput, ProposalInput, ProposalMode, ProposeContext,
};
use engramma_core::format::{At, Note, NoteType};
use engramma_core::hlc::{Hlc, HlcClock};
use engramma_core::{Cell, CellError, Confidence, Status};
use std::path::Path;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use time::OffsetDateTime;
use ulid::Ulid;

/// The fixed «now» of the whole build: every HLC is chosen by the script.
const K: u64 = 1_800_400_000_000;

/// The cut of the golden: the `seq` of the accept that closes the note —
/// the compaction falls on it, and the copy file carries its number.
const CUT: i64 = 5;

fn now() -> At {
    At(OffsetDateTime::from_unix_timestamp(1_810_000_000).unwrap(/* fixed */))
}

fn nid(i: u32) -> Ulid {
    Ulid::from_string(&format!("01{}{:08}", "0".repeat(16), i)).unwrap(/* valid Crockford */)
}

fn note(id: u32, body: &str, actor: &str) -> Note {
    Note {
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
    }
}

/// A cell with a hand-set wall and a deterministic mint. The file keeps
/// the golden's own name: the cell's rows name the copy file after it.
fn golden_cell(name: &str, node: &str, dir: &Path) -> (Cell, Arc<AtomicU64>) {
    let wall = Arc::new(AtomicU64::new(K));
    let cell = Cell::open_bare(&dir.join(format!("{name}.sqlite"))).unwrap(/* g */);
    let w = Arc::clone(&wall);
    cell.inject_clock(HlcClock::new(node.to_string(), move || {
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
    engramma_core::cell::ops::make_op(engramma_core::cell::ops::OpParts {
        op_id: cell_id,
        hlc: Hlc {
            physical_ms: K - 1,
            counter: 0,
            node: "base00000000x".into(),
        },
        actor: "user@cli".into(),
        kind: engramma_core::cell::ops::OpKind::Init,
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
    let out = std::path::PathBuf::from(out);
    std::fs::create_dir_all(&out).unwrap(/* g */);
    // the generator is pinned to the v0.6.24: on any other base it would
    // mint a golden of another engine
    assert_eq!(
        engramma_core::DERIVED_RULES,
        12,
        "this generator mints the v0.6.24 golden (rules 12); this base has rules {}",
        engramma_core::DERIVED_RULES
    );
    let work = std::env::temp_dir().join(format!(
        "engramma-oro-v0624-chiusura-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).unwrap(/* g */);

    // the cell keeps the golden's name: its rows name the copy file so
    let (a, wall) = golden_cell("v0624-chiusura", "chiusura000x", &work);
    a.ingest_op(&shared_init("v0624-chiusura")).unwrap(/* g */);
    let mut tick = 0_u64;
    let mut next = {
        let wall = Arc::clone(&wall);
        move || {
            tick += 1;
            wall.store(K + tick, Ordering::SeqCst);
        }
    };

    // the person opens the cell to proposals and writes a fact
    next();
    a.set_policy(serde_json::json!({ "write": "propose" }), "user@cli")
        .unwrap(/* g */);
    next();
    a.put_note(&note(1, "Fabio abita a Milano.", "user@cli"), "user@cli")
        .unwrap(/* g */);

    // the tool corrects the fact, and the person accepts: the note closes
    next();
    let mut correction = note(2, "Fabio abita a Roma.", "mcp:claude");
    correction.confidence = Confidence::Inferred;
    let outcome = a
        .propose(
            &ProposalInput {
                note: correction,
                mode: ProposalMode::Supersede(nid(1)),
                client: Some("claude-desktop 1.2".into()),
                reason: Some("l'utente l'ha detto".into()),
            },
            "mcp:claude",
            &ProposeContext::default(),
        )
        .unwrap(/* g */);
    let proposal = outcome.id.expect(/* g */ "a queued proposal");
    next();
    a.decide(
        &proposal,
        &DecisionInput {
            action: DecisionAction::Accept { edited: None },
            reason: Some("vero".into()),
            review: None,
        },
        "user@cli",
    )
    .unwrap(/* g */);
    let closed = a.get(&nid(1)).unwrap(/* g */);
    assert_eq!(
        (closed.status, closed.valid_to.is_some()),
        (Status::Superseded, true),
        "the accept closed the note"
    );

    // the compaction falls ON the closing, and keeps its copy file
    let head: i64 = a
        .debug_column("SELECT CAST(COALESCE(MAX(seq), 0) AS TEXT) FROM ops")
        .unwrap(/* g */)[0]
        .parse()
        .unwrap(/* g */);
    assert_eq!(head, CUT, "the cut the golden's copy file is named after");
    let report = a
        .compact(head, &CompactOptions {
            keep_snapshot: true,
        })
        .unwrap(/* g */);
    assert!(report.compacted && report.cut_seq == CUT, "{report:?}");
    let snap = report
        .snapshot
        .expect(/* g */ "the copy file")
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert_eq!(snap, format!("v0624-chiusura-snap-{CUT}.sqlite"), "{snap}");

    // above the cut: the person puts the closed note in quarantine — the
    // closing stays, its closer lives —, then forgets the correction
    next();
    a.set_status(&nid(1), Status::Quarantined, "user@cli")
        .unwrap(/* g */);
    next();
    a.purge(&proposal, "diritto all'oblio", "user@cli")
        .unwrap(/* g */);
    a.checkpoint().unwrap(/* g */);

    let stale = a
        .debug_column(&format!(
            "SELECT status || ' valid_to=' || COALESCE(valid_to, '—') FROM notes WHERE id = '{}'",
            nid(1)
        ))
        .unwrap(/* g */);
    let audit = a.verify().unwrap(/* g */);
    println!("the v0.6.24 leaves the note: {stale:?}");
    println!(
        "and its own verify on it: ok={} {:?}",
        audit.ok(),
        audit.mismatch
    );
    assert_eq!(
        stale,
        [format!(
            "quarantined valid_to={}",
            closed.valid_to.expect("the closing").to_db_string()
        )],
        "the stale row is the golden's point"
    );
    assert!(
        !audit.ok(),
        "the v0.6.24 wrote a cell its own audit cannot reproduce: the defect"
    );
    drop(a);
    std::fs::copy(
        work.join("v0624-chiusura.sqlite"),
        out.join("v0624-chiusura.sqlite"),
    )
    .unwrap(/* g */);
    std::fs::copy(work.join(&snap), out.join(&snap)).unwrap(/* g */);
    let _ = std::fs::remove_dir_all(&work);
    println!("v0624-chiusura.sqlite and its copy file written");
}
