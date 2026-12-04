// SPDX-License-Identifier: Apache-2.0

//! v0.6.11 (K1): la purga si porta via il purgato, mai il contenuto degli
//! altri. La dominanza della v0.6.10 (J1) saltava l'operazione INTERA
//! quando un suo oggetto era purgato; quella regola, scritta dal revisore
//! nella spec, faceva sparire la nota nuova di un supersede quando si
//! purgava la vecchia (le due sonde della verifica, ridotte qui in
//! `purge_own_content.rs`). La regola di oggi è per metà: la metà
//! dell'oggetto purgato non si applica, e nemmeno una metà che è solo un
//! RIFERIMENTO al purgato (la chiusura di una vecchia, di un bersaglio,
//! una riga di arco); il contenuto proprio dell'altro oggetto si applica,
//! senza quello che nomina il purgato. Le eccezioni restano la `purge`
//! stessa (il suo scrub è lo stato che porta) e `revert_decision` (che ha
//! la sua risposta `RevertOutcome::Purged`).
//!
//! Ogni operazione a due oggetti ha qui la sua prova deterministica, con la
//! purga su un lato e la scrittura che rimaterializza l'altro:
//! - `decide` (proposta e bersaglio) — il seme `14903861504949011020`
//!   ridotto a mano, il difetto dichiarato aperto nella v0.6.9;
//! - `decide` con il bersaglio purgato (la riga che nomina l'id dimenticato);
//! - `supersede` (vecchia e nuova);
//! - `link` e `unlink` (i due estremi e la nota che dichiara);
//! - `propose` con un bersaglio (v0.6.11: la proposta resta in coda, il
//!   suo testo è contenuto dell'agente — la prova nuova sta in
//!   `purge_own_content.rs`);
//! - `revert_decision`, l'AUDIT di un annullamento scritto dopo la purga
//!   (v0.7.0): lo scrub della purga lo lascia com'è, su ogni strada;
//! - `decide` con la chiusura A O SOTTO UN TAGLIO e la purga del chiudente
//!   SOPRA (v0.7.0, tappa correttiva): il bersaglio riapre come nel rigioco
//!   integrale — un rifiuto non è una chiusura, e una chiusura il cui
//!   chiudente è purgato non sta in piedi anche se la sua decisione sta.

use std::path::{Path, PathBuf};

use engramma_core::cell::EdgeInput;
use engramma_core::cell::ops::OpKind;
use engramma_core::cell::proposals::{
    DecisionAction, DecisionInput, ProposalInput, ProposalMode, ProposeContext, RevertOutcome,
};
use engramma_core::format::{At, Lang, Note, NoteType, Validity};
use engramma_core::{Cell, Confidence, NotePatch, Status};
use rusqlite::OptionalExtension as _;
use time::OffsetDateTime;
use ulid::Ulid;

fn at(day: u8) -> At {
    At(
        OffsetDateTime::from_unix_timestamp(1_800_000_000 + i64::from(day) * 86_400)
            .unwrap(/* test-only */),
    )
}

fn note_of(id: u16, body: &str) -> Note {
    Note {
        id: Ulid::from_string(&format!("01{:024}", id)).unwrap(/* test-only */),
        note_type: NoteType::Fact,
        title: Some(format!("titolo {id}")),
        body: body.to_string(),
        tags: vec![],
        scope: None,
        lang: Some(Lang::It),
        source: "user".into(),
        confidence: Confidence::Stated,
        status: Status::Active,
        valid_from: None,
        valid_to: None,
        supersedes: vec![],
        created_at: at(1),
        updated_at: at(1),
        extensions: vec![],
    }
}

/// One supersede-mode stage: a target `1` and a proposal `2` that corrects
/// it, accepted. The decide has closed the target and written the
/// `supersedes` row.
fn decided_stage(name: &str) -> (tempfile::TempDir, Cell, Ulid, Ulid) {
    let dir = test_dir();
    let cell = Cell::create_unjudged(&dir.path().join(name), "p", "tester").unwrap(/* t */);
    let target = note_of(1, "la nota che il mondo vede");
    let mut proposal = note_of(2, "la rettifica che la corregge");
    proposal.status = Status::Quarantined;
    let (t, p) = (target.id, proposal.id);
    cell.put_note(&target, "tester").unwrap(/* t */);
    cell.set_policy(serde_json::json!({ "write": "propose" }), "tester")
        .unwrap(/* t */);
    cell.propose(
        &ProposalInput {
            note: proposal,
            mode: ProposalMode::Supersede(t),
            client: None,
            reason: None,
        },
        "mcp:tester",
        &ProposeContext::default(),
    )
    .unwrap(/* t */);
    cell.decide(
        &p,
        &DecisionInput {
            action: DecisionAction::Accept { edited: None },
            reason: Some("accettata".into()),
            review: None,
        },
        "tester",
    )
    .unwrap(/* t */);
    (dir, cell, p, t)
}

fn supersedes_rows(cell: &Cell, named: &Ulid) -> usize {
    cell.debug_column(&format!(
        "SELECT CAST(COUNT(*) AS TEXT) FROM supersedes WHERE new_id = '{named}' OR old_id = '{named}'"
    ))
    .unwrap(/* t */)
    .first()
    .and_then(|v| v.parse().ok())
    .unwrap_or(0)
}

/// v0.6.12 (L3): our own name, so a killed run's leftovers can be swept
/// (see tests/common/mod.rs).
fn test_dir() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("engramma-test-")
        .tempdir()
        .expect(/* test-only */ "a fresh folder")
}

