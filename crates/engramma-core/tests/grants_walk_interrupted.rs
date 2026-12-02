// SPDX-License-Identifier: Apache-2.0

//! v0.7.0 (tappa 3): the walk of the grants can be INTERRUPTED — the
//! process dies while the cell re-derives the objects a new act names. What
//! the cell owes sits in `meta.grants_owed` until the walk is over: the
//! audit says so (`VerifyReport::awaits_catch_up`) instead of a mute red,
//! and the next writer finishes the walk. The injection is the environment
//! variable of `catch_up_interrupted.rs` (`ENGRAMMA_TEST_CATCH_UP_STOP_AFTER`,
//! read by `rebuild_the_projection`), which is why this proof lives in a
//! binary of its own.

mod common;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use engramma_core::format::{At, Lang, Note, NoteType};
use engramma_core::grants::{ActBody, Action};
use engramma_core::hlc::HlcClock;
use engramma_core::{
    Cell, Confidence, DERIVED_RULES, GrantRegistry, PolicyHandle, RootCells, Status, ToolKey,
};
use time::OffsetDateTime;

use common::TestDevice;

const T0: u64 = 1_800_400_000_000;
const STOP_AFTER: &str = "ENGRAMMA_TEST_CATCH_UP_STOP_AFTER";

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

fn statuses(cell: &Cell) -> Vec<String> {
    let mut s: Vec<String> = cell
        .debug_column("SELECT status FROM notes")
        .unwrap(/* t */)
        .into_iter()
        .filter(|s| s == "active" || s == "quarantined")
        .collect();
    s.sort();
    s
}

/// The process dies after the first object of the walk: the cell says it
/// owes the rest, the audit explains the red, and the next writer finishes.
#[test]
fn an_interrupted_walk_of_the_grants_is_resumed_by_the_next_writer() {
    assert!(
        std::env::var(STOP_AFTER).is_err(),
        "the injection starts unset"
    );
    let dir = common::test_dir();
    let root = dir.path();
    let wall = Arc::new(AtomicU64::new(T0));
    let device = TestDevice::new();
    let registry = Arc::new(Mutex::new(
        GrantRegistry::open_with_clock(root, {
            let w = Arc::clone(&wall);
            move || w.load(Ordering::SeqCst)
        })
        .unwrap(/* t */),
    ));
    let load = {
        let registry = Arc::clone(&registry);
        move || registry.lock().unwrap(/* t */).policy()
    };
    let handle = Arc::new(
        PolicyHandle::with_clock(
            &root.join("grants.db"),
            load,
            {
                let w = Arc::clone(&wall);
                move || w.load(Ordering::SeqCst)
            },
        )
        .unwrap(/* t */),
    );
    registry.lock().unwrap(/* t */).open_the_era(&device).unwrap(/* t */);
    handle.mark_dirty();
    let cells = RootCells::new(root, handle.as_judge());
    std::fs::create_dir_all(root.join("cells")).unwrap(/* t */);
    let cell = cells.open_bare(&cells.path("p")).unwrap(/* t */);
    cell.inject_clock(HlcClock::new("p000000000x", {
        let w = Arc::clone(&wall);
        move || w.load(Ordering::SeqCst)
    }))
    .unwrap(/* t */);
    assert_eq!(
        cell.meta().unwrap(/* t */).get("derived_rules").map(String::as_str),
        Some(&*DERIVED_RULES.to_string())
    );
    let tool: ToolKey = registry
        .lock()
        .unwrap(/* t */)
        .link_tool("t1", "stdio", None, None, &device)
        .unwrap(/* t */);
    wall.store(T0 + 1, Ordering::SeqCst);
    let granted = registry
        .lock()
        .unwrap(/* t */)
        .append(
            ActBody::Concedi {
                subject: tool.id.clone(),
                cell: Some("p".into()),
                actions: vec![Action::Scrivi, Action::Proponi],
                until_ms: None,
                seen: vec![],
                answers: None,
                note: String::new(),
            },
            &device,
        )
        .unwrap(/* t */);
    handle.mark_dirty();
    cell.follow_grants().unwrap(/* t */);
    // three notes of the tool, granted
    wall.store(T0 + 2, Ordering::SeqCst);
    let ids: Vec<ulid::Ulid> = (0..3)
        .map(|k| {
            let n = note(&format!("nota {k}"));
            cell.put_note(&n, &tool.actor).unwrap(/* t */);
            n.id
        })
        .collect();
    assert_eq!(statuses(&cell), vec!["active", "active", "active"]);
    // the person restricts the tool to `proponi` from a clock BEHIND the
    // writes (T0+1: the registry ticks its counter there), so the
    // restriction lands before them in the total order — and the walk is
    // cut after its first object
    wall.store(T0 + 1, Ordering::SeqCst);
    registry
        .lock()
        .unwrap(/* t */)
        .append(
            ActBody::Restringi {
                subject: tool.id.clone(),
                cell: Some("p".into()),
                grant: Some(granted.id.clone()),
                actions: vec![Action::Proponi],
                until_ms: None,
                note: String::new(),
            },
            &device,
        )
        .unwrap(/* t */);
    handle.mark_dirty();
    // SAFETY: this proof is alone in its binary (`RUST_TEST_THREADS` has
    // one test to run), as `catch_up_interrupted.rs`: the variable is the
    // test's own, set and removed around the one call that reads it
    unsafe {
        std::env::set_var(STOP_AFTER, "1");
    }
    let followed = cell.follow_grants();
    unsafe {
        std::env::remove_var(STOP_AFTER);
    }
    followed.unwrap(/* t */);
    // one note re-derived (a proposal), two still as the old set left them:
    // the walk is owed
    assert_eq!(
        statuses(&cell),
        vec!["active", "active", "quarantined"],
        "the walk stopped after its first object"
    );
    let audit = cell.verify().unwrap(/* t */);
    assert!(
        audit.awaits_catch_up() && audit.grants_owed,
        "the audit says the grants' walk is owed: {:?}",
        audit.mismatch
    );
    assert!(!audit.ok(), "and the state is not whole yet");
    // the next writer finishes the walk
    cell.follow_grants().unwrap(/* t */);
    assert_eq!(
        statuses(&cell),
        vec!["quarantined", "quarantined", "quarantined"]
    );
    let audit = cell.verify().unwrap(/* t */);
    assert!(audit.ok() && !audit.grants_owed, "{:?}", audit.mismatch);
    // the three are proposals, and the person decides them
    let queue = cell
        .debug_column("SELECT CAST(COUNT(*) AS TEXT) FROM proposals WHERE state = 'pending'")
        .unwrap(/* t */);
    assert_eq!(queue.first().map(String::as_str), Some("3"));
    for id in &ids {
        assert_eq!(
            cell.debug_column(&format!("SELECT status FROM notes WHERE id = '{id}'"))
                .unwrap(/* t */),
            vec!["quarantined".to_string()]
        );
    }
    // the tool, from now on, only proposes
    wall.store(T0 + 2_000, Ordering::SeqCst);
    let err = cell.put_note(&note("ancora"), &tool.actor).unwrap_err();
    assert!(
        matches!(err, engramma_core::CellError::NotGranted { .. }),
        "{err:?}"
    );
}
