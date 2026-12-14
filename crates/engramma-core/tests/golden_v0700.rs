// SPDX-License-Identifier: Apache-2.0

//! v0.7.0 (the fine fase): the GOLDEN CELL WITH CONCESSIONS
//! (`tests/golden/v0700.sqlite`), written by the engine of the v0.7.0
//! (`examples/make_golden_cell_v0700.rs`; synthetic data only) — the first
//! cell whose state is a function of its operations **and of the acts of
//! the grants** (DESIGN § 8.7). The projection of the acts travels in the
//! file (`grant_acts`, `meta.grants_*`), so the audit of the file alone
//! replays the same state; every version to come opens it, verifies it and
//! finds the facts below (DESIGN § 8: each phase that changes the
//! derivation adds its own golden and never touches the old ones).
//!
//! The story: the person's notes, an host actor's under the basic
//! concession, a linked tool's notes written while it held `write`; then
//! the person restricted the tool to `propose` and revoked it, while
//! another device — offline — kept writing in its name. What that device
//! wrote is judged here at each operation's instant: a proposal in
//! quarantine (accepted since: active), a correction that waits, a patch
//! and a delete without effect, two writes no row shows.

mod common;

use engramma_core::{Cell, DERIVED_RULES};
use std::path::{Path, PathBuf};
use ulid::Ulid;

fn golden() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/v0700.sqlite")
}

/// The deterministic note id of the golden's note `i`.
fn nid(i: u32) -> Ulid {
    Ulid::from_string(&format!("01{}{:08}", "0".repeat(16), i)).unwrap(/* the golden's own ids */)
}

/// The golden, under the name the grants know it by (a cell is named by
/// its file's stem), in a folder of ours.
fn a_copy(dir: &tempfile::TempDir) -> PathBuf {
    let path = dir.path().join("memoria.sqlite");
    std::fs::copy(golden(), &path).expect(/* t */ "the copy");
    path
}

fn bytes_of(path: &Path) -> String {
    blake3::hash(&std::fs::read(path).expect(/* t */ "the file"))
        .to_hex()
        .to_string()
}

fn column(cell: &Cell, sql: &str) -> Vec<String> {
    cell.debug_column(sql).expect(/* t */ "the read")
}

fn status_of(cell: &Cell, i: u32) -> String {
    column(
        cell,
        &format!("SELECT status FROM notes WHERE id = '{}'", nid(i)),
    )
    .first()
    .cloned()
    .unwrap_or_else(|| "<no row>".into())
}

fn body_of(cell: &Cell, i: u32) -> String {
    column(
        cell,
        &format!("SELECT body FROM notes WHERE id = '{}'", nid(i)),
    )
    .first()
    .cloned()
    .unwrap_or_else(|| "<no row>".into())
}

/// The facts of the golden: whose notes are there and how they stand,
/// what the held writes left, the queue, the log, the projection.
fn the_facts(cell: &Cell) {
    // the notes: the person's, the host agent's, the tool's first two
    // (written while it held `write`), the accepted proposal — active;
    // the correction that arrived as a proposal — in quarantine
    for i in 1..=5_u32 {
        assert_eq!(
            status_of(cell, i),
            "active",
            "note {i} is there, active (v0700)"
        );
    }
    assert_eq!(
        status_of(cell, 6),
        "quarantined",
        "the correction waits in the quarantine (v0700)"
    );
    assert_eq!(
        status_of(cell, 7),
        "<no row>",
        "the write made after the revoca has no row (v0700)"
    );
    // the bodies: the writes the grants held changed nothing
    assert_eq!(
        body_of(cell, 3),
        "Fabio ha corso la mezza maratona di Milano."
    );
    assert_eq!(body_of(cell, 4), "Fabio preferisce il tè al caffè.");
    assert_eq!(body_of(cell, 5), "Fabio va in bici al lavoro.");
    assert_eq!(body_of(cell, 6), "Fabio ha corso la maratona di Roma.");
    // whose hand: the sources
    assert_eq!(
        column(cell, "SELECT source FROM notes ORDER BY id"),
        vec![
            "user@cli",
            "homun:story",
            "mcp:claude",
            "mcp:claude",
            "mcp:claude",
            "mcp:claude"
        ]
        .into_iter()
        .map(str::to_string)
        .collect::<Vec<_>>()
    );
    // the queue: the person accepted the first proposal, the correction waits
    assert_eq!(
        column(
            cell,
            "SELECT 'queue ' || note_id || '|' || mode || '|' || state || '|' \
             || COALESCE(decided_by, '') FROM proposals ORDER BY note_id"
        ),
        vec![
            format!("queue {}|new|accepted|user@cli", nid(5)),
            format!("queue {}|supersede|pending|", nid(6)),
        ],
        "the queue of the golden (v0700)"
    );
    // the log holds every operation of the tool, the held ones too: the
    // text never leaves the log
    let kinds = column(
        cell,
        "SELECT kind FROM ops WHERE actor = 'mcp:claude' ORDER BY seq",
    );
    assert_eq!(
        kinds,
        vec![
            "put_note",
            "put_note",
            "put_note",
            "supersede",
            "patch_note",
            "delete_note",
            "put_note",
            "patch_note"
        ]
        .into_iter()
        .map(str::to_string)
        .collect::<Vec<_>>()
    );
    // the old side of the correction is still the active one: no closing
    assert_eq!(
        column(cell, "SELECT CAST(COUNT(*) AS TEXT) FROM supersedes"),
        vec!["0".to_string()],
        "a correction that waits closes nothing (v0700)"
    );
    // the projection: the five acts that touch the cell — the era's
    // concession, the linking, the concession, the restriction, the revoca
    assert_eq!(
        column(cell, "SELECT CAST(COUNT(*) AS TEXT) FROM grant_acts"),
        vec!["5".to_string()]
    );
    let meta = cell.meta().expect(/* t */ "the meta");
    assert_eq!(meta.get("grants_cell").map(String::as_str), Some("memoria"));
    assert!(meta.contains_key("grants_set") && meta.contains_key("grants_era"));
    assert!(!meta.contains_key("grants_owed"), "nothing is owed");
}

