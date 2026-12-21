// SPDX-License-Identifier: Apache-2.0

//! v0.5 (P1): proposals, decisions and rollback in the engine. A proposal is
//! a note born in quarantine with metadata (who proposed it, how, why); a
//! decision applies in the same operation that records it; a revert brings
//! the proposal back to the queue without ever rewriting history — and never
//! over a later human correction.

use engramma_core::cell::proposals::{
    DecisionAction, DecisionInput, DecisionState, DecisionsFilter, ProposalInput, ProposalMode,
    ProposalState, ProposalStatus, ProposalsFilter, RevertFilter, RevertOutcome,
};
use engramma_core::format::{At, Lang, Note, NoteType};
use engramma_core::search::Query;
use engramma_core::{Cell, CellError, Confidence, NotePatch, Status};
use time::OffsetDateTime;
use ulid::Ulid;

fn t() -> At {
    At(OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap(/* t */))
}

fn note(body: &str) -> Note {
    Note {
        id: engramma_core::id::new_ulid().unwrap(/* t */),
        note_type: NoteType::Fact,
        title: None,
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
        created_at: t(),
        updated_at: t(),
        extensions: vec![],
    }
}

fn cell() -> (tempfile::TempDir, Cell) {
    let dir = test_dir();
    let cell = Cell::create_unjudged(&dir.path().join("c.sqlite"), "t", "t").unwrap(/* t */);
    // v0.5 (P2): the default policy is closed (write: off); these tests
    // exercise the queue, so they open it
    cell.set_policy(serde_json::json!({ "write": "propose" }), "t")
        .unwrap(/* t */);
    (dir, cell)
}

fn propose(cell: &Cell, body: &str) -> engramma_core::cell::proposals::ProposalOutcome {
    cell.propose(
        &ProposalInput {
            note: note(body),
            mode: ProposalMode::New,
            client: Some("claude-desktop 1.2".into()),
            reason: Some("l'utente l'ha detto".into()),
        },
        "mcp:claude-desktop",
        &engramma_core::cell::proposals::ProposeContext::default(),
    )
    .unwrap(/* t */)
}

fn ids(cell: &Cell, text: &str) -> Vec<String> {
    cell.search(&Query::text(text).k(10))
        .unwrap(/* t */)
        .into_iter()
        .map(|h| h.note.id.to_string())
        .collect()
}

// ---------------------------------------------------------------------------
// the queue
// ---------------------------------------------------------------------------

/// v0.6.12 (L3): our own name, so a killed run's leftovers can be swept
/// (see tests/common/mod.rs).
fn test_dir() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("engramma-test-")
        .tempdir()
        .expect(/* test-only */ "a fresh folder")
}

#[test]
fn a_proposal_is_born_in_quarantine_and_search_never_sees_it() {
    let (_d, cell) = cell();
    let out = propose(&cell, "Fabio lavora a Milano.");
    assert!(matches!(out.status, ProposalStatus::Pending));
    let id = out.id.unwrap(/* t */);

    // the note exists, in quarantine, with its provenance
    let n = cell.get(&id).unwrap(/* t */);
    assert_eq!(n.status, Status::Quarantined);
    assert_eq!(n.source, "mcp:claude-desktop");

    // the queue, not the external quarantine: the proposals table says so
    let queue = cell.proposals(&ProposalsFilter::default()).unwrap(/* t */);
    assert_eq!(queue.len(), 1);
    assert_eq!(queue[0].id, id);
    assert_eq!(queue[0].proposer, "mcp:claude-desktop");
    assert_eq!(queue[0].client.as_deref(), Some("claude-desktop 1.2"));
    assert_eq!(queue[0].reason.as_deref(), Some("l'utente l'ha detto"));
    assert_eq!(queue[0].state, ProposalState::Pending);
    assert_eq!(queue[0].note.body, "Fabio lavora a Milano.");

    // search must not see it, not even as a graph seed
    assert!(ids(&cell, "Milano").is_empty());
    assert!(ids(&cell, "lavora").is_empty());
    let seeded = cell.search(&Query::text("Milano").k(10).graph_hops(1)).unwrap(/* t */);
    assert!(seeded.is_empty());

    // and the op is in the log
    assert!(
        cell
        .ops()
        .unwrap(/* t */)
        .iter()
        .any(|o| o.kind.as_str() == "propose")
    );
}

#[test]
fn the_queue_is_distinct_from_the_external_quarantine() {
    let (_d, cell) = cell();
    let mut ext = note("contenuto di terze parti");
    ext.confidence = Confidence::External;
    ext.status = Status::Quarantined;
    cell.put_note(&ext, "import").unwrap(/* t */);
    propose(&cell, "Fabio vive a Roma.");
    // one quarantined-by-external note, one proposal: only the latter queues
    let queue = cell.proposals(&ProposalsFilter::default()).unwrap(/* t */);
    assert_eq!(queue.len(), 1);
    assert_eq!(queue[0].note.body, "Fabio vive a Roma.");
}

// ---------------------------------------------------------------------------
// duplicates
// ---------------------------------------------------------------------------

#[test]
fn a_normalized_duplicate_is_refused_without_writing_an_op() {
    let (_d, cell) = cell();
    let a = note("Fabio lavora a Milano.");
    cell.put_note(&a, "cli").unwrap(/* t */);
    let before = cell.ops().unwrap(/* t */).len();

    let out = cell.propose(
        &ProposalInput {
            note: note("FABIO   lavora a Milano!"),
            mode: ProposalMode::New,
            client: None,
            reason: None,
        },
        "mcp:claude",

        &engramma_core::cell::proposals::ProposeContext::default(),
    )
    .unwrap(/* t */);
    assert!(matches!(out.status, ProposalStatus::Duplicate));
    assert_eq!(out.existing, Some(a.id));
    assert_eq!(cell.ops().unwrap(/* t */).len(), before);
    assert!(cell.proposals(&ProposalsFilter::default()).unwrap(/* t */).is_empty());
}

#[test]
fn a_duplicate_of_a_queued_proposal_is_refused_too() {
    let (_d, cell) = cell();
    let first = propose(&cell, "Fabio parla inglese e francese.");
    let id = first.id.unwrap(/* t */);
    let out = propose(&cell, "fabio parla inglese e francese");
    assert!(matches!(out.status, ProposalStatus::Duplicate));
    assert_eq!(out.existing, Some(id));
}

#[test]
fn different_text_is_not_a_duplicate() {
    let (_d, cell) = cell();
    cell.put_note(&note("Fabio lavora a Milano."), "cli").unwrap(/* t */);
    let out = propose(&cell, "Fabio lavora a Torino.");
    assert!(matches!(out.status, ProposalStatus::Pending));
}

#[test]
fn supersede_adding_wikilinks_is_pending_and_creates_the_entity_when_accepted() {
    let (_d, cell) = cell();
    let x = note("Engramma is API-first.");
    cell.put_note(&x, "cli").unwrap(/* t */);
    assert!(
        cell.entities("Engramma").unwrap(/* t */).is_empty(),
        "before the correction, Engramma is plain text and not an entity"
    );

    let out = cell
        .propose(
            &ProposalInput {
                note: note("[[Engramma]] is API-first."),
                mode: ProposalMode::Supersede(x.id),
                client: Some("opencode".into()),
                reason: Some("add wikilink".into()),
            },
            "mcp:opencode",
            &engramma_core::cell::proposals::ProposeContext::default(),
        )
        .unwrap(/* t */);
    assert_eq!(out.status, ProposalStatus::Pending);
    let new_id = out.id.expect(/* t */ "queued proposal id");

    // A second identical correction while the first sits in the queue is still
    // refused as a duplicate of the queued proposal (which is not X).
    let twice = cell
        .propose(
            &ProposalInput {
                note: note("[[Engramma]] is API-first."),
                mode: ProposalMode::Supersede(x.id),
                client: None,
                reason: None,
            },
            "mcp:opencode",
            &engramma_core::cell::proposals::ProposeContext::default(),
        )
        .unwrap(/* t */);
    assert_eq!(twice.status, ProposalStatus::Duplicate);
    assert_eq!(twice.existing, Some(new_id));

    // Accepting closes X with valid_to and creates the Engramma entity.
    accept(&cell, &new_id, "user@cli");
    let closed = cell.get(&x.id).unwrap(/* t */);
    assert_eq!(closed.status, Status::Superseded);
    assert!(
        closed.valid_to.is_some(),
        "X must carry valid_to once superseded"
    );
    let active = cell.get(&new_id).unwrap(/* t */);
    assert_eq!(active.status, Status::Active);
    assert_eq!(active.body, "[[Engramma]] is API-first.");
    let entities = cell.entities("Engramma").unwrap(/* t */);
    assert!(
        entities.iter().any(|e| e.name == "Engramma"),
        "expected entity Engramma, got {entities:?}"
    );
    let tl = cell.timeline("Engramma", false).unwrap(/* t */);
    assert!(tl.iter().any(|h| h.note.id == new_id));
}

#[test]
fn supersede_with_identical_trimmed_text_is_still_a_duplicate_of_target() {
    let (_d, cell) = cell();
    let mut x = note("Claudio works on Orion.");
    x.title = Some("Orion".into());
    cell.put_note(&x, "cli").unwrap(/* t */);

    // Exact match: duplicate of X.
    let mut exact = note("Claudio works on Orion.");
    exact.title = Some("Orion".into());
    let out = cell
        .propose(
            &ProposalInput {
                note: exact,
                mode: ProposalMode::Supersede(x.id),
                client: None,
                reason: None,
            },
            "mcp:opencode",
            &engramma_core::cell::proposals::ProposeContext::default(),
        )
        .unwrap(/* t */);
    assert_eq!(out.status, ProposalStatus::Duplicate);
    assert_eq!(out.existing, Some(x.id));

    // Differing only by leading/trailing whitespace on title and body: still duplicate of X.
    let mut padded = note("  Claudio works on Orion. \n");
    padded.title = Some("  Orion  ".into());
    let out = cell
        .propose(
            &ProposalInput {
                note: padded,
                mode: ProposalMode::Supersede(x.id),
                client: None,
                reason: None,
            },
            "mcp:opencode",
            &engramma_core::cell::proposals::ProposeContext::default(),
        )
        .unwrap(/* t */);
    assert_eq!(out.status, ProposalStatus::Duplicate);
    assert_eq!(out.existing, Some(x.id));
}

#[test]
fn supersede_still_refuses_normalized_duplicate_of_another_active_note() {
    let (_d, cell) = cell();
    let x = note("Claudio lives in Milan.");
    let y = note("Gaia leads Orion.");
    cell.put_note(&x, "cli").unwrap(/* t */);
    cell.put_note(&y, "cli").unwrap(/* t */);

    // Superseding X with text that normalizes to ANOTHER active note Y must still
    // be refused with existing = Y.
    let out = cell
        .propose(
            &ProposalInput {
                note: note("[[Gaia]]   leads [[Orion]]!"),
                mode: ProposalMode::Supersede(x.id),
                client: None,
                reason: None,
            },
            "mcp:opencode",
            &engramma_core::cell::proposals::ProposeContext::default(),
        )
        .unwrap(/* t */);
    assert_eq!(out.status, ProposalStatus::Duplicate);
    assert_eq!(out.existing, Some(y.id));

    // Even when X and Y share the same normalized text, superseding X with a
    // wikilinked form must still be caught against Y.
    let z = note("Gaia leads Orion!");
    cell.put_note(&z, "cli").unwrap(/* t */);
    let out_against_twin = cell
        .propose(
            &ProposalInput {
                note: note("[[Gaia]] leads [[Orion]]."),
                mode: ProposalMode::Supersede(z.id),
                client: None,
                reason: None,
            },
            "mcp:opencode",
            &engramma_core::cell::proposals::ProposeContext::default(),
        )
        .unwrap(/* t */);
    assert_eq!(out_against_twin.status, ProposalStatus::Duplicate);
    assert_eq!(out_against_twin.existing, Some(y.id));
}