/// The declared defect (v0.6.9, seed `14903861504949011020`, reduced by
/// hand): a supersede-mode proposal is accepted, the proposal is purged,
/// and a write on the TARGET rematerializes it. The decide is an operation
/// of the target too, so its half replayed and rewrote the `supersedes`
/// row the purge's transitive closure had taken — the v0.6.7 guard asked
/// «is THIS object purged?», and the target is not. The replay diverged
/// from the live state, and verify went red on one cell alone.
///
/// The rule: once the set holds the purge of the proposal, the decide
/// replays NO half — the target is not closed by it anymore, the row does
/// not come back, and the purge of the proposal reopens what the decide
/// had closed.
#[test]
fn the_target_half_of_a_decide_does_not_replay_over_the_purge_of_the_proposal_seed_14903() {
    let (_dir, cell, proposal, target) = decided_stage("decide-purga.sqlite");

    // the decide closed the target and wrote the row
    assert_eq!(cell.get(&target).unwrap(/* t */).status, Status::Superseded);
    assert_eq!(supersedes_rows(&cell, &target), 1);

    // the purge of the PROPOSAL: the row goes (its new side is the purged
    // id), and now the decide is dominated — the target's closing must go
    // with it
    cell.purge(&proposal, "diritto all'oblio", "tester").unwrap(/* t */);
    assert_eq!(
        supersedes_rows(&cell, &target),
        0,
        "the purge's closure took the row"
    );
    assert_eq!(
        cell.get(&target).unwrap(/* t */).status,
        Status::Active,
        "the dominated decide closes nothing: the target is open again"
    );

    // the write on the OTHER side — the defect's own road, as the seed
    // walked it: a CONCURRENT patch on the target (an author that had not
    // seen the decide: its base is the put) arrives after the purge, the
    // object rematerializes from the whole set, and the decide's half
    // must not replay in it
    let put_op = cell
        .ops()
        .unwrap(/* t */)
        .iter()
        .find(|op| op.kind == OpKind::PutNote)
        .cloned()
        .unwrap(/* the stage wrote one */);
    let writer = Cell::create_unjudged(
        &(_dir.path().join("scrittore-14903.sqlite")),
        "p",
        "tester",
    )
    .unwrap(/* t */);
    writer.ingest_op(&put_op).unwrap(/* t */);
    writer
        .patch_note(
            &target,
            &NotePatch {
                body: Some("la nota riscritta dopo l'oblio della rettifica".into()),
                ..Default::default()
            },
            "tester",
        )
        .unwrap(/* t */);
    let concurrent = writer
        .ops()
        .unwrap(/* t */)
        .iter()
        .find(|op| op.kind == OpKind::PatchNote)
        .cloned()
        .unwrap(/* the writer wrote one */);
    cell.ingest_op(&concurrent).unwrap(/* t */);

    assert_eq!(
        supersedes_rows(&cell, &target),
        0,
        "the rematerialization does not rewrite the row"
    );

    let report = cell.verify().unwrap(/* t */);
    assert!(report.ok(), "{:?}", report.mismatch);
}

/// The decide with the TARGET purged: the same rule, the other side. The
/// row the accept wrote names the purged id, and a write on the PROPOSAL
/// rematerializes it — the decide's half on the proposal re-creates the
/// row that names the forgotten id.
#[test]
fn the_proposal_half_of_a_decide_does_not_replay_over_the_purge_of_the_target() {
    let (_dir, cell, proposal, target) = decided_stage("bersaglio-purga.sqlite");

    cell.purge(&target, "diritto all'oblio", "tester").unwrap(/* t */);
    assert_eq!(
        supersedes_rows(&cell, &target),
        0,
        "the purge took the row that names it"
    );

    // the write on the OTHER side: a CONCURRENT patch on the (accepted,
    // living) proposal — an author that had not seen the decide — makes
    // the object rematerialize from the whole set, and the decide's half
    // must not rewrite the row that names the purged target
    let propose_op = cell
        .ops()
        .unwrap(/* t */)
        .iter()
        .find(|op| op.kind == OpKind::Propose)
        .cloned()
        .unwrap(/* the stage wrote one */);
    let writer = Cell::create_unjudged(
        &(_dir.path().join("scrittore-bersaglio.sqlite")),
        "p",
        "tester",
    )
    .unwrap(/* t */);
    writer.ingest_op(&propose_op).unwrap(/* t */);
    writer
        .patch_note(
            &proposal,
            &NotePatch {
                body: Some("la rettifica riscritta dopo l'oblio del bersaglio".into()),
                ..Default::default()
            },
            "tester",
        )
        .unwrap(/* t */);
    let concurrent = writer
        .ops()
        .unwrap(/* t */)
        .iter()
        .find(|op| op.kind == OpKind::PatchNote)
        .cloned()
        .unwrap(/* the writer wrote one */);
    cell.ingest_op(&concurrent).unwrap(/* t */);

    assert_eq!(
        supersedes_rows(&cell, &target),
        0,
        "no row may name a purged id, whatever half replays"
    );

    let report = cell.verify().unwrap(/* t */);
    assert!(report.ok(), "{:?}", report.mismatch);
}

/// `supersede` (old and new): the purge of the NEW note dominates the whole
/// operation — the OLD note's closing was the old half, and it does not
/// stay. The v0.5–v0.6.9 derivation kept the closing replayable (the
/// censored body carried it); the per-operation rule takes it back.
#[test]
fn the_old_half_of_a_supersede_does_not_replay_over_the_purge_of_the_new() {
    let dir = test_dir();
    let cell = Cell::create_unjudged(&dir.path().join("supersede-purga.sqlite"), "p", "tester")
        .unwrap(/* t */);
    let old = note_of(1, "la nota vecchia");
    let mut new = note_of(2, "la nota nuova");
    new.supersedes = vec![old.id];
    cell.put_note(&old, "tester").unwrap(/* t */);
    cell.supersede(&old.id, &new, None, "tester").unwrap(/* t */);
    assert_eq!(cell.get(&old.id).unwrap(/* t */).status, Status::Superseded);

    cell.purge(&new.id, "diritto all'oblio", "tester").unwrap(/* t */);

    // the dominated supersede closes nothing: the old note is open again,
    // and no row names the purged new id
    assert_eq!(
        cell.get(&old.id).unwrap(/* t */).status,
        Status::Active,
        "the purge of the new note reopens the old one"
    );
    assert_eq!(supersedes_rows(&cell, &new.id), 0);

    // and the write on the surviving side changes nothing about that
    cell.patch_note(
        &old.id,
        &NotePatch {
            body: Some("la vecchia riscritta dopo l'oblio della nuova".into()),
            ..Default::default()
        },
        "tester",
    )
    .unwrap(/* t */);
    assert_eq!(cell.get(&old.id).unwrap(/* t */).status, Status::Active);
    assert_eq!(supersedes_rows(&cell, &new.id), 0);

    let report = cell.verify().unwrap(/* t */);
    assert!(report.ok(), "{:?}", report.mismatch);
}

