// SPDX-License-Identifier: Apache-2.0

//! v0.7.0 (tappa 3): the GOLDEN CELL of the v0.6.24, written by THAT
//! engine (`examples/make_golden_cell_v0624.rs`, run on the tag
//! `v0.6.24-beta.1`; synthetic data only): an installation as the
//! v0.6.24 left it — the person's notes, an host agent's, the proposals of
//! an MCP tool in the queue, a correction, a conflict copy, a lapide —
//! under NO registry of grants. Opened by today's engine through the
//! factory, it is the migration of an existing installation in one cell:
//! the first open for writing rebuilds under rules 13 and arms the judge;
//! the era opens AFTER everything written before, so nothing of the past
//! is judged and the queue is intact; from then on the grants govern.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use engramma_core::cell::proposals::{ProposalInput, ProposalMode, ProposeContext};
use engramma_core::format::{At, Note, NoteType};
use engramma_core::grants::{ActBody, Action};
use engramma_core::hlc::HlcClock;
use engramma_core::{
    Cell, CellError, Confidence, DERIVED_RULES, RootCells, RootGrants, Status, Subject,
};
use time::OffsetDateTime;

use common::TestDevice;

/// The golden's clock (the generator's `K`): its operations live at
/// `K + 1 … K + 500`.
const K: u64 = 1_800_400_000_000;