#[test]
fn new_proposal_with_only_wikilinks_added_remains_a_duplicate() {
    let (_d, cell) = cell();
    let x = note("Engramma is API-first.");
    cell.put_note(&x, "cli").unwrap(/* t */);

    let out = propose(&cell, "[[Engramma]] is API-first.");
    assert_eq!(out.status, ProposalStatus::Duplicate);
    assert_eq!(out.existing, Some(x.id));
}

#[test]
fn supersede_changing_only_case_or_internal_spacing_is_pending() {
    let (_d1, cell1) = cell();
    let x = note("claudio works on  orion.");
    cell1.put_note(&x, "cli").unwrap(/* t */);

    // Case-only fix.
    let case_fix = cell1
        .propose(
            &ProposalInput {
                note: note("Claudio works on  orion."),
                mode: ProposalMode::Supersede(x.id),
                client: None,
                reason: Some("fix capitalisation".into()),
            },
            "mcp:opencode",
            &engramma_core::cell::proposals::ProposeContext::default(),
        )
        .unwrap(/* t */);
    assert_eq!(case_fix.status, ProposalStatus::Pending);

    // Internal-whitespace-only fix (on a separate cell so the queued case_fix
    // does not collide in the queue).
    let (_d2, cell2) = cell();
    let x2 = note("Claudio works on  Orion.");
    cell2.put_note(&x2, "cli").unwrap(/* t */);
    let space_fix = cell2
        .propose(
            &ProposalInput {
                note: note("Claudio works on Orion."),
                mode: ProposalMode::Supersede(x2.id),
                client: None,
                reason: Some("remove double space".into()),
            },
            "mcp:opencode",
            &engramma_core::cell::proposals::ProposeContext::default(),
        )
        .unwrap(/* t */);
    assert_eq!(space_fix.status, ProposalStatus::Pending);
}

// ---------------------------------------------------------------------------
// decisions
// ---------------------------------------------------------------------------

fn accept(cell: &Cell, id: &Ulid, actor: &str) {
    let input = DecisionInput {
        action: DecisionAction::Accept { edited: None },
        reason: Some("corretto".into()),
        review: None,
    };
    // v0.7.0: a reviewer's decision is the ENGINE's hand — a surface that
    // declares `reviewer:<x>` is refused (`reserved_actors_are_refused_at_
    // every_surface`); the tests reach it through the engine's road
    if engramma_core::grants::is_reserved_actor(actor) {
        cell.decide_as_the_engine_for_test(id, &input, actor)
    } else {
        cell.decide(id, &input, actor)
    }
    .unwrap(/* t */);
}

#[test]
fn accept_activates_the_note_in_the_same_operation() {
    let (_d, cell) = cell();
    let out = propose(&cell, "Fabio lavora a Milano.");
    let id = out.id.unwrap(/* t */);
    accept(&cell, &id, "user@cli");

    assert_eq!(cell.get(&id).unwrap(/* t */).status, Status::Active);
    assert_eq!(ids(&cell, "Milano"), vec![id.to_string()]);
    let queue = cell
        .proposals(&ProposalsFilter {
            state: Some(ProposalState::Accepted),
            ..Default::default()
        })
        .unwrap(/* t */);
    assert_eq!(queue.len(), 1);
    assert_eq!(queue[0].decided_by.as_deref(), Some("user@cli"));

    let ds = cell.decisions(&DecisionsFilter::default()).unwrap(/* t */);
    assert_eq!(ds.len(), 1);
    assert_eq!(ds[0].proposal, id);
    assert_eq!(ds[0].actor, "user@cli");
    assert_eq!(ds[0].decision, "accept");
    assert_eq!(ds[0].reason.as_deref(), Some("corretto"));
    assert_eq!(ds[0].state(), DecisionState::Active);
}

#[test]
fn accept_with_edit_activates_the_edited_text() {
    let (_d, cell) = cell();
    let out = propose(&cell, "Fabio lavora a Milano.");
    let id = out.id.unwrap(/* t */);
    let mut edited = cell.get(&id).unwrap(/* t */);
    edited.body = "Fabio lavora a Milano, in Porta Romana.".into();
    cell.decide(
        &id,
        &DecisionInput {
            action: DecisionAction::Accept {
                edited: Some(edited),
            },
            reason: Some("precisato dall'utente".into()),
            review: None,
        },
        "user@cli",
    )
    .unwrap(/* t */);
    let n = cell.get(&id).unwrap(/* t */);
    assert_eq!(n.status, Status::Active);
    assert_eq!(n.body, "Fabio lavora a Milano, in Porta Romana.");
    assert!(
        cell.note_version(&id).unwrap(/* t */) >= 2,
        "the edit is a new version"
    );
}

#[test]
fn accept_of_a_supersede_closes_the_target() {
    let (_d, cell) = cell();
    let old = note("Fabio lavora a Milano.");
    cell.put_note(&old, "cli").unwrap(/* t */);
    let mut new = note("Fabio lavora a Torino.");
    let out = cell
        .propose(
            &ProposalInput {
                note: new.clone(),
                mode: ProposalMode::Supersede(old.id),
                client: None,
                reason: Some("l'utente ha corretto".into()),
            },
            "mcp:claude",
            &engramma_core::cell::proposals::ProposeContext::default(),
        )
        .unwrap(/* t */);
    let id = out.id.unwrap(/* t */);
    new.id = id;
    accept(&cell, &id, "user@cli");

    let closed = cell.get(&old.id).unwrap(/* t */);
    assert_eq!(closed.status, Status::Superseded);
    assert!(closed.valid_to.is_some(), "the closing carries a valid_to");
    assert_eq!(cell.get(&id).unwrap(/* t */).status, Status::Active);
    let sup = cell
        .debug_column(&format!(
            "SELECT new_id FROM supersedes WHERE old_id = '{}'",
            old.id
        ))
        .unwrap(/* t */);
    assert!(sup.contains(&id.to_string()));
}

#[test]
fn reject_tombstones_but_the_text_stays_for_the_revert() {
    let (_d, cell) = cell();
    let out = propose(&cell, "Fabio venderebbe la casa.");
    let id = out.id.unwrap(/* t */);
    cell.decide(
        &id,
        &DecisionInput {
            action: DecisionAction::Reject,
            reason: Some("falso".into()),
            review: None,
        },
        "user@cli",
    )
    .unwrap(/* t */);
    let n = cell.get(&id).unwrap(/* t */);
    assert_eq!(n.status, Status::Deleted);
    assert_eq!(
        n.body, "Fabio venderebbe la casa.",
        "the lapide keeps the text"
    );
    assert!(ids(&cell, "casa").is_empty());
    let queue = cell
        .proposals(&ProposalsFilter {
            state: Some(ProposalState::Rejected),
            ..Default::default()
        })
        .unwrap(/* t */);
    assert_eq!(queue.len(), 1);
}

#[test]
fn a_decision_cannot_be_taken_twice_without_a_revert() {
    let (_d, cell) = cell();
    let out = propose(&cell, "Fabio corre la maratona.");
    let id = out.id.unwrap(/* t */);
    accept(&cell, &id, "user@cli");
    let again = cell.decide(
        &id,
        &DecisionInput {
            action: DecisionAction::Accept { edited: None },
            reason: None,
            review: None,
        },
        "user@cli",
    );
    assert!(again.is_err());
}

#[test]
fn deciding_an_unknown_note_is_refused() {
    let (_d, cell) = cell();
    let err = cell.decide(
        &Ulid::nil(),
        &DecisionInput {
            action: DecisionAction::Reject,
            reason: None,
            review: None,
        },
        "user@cli",
    );
    assert!(matches!(err, Err(CellError::Invalid(_))));
}

// ---------------------------------------------------------------------------
// revert
// ---------------------------------------------------------------------------

#[test]
fn revert_returns_the_proposal_to_the_queue_and_reopens_the_target() {
    let (_d, cell) = cell();
    let old = note("Fabio lavora a Milano.");
    cell.put_note(&old, "cli").unwrap(/* t */);
    let out = cell
        .propose(
            &ProposalInput {
                note: note("Fabio lavora a Torino."),
                mode: ProposalMode::Supersede(old.id),
                client: None,
                reason: None,
            },
            "mcp:claude",
            &engramma_core::cell::proposals::ProposeContext::default(),
        )
        .unwrap(/* t */);
    let id = out.id.unwrap(/* t */);
    accept(&cell, &id, "user@cli");
    let decision = cell.decisions(&DecisionsFilter::default()).unwrap(/* t */)[0].op_id;

    let outcome = cell.revert_decision(&decision, "errore", "user@cli").unwrap(/* t */);
    match outcome {
        RevertOutcome::Reverted { proposal, .. } => assert_eq!(proposal, id),
        RevertOutcome::Purged { .. } => panic!("nothing was purged"),
    }

    // the proposal is back in the queue, hidden again
    assert_eq!(cell.get(&id).unwrap(/* t */).status, Status::Quarantined);
    assert!(ids(&cell, "Torino").is_empty());
    let queue = cell
        .proposals(&ProposalsFilter {
            state: Some(ProposalState::Reverted),
            ..Default::default()
        })
        .unwrap(/* t */);
    assert_eq!(queue.len(), 1);

    // the target is alive again, exactly as it was
    let reopened = cell.get(&old.id).unwrap(/* t */);
    assert_eq!(reopened.status, Status::Active);
    assert!(reopened.valid_to.is_none());
    assert!(ids(&cell, "Milano") == vec![old.id.to_string()]);

    // the history says the decision was cancelled, it was not rewritten
    let ds = cell.decisions(&DecisionsFilter::default()).unwrap(/* t */);
    assert_eq!(ds[0].state(), DecisionState::Reverted);

    // and the proposal can be decided again
    accept(&cell, &id, "user@cli");
    assert_eq!(cell.get(&id).unwrap(/* t */).status, Status::Active);
}