/// `link` (the two endpoints and the note it declares): the purge of an
/// endpoint dominates the link — the edge that names the forgotten id does
/// not come back, not even when the link op itself ARRIVES after the purge
/// (the local write is already refused by the v0.6.9 guard; the arrival
/// is the hole this closes).
#[test]
fn a_link_arriving_after_the_purge_of_an_endpoint_does_not_recreate_the_edge() {
    let dir = test_dir();
    let writer = Cell::create_unjudged(&dir.path().join("scrittore.sqlite"), "p", "tester")
        .unwrap(/* t */);
    // the cited note: the edge's `note_id` — the note that declares it.
    // The endpoints stay ENTITIES (an edge between entities checks no
    // note's existence: the cited note is the purge-relevant object here)
    let cited = note_of(1, "la nota che dichiara il legame");
    writer.put_note(&cited, "tester").unwrap(/* t */);
    let edge = EdgeInput {
        src: "Alfa".into(),
        rel: "rel_x".into(),
        dst: "Beta".into(),
        note_id: Some(cited.id),
        valid_from: None,
        valid_to: None,
        confidence: Confidence::Stated,
    };
    writer.link(&edge, "tester").unwrap(/* t */);

    // the reader holds the note, purges it, and only then receives the
    // link
    let reader = Cell::create_unjudged(&dir.path().join("lettore.sqlite"), "p", "tester")
        .unwrap(/* t */);
    for op in writer.ops().unwrap(/* t */).iter().skip(1) {
        if op.kind == OpKind::PutNote {
            reader.ingest_op(op).unwrap(/* t */);
        }
    }
    reader.purge(&cited.id, "diritto all'oblio", "tester").unwrap(/* t */);
    let link_op = writer
        .ops()
        .unwrap(/* t */)
        .iter()
        .find(|op| op.kind == OpKind::Link)
        .cloned()
        .unwrap(/* the stage wrote one */);
    reader.ingest_op(&link_op).unwrap(/* t */);

    let edges: Vec<String> = reader
        .debug_column("SELECT CAST(id AS TEXT) FROM edges WHERE note_id IS NOT NULL")
        .unwrap(/* t */);
    assert!(
        edges.is_empty(),
        "no edge may cite a purged note: {edges:?}"
    );
    let pending: Vec<String> = reader
        .debug_column("SELECT object FROM pending_objects WHERE object LIKE 'edge:%'")
        .unwrap(/* t */);
    assert!(
        pending.is_empty(),
        "a dominated link does not wait: {pending:?}"
    );

    let report = reader.verify().unwrap(/* t */);
    assert!(report.ok(), "{:?}", report.mismatch);
}

/// `unlink`: an unlink whose edge cites a purged endpoint is dominated —
/// it is recorded, it does not wait (the edge it names will never
/// materialize again).
#[test]
fn an_unlink_of_an_edge_that_cited_a_purged_note_does_not_wait() {
    let dir = test_dir();
    let writer = Cell::create_unjudged(&dir.path().join("scollega-scr.sqlite"), "p", "tester")
        .unwrap(/* t */);
    let left = note_of(1, "un capo del legame che finisce");
    let right = note_of(2, "l'altro capo del legame che finisce");
    writer.put_note(&left, "tester").unwrap(/* t */);
    writer.put_note(&right, "tester").unwrap(/* t */);
    let edge = EdgeInput {
        src: format!("note:{}", left.id),
        rel: "rel_x".into(),
        dst: format!("note:{}", right.id),
        note_id: None,
        valid_from: None,
        valid_to: None,
        confidence: Confidence::Stated,
    };
    let edge_id = writer.link(&edge, "tester").unwrap(/* t */);
    writer.unlink(&edge_id, "tester").unwrap(/* t */);

    let reader = Cell::create_unjudged(&dir.path().join("scollega-leg.sqlite"), "p", "tester")
        .unwrap(/* t */);
    for op in writer.ops().unwrap(/* t */).iter().skip(1) {
        if op.kind == OpKind::PutNote {
            reader.ingest_op(op).unwrap(/* t */);
        }
    }
    // the realistic order: the reader holds the LINK (the edge exists),
    // purges the endpoint, and only then receives the unlink
    let link_op = writer
        .ops()
        .unwrap(/* t */)
        .iter()
        .find(|op| op.kind == OpKind::Link)
        .cloned()
        .unwrap(/* the stage wrote one */);
    reader.ingest_op(&link_op).unwrap(/* t */);
    assert_eq!(
        reader
            .debug_column("SELECT CAST(COUNT(*) AS TEXT) FROM edges")
            .unwrap(/* t */),
        vec!["1".to_string()],
        "the stage created the edge"
    );
    reader.purge(&right.id, "diritto all'oblio", "tester").unwrap(/* t */);
    let unlink_op = writer
        .ops()
        .unwrap(/* t */)
        .iter()
        .find(|op| op.kind == OpKind::Unlink)
        .cloned()
        .unwrap(/* the stage wrote one */);
    reader.ingest_op(&unlink_op).unwrap(/* t */);

    let pending: Vec<String> = reader
        .debug_column("SELECT object FROM pending_objects WHERE object LIKE 'edge:%'")
        .unwrap(/* t */);
    assert!(
        pending.is_empty(),
        "a dominated unlink does not wait: {pending:?}"
    );

    let report = reader.verify().unwrap(/* t */);
    assert!(report.ok(), "{:?}", report.mismatch);
}