fn note(body: &str) -> Note {
    let t = At(OffsetDateTime::from_unix_timestamp(1_810_000_000).unwrap(/* fixed */));
    Note {
        id: engramma_core::id::new_ulid().unwrap(/* t */),
        note_type: NoteType::Fact,
        title: None,
        body: body.to_string(),
        tags: vec![],
        scope: None,
        lang: Some(engramma_core::Lang::It),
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

/// What a person sees: every note's state and text, every queue row.
fn rows_of(cell: &Cell) -> Vec<String> {
    let mut rows = cell
        .debug_column("SELECT id || '|' || status || '|' || body FROM notes ORDER BY id")
        .unwrap(/* t */);
    rows.extend(
        cell.debug_column(
            "SELECT 'queue ' || note_id || '|' || state || '|' || COALESCE(decided_by, '')
             FROM proposals ORDER BY note_id",
        )
        .unwrap(/* t */),
    );
    rows
}

#[test]
fn the_v0624_golden_opens_under_the_judge_and_keeps_its_queue() {
    let dir = common::test_dir();
    let root = dir.path();
    let cells = root.join("cells");
    std::fs::create_dir_all(&cells).unwrap(/* t */);
    let path = cells.join("memoria.sqlite");
    std::fs::copy(
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/v0624.sqlite"),
        &path,
    )
    .unwrap(/* t */);

    // what the v0.6.24 left: derived under its rules, awaiting today's
    let audit = Cell::open_as_is(&path).unwrap(/* t */);
    let report = audit.verify().unwrap(/* t */);
    assert!(
        report.ok(),
        "the golden verifies as it is: {:?}",
        report.mismatch
    );
    assert_eq!(report.derived_with_rules, 12, "the v0.6.24 wrote the row");
    assert!(
        report.awaits_catch_up(),
        "and today's engine owes it the rebuild"
    );
    let before = rows_of(&audit);
    assert_eq!(
        audit
            .debug_column("SELECT CAST(COUNT(*) AS TEXT) FROM proposals WHERE state = 'pending'")
            .unwrap(/* t */),
        vec!["4".to_string()],
        "three proposals of the tool and the agent's conflict copy wait in the queue"
    );
    assert_eq!(
        audit
            .debug_column("SELECT CAST(COUNT(*) AS TEXT) FROM ops WHERE actor = 'mcp:claude'")
            .unwrap(/* t */),
        vec!["5".to_string()],
        "the tool's five proposals are there, signed as they always were"
    );
    drop(audit);

    // the upgrade: the root gets its registry and its era — the clock of
    // the root is AFTER everything the golden wrote, as the day of the
    // upgrade is after every day before it
    let wall = Arc::new(AtomicU64::new(K + 10_000));
    let clock = {
        let w = Arc::clone(&wall);
        move || w.load(Ordering::SeqCst)
    };
    let device = TestDevice::new();
    let grants = RootGrants::open_with_clock(root, &device, clock).unwrap(/* t */);
    let era = grants
        .registry
        .lock()
        .unwrap(/* t */)
        .set()
        .unwrap(/* t */)
        .era_ms
        .map(|e| e.to_string())
        .unwrap_or_default();
    assert!(
        era.parse::<u64>().unwrap() > K + 500,
        "the era opens after the past: {era}"
    );

    // the factory: the first open for writing rebuilds (rules 13) and
    // arms the judge — the cell follows the registry at once
    let cell = RootCells::new(root, grants.handle.as_judge())
        .open(&path)
        .unwrap(/* t */);
    let meta = cell.meta().unwrap(/* t */);
    assert_eq!(
        meta.get("derived_rules").map(String::as_str),
        Some(&*DERIVED_RULES.to_string()),
        "derived under today's rules"
    );
    assert_eq!(meta.get("grants_cell").map(String::as_str), Some("memoria"));
    assert!(meta.contains_key("grants_set") && meta.contains_key("grants_era"));
    assert!(!meta.contains_key("grants_owed"), "nothing is owed");
    // the past is as it was: nothing below the era is judged
    assert_eq!(
        rows_of(&cell),
        before,
        "the migration moves nothing of the past"
    );
    // the state is a function of the operations and of the acts: the copy
    // equals its reconstruction under the judge, and the audit is green
    let (rebuilt, _) = cell.rematerialize_for_test().unwrap(/* t */);
    assert_eq!(rebuilt, cell.replicated_digest().unwrap(/* t */));
    let report = cell.verify().unwrap(/* t */);
    assert!(report.ok() && !report.grants_owed, "{:?}", report.mismatch);

    // the audit opened as it is sees the new rules and the projection
    let audit = Cell::open_as_is(&path).unwrap(/* t */);
    assert_eq!(
        audit.verify().unwrap(/* t */).derived_with_rules,
        DERIVED_RULES
    );
    drop(audit);

    // «gestisci i permessi»: the basic concession revoked — the past
    // stays, and from now on the host agent holds nothing
    let basic = grants
        .registry
        .lock()
        .unwrap(/* t */)
        .set()
        .unwrap(/* t */)
        .grants
        .iter()
        .find(|g| g.subject == Subject::HostAll)
        .map(|g| g.id.clone())
        .expect(/* the era */ "the basic concession");
    wall.store(K + 20_000, Ordering::SeqCst);
    grants
        .registry
        .lock()
        .unwrap(/* t */)
        .append(
            ActBody::Revoca {
                subject: "host:*".into(),
                cell: None,
                grant: Some(basic),
                note: "gestisci i permessi".into(),
            },
            &device,
        )
        .unwrap(/* t */);
    grants.handle.mark_dirty();
    cell.follow_grants().unwrap(/* t */);
    assert_eq!(
        rows_of(&cell),
        before,
        "a revoca of today moves nothing of the past"
    );
    cell.inject_clock(HlcClock::new("memoria000000x", {
        let w = Arc::clone(&wall);
        move || w.load(Ordering::SeqCst)
    }))
    .unwrap(/* t */);
    let err = cell.put_note(&note("dopo"), "homun:story").unwrap_err();
    assert!(matches!(err, CellError::NotGranted { .. }), "{err:?}");

    // the tool is linked — its identity is a key; its label the actor it
    // already signed with — and the person grants it `proponi`: the
    // proposals of BEFORE the linking are not re-derived (they are below
    // the era), the queue is whole, and a new one lands
    wall.store(K + 30_000, Ordering::SeqCst);
    let tool = grants
        .registry
        .lock()
        .unwrap(/* t */)
        .link_tool("claude", "stdio", None, None, &device)
        .unwrap(/* t */);
    assert_eq!(tool.actor, "mcp:claude");
    grants
        .registry
        .lock()
        .unwrap(/* t */)
        .append(
            ActBody::Concedi {
                subject: tool.id.clone(),
                cell: Some("memoria".into()),
                actions: vec![Action::Leggi, Action::Proponi],
                until_ms: None,
                seen: vec![],
                answers: None,
                note: "collegato dopo l'aggiornamento".into(),
            },
            &device,
        )
        .unwrap(/* t */);
    grants.handle.mark_dirty();
    cell.follow_grants().unwrap(/* t */);
    assert_eq!(
        rows_of(&cell),
        before,
        "the linking names the tool: its operations of before the era owe nothing"
    );
    let out = cell
        .propose(
            &ProposalInput {
                note: note("Fabio ha un cane di nome Ettore."),
                mode: ProposalMode::New,
                client: Some("claude-desktop 1.2".into()),
                reason: Some("l'utente l'ha detto".into()),
            },
            "mcp:claude",
            &ProposeContext::default(),
        )
        .unwrap(/* t */);
    assert!(matches!(out.status, engramma_core::ProposalStatus::Pending));
    let report = cell.verify().unwrap(/* t */);
    assert!(report.ok(), "{:?}", report.mismatch);
}

/// v0.7.0 (the corrective step): the golden of the v0.6.24 WITH THE STALE
/// ROW (`examples/make_golden_cell_v0624_chiusura.rs`, run on the tag
/// `v0.6.24-beta.1`; synthetic data): the story of the defect that phase
/// declared (the hunt's seed `16922671521162889620`) — a note closed by an
/// accepted correction; the compaction on the closing, with its copy
/// file; above the cut the person puts the note in quarantine, then
/// purges the correction. The v0.6.24 left the note with the closing of a
/// note that no longer exists, and its own `verify` was red: the file the
/// purge scrubbed says the note open. The audit opened as it is still
/// names that row; the first open for writing rebuilds every note under
/// rules 13 — and the closing is gone, the person's word stays, `verify`
/// is green. Under the rules of `775a870` the rebuild wrote the stale
/// row again, and the audit stayed red: the proof that the correction
/// enters the rules 13 without a version of its own.
#[test]
fn the_v0624_cell_with_the_stale_closing_is_rebuilt_and_verifies() {
    let dir = common::test_dir();
    let cells = dir.path().join("cells");
    std::fs::create_dir_all(&cells).unwrap(/* t */);
    let path = cells.join("v0624-chiusura.sqlite");
    let golden = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden");
    std::fs::copy(format!("{golden}/v0624-chiusura.sqlite"), &path).unwrap(/* t */);
    // the copy file, under the name the cell's rows give it
    std::fs::copy(
        format!("{golden}/v0624-chiusura-snap-5.sqlite"),
        cells.join("v0624-chiusura-snap-5.sqlite"),
    )
    .unwrap(/* t */);
    // the golden's note `1` (`01` + sixteen zeros + eight digits)
    let target = ulid::Ulid::from_string("01000000000000000000000001").unwrap(/* t */);
    let row = |cell: &Cell| {
        let note = cell.get(&target).unwrap(/* t */);
        (note.status, note.valid_to)
    };

    // what the v0.6.24 left: the stale row, an audit that names it
    let audit = Cell::open_as_is(&path).unwrap(/* t */);
    let (status, closing) = row(&audit);
    assert_eq!(status, Status::Quarantined);
    assert!(
        closing.is_some(),
        "the closing of a note that no longer exists: the stale row"
    );
    let report = audit.verify().unwrap(/* t */);
    assert_eq!(report.derived_with_rules, 12, "the v0.6.24 wrote the row");
    assert!(
        report.awaits_catch_up(),
        "and today's engine owes it the rebuild"
    );
    assert!(
        !report.ok(),
        "as the v0.6.24 left it, the cell does not verify: {:?}",
        report.mismatch
    );
    drop(audit);

    // the upgrade: the first open for writing rebuilds every note
    let cell = Cell::open_bare(&path).unwrap(/* t */);
    assert_eq!(
        cell.meta().unwrap(/* t */).get("derived_rules").map(String::as_str),
        Some(&*DERIVED_RULES.to_string()),
        "derived under today's rules"
    );
    assert_eq!(
        row(&cell),
        (Status::Quarantined, None),
        "the person's word stays, the closing went with its closer"
    );
    let report = cell.verify().unwrap(/* t */);
    assert!(report.ok(), "{:?}", report.mismatch);
    // the copy file was never touched by the rebuild: the TAIL says the
    // word, where the purge is
    let raw = rusqlite::Connection::open(cells.join("v0624-chiusura-snap-5.sqlite"))
        .unwrap(/* t */);
    raw.pragma_update(None, "query_only", "ON")
        .unwrap(/* t */);
    let in_the_file: (String, Option<String>) = raw
        .query_row(
            "SELECT status, valid_to FROM notes WHERE id = ?1",
            [target.to_string()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap(/* t */);
    assert_eq!(in_the_file, ("active".to_string(), None));
}