// v0.6.18 (F3): two accepted corrections of the SAME note became two
// active notes — the second accept read the target without checking it
// was still standing (found by the site capture: two versions of the same
// fact, and no conflict copy). The rule of a git merge: a correction is
// worth against the version it corrected. A stale target refuses the
// accept, the proposal stays in the queue — and when the first correction
// is reverted, the target is open again and the second goes.
#[test]
fn a_second_supersede_on_the_same_note_refuses_until_the_first_is_reverted() {
    let (_d, cell) = cell();
    let old = note("Fabio lavora a Milano.");
    cell.put_note(&old, "cli").unwrap(/* t */);
    let supersede_of = |body: &str| {
        cell.propose(
            &ProposalInput {
                note: note(body),
                mode: ProposalMode::Supersede(old.id),
                client: None,
                reason: None,
            },
            "mcp:claude",
            &engramma_core::cell::proposals::ProposeContext::default(),
        )
        .unwrap(/* t */)
        .id
        .unwrap(/* t */)
    };
    let p1 = supersede_of("Fabio lavora a Torino.");
    accept(&cell, &p1, "user@cli");
    assert_eq!(cell.get(&old.id).unwrap(/* t */).status, Status::Superseded);

    // the second correction was proposed against the same note
    let p2 = supersede_of("Fabio lavora a Genova.");
    let second = cell.decide(
        &p2,
        &DecisionInput {
            action: DecisionAction::Accept { edited: None },
            reason: Some("corretto".into()),
            review: None,
        },
        "user@cli",
    );
    // the refusal names the closed target and the note that carries the
    // fact now — the accept of the first correction
    match second {
        Err(CellError::StaleTarget { target, closed_by }) => {
            assert_eq!(target, old.id.to_string());
            assert_eq!(closed_by, p1.to_string(), "the first correction closed it");
        }
        other => panic!("the second accept must refuse with StaleTarget: {other:?}"),
    }

    // the refusal leaves the proposal in the queue
    assert_eq!(cell.get(&p2).unwrap(/* t */).status, Status::Quarantined);
    assert!(
        cell
        .proposals(&ProposalsFilter {
            state: Some(ProposalState::Pending),
            ..Default::default()
        })
        .unwrap(/* t */)
        .iter()
        .any(|p| p.id == p2),
        "the stale proposal stays decidable"
    );
    // and exactly one note carries the fact
    assert_eq!(cell.get(&p1).unwrap(/* t */).status, Status::Active);

    // reverting the first correction opens the target again: the second goes
    let d1 = cell
        .decisions(&DecisionsFilter::default())
        .unwrap(/* t */)
        .into_iter()
        .find(|d| d.proposal == p1)
        .unwrap(/* t */)
        .op_id;
    cell.revert_decision(&d1, "ripensamento", "user@cli")
        .unwrap(/* t */);
    assert_eq!(cell.get(&old.id).unwrap(/* t */).status, Status::Active);
    cell.decide(
        &p2,
        &DecisionInput {
            action: DecisionAction::Accept { edited: None },
            reason: Some("corretto".into()),
            review: None,
        },
        "user@cli",
    )
    .unwrap(/* t */);
    assert_eq!(cell.get(&p2).unwrap(/* t */).status, Status::Active);
    assert_eq!(cell.get(&old.id).unwrap(/* t */).status, Status::Superseded);
    let report = cell.verify().unwrap(/* t */);
    assert!(report.ok(), "mismatch: {:?}", report.mismatch);
}

#[test]
fn revert_of_a_reject_untombstones_the_proposal() {
    let (_d, cell) = cell();
    let out = propose(&cell, "Fabio venderebbe la casa.");
    let id = out.id.unwrap(/* t */);
    cell.decide(
        &id,
        &DecisionInput {
            action: DecisionAction::Reject,
            reason: None,
            review: None,
        },
        "user@cli",
    )
    .unwrap(/* t */);
    let decision = cell.decisions(&DecisionsFilter::default()).unwrap(/* t */)[0].op_id;
    cell.revert_decision(&decision, "ripenso", "user@cli").unwrap(/* t */);
    assert_eq!(cell.get(&id).unwrap(/* t */).status, Status::Quarantined);
    let queue = cell
        .proposals(&ProposalsFilter {
            state: Some(ProposalState::Reverted),
            ..Default::default()
        })
        .unwrap(/* t */);
    assert_eq!(queue.len(), 1);
}

#[test]
fn a_revert_never_lands_on_a_later_human_correction() {
    let (_d, cell) = cell();
    // case 1: the accepted note itself was edited afterwards
    let out = propose(&cell, "Fabio corre la maratona.");
    let id = out.id.unwrap(/* t */);
    accept(&cell, &id, "user@cli");
    cell.patch_note(
        &id,
        &NotePatch {
            body: Some("Fabio corre la mezza maratona.".into()),
            ..Default::default()
        },
        "cli",
    )
    .unwrap(/* t */);
    let decision = cell.decisions(&DecisionsFilter::default()).unwrap(/* t */)[0].op_id;
    let err = cell.revert_decision(&decision, "troppo tardi", "user@cli").unwrap_err(/* t */);
    assert!(matches!(err, CellError::Conflict(_)), "got: {err}");
    // the human edit is intact and the note is still active
    assert_eq!(
        cell.get(&id).unwrap(/* t */).body,
        "Fabio corre la mezza maratona."
    );
    assert_eq!(cell.get(&id).unwrap(/* t */).status, Status::Active);

    // case 2: the TARGET of the supersede was corrected afterwards
    let old = note("Fabio lavora a Milano.");
    cell.put_note(&old, "cli").unwrap(/* t */);
    let out = cell
        .propose(
            &ProposalInput {
                note: note("Fabio lavora a Torino."),
                mode: ProposalMode::Supersede(old.id),
                client: None,
                reason: None,
            },
            "mcp:claude",
            &engramma_core::cell::proposals::ProposeContext::default(),
        )
        .unwrap(/* t */);
    let id2 = out.id.unwrap(/* t */);
    accept(&cell, &id2, "user@cli");
    cell.patch_note(
        &old.id,
        &NotePatch {
            title: Some(Some("lavoro".into())),
            ..Default::default()
        },
        "cli",
    )
    .unwrap(/* t */);
    let decision2 = cell
        .decisions(&DecisionsFilter {
            ..Default::default()
        })
        .unwrap(/* t */)
        .iter()
        .find(|d| d.proposal == id2)
        .unwrap(/* t */)
        .op_id;
    let err = cell.revert_decision(&decision2, "no", "user@cli").unwrap_err(/* t */);
    assert!(matches!(err, CellError::Conflict(_)), "got: {err}");
}

#[test]
fn the_revert_of_purged_content_says_so_and_cannot_return_it() {
    let (_d, cell) = cell();
    let out = propose(&cell, "Fabio venderebbe la casa.");
    let id = out.id.unwrap(/* t */);
    accept(&cell, &id, "user@cli");
    let decision = cell.decisions(&DecisionsFilter::default()).unwrap(/* t */)[0].op_id;
    cell.purge(&id, "diritto all'oblio", "cli").unwrap(/* t */);

    let outcome = cell.revert_decision(&decision, "troppo tardi", "user@cli").unwrap(/* t */);
    assert!(matches!(outcome, RevertOutcome::Purged { .. }));
    // nothing came back
    assert!(cell.get(&id).is_err());
    assert!(cell.proposals(&ProposalsFilter::default()).unwrap(/* t */).is_empty());
}

// ---------------------------------------------------------------------------
// filters
// ---------------------------------------------------------------------------

#[test]
fn proposals_and_decisions_filters() {
    let (_d, cell) = cell();
    let a = propose(&cell, "Fabio parla inglese.");
    let b = propose(&cell, "Fabio parla francese.");
    let c = propose(&cell, "Fabio parla tedesco.");
    accept(&cell, &a.id.unwrap(/* t */), "reviewer:strict");
    // the reviewer's rejection: the engine's hand, as above
    cell.decide_as_the_engine_for_test(
        &b.id.unwrap(/* t */),
        &DecisionInput {
            action: DecisionAction::Reject,
            reason: None,
            review: None,
        },
        "reviewer:strict",
    )
    .unwrap(/* t */);
    let _ = c; // still pending

    let pending = cell
        .proposals(&ProposalsFilter {
            state: Some(ProposalState::Pending),
            ..Default::default()
        })
        .unwrap(/* t */);
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].note.body, "Fabio parla tedesco.");

    let by = cell
        .proposals(&ProposalsFilter {
            by: Some("mcp:claude".into()),
            ..Default::default()
        })
        .unwrap(/* t */);
    assert_eq!(by.len(), 3, "the proposer filter matches by prefix");

    let reviewer = cell
        .decisions(&DecisionsFilter {
            by: Some("reviewer:".into()),
            ..Default::default()
        })
        .unwrap(/* t */);
    assert_eq!(reviewer.len(), 2);
    let human = cell
        .decisions(&DecisionsFilter {
            by: Some("user@".into()),
            ..Default::default()
        })
        .unwrap(/* t */);
    assert_eq!(human.len(), 0);
}

// ---------------------------------------------------------------------------
// bulk revert
// ---------------------------------------------------------------------------

#[test]
fn bulk_revert_by_actor_with_a_conflict_and_a_purge_in_the_middle() {
    let (_d, cell) = cell();
    // three decisions by the reviewer, one by the human
    let a = propose(&cell, "Fabio parla inglese.").id.unwrap(/* t */);
    let b = propose(&cell, "Fabio parla francese.").id.unwrap(/* t */);
    let c = propose(&cell, "Fabio parla tedesco.").id.unwrap(/* t */);
    let d = propose(&cell, "Fabio parla spagnolo.").id.unwrap(/* t */);
    accept(&cell, &a, "reviewer:strict");
    accept(&cell, &b, "reviewer:strict");
    accept(&cell, &c, "reviewer:strict");
    accept(&cell, &d, "user@cli");
    // a later human op on b: conflict
    cell.patch_note(
        &b,
        &NotePatch {
            body: Some("Fabio parla francese e catalano.".into()),
            ..Default::default()
        },
        "cli",
    )
    .unwrap(/* t */);
    // c was purged after its decision
    cell.purge(&c, "oblio", "cli").unwrap(/* t */);

    let filter = RevertFilter {
        by: Some("reviewer:".into()),
        ..Default::default()
    };
    let report = cell.revert_decisions(&filter, true).unwrap(/* t */);
    assert_eq!(report.reverted, 1, "only a is revertible");
    assert_eq!(report.conflicts.len(), 1, "b has a later human op");
    assert_eq!(report.purged, 1, "c is gone");

    // dry run changed nothing
    assert_eq!(cell.get(&a).unwrap(/* t */).status, Status::Active);

    let report = cell.revert_decisions(&filter, false).unwrap(/* t */);
    assert_eq!(report.reverted, 1);
    assert_eq!(cell.get(&a).unwrap(/* t */).status, Status::Quarantined);
    // the human decision is untouched
    assert_eq!(cell.get(&d).unwrap(/* t */).status, Status::Active);
}

// v0.6.18 (F2): the undo of what an ASSISTANT proposed. Decisions are
// signed by who decides, so `proposer` filters through the proposals —
// exact or prefix — and combines with `by`. A decision whose proposal the
// purge took is still attributed (the propose op's envelope keeps its
// actor) and keeps counting among the `purged`.
#[test]
fn revert_by_proposer_undoes_the_assistants_decisions() {
    let (_d, cell) = cell();
    let propose_as = |body: &str, who: &str| {
        cell.propose(
            &ProposalInput {
                note: note(body),
                mode: ProposalMode::New,
                client: None,
                reason: None,
            },
            who,
            &engramma_core::cell::proposals::ProposeContext::default(),
        )
        .unwrap(/* t */)
        .id
        .unwrap(/* t */)
    };
    let a = propose_as("Fabio parla inglese.", "mcp:claude-code");
    let b = propose_as("Fabio parla francese.", "mcp:claude-code");
    let c = propose_as("Fabio parla tedesco.", "mcp:altro");
    accept(&cell, &a, "reviewer:strict");
    accept(&cell, &b, "user@cli");
    accept(&cell, &c, "reviewer:strict");
    // a's content was purged after its decision: the decision is `purged`
    cell.purge(&a, "oblio", "cli").unwrap(/* t */);

    // the dry run: the assistant's two — one revertible, one purged
    let report = cell
        .revert_decisions(
            &RevertFilter {
                proposer: Some("mcp:claude-code".into()),
                ..Default::default()
            },
            true,
        )
        .unwrap(/* t */);
    assert_eq!(report.reverted, 1, "b is revertible");
    assert_eq!(
        report.purged, 1,
        "a was purged, and still counts — its propose op names the proposer"
    );
    assert!(report.conflicts.is_empty());

    // combined with `by`: the reviewer decided a and c; on claude-code's
    // proposals only a remains, and it is a purge
    let report = cell
        .revert_decisions(
            &RevertFilter {
                by: Some("reviewer:".into()),
                proposer: Some("mcp:claude-code".into()),
                ..Default::default()
            },
            true,
        )
        .unwrap(/* t */);
    assert_eq!(report.reverted, 0);
    assert_eq!(report.purged, 1);

    // the real run: b goes back to the queue, c stays decided
    let report = cell
        .revert_decisions(
            &RevertFilter {
                proposer: Some("mcp:claude-code".into()),
                ..Default::default()
            },
            false,
        )
        .unwrap(/* t */);
    assert_eq!(report.reverted, 1);
    assert_eq!(cell.get(&b).unwrap(/* t */).status, Status::Quarantined);
    assert_eq!(cell.get(&c).unwrap(/* t */).status, Status::Active);

    // the registry answers the same question: prefix, not exact only
    let rows = cell
        .decisions(&DecisionsFilter {
            proposer: Some("mcp:".into()),
            ..Default::default()
        })
        .unwrap(/* t */);
    assert_eq!(rows.len(), 2, "b and c — a's rows are purged away");
}