/// The golden opens as it is, verifies, holds its facts; the state is the
/// whole replay's under the acts the file holds; and an audit writes
/// nothing.
#[test]
fn the_v0700_golden_opens_verifies_and_holds_its_facts() {
    let dir = common::test_dir();
    let path = a_copy(&dir);
    let before = bytes_of(&path);
    {
        let cell = Cell::open_as_is(&path).expect(/* t */ "opens as it is");
        let report = cell.verify().expect(/* t */ "verify");
        assert!(
            report.ok() && !report.grants_owed,
            "the golden verifies on today's engine: {:?}",
            report.mismatch
        );
        assert_eq!(
            report.derived_with_rules, 13,
            "the v0.7.0 wrote the row under rules 13"
        );
        assert!(
            report.awaits_catch_up(),
            "rules moved to {DERIVED_RULES}: the golden awaits catch-up when opened as is"
        );
        // the state is a function of the operations and of the acts: the
        // reconstruction, seeded with the file's own projection, equals
        // the copy
        let (rebuilt, _) = cell.rematerialize_for_test().expect(/* t */ "the oracle");
        assert_eq!(
            rebuilt,
            cell.replicated_digest().expect(/* t */ "the digest"),
            "the state is the whole replay's"
        );
        the_facts(&cell);
    }
    assert_eq!(bytes_of(&path), before, "an audit writes nothing");
    assert!(
        !dir.path().join("memoria.sqlite-wal").exists(),
        "and leaves no WAL behind"
    );
}

/// The acts the file holds are signed and covered by the fingerprint: a
/// row changed under it is a tampered projection, and the audit names it
/// instead of replaying under acts nobody signed.
#[test]
fn a_tampered_projection_of_the_v0700_golden_is_named_by_the_audit() {
    let dir = common::test_dir();
    let path = a_copy(&dir);
    {
        let conn = rusqlite::Connection::open(&path).expect(/* t */ "the file");
        // a concession that says something else than what was signed —
        // still a valid act, and not the one the device signed
        let changed = conn
            .execute(
                "UPDATE grant_acts SET body_json = replace(body_json, 'cancella', 'leggi') \
                 WHERE body_json LIKE '%cancella%'",
                [],
            )
            .expect(/* t */ "the change");
        assert!(
            changed >= 1,
            "the golden holds a concession with `cancella`"
        );
    }
    let cell = Cell::open_as_is(&path).expect(/* t */ "opens as it is");
    let report = cell.verify().expect(/* t */ "verify");
    assert!(
        !report.ok(),
        "a projection changed under its fingerprint does not verify"
    );
    assert!(
        report
            .mismatch
            .as_deref()
            .is_some_and(|m| m.contains("projection of the grants")),
        "and the audit says what it sees: {:?}",
        report.mismatch
    );
}