/// `propose` with a target — v0.6.11 (K1), CORRECTED: the v0.6.10 rule
/// («the dominated propose materializes nothing: the proposal goes»)
/// encoded the wrong behavior this file was born from. The proposal's
/// text is the agent's content, and the user must be able to see it and
/// refuse it: the purge of the target leaves it in the queue, and no
/// rematerialization may lose it. The full new behavior (the queue stays
/// decidable, an accept lands a new note) is in `purge_own_content.rs`;
/// what stays HERE is the purge-dominance half this file guards: no row
/// and no edge may name the purged target, whatever half replays.
#[test]
fn a_propose_for_a_purged_target_keeps_its_queue_row_and_names_nothing_purged() {
    let dir = test_dir();
    let cell = Cell::create_unjudged(&dir.path().join("proposta-purga.sqlite"), "p", "tester")
        .unwrap(/* test-only */);
    let target = note_of(1, "la nota che il mondo correggeva");
    let mut proposal = note_of(2, "la rettifica orfana");
    proposal.status = Status::Quarantined;
    cell.put_note(&target, "tester").unwrap(/* test-only */);
    cell.set_policy(serde_json::json!({ "write": "propose" }), "tester")
        .unwrap(/* test-only */);
    cell.propose(
        &ProposalInput {
            note: proposal,
            mode: ProposalMode::Supersede(target.id),
            client: None,
            reason: None,
        },
        "mcp:tester",
        &ProposeContext::default(),
    )
    .unwrap(/* test-only */);
    assert!(
        cell.note_ids_all().unwrap(/* test-only */).contains(&proposal_id(&cell, 2)),
        "the stage wrote the proposal"
    );

    cell.purge(&target.id, "diritto all'oblio", "tester").unwrap(/* test-only */);

    let pid = proposal_id(&cell, 2);
    assert!(
        cell.note_ids_all().unwrap(/* test-only */).contains(&pid),
        "the proposal's text survives the purge of its target"
    );
    let queue: Vec<String> = cell
        .debug_column(&format!(
            "SELECT CAST(COUNT(*) AS TEXT) FROM proposals WHERE note_id = '{pid}'"
        ))
        .unwrap(/* test-only */);
    assert_eq!(
        queue.first().map(String::as_str),
        Some("1"),
        "the queue still holds the proposal for the purged target"
    );
    let rows: Vec<String> = cell
        .debug_column(&format!(
            "SELECT CAST(COUNT(*) AS TEXT) FROM supersedes WHERE new_id = '{pid}' OR old_id = '{}'",
            target.id
        ))
        .unwrap(/* test-only */);
    assert_eq!(
        rows.first().map(String::as_str),
        Some("0"),
        "no row may name the purged target"
    );

    let report = cell.verify().unwrap(/* test-only */);
    assert!(report.ok(), "{:?}", report.mismatch);
}

/// v0.7.0 (the fine fase, the third hunt: seed `5380907713099072890`,
/// reduced by hand): a proposal is accepted, a second one is queued to
/// correct it, the first is purged, and its decision is cancelled — the
/// proposal is gone, so the cancel is AUDIT ONLY (`RevertOutcome::Purged`:
/// the op is written with `purged` true, and nothing comes back). That
/// audit is the one operation a hand still writes about a purged note,
/// AFTER the purge: the live purge never saw it. Then the correction is
/// accepted (its target is gone: it closes nothing) and that decision is
/// cancelled — and a cancel's TARGET replays from the whole set (v0.6.24):
/// the purge op was applied again on that road, and its scrub censored
/// the audit there only. The replay held the audit censored, the live
/// state whole: `verify` was red on one cell alone — and the censor had
/// dropped the very flag `the_ruling` reads to tell an audit from a
/// cancel that took effect.
///
/// The rule: the scrub leaves an audit cancel as the writer wrote it, on
/// every road — it carries no content of the purged note and moves no
/// state.
#[test]
fn the_audit_of_a_cancel_written_after_the_purge_keeps_its_body_on_every_road() {
    let dir = test_dir();
    let cell = Cell::create_unjudged(&dir.path().join("audit-purga.sqlite"), "p", "tester")
        .unwrap(/* test-only */);
    cell.set_policy(serde_json::json!({ "write": "propose" }), "tester")
        .unwrap(/* test-only */);
    let accept = |id: &Ulid| {
        cell.decide(
            id,
            &DecisionInput {
                action: DecisionAction::Accept { edited: None },
                reason: Some("accettata".into()),
                review: None,
            },
            "tester",
        )
        .unwrap(/* test-only */)
    };
    cell.propose(
        &ProposalInput {
            note: note_of(2, "la proposta che la persona accetta"),
            mode: ProposalMode::New,
            client: None,
            reason: None,
        },
        "mcp:tester",
        &ProposeContext::default(),
    )
    .unwrap(/* test-only */);
    let proposal = proposal_id(&cell, 2);
    let decision = accept(&proposal);
    // queued BEFORE the purge: its cancel will name the purged note
    cell.propose(
        &ProposalInput {
            note: note_of(3, "la correzione della proposta"),
            mode: ProposalMode::Supersede(proposal),
            client: None,
            reason: None,
        },
        "mcp:tester",
        &ProposeContext::default(),
    )
    .unwrap(/* test-only */);
    cell.purge(&proposal, "diritto all'oblio", "tester")
        .unwrap(/* test-only */);

    let outcome = cell
        .revert_decision(&decision, "troppo tardi", "tester")
        .unwrap(/* test-only */);
    assert!(
        matches!(outcome, RevertOutcome::Purged { .. }),
        "the proposal is gone: the cancel is audit only"
    );
    let audit = cell
        .debug_column(
            "SELECT op_id FROM ops WHERE kind = 'revert_decision' ORDER BY seq LIMIT 1",
        )
        .unwrap(/* test-only */);
    assert_eq!(audit.len(), 1, "the stage wrote the audit");

    let second = accept(&proposal_id(&cell, 3));
    cell.revert_decision(&second, "ripensata", "tester")
        .unwrap(/* test-only */);

    let report = cell.verify().unwrap(/* test-only */);
    assert!(report.ok(), "{:?}", report.mismatch);
    // the arrival road holds the same bytes: a copy receives the whole
    // log, in order — and the cancel of the correction rematerializes the
    // purged note there, the road on which the audit used to be censored
    let copy = Cell::create_unjudged(&dir.path().join("audit-copia.sqlite"), "p", "tester")
        .unwrap(/* test-only */);
    for op in cell
        .ops()
        .unwrap(/* test-only */)
        .into_iter()
        .filter(|op| op.kind != OpKind::Init)
    {
        copy.ingest_op(&op).unwrap(/* t */);
    }
    let report = copy.verify().unwrap(/* test-only */);
    assert!(report.ok(), "the copy: {:?}", report.mismatch);
    // the audit is whole, as the writer wrote it, on the writer and on the
    // copy alike — and each replay said the same (the verifies above)
    let held = |cell: &Cell| {
        cell.debug_column(&format!(
            "SELECT o.payload_state || ' purged=' || json_extract(p.body, '$.purged')
                    || ' reason=' || json_extract(p.body, '$.reason')
               FROM ops o JOIN op_payloads p ON p.op_id = o.op_id WHERE o.op_id = '{}'",
            audit[0]
        ))
        .unwrap(/* test-only */)
    };
    // SQLite prints a JSON `true` as 1
    assert_eq!(held(&cell), ["whole purged=1 reason=troppo tardi"]);
    assert_eq!(held(&copy), ["whole purged=1 reason=troppo tardi"]);
}