// ---------------------------------------------------------------------------
// the log: replay, verify, purge
// ---------------------------------------------------------------------------

#[test]
fn verify_covers_the_new_operations_and_the_replay_matches() {
    let (_d, cell) = cell();
    let old = note("Fabio lavora a Milano.");
    cell.put_note(&old, "cli").unwrap(/* t */);
    let out = cell
        .propose(
            &ProposalInput {
                note: note("Fabio lavora a Torino."),
                mode: ProposalMode::Supersede(old.id),
                client: Some("claude".into()),
                reason: Some("correzione".into()),
            },
            "mcp:claude",
            &engramma_core::cell::proposals::ProposeContext::default(),
        )
        .unwrap(/* t */);
    accept(&cell, &out.id.unwrap(/* t */), "user@cli");
    propose(&cell, "Fabio corre la maratona.");
    let decision = cell.decisions(&DecisionsFilter::default()).unwrap(/* t */)[0].op_id;
    cell.revert_decision(&decision, "ripensamento", "user@cli").unwrap(/* t */);

    let report = cell.verify().unwrap(/* t */);
    assert!(report.ok(), "mismatch: {:?}", report.mismatch);
    assert_eq!(report.ops, cell.ops().unwrap(/* t */).len());
}

#[test]
fn a_purge_forgets_the_proposal_its_decisions_and_stays_verifiable() {
    let (_d, cell) = cell();
    let out = propose(&cell, "Fabio venderebbe la casa.");
    let id = out.id.unwrap(/* t */);
    accept(&cell, &id, "user@cli");
    assert_eq!(
        cell.decisions(&DecisionsFilter::default()).unwrap(/* t */).len(),
        1
    );
    cell.purge(&id, "oblio", "cli").unwrap(/* t */);
    assert!(cell.proposals(&ProposalsFilter::default()).unwrap(/* t */).is_empty());
    assert!(cell.decisions(&DecisionsFilter::default()).unwrap(/* t */).is_empty());
    let report = cell.verify().unwrap(/* t */);
    assert!(report.ok(), "mismatch: {:?}", report.mismatch);
}

/// v0.6.10 (J1) rewrote this replay equality: purging an ACCEPTED
/// supersede proposal dominates the whole DECIDE — the target's closing
/// goes with the proposal, and the from-zero replay of the redacted log
/// must agree with the live state. (v0.5–v0.6.9 kept the target closed:
/// the censored decide still replayed the closing. That was the hole the
/// reviewer's seed `14903861504949011020` walked through.)
#[test]
fn purging_an_accepted_supersede_reopens_the_target_and_stays_verifiable() {
    let (_d, cell) = cell();
    let old = note("Fabio lavora a Milano.");
    cell.put_note(&old, "cli").unwrap(/* t */);
    let out = cell
        .propose(
            &ProposalInput {
                note: note("Fabio lavora a Torino."),
                mode: ProposalMode::Supersede(old.id),
                client: None,
                reason: Some("correzione".into()),
            },
            "mcp:claude",
            &engramma_core::cell::proposals::ProposeContext::default(),
        )
        .unwrap(/* t */);
    let id = out.id.unwrap(/* t */);
    accept(&cell, &id, "reviewer:bravo");
    cell.purge(&id, "la proposta era avvelenata", "cli").unwrap(/* t */);

    // the proposal is gone, its decision with it…
    assert!(cell.get(&id).is_err());
    assert!(cell.proposals(&ProposalsFilter::default()).unwrap(/* t */).is_empty());
    assert!(cell.decisions(&DecisionsFilter::default()).unwrap(/* t */).is_empty());
    // …and the TARGET is open again: the dominated decide closed nothing
    let reopened = cell.get(&old.id).unwrap(/* t */);
    assert_eq!(reopened.status, Status::Active);
    assert!(reopened.valid_to.is_none());
    assert!(
        !ids(&cell, "Milano").is_empty(),
        "the reopened note is the current truth again"
    );
    // and the redacted replay (from zero: no compaction) reproduces it
    let report = cell.verify().unwrap(/* t */);
    assert!(report.ok(), "mismatch: {:?}", report.mismatch);
}

// ---------------------------------------------------------------------------
// v0.6.18: no revert under a correction that stands on it
// ---------------------------------------------------------------------------
//
// The chain property (proposals_props.rs), once it read the active notes
// back from the cell, found one family in three forms — 140 reds out of
// 20 000 seeds, all on the v0.6.17 engine too, all green to `verify`: two
// active versions of the same fact. The rule of git: a commit another one
// stands on is not reverted before that one; a correction is worth against
// the CURRENT version. Each test below pins one form by hand.

fn supersede(cell: &Cell, target: &Ulid, body: &str) -> Ulid {
    cell.propose(
        &ProposalInput {
            note: note(body),
            mode: ProposalMode::Supersede(*target),
            client: None,
            reason: None,
        },
        "mcp:claude",
        &engramma_core::cell::proposals::ProposeContext::default(),
    )
    .unwrap(/* t */)
    .id
    .unwrap(/* t */)
}

fn try_accept(cell: &Cell, id: &Ulid) -> Result<Ulid, CellError> {
    cell.decide(
        id,
        &DecisionInput {
            action: DecisionAction::Accept { edited: None },
            reason: Some("corretto".into()),
            review: None,
        },
        "user@cli",
    )
}

fn decision_of(cell: &Cell, proposal: &Ulid) -> Ulid {
    cell.decisions(&DecisionsFilter::default())
        .unwrap(/* t */)
        .into_iter()
        .rfind(|d| d.proposal == *proposal && d.state() == DecisionState::Active)
        .unwrap(/* t */)
        .op_id
}

fn active_of(cell: &Cell, ids: &[Ulid]) -> Vec<Ulid> {
    ids.iter()
        .copied()
        .filter(|id| cell.get(id).is_ok_and(|n| n.status == Status::Active))
        .collect()
}

// A1: P corrects T, C corrects P, both accepted. Reverting P used to pass
// (the conflict check looked for later ops on P or T, and the decide that
// closed P is filed under C): T reopened, P back in the queue under a live
// C → P, and accepting P again left P and C active in one chain.
#[test]
fn a_revert_refuses_while_a_later_correction_stands_on_the_note() {
    let (_d, cell) = cell();
    let t0 = note("Fabio lavora a Milano.");
    cell.put_note(&t0, "cli").unwrap(/* t */);
    let p = supersede(&cell, &t0.id, "Fabio lavora a Torino.");
    accept(&cell, &p, "user@cli");
    let c = supersede(&cell, &p, "Fabio lavora a Genova.");
    accept(&cell, &c, "user@cli");
    let dp = decision_of(&cell, &p);

    // the preview and the revert say the same: C stands on P
    match cell.revert_preview(&dp).unwrap(/* t */) {
        engramma_core::cell::proposals::RevertPreview::Conflict(what) => {
            assert!(
                what.contains(&c.to_string()),
                "names the correction: {what}"
            );
        }
        other => panic!("the preview must see the correction on P: {other:?}"),
    }
    match cell.revert_decision(&dp, "ripensamento", "user@cli") {
        Err(CellError::Conflict(what)) => {
            assert!(
                what.contains(&c.to_string()),
                "names the correction: {what}"
            );
        }
        other => panic!("the revert must refuse while C stands on P: {other:?}"),
    }
    assert_eq!(active_of(&cell, &[t0.id, p, c]), vec![c], "nothing moved");

    // in the right order both go: first C, then P — and T is back
    cell.revert_decision(&decision_of(&cell, &c), "ripensamento", "user@cli")
        .unwrap(/* t */);
    cell.revert_decision(&dp, "ripensamento", "user@cli")
        .unwrap(/* t */);
    assert_eq!(active_of(&cell, &[t0.id, p, c]), vec![t0.id]);
    let report = cell.verify().unwrap(/* t */);
    assert!(report.ok(), "mismatch: {:?}", report.mismatch);
}

// A1 in bulk: when the filter selects both decisions, the run undoes the
// newest first, so both go — and the dry run says exactly that.
#[test]
fn a_bulk_revert_undoes_the_correction_before_the_note_it_stands_on() {
    let (_d, cell) = cell();
    let t0 = note("Fabio lavora a Milano.");
    cell.put_note(&t0, "cli").unwrap(/* t */);
    let p = supersede(&cell, &t0.id, "Fabio lavora a Torino.");
    accept(&cell, &p, "reviewer:strict");
    let c = supersede(&cell, &p, "Fabio lavora a Genova.");
    accept(&cell, &c, "reviewer:strict");

    let filter = RevertFilter {
        by: Some("reviewer:".into()),
        ..Default::default()
    };
    let dry = cell.revert_decisions(&filter, true).unwrap(/* t */);
    assert_eq!(
        (dry.reverted, dry.conflicts.len()),
        (2, 0),
        "{:?}",
        dry.conflicts
    );
    let real = cell.revert_decisions(&filter, false).unwrap(/* t */);
    assert_eq!(
        (real.reverted, real.conflicts.len()),
        (2, 0),
        "{:?}",
        real.conflicts
    );
    assert_eq!(active_of(&cell, &[t0.id, p, c]), vec![t0.id]);
    let report = cell.verify().unwrap(/* t */);
    assert!(report.ok(), "mismatch: {:?}", report.mismatch);
}

// A2: P accepted over T; C proposed on P and left in the queue; P's
// decision reverted (lawful: nothing stood on P yet). Accepting C then
// corrected a version that was no longer the current one — a proposal in
// the queue — and accepting P again put P back over T with C on top.
#[test]
fn an_accept_refuses_a_correction_of_a_proposal_still_in_the_queue() {
    let (_d, cell) = cell();
    let t0 = note("Fabio lavora a Milano.");
    cell.put_note(&t0, "cli").unwrap(/* t */);
    let p = supersede(&cell, &t0.id, "Fabio lavora a Torino.");
    accept(&cell, &p, "user@cli");
    let c = supersede(&cell, &p, "Fabio lavora a Genova.");
    cell.revert_decision(&decision_of(&cell, &p), "ripensamento", "user@cli")
        .unwrap(/* t */);

    match try_accept(&cell, &c) {
        Err(CellError::StaleTarget { target, .. }) => assert_eq!(target, p.to_string()),
        other => panic!("C corrects a proposal in the queue: {other:?}"),
    }
    // P goes, and C is left to reject or propose again
    try_accept(&cell, &p).unwrap(/* t */);
    assert_eq!(active_of(&cell, &[t0.id, p, c]), vec![p]);
    let report = cell.verify().unwrap(/* t */);
    assert!(report.ok(), "mismatch: {:?}", report.mismatch);
}

