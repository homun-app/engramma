// SPDX-License-Identifier: Apache-2.0

//! Stage 1 of the documents design: `document`/`passage` note types,
//! `CellKind` (`Memory` / `Documents`), cell-kind enforcement across local
//! writes and proposals, `ingest_op` convergence with `verify` diagnostics,
//! and `RootCells::create_documents` grants enforcement.

mod common;

use engramma_core::cell::ops::{OpKind, OpParts, make_op};
use engramma_core::cell::proposals::{ProposalInput, ProposalMode, ProposeContext};
use engramma_core::format::yaml::YamlValue;
use engramma_core::format::{At, Note, NoteType, ParseMode, parse};
use engramma_core::hlc::Hlc;
use engramma_core::{Cell, CellError, CellKind, Confidence, RootCells, RootGrants, Status};
use std::path::Path;
use time::OffsetDateTime;
use ulid::Ulid;

fn at() -> At {
    At(OffsetDateTime::from_unix_timestamp(1_810_000_000).unwrap(/* fixed */))
}

fn id(n: u32) -> Ulid {
    Ulid::from_string(&format!("01{}{:08}", "0".repeat(16), n)).unwrap(/* valid Crockford */)
}

fn make_note(n: u32, note_type: NoteType, title: Option<&str>, body: &str) -> Note {
    Note {
        id: id(n),
        note_type,
        title: title.map(str::to_string),
        body: body.to_string(),
        tags: vec![],
        scope: None,
        lang: Some(engramma_core::Lang::En),
        source: "file:orion-contract.pdf".into(),
        confidence: Confidence::Stated,
        status: Status::Active,
        valid_from: None,
        valid_to: None,
        supersedes: vec![],
        created_at: at(),
        updated_at: at(),
        extensions: vec![],
    }
}

#[test]
fn document_and_passage_round_trip_with_nested_extensions() {
    let mut doc = make_note(
        1,
        NoteType::Document,
        Some("Orion Contract"),
        "Pages: 12. Sections: Parties, Termination.\n",
    );
    doc.confidence = Confidence::External;
    doc.extensions = vec![
        (
            "x-blob".into(),
            YamlValue::Map(vec![
                ("hash".into(), YamlValue::Str("0123456789abcdef".into())),
                ("mime".into(), YamlValue::Str("application/pdf".into())),
                ("size".into(), YamlValue::Int(48_192)),
                ("pages".into(), YamlValue::Int(12)),
            ]),
        ),
        ("x-reader".into(), YamlValue::Str("pdf-text@1".into())),
        ("x-added-from".into(), YamlValue::Str("file".into())),
    ];

    let doc_md = doc.serialize().unwrap(/* t */);
    let doc_back = parse(&doc_md, ParseMode::Strict).unwrap(/* t */);
    assert_eq!(doc_back.note, doc);
    assert_eq!(Note::from_json(&doc.to_json()).unwrap(/* t */), doc);

    let mut passage = make_note(
        2,
        NoteType::Passage,
        None,
        "Either party may terminate with 30 days notice.\n\n## Relations\n- part_of:: [[Orion Contract]]\n",
    );
    passage.confidence = Confidence::External;
    passage.extensions = vec![
        (
            "x-anchor".into(),
            YamlValue::Map(vec![
                ("page".into(), YamlValue::Int(4)),
                (
                    "bbox".into(),
                    YamlValue::Seq(vec![
                        YamlValue::Float(0.1),
                        YamlValue::Float(0.25),
                        YamlValue::Float(0.88),
                        YamlValue::Float(0.42),
                    ]),
                ),
                ("locator".into(), YamlValue::Null),
                ("order".into(), YamlValue::Int(7)),
                (
                    "extra".into(),
                    YamlValue::Seq(vec![YamlValue::Map(vec![
                        ("page".into(), YamlValue::Int(5)),
                        ("order".into(), YamlValue::Int(8)),
                    ])]),
                ),
            ]),
        ),
        ("x-section".into(), YamlValue::Str("Termination".into())),
    ];

    let passage_md = passage.serialize().unwrap(/* t */);
    let passage_back = parse(&passage_md, ParseMode::Strict).unwrap(/* t */);
    assert_eq!(passage_back.note, passage);
    assert_eq!(Note::from_json(&passage.to_json()).unwrap(/* t */), passage);
}