// ---------------------------------------------------------------------------
// v0.7.0 (the corrective step): the purge of a CLOSER above the cut
// ---------------------------------------------------------------------------
//
// The family of the cut, as `open-defects.txt` told it: above a cut, the
// purge of a note that had closed others is not applied as the whole
// replay applies it. Two words were missing, and both are read on every
// road — the live cell, the copy file the purge itself scrubs, the
// reconstruction `verify` makes from it:
//
// - **a refusal is not a closing.** The newest closing of a note was read
//   as the newest `decide` that named it — a refusal too. The purge of the
//   accepted correction found «another closing, whose closer lives» in the
//   refusal of a second one, and the target stayed closed by a note that
//   no longer existed (the seed `4508092127571963564` of the fine fase:
//   `verify` red, the person's `setStatus` keeping a closing of nobody);
// - **a closing whose closer is purged does not stand, though its
//   decision does.** The anchor's correction (v0.6.24) asked only whether
//   the decision stood — and it does, nothing annuls it. The purge of the
//   proposal was asked until the v0.6.23 and went lost in the rewrite (the
//   seed `16922671521162889620` of the v0.6.24).
//
// Every story runs in three shapes — without a cut, with a cut and its
// copy file, with a cut and no file (a checkpoint) — and must give the
// same word in all three: the cut freezes a state, it does not change it
// (DESIGN § 4.3.1). Without the file `verify` cannot replay (`ChainOnly`):
// the state is what is compared, never only the audit.

/// How a story runs: without a cut, with a cut and its copy file (`verify`
/// replays from the file), or with a cut and no file (a checkpoint).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    NoCut,
    CutWithFile,
    Checkpoint,
}

const SHAPES: [Shape; 3] = [Shape::NoCut, Shape::CutWithFile, Shape::Checkpoint];

/// The head of the log: the seq of the last operation.
fn head_of(cell: &Cell) -> i64 {
    cell.debug_column("SELECT CAST(COALESCE(MAX(seq), 0) AS TEXT) FROM ops")
        .unwrap(/* t */)
        .first()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

/// Cut the cell where its log stands, in the shape's form: `None` without
/// a cut and for a checkpoint, the copy file otherwise.
fn cut_here(cell: &Cell, shape: Shape) -> Option<PathBuf> {
    if shape == Shape::NoCut {
        return None;
    }
    let head = head_of(cell);
    let report = cell
        .compact(
            head,
            &engramma_core::cell::CompactOptions {
                keep_snapshot: shape == Shape::CutWithFile,
            },
        )
        .unwrap(/* t */);
    assert!(
        report.compacted && report.cut_seq == head,
        "the cut falls where the log stands: {report:?}"
    );
    assert_eq!(
        report.snapshot.is_some(),
        shape == Shape::CutWithFile,
        "the file only in the shape that asks it"
    );
    report.snapshot
}

/// A second correction of the same target, proposed by the agent.
fn a_second_correction(cell: &Cell, target: &Ulid, id: u16) -> Ulid {
    let mut second = note_of(id, "la seconda correzione dello stesso bersaglio");
    second.status = Status::Quarantined;
    let pid = second.id;
    cell.propose(
        &ProposalInput {
            note: second,
            mode: ProposalMode::Supersede(*target),
            client: None,
            reason: None,
        },
        "mcp:tester",
        &ProposeContext::default(),
    )
    .unwrap(/* t */);
    pid
}

fn refused(cell: &Cell, id: &Ulid) {
    cell.decide(
        id,
        &DecisionInput {
            action: DecisionAction::Reject,
            reason: Some("no".into()),
            review: None,
        },
        "tester",
    )
    .unwrap(/* t */);
}

/// The target's row on the LIVE cell: its status and its closing.
fn live_row(cell: &Cell, id: &Ulid) -> (Status, Option<Validity>) {
    let note = cell.get(id).unwrap(/* t */);
    (note.status, note.valid_to)
}

/// The target's row in the COPY FILE, read-only — the file the purge
/// itself scrubs: the state at the cut, with the purge applied to it.
fn row_in_the_file(file: &Path, id: &Ulid) -> Option<(Status, Option<Validity>)> {
    let raw = rusqlite::Connection::open(file).unwrap(/* t */);
    raw.pragma_update(None, "query_only", "ON")
        .unwrap(/* t */);
    raw.query_row(
        "SELECT status, valid_to FROM notes WHERE id = ?1",
        [id.to_string()],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?)),
    )
    .optional()
    .unwrap(/* t */)
    .map(|(status, closing)| {
        (
            Status::parse(&status).unwrap(/* t */),
            closing.map(|c| Validity::parse(&c).unwrap(/* t */)),
        )
    })
}