// B: C accepted; G corrects C and is accepted; F corrects C too. Reverting
// C's decision used to pass with G standing, leaving C quarantined — an
// admitted target — so F's accept went through: F and G active, siblings
// over C. The revert refuses now; and an accept over a target a standing
// correction already closed refuses too, quarantined or not.
#[test]
fn sibling_corrections_cannot_come_back_through_a_revert() {
    let (_d, cell) = cell();
    let t0 = note("Fabio lavora a Milano.");
    cell.put_note(&t0, "cli").unwrap(/* t */);
    let c = supersede(&cell, &t0.id, "Fabio lavora a Torino.");
    accept(&cell, &c, "user@cli");
    let f = supersede(&cell, &c, "Fabio lavora a Genova.");
    let g = supersede(&cell, &c, "Fabio lavora a Bologna.");
    accept(&cell, &g, "user@cli");

    assert!(
        matches!(
            cell.revert_decision(&decision_of(&cell, &c), "ripensamento", "user@cli"),
            Err(CellError::Conflict(_))
        ),
        "G stands on C"
    );
    match try_accept(&cell, &f) {
        Err(CellError::StaleTarget { target, closed_by }) => {
            assert_eq!(target, c.to_string());
            assert_eq!(closed_by, g.to_string(), "G carries the fact now");
        }
        other => panic!("G already corrected C: {other:?}"),
    }
    assert_eq!(active_of(&cell, &[t0.id, c, f, g]), vec![g]);
    let report = cell.verify().unwrap(/* t */);
    assert!(report.ok(), "mismatch: {:?}", report.mismatch);
}

// v0.6.19: a REJECT never touched its target, so its revert must not
// touch it either. The revert of a reject used to restore the target «as
// the decision photographed it»: P1 and P2 correct T, P1 accepted (T
// superseded), P2 rejected (the photo says superseded), P1 purged (T
// reopens) — and the revert of P2's reject put T back to superseded with
// nothing standing on it. With a quarantined T, the note left the
// quarantine with no decision (seed 4586480981517075520 of
// `quarantine_exits_only_by_decision`, reachable since 0.6.18).
#[test]
fn the_revert_of_a_reject_leaves_the_target_as_it_is() {
    let (_d, cell) = cell();
    let t0 = note("Fabio lavora a Milano.");
    cell.put_note(&t0, "cli").unwrap(/* t */);
    let p1 = supersede(&cell, &t0.id, "Fabio lavora a Torino.");
    let p2 = supersede(&cell, &t0.id, "Fabio lavora a Genova.");
    accept(&cell, &p1, "user@cli");
    cell.decide(
        &p2,
        &DecisionInput {
            action: DecisionAction::Reject,
            reason: None,
            review: None,
        },
        "user@cli",
    )
    .unwrap(/* t */);
    let d2 = decision_of(&cell, &p2);
    cell.purge(&p1, "via", "user@cli").unwrap(/* t */);
    assert_eq!(
        cell.get(&t0.id).unwrap(/* t */).status,
        Status::Active,
        "the purge reopens T"
    );

    cell.revert_decision(&d2, "ripensamento", "user@cli")
        .unwrap(/* t */);
    assert_eq!(
        cell.get(&t0.id).unwrap(/* t */).status,
        Status::Active,
        "the revert of a reject must not close T again"
    );
    assert_eq!(
        cell.get(&p2).unwrap(/* t */).status,
        Status::Quarantined,
        "P2 is back in the queue"
    );
    let report = cell.verify().unwrap(/* t */);
    assert!(report.ok(), "mismatch: {:?}", report.mismatch);
}

// ---------------------------------------------------------------------------
// v0.6.24: from the quarantine one leaves only by decision — annulling too.
// Declared in the v0.6.23 (seed `2339631127619409434` of
// `quarantine_exits_only_by_decision`): the target of an annulled decision
// reopened from a photograph of another time. The stories by hand, on two
// devices: the shared stage of the fleet — fixed clocks, deterministic
// mints, the union of the logs. All red on the engine of the v0.6.23, green
// with the rules of this phase: the state of a target is what its
// operations give without the annulled decision, never a photograph taken
// by whoever decided, on what THEY had in front of them; a cancel of a
// decision without effect is without effect; a closing written over a
// lapide does not reopen it; a write that holds a lapide brings the note
// back to the state it had before it.
// ---------------------------------------------------------------------------

mod common;

use common::{K, Kept, cell_with, shared_init, union};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// One device of the story: a copy and the wall clock its HLCs follow.
struct Device {
    cell: Kept,
    wall: Arc<AtomicU64>,
}

impl std::ops::Deref for Device {
    type Target = Cell;
    fn deref(&self) -> &Cell {
        &self.cell
    }
}

/// Two devices on one cell, the policy open to proposals, in sync.
fn two_devices(tag: &str) -> (Device, Device) {
    let init = shared_init(tag);
    let (ca, wa) = cell_with("qa");
    let (cb, wb) = cell_with("qb");
    for cell in [&ca, &cb] {
        cell.ingest_op(&init).unwrap(/* t */);
    }
    ca.set_policy(serde_json::json!({ "write": "propose" }), "prop")
        .unwrap(/* t */);
    let a = Device { cell: ca, wall: wa };
    let b = Device { cell: cb, wall: wb };
    sync_all(&[&a, &b]);
    (a, b)
}

/// Everything the devices hold, to all of them, in the total order.
fn sync_all(cells: &[&Device]) {
    let mut ops: Vec<engramma_core::cell::ops::Op> = Vec::new();
    for c in cells {
        ops.extend(union(c.as_cell(), c.as_cell()));
    }
    for op in ops {
        for c in cells {
            let _ = c.ingest_op(&op);
        }
    }
}

impl Device {
    fn as_cell(&self) -> &Cell {
        &self.cell
    }

    /// The clock at `K + t`. Every write of a story has its own tick, so
    /// the total order is the order the story tells them in — whoever
    /// writes them, on whatever device.
    fn at(&self, t: u64) {
        self.wall.store(K + t, Ordering::SeqCst);
    }

    /// The agent proposes `n`: a new fact, or the correction of a note.
    fn proposes(&self, t: u64, n: Note, mode: ProposalMode) -> Ulid {
        self.at(t);
        self.propose(
            &ProposalInput {
                note: n,
                mode,
                client: None,
                reason: None,
            },
            "mcp:claude",
            &engramma_core::cell::proposals::ProposeContext::default(),
        )
        .unwrap(/* t */)
        .id
        .unwrap(/* t */)
    }

    /// The user accepts `id`; back comes the decision's op.
    fn accepts(&self, t: u64, id: &Ulid) -> Ulid {
        self.at(t);
        self.decide(
            id,
            &DecisionInput {
                action: DecisionAction::Accept { edited: None },
                reason: None,
                review: None,
            },
            "user@cli",
        )
        .unwrap(/* t */)
    }

    /// The user cancels the decision `d`.
    fn cancels(&self, t: u64, d: &Ulid) -> Result<RevertOutcome, CellError> {
        self.at(t);
        self.revert_decision(d, "ripensato", "user@cli")
    }
}

fn status_of(cell: &Cell, id: &Ulid) -> Status {
    cell.get(id).unwrap(/* t */).status
}

/// The queue's word on a proposal (`pending`, `accepted`, `reverted`…).
fn queue_state(cell: &Cell, id: &Ulid) -> String {
    cell.debug_column(&format!(
        "SELECT state FROM proposals WHERE note_id = '{}'",
        id
    ))
    .unwrap(/* t */)
    .first()
    .cloned()
    .unwrap_or_else(|| "<no queue row>".into())
}

/// The `supersedes` rows that stand: who corrects whom.
fn standing_supersedes(cell: &Cell) -> Vec<String> {
    cell.debug_column("SELECT new_id || ' -> ' || old_id FROM supersedes ORDER BY old_id")
        .unwrap(/* t */)
}

/// The HLC of an operation, as the log holds it.
fn hlc_of(cell: &Cell, op: &Ulid) -> String {
    cell.debug_column(&format!("SELECT hlc FROM ops WHERE op_id = '{}'", op))
        .unwrap(/* t */)
        .first()
        .cloned()
        .unwrap_or_default()
}

/// v0.6.24: the seed's story, step by step. A proposes P and the user
/// accepts it; A proposes P2, a correction of P; B accepts P2 — the
/// decision photographs the target `active`; A, which has not that accept
/// yet, cancels the accept of P: P is back in the queue, and in the total
/// order that cancel comes AFTER the accept of P2. Then the accept of P2 is
/// cancelled too, written where it is lawful (B holds that accept and
/// nothing that came after it). P is what its operations give without the
/// annulled decision: the queue. Today `reopen_target` (`cell/ops.rs`) puts
/// it back to the photograph — `active` with the queue `reverted`, on both
/// devices, `verify` green: it left the quarantine with no decision.
#[test]
fn an_annulled_accept_does_not_take_its_target_out_of_the_queue() {
    let (a, b) = two_devices("v0624-il-seme");
    let p = a.proposes(1, note("Fabio lavora a Milano."), ProposalMode::New);
    let d_p = a.accepts(2, &p);
    let p2 = a.proposes(
        3,
        note("Fabio lavora a Torino."),
        ProposalMode::Supersede(p),
    );
    sync_all(&[&a, &b]);

    // B accepts the correction: the decision photographs P as B holds it
    let d2 = b.accepts(4, &p2);
    assert_eq!(status_of(&b, &p), Status::Superseded);

    // A, without that accept, cancels the accept of P: P is back in the
    // queue — AFTER the accept of P2, in the total order
    a.cancels(5, &d_p).unwrap(/* t */);
    assert_eq!(status_of(&a, &p), Status::Quarantined);
    let back = a
        .ops()
        .unwrap(/* t */)
        .into_iter()
        .find(|o| o.kind == engramma_core::cell::ops::OpKind::RevertDecision)
        .expect(/* t */ "A wrote the cancel")
        .op_id;
    assert!(
        hlc_of(&a, &d2) < hlc_of(&a, &back),
        "the story: the accept of P2 sorts BEFORE the return of P to the queue"
    );

    // B, which holds the accept of P2 and not yet the return of P, cancels
    // that accept: valid where it is written
    b.cancels(6, &d2).unwrap(/* t */);
    sync_all(&[&a, &b]);

    for (name, cell) in [("A", a.as_cell()), ("B", b.as_cell())] {
        assert_eq!(
            status_of(cell, &p),
            Status::Quarantined,
            "{name}: P is visible with the queue `reverted` — it left the quarantine by a \
             photograph, not by a decision"
        );
        assert_eq!(queue_state(cell, &p), "reverted", "{name}");
        assert_eq!(
            status_of(cell, &p2),
            Status::Quarantined,
            "{name}: P2 is back in the queue"
        );
        assert_eq!(queue_state(cell, &p2), "reverted", "{name}");
        assert!(
            standing_supersedes(cell).is_empty(),
            "{name}: nothing corrects P"
        );
        let report = cell.verify().unwrap(/* t */);
        assert!(report.ok(), "{name}: {:?}", report.mismatch);
    }
    // …and the row does not come back when the PROPOSAL alone replays (a
    // copy that rematerializes it after the cancel, the rebuild at open,
    // the object-by-object rebuild here): its half used to write the
    // `supersedes` row again from the target's photograph — alive, at the
    // decision's place — and a correction stood on a note whose decision
    // was annulled. The live state must be what the set derives, object
    // by object.
    for (name, cell) in [("A", a.as_cell()), ("B", b.as_cell())] {
        let (rebuilt, _) = cell.rematerialize_for_test().unwrap(/* t */);
        assert_eq!(
            cell.replicated_digest().unwrap(/* t */),
            rebuilt,
            "{name}: the live state is not what the set derives object by object"
        );
    }
}