#[test]
fn documents_cell_rejects_facts_and_memory_cell_rejects_passages_and_documents() {
    let dir = common::test_dir();
    let docs = Cell::create_documents(&dir.path().join("docs.sqlite"), "docs", "user@cli")
        .unwrap(/* t */);
    let mem = Cell::create_unjudged(&dir.path().join("mem.sqlite"), "mem", "user@cli")
        .unwrap(/* t */);

    // Open both cells to proposals so any refusal comes from the cell kind rule,
    // not from `write: off`.
    let open_policy = serde_json::json!({ "write": "propose" });
    docs.set_policy(open_policy.clone(), "user@cli").unwrap(/* t */);
    mem.set_policy(open_policy, "user@cli").unwrap(/* t */);

    let fact = make_note(
        10,
        NoteType::Fact,
        Some("Claudio"),
        "Claudio lives in Milan.",
    );
    let doc = make_note(11, NoteType::Document, Some("Orion Manual"), "Pages: 3.\n");
    let passage = make_note(
        12,
        NoteType::Passage,
        None,
        "Press the green button.\n\n## Relations\n- part_of:: [[Orion Manual]]\n",
    );

    // 1. Documents cell rejects `fact` via put_note, put_notes, supersede, and propose.
    let err = docs.put_note(&fact, "user@cli").unwrap_err();
    assert!(
        matches!(&err, CellError::Invalid(m) if m.contains("memory cell")),
        "expected Invalid naming memory cell, got: {err:?}"
    );
    let err = docs
        .put_notes(std::slice::from_ref(&fact), "user@cli")
        .unwrap_err();
    assert!(
        matches!(&err, CellError::Invalid(m) if m.contains("memory cell")),
        "put_notes on docs cell: {err:?}"
    );
    let err = docs
        .propose(
            &ProposalInput {
                note: fact.clone(),
                mode: ProposalMode::New,
                client: None,
                reason: Some("test".into()),
            },
            "mcp:claude",
            &ProposeContext::default(),
        )
        .unwrap_err();
    assert!(
        matches!(&err, CellError::Invalid(m) if m.contains("memory cell")),
        "propose on docs cell: {err:?}"
    );

    // Documents cell accepts `document` and `passage`, and rejects superseding with a `fact`.
    docs.put_notes(&[doc.clone(), passage.clone()], "user@cli")
        .unwrap(/* t */);
    let err = docs
        .supersede(&doc.id, &fact, None, "user@cli")
        .unwrap_err();
    assert!(
        matches!(&err, CellError::Invalid(m) if m.contains("memory cell")),
        "supersede on docs cell: {err:?}"
    );

    // 2. Memory cell rejects `document` and `passage` via put_note, put_notes, supersede, and propose.
    for bad in [&doc, &passage] {
        let err = mem.put_note(bad, "user@cli").unwrap_err();
        assert!(
            matches!(&err, CellError::Invalid(m) if m.contains("documents cell")),
            "put_note on memory cell for {:?}: {err:?}",
            bad.note_type
        );
        let err = mem
            .put_notes(std::slice::from_ref(bad), "user@cli")
            .unwrap_err();
        assert!(
            matches!(&err, CellError::Invalid(m) if m.contains("documents cell")),
            "put_notes on memory cell for {:?}: {err:?}",
            bad.note_type
        );
        let err = mem
            .propose(
                &ProposalInput {
                    note: bad.clone(),
                    mode: ProposalMode::New,
                    client: None,
                    reason: Some("test".into()),
                },
                "mcp:claude",
                &ProposeContext::default(),
            )
            .unwrap_err();
        assert!(
            matches!(&err, CellError::Invalid(m) if m.contains("documents cell")),
            "propose on memory cell for {:?}: {err:?}",
            bad.note_type
        );
    }

    // Memory cell accepts `fact` and rejects superseding it with a `passage`.
    mem.put_note(&fact, "user@cli").unwrap(/* t */);
    let err = mem
        .supersede(&fact.id, &passage, None, "user@cli")
        .unwrap_err();
    assert!(
        matches!(&err, CellError::Invalid(m) if m.contains("documents cell")),
        "supersede on memory cell: {err:?}"
    );

    assert!(docs.verify().unwrap(/* t */).ok());
    assert!(mem.verify().unwrap(/* t */).ok());
}

