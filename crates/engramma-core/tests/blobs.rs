// SPDX-License-Identifier: Apache-2.0

//! Stage 2.1 of the documents design: content-addressed originals under
//! `<root>/blobs/<blake3>`, read-only deduplicated writes, garbage collection
//! via `collect_unreferenced`, and `Cell::verify` blob integrity checks.

mod common;

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use engramma_core::blobs::{blob_path, collect_unreferenced, is_valid_hash, put_blob};
use engramma_core::format::yaml::YamlValue;
use engramma_core::format::{At, Note, NoteType};
use engramma_core::{Cell, Confidence, RootCells, RootGrants, Status};
use time::OffsetDateTime;
use ulid::Ulid;

fn at() -> At {
    At(OffsetDateTime::from_unix_timestamp(1_810_000_100).unwrap(/* fixed */))
}

fn id(n: u32) -> Ulid {
    Ulid::from_string(&format!("01{}{:08}", "0".repeat(16), n)).unwrap(/* valid Crockford */)
}

fn doc_note(n: u32, title: &str, hash: &str, size: u64) -> Note {
    Note {
        id: id(n),
        note_type: NoteType::Document,
        title: Some(title.to_string()),
        body: "Pages: 1.\n".to_string(),
        tags: vec![],
        scope: None,
        lang: Some(engramma_core::Lang::En),
        source: format!("file:{title}.pdf"),
        confidence: Confidence::External,
        status: Status::Active,
        valid_from: None,
        valid_to: None,
        supersedes: vec![],
        created_at: at(),
        updated_at: at(),
        extensions: vec![
            (
                "x-blob".into(),
                YamlValue::Map(vec![
                    ("hash".into(), YamlValue::Str(hash.to_string())),
                    ("mime".into(), YamlValue::Str("application/pdf".into())),
                    ("size".into(), YamlValue::Int(size as i64)),
                    ("pages".into(), YamlValue::Int(1)),
                ]),
            ),
            ("x-reader".into(), YamlValue::Str("pdf-text@1".into())),
            ("x-added-from".into(), YamlValue::Str("file".into())),
        ],
    }
}

#[test]
fn put_blob_is_atomic_readonly_and_deduplicates_without_rewriting() {
    let dir = common::test_dir();
    let root = dir.path().join("root");
    let src_a = dir.path().join("contract-a.bin");
    let src_b = dir.path().join("contract-b.bin");
    let payload = b"Orion agreement between Claudio and Gaia.\n";
    fs::write(&src_a, payload).unwrap(/* t */);
    fs::write(&src_b, payload).unwrap(/* t */);

    let r1 = put_blob(&root, &src_a).unwrap(/* t */);
    assert!(is_valid_hash(&r1.hash), "valid 64-char hex: {}", r1.hash);
    assert_eq!(r1.size, payload.len() as u64);
    assert_eq!(r1.hash, blake3::hash(payload).to_hex().as_str());

    let stored = blob_path(&root, &r1.hash);
    assert_eq!(fs::read(&stored).unwrap(/* t */), payload);

    let meta1 = fs::metadata(&stored).unwrap(/* t */);
    assert!(
        meta1.permissions().readonly(),
        "stored blob must be read-only"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(meta1.permissions().mode() & 0o777, 0o400);
    }

    // Putting the exact same bytes again returns the same BlobRef without
    // rewriting the file on disk (same inode and only one entry in blobs/).
    let r2 = put_blob(&root, &src_b).unwrap(/* t */);
    assert_eq!(r2, r1);

    let meta2 = fs::metadata(&stored).unwrap(/* t */);
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        assert_eq!(
            meta1.ino(),
            meta2.ino(),
            "existing blob must not be rewritten"
        );
    }
    assert_eq!(
        meta1.modified().unwrap(/* t */),
        meta2.modified().unwrap(/* t */)
    );

    let entries: Vec<_> = fs::read_dir(root.join("blobs"))
        .unwrap(/* t */)
        .collect::<Result<Vec<_>, _>>()
        .unwrap(/* t */);
    assert_eq!(entries.len(), 1, "only one blob on disk, no temp leftovers");
}

#[test]
fn collect_unreferenced_removes_only_unreferenced_blobs_and_spares_non_blobs() {
    let dir = common::test_dir();
    let root = dir.path().join("root");

    // Empty / absent blobs dir returns empty list without error.
    let empty_removed = collect_unreferenced(&root, &HashSet::new()).unwrap(/* t */);
    assert!(empty_removed.is_empty());

    let f1 = dir.path().join("one.bin");
    let f2 = dir.path().join("two.bin");
    let f3 = dir.path().join("three.bin");
    fs::write(&f1, b"first document").unwrap(/* t */);
    fs::write(&f2, b"second document").unwrap(/* t */);
    fs::write(&f3, b"third document").unwrap(/* t */);

    let b1 = put_blob(&root, &f1).unwrap(/* t */);
    let b2 = put_blob(&root, &f2).unwrap(/* t */);
    let b3 = put_blob(&root, &f3).unwrap(/* t */);

    // A stray temporary file in blobs/ must not be touched by GC.
    let tmp_file = root.join("blobs").join(".tmp-inflight");
    fs::write(&tmp_file, b"partial").unwrap(/* t */);

    let referenced: HashSet<String> = [b1.hash.clone()].into_iter().collect();
    let removed = collect_unreferenced(&root, &referenced).unwrap(/* t */);

    let mut expected = vec![b2.hash.clone(), b3.hash.clone()];
    expected.sort();
    assert_eq!(removed, expected);
    assert!(blob_path(&root, &b1.hash).exists(), "referenced blob stays");
    assert!(
        !blob_path(&root, &b2.hash).exists(),
        "unreferenced blob gone"
    );
    assert!(
        !blob_path(&root, &b3.hash).exists(),
        "unreferenced blob gone"
    );
    assert!(tmp_file.exists(), "non-hash temp file left untouched");
}