/// v0.6.24: the same photograph over a word of the user that came AFTER
/// the decision. T is a note; B accepts P2, a correction of T (the decision
/// photographs T `active`); A, which has not that accept, puts T in
/// quarantine; B cancels the accept without having seen that status. In the
/// total order the status comes after the decision, and an annulled
/// decision never closed anything: T stays where the user put it. Today the
/// cancel writes the photograph — T is `active`, out of the quarantine with
/// no decision after its entry (rule 1 of M3).
#[test]
fn an_annulled_accept_does_not_undo_a_later_status_of_the_target() {
    let (a, b) = two_devices("v0624-lo-stato");
    let t = note("Fabio lavora a Milano.");
    a.at(1);
    a.put_note(&t, "cli").unwrap(/* t */);
    let p2 = a.proposes(
        2,
        note("Fabio lavora a Torino."),
        ProposalMode::Supersede(t.id),
    );
    sync_all(&[&a, &b]);

    let d2 = b.accepts(3, &p2);
    a.at(4);
    a.set_status(&t.id, Status::Quarantined, "cli")
        .unwrap(/* t */);
    b.cancels(5, &d2).unwrap(/* t */);
    sync_all(&[&a, &b]);

    for (name, cell) in [("A", a.as_cell()), ("B", b.as_cell())] {
        assert_eq!(
            status_of(cell, &t.id),
            Status::Quarantined,
            "{name}: the user's status came after the decision; the cancel of that decision \
             brought T out of the quarantine with no decision after it"
        );
        assert_eq!(
            status_of(cell, &p2),
            Status::Quarantined,
            "{name}: P2 is back in the queue"
        );
        assert!(
            standing_supersedes(cell).is_empty(),
            "{name}: nothing corrects T"
        );
    }
}

/// v0.6.24: and over a correction that STANDS. B accepts P2; A, which has
/// not that accept, has P3 correct P and accepts it; B cancels the accept
/// of P2 without having seen P3. The fact is P3's: P stays closed under
/// it, and P2 is back in the queue. Today the cancel reopens P from the
/// photograph: P and P3 are both `active` with the `supersedes` row of P3
/// standing — two versions of one fact, the shape the F3 of the v0.6.18
/// closed at creation.
#[test]
fn an_annulled_accept_does_not_reopen_a_target_another_correction_closed() {
    let (a, b) = two_devices("v0624-il-secondo");
    let p = a.proposes(1, note("Fabio lavora a Milano."), ProposalMode::New);
    a.accepts(2, &p);
    let p2 = a.proposes(
        3,
        note("Fabio lavora a Torino."),
        ProposalMode::Supersede(p),
    );
    sync_all(&[&a, &b]);

    let d2 = b.accepts(4, &p2);
    let p3 = a.proposes(
        5,
        note("Fabio lavora a Genova."),
        ProposalMode::Supersede(p),
    );
    a.accepts(6, &p3);
    assert_eq!(status_of(&a, &p), Status::Superseded, "on A, P3 corrects P");
    b.cancels(7, &d2).unwrap(/* t */);
    sync_all(&[&a, &b]);

    for (name, cell) in [("A", a.as_cell()), ("B", b.as_cell())] {
        assert_eq!(
            active_of(cell, &[p, p2, p3]),
            vec![p3],
            "{name}: two versions of one fact are active — the cancel reopened P from the \
             photograph under the correction that stands on it"
        );
        assert_eq!(
            status_of(cell, &p),
            Status::Superseded,
            "{name}: P3 carries the fact"
        );
        assert_eq!(
            standing_supersedes(cell),
            vec![format!("{p3} -> {p}")],
            "{name}"
        );
        assert_eq!(
            status_of(cell, &p2),
            Status::Quarantined,
            "{name}: P2 is back in the queue"
        );
        // …and the live state is what the set derives, object by object:
        // the standing correction's row stays, the annulled one's never
        // comes back (the proposal's half alone used to write it again)
        let (rebuilt, _) = cell.rematerialize_for_test().unwrap(/* t */);
        assert_eq!(
            cell.replicated_digest().unwrap(/* t */),
            rebuilt,
            "{name}: the live state is not what the set derives object by object"
        );
    }
}

/// v0.6.24: the `supersedes` row is the TARGET's word alone — and a NEW
/// decision on a proposal whose first one was cancelled. A proposes P2, a
/// correction of T; B accepts it; B cancels the accept; the user thinks
/// again, and B accepts P2 again. The fact is P2's: T is closed under it,
/// and the row stands. The cancel is in P2's replay too, and its half —
/// the proposal's — must not touch the row: a proposal reconstructed
/// alone (the object-by-object rebuild, the rebuild at open) took back
/// the row of the decision that stood, and the live state and the
/// reconstruction disagreed.
#[test]
fn a_new_decision_after_a_cancelled_one_keeps_its_row() {
    let (a, b) = two_devices("v0624-la-seconda-decisione");
    let t = note("Fabio lavora a Milano.");
    a.at(1);
    a.put_note(&t, "cli").unwrap(/* t */);
    let p2 = a.proposes(
        2,
        note("Fabio lavora a Torino."),
        ProposalMode::Supersede(t.id),
    );
    sync_all(&[&a, &b]);

    let first = b.accepts(3, &p2);
    b.cancels(4, &first).unwrap(/* t */);
    sync_all(&[&a, &b]);
    for (name, cell) in [("A", a.as_cell()), ("B", b.as_cell())] {
        assert_eq!(
            status_of(cell, &t.id),
            Status::Active,
            "{name}: T is as it was"
        );
        assert!(
            standing_supersedes(cell).is_empty(),
            "{name}: the cancelled decision closed nothing"
        );
    }

    b.accepts(5, &p2);
    sync_all(&[&a, &b]);
    for (name, cell) in [("A", a.as_cell()), ("B", b.as_cell())] {
        assert_eq!(
            status_of(cell, &t.id),
            Status::Superseded,
            "{name}: the new decision closes T"
        );
        assert_eq!(
            status_of(cell, &p2),
            Status::Active,
            "{name}: P2 carries the fact"
        );
        assert_eq!(
            standing_supersedes(cell),
            vec![format!("{p2} -> {}", t.id)],
            "{name}: the row of the decision that stands"
        );
        let (rebuilt, _) = cell.rematerialize_for_test().unwrap(/* t */);
        assert_eq!(
            cell.replicated_digest().unwrap(/* t */),
            rebuilt,
            "{name}: the live state is not what the set derives object by object"
        );
    }
}

/// v0.6.24: the `supersedes` row is the OLD side's word alone. Two
/// devices. On A the user corrects T with T2, and deletes T2; the user
/// retouches T over the correction; on B, which has not seen the
/// retouch, the user deletes T. At the correction's place T was alive:
/// the closing applied, and the row stands — on both devices, and after
/// a rebuild. The hunt's seed `10444437632848138666` (four devices): the
/// new side's half read T's photograph to learn whether the closing had
/// applied, and the lapide that had not seen the retouch rolled the note
/// back over it, at the same version — three devices without the row,
/// one with it.
#[test]
fn the_supersedes_row_is_the_old_sides_word_alone() {
    let (a, b) = two_devices("v0624-la-parola-del-lato-vecchio");
    let t = note("Fabio lavora a Milano.");
    a.at(1);
    a.put_note(&t, "cli").unwrap(/* t */);
    sync_all(&[&a, &b]);
    let mut t2 = note("Fabio lavora a Torino.");
    t2.supersedes = vec![t.id];
    a.at(2);
    a.supersede(&t.id, &t2, None, "cli").unwrap(/* t */);
    sync_all(&[&a, &b]);
    a.at(3);
    a.delete_note(&t2.id, "cli").unwrap(/* t */);
    a.at(4);
    a.patch_note(
        &t.id,
        &NotePatch {
            body: Some("Fabio lavora a Milano, ma non per sempre.".into()),
            ..Default::default()
        },
        "cli",
    )
    .unwrap(/* t */);
    b.at(5);
    b.delete_note(&t.id, "cli").unwrap(/* t */);
    sync_all(&[&a, &b]);

    for (name, cell) in [("A", a.as_cell()), ("B", b.as_cell())] {
        assert_eq!(
            status_of(cell, &t.id),
            Status::Deleted,
            "{name}: the lapide that did not see the retouch wins over it"
        );
        assert_eq!(
            status_of(cell, &t2.id),
            Status::Deleted,
            "{name}: T2 is in the bin"
        );
        assert_eq!(
            standing_supersedes(cell),
            vec![format!("{} -> {}", t2.id, t.id)],
            "{name}: at the correction's place T was alive — the closing applied"
        );
        let (rebuilt, _) = cell.rematerialize_for_test().unwrap(/* t */);
        assert_eq!(
            cell.replicated_digest().unwrap(/* t */),
            rebuilt,
            "{name}: the live state is not what the set derives object by object"
        );
        let report = cell.verify().unwrap(/* t */);
        assert!(report.ok(), "{name}: {:?}", report.mismatch);
    }
}

/// v0.6.24: and on the receiving side, alone. P is back in the queue on
/// both; B cancels the accept of P2, and A receives THAT cancel before the
/// decision it names (a sync that stopped midway). A copy that does not
/// even hold the decision cannot have its target closed: the cancel has
/// nothing to reopen, and P stays in the queue. Today it reopens P from the
/// photograph — on A the quarantine ends with no decision in sight.
#[test]
fn a_cancel_that_arrives_before_its_decision_reopens_nothing() {
    let (a, b) = two_devices("v0624-la-partizione");
    let p = a.proposes(1, note("Fabio lavora a Milano."), ProposalMode::New);
    let d_p = a.accepts(2, &p);
    let p2 = a.proposes(
        3,
        note("Fabio lavora a Torino."),
        ProposalMode::Supersede(p),
    );
    sync_all(&[&a, &b]);

    let d2 = b.accepts(4, &p2);
    a.cancels(5, &d_p).unwrap(/* t */);
    // B cancels the accept of P2 before receiving anything of A
    b.cancels(6, &d2).unwrap(/* t */);
    let r = b
        .ops()
        .unwrap(/* t */)
        .into_iter()
        .find(|o| {
            o.kind == engramma_core::cell::ops::OpKind::RevertDecision
                && o.body
                    .as_ref()
                    .and_then(|body| body.get("decision"))
                    .and_then(serde_json::Value::as_str)
                    .is_some_and(|d| d == d2.to_string())
        })
        .expect(/* t */ "B wrote the cancel of the accept of P2");

    // Nothing travels: P is back in the queue on A, and A takes the cancel
    // of that accept ALONE — the decision it names is still on its way
    assert_eq!(status_of(&a, &p), Status::Quarantined);
    assert!(
        hlc_of(&b, &d2) < hlc_of(&b, &r.op_id),
        "the story: the cancel sorts AFTER the decision it names"
    );
    assert!(
        a.ops()
            .unwrap(/* t */)
            .iter()
            .all(|o| o.op_id != d2),
        "A does not hold the decision yet"
    );
    let _ = a.ingest_op(&r).unwrap(/* t */);
    assert_eq!(
        status_of(&a, &p),
        Status::Quarantined,
        "A does not hold the decision this cancel names: nothing on A was closed, and the \
         cancel brought P out of the queue by a photograph"
    );
}