#[test]
fn passage_skips_body_entities_and_mentions_but_keeps_part_of_relation() {
    let dir = common::test_dir();
    let docs = Cell::create_documents(&dir.path().join("docs.sqlite"), "docs", "user@cli")
        .unwrap(/* t */);

    let mut doc = make_note(
        20,
        NoteType::Document,
        Some("Orion Contract"),
        "Pages: 4. Sections: Notice.\n",
    );
    doc.confidence = Confidence::External;
    doc.status = Status::Active;

    let mut passage = make_note(
        21,
        NoteType::Passage,
        None,
        "The meeting in [[Milano]] with [[Gaia]] defines the schedule.\n\
         \n\
         ## Relations\n\
         - part_of:: [[Orion Contract]]\n",
    );
    passage.confidence = Confidence::External;
    passage.status = Status::Active;

    // Human surface writes external `document` and `passage` as `active` in one batch.
    let report = docs
        .put_notes(&[doc.clone(), passage.clone()], "user@cli")
        .unwrap(/* t */);
    assert_eq!(report.created, 2);

    // An agent still cannot write an active `external` passage.
    let mut agent_passage = make_note(22, NoteType::Passage, None, "Injected text.\n");
    agent_passage.confidence = Confidence::External;
    agent_passage.status = Status::Active;
    assert!(docs.put_note(&agent_passage, "mcp:claude").is_err());

    // No entities created for `Milano` or `Gaia`.
    let entities = docs
        .debug_column("SELECT name FROM entities ORDER BY name")
        .unwrap(/* t */);
    assert!(
        !entities.iter().any(|e| e.eq_ignore_ascii_case("Milano")),
        "Milano must not become an entity: {entities:?}"
    );
    assert!(
        !entities.iter().any(|e| e.eq_ignore_ascii_case("Gaia")),
        "Gaia must not become an entity: {entities:?}"
    );
    assert!(
        entities.iter().any(|e| e == "Orion Contract"),
        "part_of destination must exist: {entities:?}"
    );

    // No `mentions` edges; `part_of` edge is present.
    let mentions = docs
        .debug_column("SELECT id FROM edges WHERE rel = 'mentions'")
        .unwrap(/* t */);
    assert!(
        mentions.is_empty(),
        "passages have no mentions: {mentions:?}"
    );

    let part_of = docs
        .debug_column(&format!(
            "SELECT src || ' -> ' || dst FROM edges WHERE rel = 'part_of' AND note_id = '{}'",
            passage.id
        ))
        .unwrap(/* t */);
    assert_eq!(
        part_of,
        vec![format!("note:{} -> Orion Contract", passage.id)]
    );

    let vr = docs.verify().unwrap(/* t */);
    assert!(vr.ok(), "documents cell verifies: {vr:?}");
}

#[test]
fn cell_kind_for_documents_memory_and_pre_spec_cells() {
    let dir = common::test_dir();

    // 1. New documents cell.
    let docs_path = dir.path().join("docs.sqlite");
    let docs = Cell::create_documents(&docs_path, "docs", "user@cli").unwrap(/* t */);
    assert_eq!(docs.kind().unwrap(/* t */), CellKind::Documents);
    let (rebuilt, _) = docs.rematerialize_for_test().unwrap(/* t */);
    assert_eq!(rebuilt, docs.replicated_digest().unwrap(/* t */));
    drop(docs);
    let reopened = Cell::open_unjudged(&docs_path).unwrap(/* t */);
    assert_eq!(reopened.kind().unwrap(/* t */), CellKind::Documents);

    // 2. New memory cell.
    let mem = Cell::create_unjudged(&dir.path().join("mem.sqlite"), "mem", "user@cli")
        .unwrap(/* t */);
    assert_eq!(mem.kind().unwrap(/* t */), CellKind::Memory);

    // 3. Legacy cell (`init` payload without `kind`) — both synthetic bare cell
    //    and a real golden cell written before this spec.
    let legacy = Cell::open_bare(&dir.path().join("legacy.sqlite")).unwrap(/* t */);
    let init_op = make_op(OpParts {
        op_id: id(100),
        hlc: Hlc {
            physical_ms: 1_700_000_000_000,
            counter: 0,
            node: "legacy000001".into(),
        },
        actor: "user@cli".into(),
        kind: OpKind::Init,
        note_id: None,
        base: None,
        body: serde_json::json!({ "cell_id": id(101).to_string(), "name": "legacy" }),
        salt: vec![7_u8; 16],
        device: None,
        sig: None,
    })
    .unwrap(/* t */);
    legacy.ingest_op(&init_op).unwrap(/* t */);
    assert_eq!(legacy.kind().unwrap(/* t */), CellKind::Memory);

    let golden_copy = dir.path().join("v0700.sqlite");
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/v0700.sqlite"),
        &golden_copy,
    )
    .unwrap(/* t */);
    let golden = Cell::open_as_is(&golden_copy).unwrap(/* t */);
    assert_eq!(golden.kind().unwrap(/* t */), CellKind::Memory);
}