/// The story of the seed `4508092127571963564` (the fine fase of the
/// v0.7.0), by hand: the correction is accepted — the target closes —,
/// the cut falls on the closing, and above it a SECOND correction of the
/// same target is refused; then the first one is purged. The refusal named
/// the target too, and the purge read it as the newest closing, one whose
/// closer lived: the target stayed `superseded` with the closing of a note
/// that no longer existed, and the `setStatus` that followed kept that
/// closing — `verify` red, the reconstruction saying a note without one.
///
/// The rule: a refusal closes nothing. The closing was the purged note's
/// work (K1) and goes with it: the target is back as the accept found it,
/// and the status the person gives it now finds no closing to keep.
#[test]
fn a_refusal_is_not_a_closing_the_purged_closer_reopens_its_target_above_the_cut() {
    for shape in SHAPES {
        let (_dir, cell, first, target) = decided_stage("rifiuto-non-chiude.sqlite");
        let file = cut_here(&cell, shape);
        refused(&cell, &a_second_correction(&cell, &target, 3));
        // the refusal touched nothing of the target: the first correction's
        // closing stands, its closer lives
        let (status, closing) = live_row(&cell, &target);
        assert_eq!(status, Status::Superseded, "{shape:?}: the stage");
        assert!(closing.is_some(), "{shape:?}: the closing stands");
        cell.purge(&first, "diritto all'oblio", "tester")
            .unwrap(/* t */);
        assert_eq!(
            live_row(&cell, &target),
            (Status::Active, None),
            "{shape:?}: the closing was the purged note's work"
        );
        assert_eq!(supersedes_rows(&cell, &first), 0, "{shape:?}");
        if let Some(file) = &file {
            assert_eq!(
                row_in_the_file(file, &target),
                Some((Status::Active, None)),
                "{shape:?}: the copy file says the same word"
            );
        }
        cell.set_status(&target, Status::Quarantined, "tester")
            .unwrap(/* t */);
        assert_eq!(
            live_row(&cell, &target),
            (Status::Quarantined, None),
            "{shape:?}: the status finds no closing to keep"
        );
        let report = cell.verify().unwrap(/* t */);
        assert!(report.ok(), "{shape:?}: {:?}", report.mismatch);
    }
}

/// The story of the seed `16922671521162889620` (the v0.6.24), by hand:
/// the cut falls on the closing, and above it the person puts the target
/// in quarantine — the closing stays, its closer lives —; then the
/// correction is purged. The live row kept the closing of a note that no
/// longer existed: the anchor's correction asked only whether the decision
/// stood.
///
/// The rule: a closing stands while its CLOSER lives. The decision stands
/// — nothing annuls it — and it does not matter: the purge of the
/// proposal took the closing with it, as the whole replay does where the
/// dominated half never applies. The target keeps the word the person
/// gave it and loses the closing; a write that comes after, whose
/// photograph is taken on the reopened note, does not bring it back.
#[test]
fn a_closing_whose_closer_is_purged_does_not_stand_above_the_cut() {
    for shape in SHAPES {
        let (_dir, cell, first, target) = decided_stage("chiusura-purgata.sqlite");
        let file = cut_here(&cell, shape);
        cell.set_status(&target, Status::Quarantined, "tester")
            .unwrap(/* t */);
        let (status, closing) = live_row(&cell, &target);
        assert_eq!(status, Status::Quarantined, "{shape:?}: the stage");
        assert!(
            closing.is_some(),
            "{shape:?}: the closing stays while its closer lives"
        );
        cell.purge(&first, "diritto all'oblio", "tester")
            .unwrap(/* t */);
        assert_eq!(
            live_row(&cell, &target),
            (Status::Quarantined, None),
            "{shape:?}: the closing was the purged note's work"
        );
        if let Some(file) = &file {
            // the file holds the state AT THE CUT — the target as the
            // accept found it, reopened by the purge's own scrub
            assert_eq!(
                row_in_the_file(file, &target),
                Some((Status::Active, None)),
                "{shape:?}: the copy file"
            );
        }
        // a write above the purge photographs the note it finds: reopened
        cell.patch_note(
            &target,
            &NotePatch {
                body: Some("la nota riscritta dopo la purga".into()),
                ..Default::default()
            },
            "tester",
        )
        .unwrap(/* t */);
        assert_eq!(
            live_row(&cell, &target),
            (Status::Quarantined, None),
            "{shape:?}: the closing does not come back with a write"
        );
        let report = cell.verify().unwrap(/* t */);
        assert!(report.ok(), "{shape:?}: {:?}", report.mismatch);
    }
}

/// The refusal BELOW the cut, whose body the cut took away: nothing in
/// the log says «refusal» anymore. What tells is the photograph — the
/// accept's half photographs the target it closes, the refusal's half
/// never touches it. A decide that says nothing and photographed nothing
/// closed nothing: the purge of the first correction, above the cut,
/// reopens the target. Here `verify` used to stay GREEN — the live cell
/// and the copy file agreed on the wrong word — and only the state tells.
#[test]
fn a_refusal_below_the_cut_whose_body_is_gone_is_not_a_closing() {
    for shape in SHAPES {
        let (_dir, cell, first, target) = decided_stage("rifiuto-sotto-il-taglio.sqlite");
        refused(&cell, &a_second_correction(&cell, &target, 3));
        let file = cut_here(&cell, shape); // the cut falls on the refusal
        cell.purge(&first, "diritto all'oblio", "tester")
            .unwrap(/* t */);
        assert_eq!(
            live_row(&cell, &target),
            (Status::Active, None),
            "{shape:?}: the closing was the purged note's work"
        );
        if let Some(file) = &file {
            assert_eq!(
                row_in_the_file(file, &target),
                Some((Status::Active, None)),
                "{shape:?}: the copy file says the same word"
            );
        }
        let report = cell.verify().unwrap(/* t */);
        assert!(report.ok(), "{shape:?}: {:?}", report.mismatch);
    }
}

