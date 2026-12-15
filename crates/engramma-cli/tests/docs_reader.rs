// SPDX-License-Identifier: Apache-2.0

//! Integration tests for stage 2.3: hidden `engramma docs read-child`
//! subprocess, file/page limits, test-only sleep hook, and `engramma verify`
//! diagnostics on missing/corrupt document blobs.

mod common;

use std::fs;
use std::io::Write as _;
use std::process::Command;
#[cfg(feature = "test-docs-sleep")]
use std::process::Stdio;
use std::time::{Duration, Instant};

use engramma_core::blobs::{blob_path, put_blob};
use engramma_core::format::yaml::YamlValue;
use engramma_core::format::{At, Lang, Note, NoteType};
use engramma_core::{Cell, Confidence, Status};
use engramma_docs::{BlockKind, MIME_HTML, MIME_PDF, ReadDocument};
use time::OffsetDateTime;
use ulid::Ulid;

fn engramma_bin() -> &'static str {
    env!("CARGO_BIN_EXE_engramma")
}

fn build_pdf(title: &str, page_streams: &[&str]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n");
    let mut offsets = Vec::new();
    let push_obj = |out: &mut Vec<u8>, offsets: &mut Vec<usize>, id: usize, body: &[u8]| {
        offsets.push(out.len());
        let _ = writeln!(out, "{id} 0 obj");
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    };
    let page_count = page_streams.len();
    let kids: String = (0..page_count)
        .map(|i| format!("{} 0 R", 5 + i * 2))
        .collect::<Vec<_>>()
        .join(" ");
    push_obj(
        &mut out,
        &mut offsets,
        1,
        b"<< /Type /Catalog /Pages 2 0 R >>",
    );
    push_obj(
        &mut out,
        &mut offsets,
        2,
        format!("<< /Type /Pages /Kids [{kids}] /Count {page_count} >>").as_bytes(),
    );
    push_obj(
        &mut out,
        &mut offsets,
        3,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
    );
    push_obj(
        &mut out,
        &mut offsets,
        4,
        format!("<< /Title ({title}) >>").as_bytes(),
    );
    for (i, stream) in page_streams.iter().enumerate() {
        let page_id = 5 + i * 2;
        let content_id = page_id + 1;
        push_obj(
            &mut out,
            &mut offsets,
            page_id,
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
                 /Resources << /Font << /F1 3 0 R >> >> /Contents {content_id} 0 R >>"
            )
            .as_bytes(),
        );
        let body = format!(
            "<< /Length {} >>\nstream\n{stream}\nendstream",
            stream.len()
        );
        push_obj(&mut out, &mut offsets, content_id, body.as_bytes());
    }
    let xref_off = out.len();
    let total = offsets.len() + 1;
    let _ = writeln!(out, "xref\n0 {total}");
    out.extend_from_slice(b"0000000000 65535 f \n");
    for off in &offsets {
        let _ = writeln!(out, "{off:010} 00000 n ");
    }
    let _ = write!(
        out,
        "trailer\n<< /Size {total} /Root 1 0 R /Info 4 0 R >>\nstartxref\n{xref_off}\n%%EOF\n"
    );
    out
}