#[test]
fn root_cells_create_documents_checks_grants() {
    let dir = common::test_dir();
    let root = dir.path();
    let device = common::TestDevice::new();
    let grants = RootGrants::open(root, &device).unwrap(/* t */);
    let cells = RootCells::new(root, grants.handle.as_judge());

    let denied_path = cells.path("docs-denied");
    let err = match cells.create_documents(&denied_path, "docs-denied", "mcp:stranger") {
        Ok(_) => panic!("ungranted tool must not create a documents cell"),
        Err(e) => e,
    };
    assert!(matches!(err, CellError::NotGranted { .. }), "{err:?}");
    assert!(
        !denied_path.exists(),
        "refused creation must leave no file behind"
    );

    let cell = cells
        .create_documents_name("docs", "user@cli")
        .unwrap(/* t */);
    assert_eq!(cell.kind().unwrap(/* t */), CellKind::Documents);
}

#[test]
fn ingest_op_accepts_misplaced_note_and_verify_names_it() {
    let dir = common::test_dir();
    let mem = Cell::create_unjudged(&dir.path().join("mem.sqlite"), "mem", "user@cli")
        .unwrap(/* t */);
    let docs = Cell::create_documents(&dir.path().join("docs.sqlite"), "docs", "user@cli")
        .unwrap(/* t */);

    let fact = make_note(30, NoteType::Fact, Some("Claudio"), "Claudio prefers tea.");
    mem.put_note(&fact, "user@cli").unwrap(/* t */);
    let fact_op = mem
        .ops()
        .unwrap(/* t */)
        .into_iter()
        .find(|o| o.note_id == Some(fact.id))
        .expect("put_note op");

    let passage = make_note(31, NoteType::Passage, None, "Article 1: scope.\n");
    docs.put_note(&passage, "user@cli").unwrap(/* t */);
    let passage_op = docs
        .ops()
        .unwrap(/* t */)
        .into_iter()
        .find(|o| o.note_id == Some(passage.id))
        .expect("put_note op");

    // Ingesting a misplaced op from a peer succeeds so convergence is never broken.
    assert!(docs.ingest_op(&fact_op).unwrap(/* t */));
    assert!(mem.ingest_op(&passage_op).unwrap(/* t */));

    // `verify` names the misplaced notes while hash chain and replay remain valid.
    let vr_docs = docs.verify().unwrap(/* t */);
    assert!(vr_docs.hash_chain_ok && vr_docs.replay_ok && vr_docs.fts_ok);
    assert!(
        !vr_docs.ok(),
        "misplaced note makes verify fail: {vr_docs:?}"
    );
    assert!(
        vr_docs
            .misplaced_notes
            .iter()
            .any(|s| s.contains(&fact.id.to_string()) && s.contains("fact")),
        "verify must name the misplaced fact: {:?}",
        vr_docs.misplaced_notes
    );

    let vr_mem = mem.verify().unwrap(/* t */);
    assert!(vr_mem.hash_chain_ok && vr_mem.replay_ok && vr_mem.fts_ok);
    assert!(!vr_mem.ok(), "misplaced note makes verify fail: {vr_mem:?}");
    assert!(
        vr_mem
            .misplaced_notes
            .iter()
            .any(|s| s.contains(&passage.id.to_string()) && s.contains("passage")),
        "verify must name the misplaced passage: {:?}",
        vr_mem.misplaced_notes
    );
}

#[test]
fn scoped_search_rechecks_live_parents_for_stale_folder_ids() {
    let dir = common::test_dir();
    let docs = Cell::create_documents(&dir.path().join("docs.sqlite"), "docs", "user@cli")
        .unwrap(/* t */);
    let doc = make_note(47, NoteType::Document, Some("Orion"), "Orion manual.");
    let mut passage = make_note(48, NoteType::Passage, None, "Celestial navigation.");
    let key = doc.id.to_string();
    passage
        .extensions
        .push(("x-document".into(), YamlValue::Str(key.clone())));
    docs.put_notes(&[doc.clone(),passage.clone()],"user@cli").unwrap(/* t */);
    let scope = [key.as_str()];
    let searches = || {
        [
            docs.search_documents_text("navigation",10,&scope).unwrap(/* t */),
            docs.search_project_text("navigation",&scope).unwrap(/* t */),
        ]
    };
    for hits in searches() {
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].note.id, passage.id);
    }
    docs.delete_note(&doc.id,"user@cli").unwrap(/* t */);
    for hits in searches() {
        assert!(
            hits.is_empty(),
            "a passage of a deleted document must disappear"
        );
    }
}