/// v0.6.24 (a): the guard «mai sopra una correzione umana» reads the TOTAL
/// order, not the seq of arrival. A holds the accept of P2 — it arrived
/// with the sync — and, before it, had written the cancel of the accept of
/// P, which in the total order comes AFTER that accept. Same set on A and
/// on B; before, `revert_preview` answered `Revertable` on A and
/// `Conflict` on B. It is a LOCAL precondition — it asks only what the
/// writer holds — but what it holds it reads in the order the replay
/// applies. (The right state is the replay's anyway: see the test above.)
#[test]
fn the_guard_of_a_cancel_reads_the_total_order_not_the_seq_of_arrival() {
    let (a, b) = two_devices("v0624-la-guardia");
    let p = a.proposes(1, note("Fabio lavora a Milano."), ProposalMode::New);
    let d_p = a.accepts(2, &p);
    let p2 = a.proposes(
        3,
        note("Fabio lavora a Torino."),
        ProposalMode::Supersede(p),
    );
    sync_all(&[&a, &b]);
    let d2 = b.accepts(4, &p2);
    a.cancels(5, &d_p).unwrap(/* t */);
    sync_all(&[&a, &b]);
    // on A the cancel of P has the LOWER seq and the HIGHER hlc
    let seqs = |cell: &Cell, op: &Ulid| -> i64 {
        cell.debug_column(&format!("SELECT CAST(seq AS TEXT) FROM ops WHERE op_id = '{op}'"))
            .unwrap(/* t */)
            .first()
            .and_then(|s| s.parse().ok())
            .unwrap_or_default()
    };
    let back = a
        .ops()
        .unwrap(/* t */)
        .into_iter()
        .find(|o| o.kind == engramma_core::cell::ops::OpKind::RevertDecision)
        .expect(/* t */ "A wrote the cancel")
        .op_id;
    assert!(seqs(&a, &back) < seqs(&a, &d2), "the seqs lie on A");
    assert!(
        hlc_of(&a, &d2) < hlc_of(&a, &back),
        "the total order is the story"
    );
    for (name, cell) in [("A", a.as_cell()), ("B", b.as_cell())] {
        assert!(
            matches!(
                cell.revert_preview(&d2),
                Ok(engramma_core::cell::proposals::RevertPreview::Conflict(_))
            ),
            "{name}: the cancel of the accept of P came after the accept of P2"
        );
        assert!(
            matches!(
                cell.revert_decision(&d2, "tardi", "user@cli"),
                Err(CellError::Conflict(_))
            ),
            "{name}"
        );
    }
}

/// v0.6.24 (b): a cancel of a decision that LOST the total order moves
/// nothing. P3 is decided on two devices that have not synced: A accepts,
/// B refuses; in the total order the accept comes first and the refusal is
/// «decisione superata» — a row of the registry, no effect. B, where its
/// refusal is the one that rules, cancels it: valid where it is written.
/// After the sync the cancel lands in a set where its decision never took
/// effect, and moves nothing: P3 stays accepted and active, the refusal's
/// row is not marked, the accept's row stands. Before, the proposal went
/// back to the queue with the queue `reverted` while the accept that won
/// stayed in the registry, not annulled.
#[test]
fn a_cancel_of_a_decision_that_lost_the_total_order_moves_nothing() {
    let (a, b) = two_devices("v0624-la-perdente");
    let p3 = a.proposes(1, note("Fabio venderebbe la casa."), ProposalMode::New);
    sync_all(&[&a, &b]);
    a.accepts(2, &p3);
    b.at(3);
    let d_rej = b
        .decide(
            &p3,
            &DecisionInput {
                action: DecisionAction::Reject,
                reason: None,
                review: None,
            },
            "user@cli",
        )
        .unwrap(/* t */);
    // on B the refusal rules: the cancel is lawful there
    b.cancels(4, &d_rej).unwrap(/* t */);
    assert_eq!(
        status_of(&b, &p3),
        Status::Quarantined,
        "on B, where the refusal ruled"
    );
    sync_all(&[&a, &b]);

    for (name, cell) in [("A", a.as_cell()), ("B", b.as_cell())] {
        assert_eq!(
            status_of(cell, &p3),
            Status::Active,
            "{name}: the accept won"
        );
        assert_eq!(queue_state(cell, &p3), "accepted", "{name}");
        let registry = cell
            .debug_column(&format!(
                "SELECT decision || ' rev=' || COALESCE(reverted_by, '-') FROM decisions \
                 WHERE proposal = '{}' ORDER BY op_id",
                p3
            ))
            .unwrap(/* t */);
        assert_eq!(registry.len(), 2, "{name}: both decisions stay on record");
        assert!(
            registry.iter().all(|r| r.ends_with("rev=-")),
            "{name}: the cancel of the refusal marked nothing: {registry:?}"
        );
        let report = cell.verify().unwrap(/* t */);
        assert!(report.ok(), "{name}: {:?}", report.mismatch);
    }
    // and on a device that holds both, the cancel of the loser is refused
    // by name, its preview says so, and it does not stand in the way of
    // cancelling the decision that won
    assert!(
        matches!(
            a.revert_preview(&d_rej),
            Ok(engramma_core::cell::proposals::RevertPreview::NoEffect { proposal })
                if proposal == p3
        ),
        "the refusal never took effect: {:?}",
        a.revert_preview(&d_rej)
    );
    match a.revert_decision(&d_rej, "troppo tardi", "user@cli") {
        Err(CellError::Invalid(words)) => {
            assert!(words.contains("lost the total order"), "{words}")
        }
        other => panic!("the cancel of a decision without effect must be refused: {other:?}"),
    }
    let filter = RevertFilter {
        by: Some("user@".into()),
        ..Default::default()
    };
    let dry = a.revert_decisions(&filter, true).unwrap(/* t */);
    assert_eq!(
        (dry.reverted, dry.conflicts.len(), dry.purged),
        (1, 0, 0),
        "{:?}",
        dry.conflicts
    );
    a.revert_decision(&d_accept_of(&a, &p3), "ripensato", "user@cli")
        .unwrap(/* t */);
    assert_eq!(
        status_of(&a, &p3),
        Status::Quarantined,
        "the accept can still be cancelled"
    );
}

/// The decision that accepted `proposal` on this cell.
/// v0.6.24: the same race on a CORRECTION, and the other way round. The
/// word of the set on a decision — `material::the_ruling`, the walk the
/// proposal's replay does with its registry, asked of the log — decides
/// the target's half too: a decision that lost never closed anything,
/// and the cancel of a decision that lost is a record. The fleet does not
/// generate corrections; these two are by hand.
///
/// T is a note; A proposes P2, a correction of T. First story: A accepts
/// it, and B — which has not that accept — accepts it too: on B the
/// accept rules, and closes T there. In the total order A's accept comes
/// first; B's lost. B cancels its own accept, lawful where it ruled.
/// After the sync T is closed by the accept that won, and its row
/// stands: the cancel of the accept that lost is a record — it takes
/// neither the row nor a slot of T — on both devices, and in what the
/// set derives object by object. Before, the target's half took the row
/// back at ANY cancel that named it.
#[test]
fn the_cancel_of_a_lost_decision_takes_not_the_row_of_the_one_that_won() {
    let (a, b) = two_devices("v0624-la-perdente-della-correzione");
    let t = note("Fabio lavora a Milano.");
    a.at(1);
    a.put_note(&t, "cli").unwrap(/* t */);
    let p2 = a.proposes(
        2,
        note("Fabio lavora a Torino."),
        ProposalMode::Supersede(t.id),
    );
    sync_all(&[&a, &b]);
    a.accepts(3, &p2);
    // on B its own accept rules: it closes T there
    let lost = b.accepts(4, &p2);
    assert_eq!(
        status_of(&b, &t.id),
        Status::Superseded,
        "on B, where the accept rules"
    );
    b.cancels(5, &lost).unwrap(/* t */);
    assert_eq!(
        status_of(&b, &t.id),
        Status::Active,
        "on B, the cancelled accept closed nothing"
    );
    sync_all(&[&a, &b]);

    for (name, cell) in [("A", a.as_cell()), ("B", b.as_cell())] {
        assert_eq!(
            status_of(cell, &t.id),
            Status::Superseded,
            "{name}: the accept that won closes T"
        );
        assert_eq!(
            status_of(cell, &p2),
            Status::Active,
            "{name}: P2 carries the fact"
        );
        assert_eq!(queue_state(cell, &p2), "accepted", "{name}");
        assert_eq!(
            standing_supersedes(cell),
            vec![format!("{p2} -> {}", t.id)],
            "{name}: the row of the decision that won stands"
        );
        let (rebuilt, _) = cell.rematerialize_for_test().unwrap(/* t */);
        assert_eq!(
            cell.replicated_digest().unwrap(/* t */),
            rebuilt,
            "{name}: the live state is not what the set derives object by object"
        );
        let report = cell.verify().unwrap(/* t */);
        assert!(report.ok(), "{name}: {:?}", report.mismatch);
    }
}

/// Second story: A refuses P2, and B — which has not that refusal —
/// accepts it: the accept loses the total order. After the sync P2 is
/// refused, and T was never closed: the accept that lost is a dominated
/// half — on B it ruled and consumed its slot (L1), and it closes
/// nothing. Before, it closed T under a refused proposal.
#[test]
fn an_accept_that_lost_the_total_order_closes_nothing() {
    let (a, b) = two_devices("v0624-laccetto-perdente");
    let t = note("Fabio lavora a Milano.");
    a.at(1);
    a.put_note(&t, "cli").unwrap(/* t */);
    let p2 = a.proposes(
        2,
        note("Fabio lavora a Torino."),
        ProposalMode::Supersede(t.id),
    );
    sync_all(&[&a, &b]);
    a.at(3);
    a.decide(
        &p2,
        &DecisionInput {
            action: DecisionAction::Reject,
            reason: None,
            review: None,
        },
        "user@cli",
    )
    .unwrap(/* t */);
    // on B the accept rules: it closes T there
    b.accepts(4, &p2);
    assert_eq!(
        status_of(&b, &t.id),
        Status::Superseded,
        "on B, where the accept rules"
    );
    sync_all(&[&a, &b]);

    for (name, cell) in [("A", a.as_cell()), ("B", b.as_cell())] {
        assert_eq!(
            status_of(cell, &t.id),
            Status::Active,
            "{name}: the refusal won; the accept that lost never closed T"
        );
        assert_eq!(
            status_of(cell, &p2),
            Status::Deleted,
            "{name}: P2 is refused"
        );
        assert_eq!(queue_state(cell, &p2), "rejected", "{name}");
        assert!(
            standing_supersedes(cell).is_empty(),
            "{name}: nothing corrects T: {:?}",
            standing_supersedes(cell)
        );
        let (rebuilt, _) = cell.rematerialize_for_test().unwrap(/* t */);
        assert_eq!(
            cell.replicated_digest().unwrap(/* t */),
            rebuilt,
            "{name}: the live state is not what the set derives object by object"
        );
        let report = cell.verify().unwrap(/* t */);
        assert!(report.ok(), "{name}: {:?}", report.mismatch);
    }
}

fn d_accept_of(cell: &Cell, proposal: &Ulid) -> Ulid {
    cell.debug_column(&format!(
        "SELECT op_id FROM decisions WHERE proposal = '{}' AND decision = 'accept'",
        proposal
    ))
    .unwrap(/* t */)
    .first()
    .and_then(|s| Ulid::from_string(s).ok())
    .expect(/* t */ "the accept")
}