#[test]
fn verify_checks_document_blobs_missing_and_corrupted() {
    let dir = common::test_dir();
    let root = dir.path().join("root");
    let cells_dir = root.join("cells");
    fs::create_dir_all(&cells_dir).unwrap(/* t */);

    let src = dir.path().join("manual.bin");
    fs::write(&src, b"Orion field manual v1").unwrap(/* t */);
    let blob = put_blob(&root, &src).unwrap(/* t */);

    let docs = Cell::create_documents(&cells_dir.join("docs.sqlite"), "docs", "user@cli")
        .unwrap(/* t */);
    let d1 = doc_note(1, "Orion Manual", &blob.hash, blob.size);
    docs.put_note(&d1, "user@cli").unwrap(/* t */);

    // 1. Healthy blob verifies cleanly.
    let vr = docs.verify().unwrap(/* t */);
    assert!(vr.ok(), "healthy document blob verifies: {vr:?}");
    assert!(vr.bad_blobs.is_empty());

    // 2. Corrupt blob (hash mismatch) is named by verify.
    let stored = blob_path(&root, &blob.hash);
    #[allow(clippy::permissions_set_readonly_false)]
    {
        let mut p = fs::metadata(&stored).unwrap(/* t */).permissions();
        p.set_readonly(false);
        fs::set_permissions(&stored, p).unwrap(/* t */);
    }
    fs::write(&stored, b"tampered bytes").unwrap(/* t */);

    let vr_corrupt = docs.verify().unwrap(/* t */);
    assert!(vr_corrupt.hash_chain_ok && vr_corrupt.replay_ok && vr_corrupt.fts_ok);
    assert!(!vr_corrupt.ok(), "corrupt blob must fail verify");
    assert_eq!(vr_corrupt.bad_blobs.len(), 1);
    assert!(
        vr_corrupt.bad_blobs[0].contains(&d1.id.to_string())
            && vr_corrupt.bad_blobs[0].contains("hash mismatch"),
        "verify must name document and mismatch: {:?}",
        vr_corrupt.bad_blobs
    );

    // 3. Missing blob is named by verify with "original not on this device".
    fs::remove_file(&stored).unwrap(/* t */);
    let vr_missing = docs.verify().unwrap(/* t */);
    assert!(vr_missing.hash_chain_ok && vr_missing.replay_ok && vr_missing.fts_ok);
    assert!(!vr_missing.ok(), "missing blob must fail verify");
    assert_eq!(vr_missing.bad_blobs.len(), 1);
    assert!(
        vr_missing.bad_blobs[0].contains(&d1.id.to_string())
            && vr_missing.bad_blobs[0].contains("original not on this device"),
        "verify must name document and missing original: {:?}",
        vr_missing.bad_blobs
    );

    // 4. Deleting the document note clears the blob requirement.
    docs.delete_note(&d1.id, "user@cli").unwrap(/* t */);
    let vr_deleted = docs.verify().unwrap(/* t */);
    assert!(
        vr_deleted.ok(),
        "deleted document needs no blob: {vr_deleted:?}"
    );
}

#[test]
fn shared_blob_survives_gc_until_every_documents_cell_drops_it() {
    let dir = common::test_dir();
    let root = dir.path().join("root");
    let device = common::TestDevice::new();
    let grants = RootGrants::open(&root, &device).unwrap(/* t */);
    let cells = RootCells::new(&root, grants.handle.as_judge());

    let src = dir.path().join("shared.bin");
    fs::write(&src, b"Shared normative annex").unwrap(/* t */);
    let blob = put_blob(&root, &src).unwrap(/* t */);

    let c1 = cells.create_documents_name("docs-a", "user@cli").unwrap(/* t */);
    let c2 = cells.create_documents_name("docs-b", "user@cli").unwrap(/* t */);
    let n1 = doc_note(10, "Annex", &blob.hash, blob.size);
    let n2 = doc_note(11, "Annex copy", &blob.hash, blob.size);
    c1.put_note(&n1, "user@cli").unwrap(/* t */);
    c2.put_note(&n2, "user@cli").unwrap(/* t */);

    // Removing from docs-a leaves docs-b referencing the blob.
    c1.purge(&n1.id, "no longer needed", "user@cli").unwrap(/* t */);
    let referenced = cells.referenced_blob_hashes().unwrap(/* t */);
    assert!(referenced.contains(&blob.hash));
    let removed = collect_unreferenced(&root, &referenced).unwrap(/* t */);
    assert!(removed.is_empty());
    assert!(Path::new(&blob_path(&root, &blob.hash)).exists());

    // Removing from docs-b too allows GC to remove the blob.
    c2.purge(&n2.id, "no longer needed", "user@cli").unwrap(/* t */);
    let referenced = cells.referenced_blob_hashes().unwrap(/* t */);
    assert!(!referenced.contains(&blob.hash));
    let removed = collect_unreferenced(&root, &referenced).unwrap(/* t */);
    assert_eq!(removed, vec![blob.hash.clone()]);
    assert!(!blob_path(&root, &blob.hash).exists());
}
