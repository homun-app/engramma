// SPDX-License-Identifier: Apache-2.0

//! v0.7.7b: **editing a note after a search built the graph removes each
//! of its base edges once.** `drop_note_edges` used to count a base edge
//! twice (once per direction): `live_edges` went below zero — a panic in
//! debug, a wrapped counter in release — and the source node's degree
//! dropped by three instead of one. The documents correction rewrites a
//! passage right after a search, which is how it surfaced.

mod common;

use engramma_core::format::{At, Lang, Note, NoteType};
use engramma_core::{Cell, Confidence, NotePatch, Status};
use time::OffsetDateTime;
use ulid::Ulid;

fn note(id: u16, body: &str) -> Note {
    let at = At(OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap(/* t */));
    Note {
        id: Ulid::from_string(&format!("01{:024}", id)).unwrap(/* t */),
        note_type: NoteType::Fact,
        title: None,
        body: body.to_string(),
        tags: vec![],
        scope: None,
        lang: Some(Lang::En),
        source: "user".into(),
        confidence: Confidence::Stated,
        status: Status::Active,
        valid_from: None,
        valid_to: None,
        supersedes: vec![],
        created_at: at,
        updated_at: at,
        extensions: vec![],
    }
}

#[test]
fn editing_a_note_after_the_graph_is_built_keeps_the_edge_count() {
    let dir = common::test_dir();
    let c = Cell::create_unjudged(&dir.path().join("graph.sqlite"), "p", "g").unwrap(/* t */);
    let n = note(
        1,
        "Gaia works with [[Orion]] and [[Claudio]] on the release.",
    );
    c.put_note(&n, "user").unwrap(/* t */);

    let (_, (_, before, _)) = c.build_graph().unwrap(/* t */);
    assert!(before > 0, "the note's links make edges");

    for round in 0..3 {
        let body = format!("Gaia works with [[Orion]] and [[Claudio]] on release {round}.");
        c.patch_note(&n.id, &NotePatch { body: Some(body), ..Default::default() }, "user")
            .unwrap(/* t */);
        let (_, (_, after, _)) = c.build_graph().unwrap(/* t */);
        assert_eq!(after, before, "same links, same edges (round {round})");
    }
}