#[test]
fn read_child_is_hidden_from_help_and_emits_valid_read_document_json() {
    let help = Command::new(engramma_bin())
        .arg("--help")
        .env("ENGRAMMA_NO_UPDATE_CHECK", "1")
        .output()
        .expect(/* t */ "run --help");
    assert!(help.status.success());
    let help_text = String::from_utf8_lossy(&help.stdout);
    assert!(
        !help_text.contains("read-child"),
        "read-child must be hidden from --help: {help_text}"
    );

    let dir = common::test_dir();
    let pdf_path = dir.path().join("brief.pdf");
    fs::write(
        &pdf_path,
        build_pdf(
            "Orion Brief",
            &[
                "BT /F1 12 Tf 72 720 Td (Clause one for Claudio.) Tj ET",
                "0.5 g 72 600 100 50 re f",
            ],
        ),
    )
    .expect(/* t */ "write pdf");

    let out = Command::new(engramma_bin())
        .args(["docs", "read-child", "--"])
        .arg(&pdf_path)
        .arg(MIME_PDF)
        .output()
        .expect(/* t */ "run read-child");
    assert!(
        out.status.success(),
        "read-child failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let doc: ReadDocument =
        serde_json::from_slice(&out.stdout).expect(/* t */ "valid ReadDocument JSON");
    assert_eq!(doc.reader, "pdf-text@3");
    assert_eq!(doc.title.as_deref(), Some("Orion Brief"));
    assert_eq!(doc.pages, Some(2));
    assert_eq!(doc.pages_without_text, vec![2]);
    assert_eq!(doc.blocks.len(), 1);
    assert_eq!(doc.blocks[0].kind, BlockKind::Paragraph);
    assert_eq!(doc.blocks[0].anchor.page, Some(1));
    assert!(doc.blocks[0].text.contains("Clause one for Claudio."));

    // HTML via read-child
    let html_path = dir.path().join("page.html");
    fs::write(
        &html_path,
        "<!doctype html><html><head><title>Gaia Note</title></head><body><nav>Menu</nav><article><p>Article text for Gaia.</p></article><footer>Footer</footer></body></html>",
    )
    .expect(/* t */ "write html");
    let out_html = Command::new(engramma_bin())
        .args(["docs", "read-child", "--"])
        .arg(&html_path)
        .arg(MIME_HTML)
        .output()
        .expect(/* t */ "run read-child html");
    assert!(out_html.status.success());
    let html_doc: ReadDocument =
        serde_json::from_slice(&out_html.stdout).expect(/* t */ "valid html ReadDocument");
    assert_eq!(html_doc.reader, "html-reader@2");
    assert_eq!(html_doc.title.as_deref(), Some("Gaia Note"));
    assert!(
        html_doc
            .blocks
            .iter()
            .any(|b| b.text.contains("Article text for Gaia."))
    );
}

#[test]
fn read_child_enforces_page_and_byte_limits_and_honors_test_sleep_env() {
    let dir = common::test_dir();
    let pdf_path = dir.path().join("two-pages.pdf");
    let p = "BT /F1 12 Tf 72 720 Td (Hello) Tj ET";
    fs::write(&pdf_path, build_pdf("Two", &[p, p])).expect(/* t */ "write pdf");

    // 1. Page limit exceeded -> structured `too_many_pages` on stderr.
    let out_pages = Command::new(engramma_bin())
        .args(["docs", "read-child", "--max-pages", "1", "--"])
        .arg(&pdf_path)
        .arg(MIME_PDF)
        .output()
        .expect(/* t */ "run read-child");
    assert!(!out_pages.status.success());
    let err_json: serde_json::Value =
        serde_json::from_slice(&out_pages.stderr).expect(/* t */ "structured stderr JSON");
    assert_eq!(err_json["kind"], "too_many_pages");
    assert_eq!(err_json["pages"], 2);
    assert_eq!(err_json["max"], 1);

    // 2. Byte limit exceeded -> structured `file_too_large` on stderr.
    let out_bytes = Command::new(engramma_bin())
        .args(["docs", "read-child", "--max-bytes", "16", "--"])
        .arg(&pdf_path)
        .arg(MIME_PDF)
        .output()
        .expect(/* t */ "run read-child");
    assert!(!out_bytes.status.success());
    let err_json: serde_json::Value =
        serde_json::from_slice(&out_bytes.stderr).expect(/* t */ "structured stderr JSON");
    assert_eq!(err_json["kind"], "file_too_large");
    assert_eq!(err_json["max"], 16);

    // 3. `ENGRAMMA_TEST_DOCS_SLEEP_MS` is gated behind the non-default
    //    `test-docs-sleep` feature: default (and release) builds must never
    //    carry or honor it.
    #[cfg(not(feature = "test-docs-sleep"))]
    {
        let bin_bytes = fs::read(engramma_bin()).expect(/* t */ "read engramma binary");
        const NEEDLE: &[u8] = b"ENGRAMMA_TEST_DOCS_SLEEP_MS";
        assert!(
            !bin_bytes.windows(NEEDLE.len()).any(|w| w == NEEDLE),
            "default/release binary must not contain ENGRAMMA_TEST_DOCS_SLEEP_MS"
        );

        let start = Instant::now();
        let out = Command::new(engramma_bin())
            .args(["docs", "read-child", "--"])
            .arg(&pdf_path)
            .arg(MIME_PDF)
            .env("ENGRAMMA_TEST_DOCS_SLEEP_MS", "10000")
            .output()
            .expect(/* t */ "run read-child with sleep env");
        assert!(out.status.success(), "read-child must succeed immediately");
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "default binary must ignore ENGRAMMA_TEST_DOCS_SLEEP_MS, took {:?}",
            start.elapsed()
        );
    }

    #[cfg(feature = "test-docs-sleep")]
    {
        let mut child = Command::new(engramma_bin())
            .args(["docs", "read-child", "--"])
            .arg(&pdf_path)
            .arg(MIME_PDF)
            .env("ENGRAMMA_TEST_DOCS_SLEEP_MS", "10000")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect(/* t */ "spawn sleeping read-child");

        let start = Instant::now();
        std::thread::sleep(Duration::from_millis(150));
        assert!(
            child.try_wait().expect(/* t */ "try_wait").is_none(),
            "read-child must still be sleeping under ENGRAMMA_TEST_DOCS_SLEEP_MS"
        );
        child.kill().expect(/* t */ "kill sleeping child");
        let status = child.wait().expect(/* t */ "wait killed child");
        assert!(!status.success());
        assert!(start.elapsed() < Duration::from_secs(5));
    }
}