/// DECLARED, open after the corrective step of the v0.7.0 — IGNORED, run
/// by hand: it FALLS while the shape stays open. The same rule where no
/// `superseded` row is left to reopen: the person had ALREADY moved the
/// status of the closed note — before the cut — and the status keeps the
/// closing while its closer lives. Then the closer is purged above the
/// cut. The no-cut replay never applies the closing, so the person's
/// status lands on an open note: no closing. Under the cut the closing
/// stays on the note — a date nothing closes anymore — and `verify`
/// stays GREEN: the live cell and the copy file agree on the wrong word
/// (the scrub of the file reopens a `superseded` row alone). Only the
/// twin without the cut tells; no property does. Found by reading, not
/// by a hunt: none of the fourteen declared seeds walks it.
#[test]
#[ignore = "il residuo dichiarato della famiglia del taglio: uno stato mosso PRIMA del taglio tiene la chiusura di un chiudente purgato sopra il taglio"]
fn a_status_moved_before_the_cut_loses_the_closing_of_a_closer_purged_above_it() {
    for shape in SHAPES {
        let (dir, cell, first, target) = decided_stage("stato-prima-del-taglio.sqlite");
        cell.set_status(&target, Status::Quarantined, "tester")
            .unwrap(/* t */);
        let (status, closing) = live_row(&cell, &target);
        assert_eq!(status, Status::Quarantined, "{shape:?}: the stage");
        assert!(
            closing.is_some(),
            "{shape:?}: the closing stays while its closer lives"
        );
        let file = cut_here(&cell, shape);
        // a write above the cut, BEFORE the purge: its photograph is the
        // note's anchor, and it freezes the closing too
        cell.patch_note(
            &target,
            &NotePatch {
                body: Some("la nota riscritta sopra il taglio".into()),
                ..Default::default()
            },
            "tester",
        )
        .unwrap(/* t */);
        cell.purge(&first, "diritto all'oblio", "tester")
            .unwrap(/* t */);
        assert_eq!(
            live_row(&cell, &target),
            (Status::Quarantined, None),
            "{shape:?}: the person's word stays, the closing goes"
        );
        if let Some(file) = &file {
            // the file keeps the state at the cut as its scrub leaves it:
            // the row was not `superseded`, and the scrub reopened nothing
            // — the TAIL corrects it, where the purge is
            assert!(
                row_in_the_file(file, &target).is_some_and(|(_, c)| c.is_some()),
                "{shape:?}: the copy file still holds the closing"
            );
        }
        let report = cell.verify().unwrap(/* t */);
        assert!(report.ok(), "{shape:?}: {:?}", report.mismatch);
        drop(dir);
    }
}

/// DECLARED, open after the corrective step of the v0.7.0 — IGNORED, run
/// by hand: it FALLS while the shape stays open. Two closings in a chain
/// — the note superseded twice, by two notes — and the NEWER closer
/// purged above the cut: the older closing stands, and the note is
/// closed by it, with ITS date. The anchor's correction stops at the
/// first closing that stands («closed, rightly») and leaves the date the
/// purged one had written; the scrub of the copy file reopened the row
/// to the older one — `verify` red on the date. Found by reading: a
/// `supersede` closes whatever state the old note is in, and no
/// generator of the properties closes a note twice.
#[test]
#[ignore = "il residuo dichiarato della famiglia del taglio: la chiusura più vecchia sta, quella più nuova è purgata sopra il taglio, e la data resta quella della purgata"]
fn the_older_closing_stands_when_the_newer_closer_is_purged_above_the_cut() {
    for shape in SHAPES {
        let (dir, cell, target) = a_note_closed_twice("catena-di-chiusure.sqlite");
        let file = cut_here(&cell, shape);
        cell.patch_note(
            &target,
            &NotePatch {
                body: Some("la nota riscritta sopra il taglio".into()),
                ..Default::default()
            },
            "tester",
        )
        .unwrap(/* t */);
        cell.purge(&proposal_id(&cell, 4), "diritto all'oblio", "tester")
            .unwrap(/* t */);
        if let Some(file) = &file {
            // the scrub of the copy file reopened the row to the state
            // the second closing photographed: closed by the first
            assert_eq!(
                row_in_the_file(file, &target),
                Some((
                    Status::Superseded,
                    Some(Validity::parse("2027-01-01").unwrap(/* t */))
                )),
                "{shape:?}: the copy file says the older closing"
            );
        }
        assert_eq!(
            live_row(&cell, &target),
            (
                Status::Superseded,
                Some(Validity::parse("2027-01-01").unwrap(/* t */))
            ),
            "{shape:?}: closed by the first, with its date"
        );
        let report = cell.verify().unwrap(/* t */);
        assert!(report.ok(), "{shape:?}: {:?}", report.mismatch);
        drop(dir);
    }
}

/// DECLARED — the cut's own limit, said by hand: IGNORED, run by hand,
/// it FALLS while the limit stands. `the_ruling` reads the LOG, and «one
/// [cancel] whose payload the cut took away cannot be read — the frozen
/// prefix is the declared limit of the cut» (v0.6.24). Here that limit
/// meets this family: a correction accepted, the accept CANCELLED, the
/// note closed again by a `supersede`; the cut; above it a write on the
/// note, the refusal of the cancelled proposal (back in the queue), and
/// the purge of the supersede's new note. The cancel sits below the cut:
/// nothing says the accept was annulled, the accept reads as a closing
/// that STANDS, and the anchor keeps the second closing's date — while
/// the scrub of the copy file reopened the note. `verify` red.
#[test]
#[ignore = "il limite dichiarato del taglio: un annullamento il cui payload il taglio ha preso non si legge, e la chiusura annullata sta per l'ancora"]
fn a_cancel_the_cut_silenced_leaves_the_annulled_closing_stand() {
    let (dir, cell, target) = a_note_closed_after_a_cancel("annullo-sotto-il-taglio.sqlite");
    cell.patch_note(
        &target,
        &NotePatch {
            body: Some("la nota riscritta sopra il taglio".into()),
            ..Default::default()
        },
        "tester",
    )
    .unwrap(/* t */);
    cell.decide(
        &proposal_id(&cell, 2),
        &DecisionInput {
            action: DecisionAction::Reject,
            reason: Some("no".into()),
            review: None,
        },
        "tester",
    )
    .unwrap(/* t */);
    cell.purge(&proposal_id(&cell, 3), "diritto all'oblio", "tester")
        .unwrap(/* t */);
    let report = cell.verify().unwrap(/* t */);
    assert!(
        report.ok(),
        "the scrubbed file reopened the note, the anchor kept the closing: {:?}",
        report.mismatch
    );
    drop(dir);
}