/// v0.6.24 (c): a closing written where the note was alive does not
/// reopen it where it is in the bin — the lapide rule of the v0.6.22,
/// «chi non l'ha vista non la muove», written for the half that closes.
/// Two devices: A deletes T; B, which has not seen that, accepts P2, a
/// correction of T (or corrects T with a `supersede`). Before, T came
/// back `superseded` — legible — on both, `verify` green. Now the lapide
/// stays, the other half lands as ever (the accepted proposal, the new
/// note), and no `supersedes` row names a note in the bin.
#[test]
fn a_closing_written_over_a_lapide_does_not_reopen_it() {
    // the accepted correction
    let (a, b) = two_devices("v0624-la-lapide-accetto");
    let t = note("Fabio lavora a Milano.");
    a.at(1);
    a.put_note(&t, "cli").unwrap(/* t */);
    let p2 = a.proposes(
        2,
        note("Fabio lavora a Torino."),
        ProposalMode::Supersede(t.id),
    );
    sync_all(&[&a, &b]);
    a.at(3);
    a.delete_note(&t.id, "cli").unwrap(/* t */);
    b.accepts(4, &p2);
    sync_all(&[&a, &b]);
    for (name, cell) in [("A", a.as_cell()), ("B", b.as_cell())] {
        assert_eq!(
            status_of(cell, &t.id),
            Status::Deleted,
            "{name}: the lapide stays"
        );
        assert_eq!(
            status_of(cell, &p2),
            Status::Active,
            "{name}: the accepted text lives, as a new note"
        );
        assert!(
            standing_supersedes(cell).is_empty(),
            "{name}: nothing corrects a note in the bin"
        );
        let report = cell.verify().unwrap(/* t */);
        assert!(report.ok(), "{name}: {:?}", report.mismatch);
    }

    // the `supersede` written blind
    let (a, b) = two_devices("v0624-la-lapide-supersede");
    let t = note("Fabio lavora a Milano.");
    a.at(1);
    a.put_note(&t, "cli").unwrap(/* t */);
    sync_all(&[&a, &b]);
    a.at(2);
    a.delete_note(&t.id, "cli").unwrap(/* t */);
    let mut n = note("Fabio lavora a Torino.");
    n.supersedes = vec![t.id];
    b.at(3);
    b.supersede(&t.id, &n, None, "cli").unwrap(/* t */);
    sync_all(&[&a, &b]);
    for (name, cell) in [("A", a.as_cell()), ("B", b.as_cell())] {
        assert_eq!(
            status_of(cell, &t.id),
            Status::Deleted,
            "{name}: the lapide stays"
        );
        assert_eq!(
            status_of(cell, &n.id),
            Status::Active,
            "{name}: the new note lives"
        );
        assert!(
            standing_supersedes(cell).is_empty(),
            "{name}: nothing corrects a note in the bin"
        );
        let report = cell.verify().unwrap(/* t */);
        assert!(report.ok(), "{name}: {:?}", report.mismatch);
    }

    // and a LOCAL creation over the lapide answers the words of the rule
    let err = b
        .supersede(&t.id, &note("Fabio lavora a Genova."), None, "cli")
        .unwrap_err();
    match err {
        CellError::Invalid(words) => {
            assert!(words.contains("the lapide stays"), "{words}")
        }
        other => panic!("a correction of a note in the bin must be refused: {other:?}"),
    }
}

/// v0.6.24: the declared list is not a second writer of the row. T is in
/// the bin; T2, which declares `supersedes: [T]`, corrects it blindly: the
/// closing is held, no row (above). Then T2 is written again as it is —
/// the backfill of a device, or a rebuild of T2 alone: its `put` used to
/// write the row from the DECLARED list, and the link of a held closing
/// came back — in the reconstruction (T first: it takes the row; T2
/// after: it puts it back), never in the live cell. The pair has a
/// `supersede` operation: the row is the old side's word alone.
#[test]
fn the_declared_list_does_not_write_the_row_of_a_held_closing() {
    let (a, b) = two_devices("v0624-la-lista-dichiarata");
    let t = note("Fabio lavora a Milano.");
    a.at(1);
    a.put_note(&t, "cli").unwrap(/* t */);
    sync_all(&[&a, &b]);
    a.at(2);
    a.delete_note(&t.id, "cli").unwrap(/* t */);
    let mut t2 = note("Fabio lavora a Torino.");
    t2.supersedes = vec![t.id];
    b.at(3);
    b.supersede(&t.id, &t2, None, "cli").unwrap(/* t */);
    sync_all(&[&a, &b]);
    // T2 again as it is, with its declared list, from both devices
    a.at(4);
    let again = a.get(&t2.id).unwrap(/* t */);
    assert_eq!(again.supersedes, vec![t.id], "the claim stays in the note");
    a.put_note(&again, "cli").unwrap(/* t */);
    b.at(5);
    b.put_note(&b.get(&t2.id).unwrap(/* t */), "cli").unwrap(/* t */);
    sync_all(&[&a, &b]);

    for (name, cell) in [("A", a.as_cell()), ("B", b.as_cell())] {
        assert_eq!(
            status_of(cell, &t.id),
            Status::Deleted,
            "{name}: the lapide stays"
        );
        assert_eq!(
            status_of(cell, &t2.id),
            Status::Active,
            "{name}: the new note lives"
        );
        assert!(
            standing_supersedes(cell).is_empty(),
            "{name}: nothing corrects a note in the bin: {:?}",
            standing_supersedes(cell)
        );
        let (rebuilt, _) = cell.rematerialize_for_test().unwrap(/* t */);
        assert_eq!(
            cell.replicated_digest().unwrap(/* t */),
            rebuilt,
            "{name}: the live state is not what the set derives object by object"
        );
        let report = cell.verify().unwrap(/* t */);
        assert!(report.ok(), "{name}: {:?}", report.mismatch);
    }
}

/// v0.6.24 (d): a write over a lapide brings the note back to the state it
/// had BEFORE the lapide, derived from the set — never a state computed
/// from its confidence. In three steps on one device: the user puts T in
/// quarantine, deletes it, rewrites its body over the lapide. Before, T
/// came back `active`: out of the quarantine with no decision after its
/// entry (M3, found by the judge entered in the fleet). An `external`
/// note went back to the quarantine already, by its own computed word.
#[test]
fn a_write_over_a_lapide_brings_the_note_back_to_the_state_it_had() {
    let (_d, cell) = cell();
    let t = note("Fabio lavora a Milano.");
    cell.put_note(&t, "cli").unwrap(/* t */);
    cell.set_status(&t.id, Status::Quarantined, "cli")
        .unwrap(/* t */);
    cell.delete_note(&t.id, "cli").unwrap(/* t */);
    cell.patch_note(
        &t.id,
        &NotePatch {
            body: Some("Fabio lavora a Torino.".into()),
            ..Default::default()
        },
        "cli",
    )
    .unwrap(/* t */);
    let back = cell.get(&t.id).unwrap(/* t */);
    assert_eq!(
        back.status,
        Status::Quarantined,
        "where the user had put it"
    );
    assert_eq!(back.body, "Fabio lavora a Torino.", "the write landed");
    let report = cell.verify().unwrap(/* t */);
    assert!(report.ok(), "mismatch: {:?}", report.mismatch);

    // an active note comes back active, under a redundant lapide too
    let u = note("Fabio corre la maratona.");
    cell.put_note(&u, "cli").unwrap(/* t */);
    cell.delete_note(&u.id, "cli").unwrap(/* t */);
    cell.delete_note(&u.id, "cli").unwrap(/* t */);
    cell.patch_note(
        &u.id,
        &NotePatch {
            body: Some("Fabio corre la mezza maratona.".into()),
            ..Default::default()
        },
        "cli",
    )
    .unwrap(/* t */);
    assert_eq!(cell.get(&u.id).unwrap(/* t */).status, Status::Active);
    let report = cell.verify().unwrap(/* t */);
    assert!(report.ok(), "mismatch: {:?}", report.mismatch);
}

/// v0.7.0.2: a reviewer's decision leaves `verify` green. Its metadata rides
/// in the operation as JSON; the state used to keep it in the order the
/// write built it, the replay in the canonical order of the stored payload —
/// two states for one log, as soon as `serde_json` keeps the order of its
/// maps (cedar-policy turns that on for the whole workspace since 0.7.0).
#[test]
fn a_reviewers_decision_leaves_verify_green() {
    let (_dir, cell) = cell();
    let id = propose(&cell, "Il server usa OAuth 2.1").id.unwrap(/* t */);
    let input = DecisionInput {
        action: DecisionAction::Accept { edited: None },
        reason: Some("A stable fact the user stated".into()),
        review: Some(engramma_core::cell::proposals::ReviewMeta {
            reviewer: "local".into(),
            model: None,
            prompt_hash: "a3b3df6091891f53c1800063c13edcacfd573f5f73bee4e7e80ba0d40883911e".into(),
            confidence: 0.9,
        }),
    };
    cell.decide_as_the_engine_for_test(&id, &input, "reviewer:local")
        .unwrap(/* t */);
    let report = cell.verify().unwrap(/* t */);
    assert!(
        report.ok(),
        "verify after a reviewer's decision: {report:?}"
    );
}

/// v0.7.0.2: a cell an engine of 0.7.0 wrote holds the reviewer's metadata
/// in the order the write built it — a red `verify`, and a digest the other
/// copies do not share. The first open for writing puts it in the canonical
/// form, in the queue and in the registry, and `verify` is green again.
#[test]
fn the_first_open_for_writing_mends_a_reviewers_metadata_of_0_7_0() {
    let (dir, cell) = cell();
    let id = propose(&cell, "Il server usa OAuth 2.1").id.unwrap(/* t */);
    let input = DecisionInput {
        action: DecisionAction::Accept { edited: None },
        reason: Some("A stable fact the user stated".into()),
        review: Some(engramma_core::cell::proposals::ReviewMeta {
            reviewer: "local".into(),
            model: None,
            prompt_hash: "a3b3".into(),
            confidence: 0.9,
        }),
    };
    cell.decide_as_the_engine_for_test(&id, &input, "reviewer:local")
        .unwrap(/* t */);
    let digest = cell.replicated_digest().unwrap(/* t */);
    drop(cell);
    // the row as 0.7.0 wrote it: the order of the `json!` that built it
    let path = dir.path().join("c.sqlite");
    let old = r#"{"name":"local","model":null,"prompt_hash":"a3b3","confidence":0.9}"#;
    {
        let conn = rusqlite::Connection::open(&path).unwrap(/* t */);
        let n = conn
            .execute("UPDATE proposals SET review_json = ?1 WHERE review_json IS NOT NULL", [old])
            .unwrap(/* t */)
            + conn
                .execute("UPDATE decisions SET review_json = ?1 WHERE review_json IS NOT NULL", [old])
                .unwrap(/* t */);
        assert_eq!(n, 2, "a queue row and a registry row carry the metadata");
    }
    let cell = Cell::open_unjudged(&path).unwrap(/* t */);
    let report = cell.verify().unwrap(/* t */);
    assert!(
        report.ok(),
        "verify after the first open for writing: {report:?}"
    );
    assert_eq!(
        cell.replicated_digest().unwrap(/* t */),
        digest,
        "the digest every copy shares"
    );
}

#[test]
fn confirmed_external_is_refused_before_queue_and_after_reopen() {
    let (dir, db) = cell();
    let mut ext = note("Originale del fornitore");
    ext.confidence = Confidence::External;
    ext.status = Status::Quarantined;
    db.put_note(&ext, "import").unwrap();
    db.confirm(&ext.id, "user@cli").unwrap();
    let before = db.ops().unwrap().len();
    let input = ProposalInput {
        note: note("Riscrittura"),
        mode: ProposalMode::Supersede(ext.id),
        client: None,
        reason: None,
    };
    assert!(
        matches!(db.propose(&input,"mcp:claude",&Default::default()), Err(CellError::Invalid(m)) if m.contains("external source"))
    );
    drop(db);
    let db = Cell::open_unjudged(&dir.path().join("c.sqlite")).unwrap();
    assert_eq!(db.ops().unwrap().len(), before);
    assert_eq!(db.get(&ext.id).unwrap().status, Status::Active);
    assert!(db.proposals(&Default::default()).unwrap().is_empty());
}