#[test]
fn cli_verify_reports_missing_document_blob_in_text_and_json() {
    let dir = common::test_dir();
    let root = dir.path().join("root");
    let cells = root.join("cells");
    fs::create_dir_all(&cells).expect(/* t */ "mkdir cells");

    let src = dir.path().join("original.pdf");
    fs::write(&src, b"%PDF-1.4\nsynthetic").expect(/* t */ "write src");
    let blob = put_blob(&root, &src).expect(/* t */ "put_blob");

    let cell = Cell::create_documents(&cells.join("docs.sqlite"), "docs", "user@cli")
        .expect(/* t */ "create docs cell");
    let t = At(OffsetDateTime::from_unix_timestamp(1_810_000_200).unwrap(/* fixed */));
    let doc_id = Ulid::from_string("01000000000000000000000042").unwrap(/* valid */);
    let note = Note {
        id: doc_id,
        note_type: NoteType::Document,
        title: Some("Orion Spec".into()),
        body: "Pages: 1.\n".into(),
        tags: vec![],
        scope: None,
        lang: Some(Lang::En),
        source: "file:orion-spec.pdf".into(),
        confidence: Confidence::External,
        status: Status::Active,
        valid_from: None,
        valid_to: None,
        supersedes: vec![],
        created_at: t,
        updated_at: t,
        extensions: vec![(
            "x-blob".into(),
            YamlValue::Map(vec![
                ("hash".into(), YamlValue::Str(blob.hash.clone())),
                ("mime".into(), YamlValue::Str(MIME_PDF.into())),
                ("size".into(), YamlValue::Int(blob.size as i64)),
                ("pages".into(), YamlValue::Int(1)),
            ]),
        )],
    };
    cell.put_note(&note, "user@cli").expect(/* t */ "put doc");
    drop(cell);

    // Delete the blob on disk to simulate a synced copy without the original.
    fs::remove_file(blob_path(&root, &blob.hash)).expect(/* t */ "remove blob");

    let out_text = Command::new(engramma_bin())
        .arg("--root")
        .arg(&root)
        .args(["--cell", "docs", "verify"])
        .env("ENGRAMMA_NO_UPDATE_CHECK", "1")
        .output()
        .expect(/* t */ "verify text");
    assert!(!out_text.status.success());
    let stdout = String::from_utf8_lossy(&out_text.stdout);
    assert!(
        stdout.contains(&doc_id.to_string()) && stdout.contains("original not on this device"),
        "expected document id and missing-original message, got: {stdout}"
    );

    let out_json = Command::new(engramma_bin())
        .arg("--root")
        .arg(&root)
        .args(["--cell", "docs", "--json", "verify"])
        .env("ENGRAMMA_NO_UPDATE_CHECK", "1")
        .output()
        .expect(/* t */ "verify json");
    let v: serde_json::Value = serde_json::from_slice(&out_json.stdout).expect(/* t */ "json");
    assert_eq!(v["ok"], false);
    let bad = v["bad_blobs"].as_array().expect(/* t */ "bad_blobs array");
    assert_eq!(bad.len(), 1);
    assert!(bad[0].as_str().unwrap_or("").contains(&doc_id.to_string()));
}