/// A refusal must not hide the closing from the LIVE row either — where
/// the anchor's correction cannot take it back. The stage of the declared
/// limit (a correction accepted, the accept cancelled below the cut, the
/// note superseded again; the cut, with its copy file): above the cut the
/// cancelled proposal — back in the queue — is refused, and the
/// supersede's new note is purged, with no other write on the note. The
/// refusal is the newest `decide` naming the note, and its closer lives:
/// read as «the newest closing, whose closer lives», it left the live row
/// closed — and the anchor's correction cannot reopen it, since the
/// cancelled accept reads as a closing that stands (the cut's limit) —
/// while the scrub of the copy file, whose log holds no refusal above the
/// cut, reopened it. A refusal closes nothing: the live row goes back to
/// the state the supersede photographed — `active`: the accept was
/// cancelled. (The story of the sixth seed does not need this word: with
/// no cancelled accept below the cut, the anchor's correction reopens
/// the note on its own.)
#[test]
fn a_refusal_does_not_hide_the_closing_from_the_live_row() {
    let (dir, cell, target) = a_note_closed_after_a_cancel("rifiuto-non-nasconde.sqlite");
    cell.decide(
        &proposal_id(&cell, 2),
        &DecisionInput {
            action: DecisionAction::Reject,
            reason: Some("no".into()),
            review: None,
        },
        "tester",
    )
    .unwrap(/* t */);
    cell.purge(&proposal_id(&cell, 3), "diritto all'oblio", "tester")
        .unwrap(/* t */);
    assert_eq!(
        live_row(&cell, &target),
        (Status::Active, None),
        "the refusal hid nothing: the supersede's closing went with its note"
    );
    let report = cell.verify().unwrap(/* t */);
    assert!(report.ok(), "{:?}", report.mismatch);
    drop(dir);
}

/// The stage of the declared limit: the target corrected and accepted
/// (note `2`), the accept cancelled — the target is `active` again —,
/// then superseded by note `3`; the cut, with its copy file, falls on
/// the supersede.
fn a_note_closed_after_a_cancel(name: &str) -> (tempfile::TempDir, Cell, Ulid) {
    let dir = test_dir();
    let cell = Cell::create_unjudged(&dir.path().join(name), "p", "tester").unwrap(/* t */);
    let target = note_of(1, "la nota corretta, poi chiusa di nuovo");
    let mut correction = note_of(2, "la correzione accettata e annullata");
    correction.status = Status::Quarantined;
    cell.put_note(&target, "tester").unwrap(/* t */);
    cell.set_policy(serde_json::json!({ "write": "propose" }), "tester")
        .unwrap(/* t */);
    cell.propose(
        &ProposalInput {
            note: correction,
            mode: ProposalMode::Supersede(target.id),
            client: None,
            reason: None,
        },
        "mcp:tester",
        &ProposeContext::default(),
    )
    .unwrap(/* t */);
    let accept = cell
        .decide(
            &proposal_id(&cell, 2),
            &DecisionInput {
                action: DecisionAction::Accept { edited: None },
                reason: None,
                review: None,
            },
            "tester",
        )
        .unwrap(/* t */);
    cell.revert_decision(&accept, "ripensata", "tester")
        .unwrap(/* t */);
    assert_eq!(
        live_row(&cell, &target.id),
        (Status::Active, None),
        "the stage: the cancel reopened the target"
    );
    let mut again = note_of(3, "la seconda chiusura");
    again.supersedes = vec![target.id];
    cell.supersede(&target.id, &again, None, "tester")
        .unwrap(/* t */);
    let file = cut_here(&cell, Shape::CutWithFile);
    assert!(file.is_some(), "the stage: the cut, with its file");
    (dir, cell, target.id)
}

/// A note closed TWICE: superseded by note `3` until 2027-01-01, then by
/// note `4` until 2028-01-01 (a `supersede` closes whatever state the old
/// note is in). Answers the cell and the target's id.
fn a_note_closed_twice(name: &str) -> (tempfile::TempDir, Cell, Ulid) {
    let dir = test_dir();
    let cell = Cell::create_unjudged(&dir.path().join(name), "p", "tester").unwrap(/* t */);
    let target = note_of(1, "la nota chiusa due volte");
    cell.put_note(&target, "tester").unwrap(/* t */);
    let (mut first, mut second) = (
        note_of(3, "la prima che la chiude"),
        note_of(4, "la seconda che la chiude"),
    );
    first.supersedes = vec![target.id];
    second.supersedes = vec![target.id];
    cell.supersede(
        &target.id,
        &first,
        Some(Validity::parse("2027-01-01").unwrap(/* t */)),
        "tester",
    )
    .unwrap(/* t */);
    cell.supersede(
        &target.id,
        &second,
        Some(Validity::parse("2028-01-01").unwrap(/* t */)),
        "tester",
    )
    .unwrap(/* t */);
    assert_eq!(
        live_row(&cell, &target.id),
        (
            Status::Superseded,
            Some(Validity::parse("2028-01-01").unwrap(/* t */))
        ),
        "the stage: closed by the second, with its date"
    );
    (dir, cell, target.id)
}

/// The proposal's id as the note_of(n) helper mints it (the row is gone
/// after the purge, so it cannot be read from the cell).
fn proposal_id(_cell: &Cell, n: u16) -> Ulid {
    Ulid::from_string(&format!("01{:024}", n)).unwrap(/* test-only */)
}
