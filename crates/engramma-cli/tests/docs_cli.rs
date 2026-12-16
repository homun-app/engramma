// SPDX-License-Identifier: Apache-2.0

//! Integration tests for stage 3.2: `engramma docs add|list|show|forget`,
//! URL snapshot ingestion against a local loopback server, deduplication,
//! cross-cell blob garbage collection, and `engramma import` skip notice.

mod common;

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::thread;

use engramma_core::blobs::blob_path;
use engramma_core::{Cell, CellKind, Confidence, NoteType, Status};
use ulid::Ulid;

fn engramma_bin() -> &'static str {
    env!("CARGO_BIN_EXE_engramma")
}

/// Run `engramma` against an isolated `root`, fake `HOME`, and empty model dir
/// (never touches the real HOME, real memory, or external network).
fn run_cli(root: &Path, home: &Path, args: &[&str]) -> Output {
    let models = home.join("models");
    let _ = fs::create_dir_all(&models);
    Command::new(engramma_bin())
        .arg("--root")
        .arg(root)
        .args(args)
        .env("HOME", home)
        .env("ENGRAMMA_MODEL_DIR", &models)
        .env("ENGRAMMA_NO_UPDATE_CHECK", "1")
        .stdin(Stdio::null())
        .output()
        .expect(/* t */ "spawn engramma")
}

fn run_ok(root: &Path, home: &Path, args: &[&str]) -> String {
    let out = run_cli(root, home, args);
    assert!(
        out.status.success(),
        "command {args:?} failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn run_json(root: &Path, home: &Path, args: &[&str]) -> serde_json::Value {
    let mut full = Vec::with_capacity(args.len() + 1);
    full.push("--json");
    full.extend_from_slice(args);
    let text = run_ok(root, home, &full);
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("invalid JSON: {e}\n{text}"))
}

/// Minimal IEEE 802.3 CRC-32 for building uncompressed (stored) ZIP archives in tests.
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// Write a valid stored (method 0) ZIP archive from `(name, content)` pairs.
fn write_stored_zip(path: &Path, entries: &[(&str, &[u8])]) {
    let mut buf: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();

    for &(name, data) in entries {
        let offset = buf.len() as u32;
        let name_bytes = name.as_bytes();
        let crc = crc32(data);
        let len = data.len() as u32;

        // Local file header
        buf.extend_from_slice(&0x0403_4b50_u32.to_le_bytes());
        buf.extend_from_slice(&20_u16.to_le_bytes()); // version needed
        buf.extend_from_slice(&0_u16.to_le_bytes()); // flags
        buf.extend_from_slice(&0_u16.to_le_bytes()); // method: store
        buf.extend_from_slice(&0_u16.to_le_bytes()); // mod time
        buf.extend_from_slice(&0_u16.to_le_bytes()); // mod date
        buf.extend_from_slice(&crc.to_le_bytes());
        buf.extend_from_slice(&len.to_le_bytes());
        buf.extend_from_slice(&len.to_le_bytes());
        buf.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        buf.extend_from_slice(&0_u16.to_le_bytes()); // extra len
        buf.extend_from_slice(name_bytes);
        buf.extend_from_slice(data);

        // Central directory header
        central.extend_from_slice(&0x0201_4b50_u32.to_le_bytes());
        central.extend_from_slice(&20_u16.to_le_bytes()); // version made by
        central.extend_from_slice(&20_u16.to_le_bytes()); // version needed
        central.extend_from_slice(&0_u16.to_le_bytes()); // flags
        central.extend_from_slice(&0_u16.to_le_bytes()); // method: store
        central.extend_from_slice(&0_u16.to_le_bytes()); // mod time
        central.extend_from_slice(&0_u16.to_le_bytes()); // mod date
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&len.to_le_bytes());
        central.extend_from_slice(&len.to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0_u16.to_le_bytes()); // extra len
        central.extend_from_slice(&0_u16.to_le_bytes()); // comment len
        central.extend_from_slice(&0_u16.to_le_bytes()); // disk start
        central.extend_from_slice(&0_u16.to_le_bytes()); // internal attrs
        central.extend_from_slice(&0_u32.to_le_bytes()); // external attrs
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name_bytes);
    }

    let cd_offset = buf.len() as u32;
    let cd_size = central.len() as u32;
    buf.extend_from_slice(&central);

    // End of central directory record
    let count = entries.len() as u16;
    buf.extend_from_slice(&0x0605_4b50_u32.to_le_bytes());
    buf.extend_from_slice(&0_u16.to_le_bytes()); // disk number
    buf.extend_from_slice(&0_u16.to_le_bytes()); // start disk
    buf.extend_from_slice(&count.to_le_bytes());
    buf.extend_from_slice(&count.to_le_bytes());
    buf.extend_from_slice(&cd_size.to_le_bytes());
    buf.extend_from_slice(&cd_offset.to_le_bytes());
    buf.extend_from_slice(&0_u16.to_le_bytes()); // comment len

    fs::write(path, buf).expect(/* t */ "write zip");
}

/// Build a synthetic `.docx` file with a title, two headed sections, and a
/// `[[Milano]]` link inside passage text (to verify no entity is created).
fn write_sample_docx(path: &Path, title: &str) {
    let core_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties"
  xmlns:dc="http://purl.org/dc/elements/1.1/">
  <dc:title>{title}</dc:title>
</cp:coreProperties>"#
    );
    let doc_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:p>
      <w:pPr><w:pStyle w:val="Heading1"/></w:pPr>
      <w:r><w:t>Scope of Services</w:t></w:r>
    </w:p>
    <w:p>
      <w:r><w:t>Claudio and Gaia coordinate the Orion launch across [[Milano]] offices.</w:t></w:r>
    </w:p>
    <w:p>
      <w:pPr><w:pStyle w:val="Heading2"/></w:pPr>
      <w:r><w:t>Termination</w:t></w:r>
    </w:p>
    <w:p>
      <w:r><w:t>Either party may terminate with thirty days written notice prior to renewal.</w:t></w:r>
    </w:p>
  </w:body>
</w:document>"#;
    write_stored_zip(
        path,
        &[
            ("docProps/core.xml", core_xml.as_bytes()),
            ("word/document.xml", doc_xml.as_bytes()),
        ],
    );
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

/// Start a minimal single-response loopback HTTP server serving `body` with
/// `content_type`. Never touches external networks.
fn spawn_local_http(body: &'static str, content_type: &'static str, requests: usize) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect(/* t */ "bind loopback");
    let addr = listener.local_addr().expect(/* t */ "local addr");
    thread::spawn(move || {
        for _ in 0..requests {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut req_buf = [0_u8; 4096];
            let _ = stream.read(&mut req_buf);
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
        }
    });
    format!("http://{addr}/article.html")
}

#[test]
fn docs_add_docx_creates_document_and_passages_once_and_deduplicates() {
    let dir = common::test_dir();
    let root = dir.path().join("root");
    let home = dir.path().join("home");
    let docx = dir.path().join("orion-agreement.docx");
    write_sample_docx(&docx, "Orion Agreement");

    // First add: auto-creates the `docs` cell and writes 1 document + 2 passages.
    let v1 = run_json(&root, &home, &["docs", "add", docx.to_str().unwrap()]);
    assert_eq!(v1["cell"], "docs");
    assert_eq!(v1["created_cell"], true);
    let doc1 = &v1["documents"][0];
    assert_eq!(doc1["duplicate"], false);
    assert_eq!(doc1["title"], "Orion Agreement");
    assert_eq!(doc1["source"], "file:orion-agreement.docx");
    assert_eq!(doc1["reader"], "docx@1");
    assert_eq!(doc1["added_from"], "file");
    assert_eq!(doc1["passages"], 2);
    let doc_id_str = doc1["id"].as_str().unwrap().to_string();
    let hash = doc1["hash"].as_str().unwrap().to_string();
    assert!(blob_path(&root, &hash).is_file());

    // Inspect the SQLite cell directly: Documents kind, 1 doc + 2 passages,
    // all active/external, single created_at, zero `Milano` entity created.
    let cell = Cell::open_as_is(&root.join("cells/docs.sqlite")).unwrap(/* t */);
    assert_eq!(cell.kind().unwrap(/* t */), CellKind::Documents);
    let ids = cell.note_ids().unwrap(/* t */);
    assert_eq!(ids.len(), 3, "expected 1 document + 2 passages");
    let doc_note = cell.get(&Ulid::from_string(&doc_id_str).unwrap()).unwrap();
    assert_eq!(doc_note.note_type, NoteType::Document);
    assert_eq!(doc_note.status, Status::Active);
    assert_eq!(doc_note.confidence, Confidence::External);
    let passages = cell.passages_of_document(&doc_note).unwrap(/* t */);
    assert_eq!(passages.len(), 2);
    for p in &passages {
        assert_eq!(p.note_type, NoteType::Passage);
        assert_eq!(p.status, Status::Active);
        assert_eq!(p.confidence, Confidence::External);
        assert!(p.body.contains("part_of:: [[Orion Agreement]]"));
    }
    let entities = cell.entities("").unwrap(/* t */);
    assert!(
        !entities
            .iter()
            .any(|e| e.name.eq_ignore_ascii_case("Milano")),
        "passage body [[Milano]] must not create an entity: {entities:?}"
    );
    let ops_before: Vec<String> = cell
        .debug_column("SELECT CAST(COUNT(*) AS TEXT) FROM ops")
        .unwrap(/* t */);
    assert!(cell.verify().unwrap(/* t */).ok());
    drop(cell);

    // Second add of the exact same file: no duplicate created, op count unchanged.
    let v2 = run_json(&root, &home, &["docs", "add", docx.to_str().unwrap()]);
    assert_eq!(v2["created_cell"], false);
    assert_eq!(v2["documents"][0]["duplicate"], true);
    assert_eq!(v2["documents"][0]["id"], doc_id_str);

    let cell = Cell::open_as_is(&root.join("cells/docs.sqlite")).unwrap(/* t */);
    assert_eq!(cell.note_ids().unwrap(/* t */).len(), 3);
    let ops_after: Vec<String> = cell
        .debug_column("SELECT CAST(COUNT(*) AS TEXT) FROM ops")
        .unwrap(/* t */);
    assert_eq!(ops_before, ops_after, "duplicate add must write no new ops");
    drop(cell);

    // `docs list` & `docs show` in text and JSON.
    let list_text = run_ok(&root, &home, &["docs", "list"]);
    assert!(list_text.contains("Orion Agreement"), "{list_text}");
    assert!(list_text.contains("docx"), "{list_text}");
    assert!(list_text.contains("2 passages"), "{list_text}");

    let list_json = run_json(&root, &home, &["docs", "list"]);
    assert_eq!(list_json["documents"].as_array().unwrap().len(), 1);
    assert_eq!(list_json["documents"][0]["original_present"], true);

    let short = engramma_core::id::id8(&Ulid::from_string(&doc_id_str).unwrap());
    let show_text = run_ok(&root, &home, &["docs", "show", &short]);
    assert!(show_text.contains("Orion Agreement"), "{show_text}");
    assert!(show_text.contains("Scope of Services"), "{show_text}");
    assert!(show_text.contains("Termination"), "{show_text}");

    let show_json = run_json(&root, &home, &["docs", "show", &short]);
    assert_eq!(show_json["passages"].as_array().unwrap().len(), 2);
    assert_eq!(show_json["passages"][0]["section"], "Scope of Services");
    assert_eq!(show_json["passages"][1]["section"], "Termination");
}

#[test]
fn docs_add_pdf_skips_vector_pages_and_url_saves_html_snapshot() {
    let dir = common::test_dir();
    let root = dir.path().join("root");
    let home = dir.path().join("home");

    // PDF with 1 text page and 2 vector graphics.
    let pdf = dir.path().join("handbook.pdf");
    fs::write(
        &pdf,
        build_pdf(
            "Orion Manual",
            &[
                "BT /F1 12 Tf 72 720 Td (Maintenance schedule for Claudio.) Tj ET",
                "0.5 g 72 600 100 50 re f",
                "0.3 g 72 500 100 50 re f",
            ],
        ),
    )
    .unwrap(/* t */);

    let out = run_ok(&root, &home, &["docs", "add", pdf.to_str().unwrap()]);
    assert!(out.contains("created documents cell: docs"), "{out}");
    assert!(out.contains("Orion Manual"), "{out}");
    assert!(out.contains("3 pages"), "{out}");
    assert!(!out.contains("OCR"), "{out}");

    // Local HTTP URL snapshot (never external network).
    let html = "<!doctype html><html lang=\"en\"><head><title>Gaia Field Notes</title></head>\
                <body><nav>Home | About</nav><article><h1>Field Notes</h1>\
                <p>Gaia recorded solar telemetry readings from Orion station every morning.</p>\
                </article><footer>Copyright 2026</footer></body></html>";
    let url = spawn_local_http(html, "text/html; charset=utf-8", 2);

    let v_url = run_json(&root, &home, &["docs", "add", &url]);
    let udoc = &v_url["documents"][0];
    assert_eq!(udoc["duplicate"], false);
    assert_eq!(udoc["added_from"], "url");
    assert_eq!(udoc["source"], url);
    assert_eq!(udoc["mime"], "text/html");
    assert_eq!(udoc["title"], "Gaia Field Notes");
    assert!(udoc["passages"].as_u64().unwrap() >= 1);

    // Saved original blob must hold the exact downloaded HTML snapshot.
    let blob_bytes = fs::read(blob_path(&root, udoc["hash"].as_str().unwrap())).unwrap(/* t */);
    assert_eq!(blob_bytes, html.as_bytes());

    // Re-adding the same URL with identical content deduplicates cleanly.
    let v_url2 = run_json(&root, &home, &["docs", "add", &url]);
    assert_eq!(v_url2["documents"][0]["duplicate"], true);

    // Cell verification passes with all blobs present.
    let verify = run_json(&root, &home, &["--cell", "docs", "verify"]);
    assert_eq!(verify["ok"], true, "{verify}");
}

#[test]
fn docs_forget_requires_yes_without_terminal_and_preserves_shared_blobs() {
    let dir = common::test_dir();
    let root = dir.path().join("root");
    let home = dir.path().join("home");
    let docx = dir.path().join("shared.docx");
    write_sample_docx(&docx, "Shared Charter");

    // Add the same file to TWO documents cells: `docs` and `docs-work`.
    let v1 = run_json(&root, &home, &["docs", "add", docx.to_str().unwrap()]);
    let doc_id_1 = v1["documents"][0]["id"].as_str().unwrap().to_string();
    let hash = v1["documents"][0]["hash"].as_str().unwrap().to_string();

    let v2 = run_json(
        &root,
        &home,
        &["docs", "add", "--cell", "docs-work", docx.to_str().unwrap()],
    );
    let doc_id_2 = v2["documents"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(v2["documents"][0]["hash"], hash);
    assert!(blob_path(&root, &hash).is_file());

    // Without terminal and without --yes: refused, nothing deleted.
    let refused = run_cli(&root, &home, &["docs", "forget", &doc_id_1]);
    assert!(
        !refused.status.success(),
        "forget without terminal and without --yes must fail"
    );
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("--yes"),
        "{}",
        String::from_utf8_lossy(&refused.stderr)
    );
    assert!(blob_path(&root, &hash).is_file());

    // Forget from `docs` with `--yes`: purges doc + passages in `docs`, but
    // keeps the blob because `docs-work` still references it!
    let f1 = run_json(&root, &home, &["docs", "forget", "--yes", &doc_id_1]);
    assert_eq!(f1["forgotten"], doc_id_1);
    assert_eq!(f1["passages_forgotten"], 2);
    assert_eq!(f1["blob_removed"], false);
    assert_eq!(f1["scrubbed"], true);
    assert!(
        blob_path(&root, &hash).is_file(),
        "blob referenced by docs-work must stay on disk"
    );
    let docs_cell = Cell::open_as_is(&root.join("cells/docs.sqlite")).unwrap(/* t */);
    assert!(
        docs_cell.note_ids_all().unwrap(/* t */).is_empty(),
        "all document and passage notes must be purged from docs"
    );
    assert!(docs_cell.verify().unwrap(/* t */).ok());
    drop(docs_cell);

    // Forget from `docs-work` with `--yes`: now no cell cites the blob, so it is deleted.
    let f2 = run_json(
        &root,
        &home,
        &["docs", "forget", "--cell", "docs-work", "--yes", &doc_id_2],
    );
    assert_eq!(f2["forgotten"], doc_id_2);
    assert_eq!(f2["passages_forgotten"], 2);
    assert_eq!(f2["blob_removed"], true);
    assert!(
        !blob_path(&root, &hash).exists(),
        "unreferenced blob must be removed from disk"
    );
    let work_cell = Cell::open_as_is(&root.join("cells/docs-work.sqlite")).unwrap(/* t */);
    assert!(work_cell.note_ids_all().unwrap(/* t */).is_empty());
    assert!(work_cell.verify().unwrap(/* t */).ok());
}

#[test]
fn import_reports_skipped_pdf_and_office_files_and_docs_add_refuses_memory_cell() {
    let dir = common::test_dir();
    let root = dir.path().join("root");
    let home = dir.path().join("home");
    run_ok(&root, &home, &["init"]);

    let vault = dir.path().join("vault");
    fs::create_dir_all(&vault).unwrap(/* t */);
    fs::write(vault.join("note.md"), "Claudio likes astronomy.\n").unwrap(/* t */);
    fs::write(vault.join("contract.pdf"), b"%PDF-1.4\nplaceholder").unwrap(/* t */);
    write_sample_docx(&vault.join("memo.docx"), "Memo");

    let out = run_ok(
        &root,
        &home,
        &["import", "--obsidian", vault.to_str().unwrap()],
    );
    assert!(out.contains("imported: 1"), "{out}");
    assert!(
        out.contains("2 files were skipped: add them with engramma docs add"),
        "expected skip hint in import output: {out}"
    );

    let out_json = run_json(
        &root,
        &home,
        &["import", "--obsidian", vault.to_str().unwrap()],
    );
    assert_eq!(out_json["skipped_documents"].as_array().unwrap().len(), 2);

    // Attempting `docs add --cell default` (memory cell) fails cleanly.
    let bad = run_cli(
        &root,
        &home,
        &[
            "docs",
            "add",
            "--cell",
            "default",
            vault.join("memo.docx").to_str().unwrap(),
        ],
    );
    assert!(!bad.status.success());
    let stderr = String::from_utf8_lossy(&bad.stderr);
    assert!(
        stderr.contains("memory cell") && stderr.contains("documents cell"),
        "expected clear cell-kind error: {stderr}"
    );
}

#[test]
fn docs_add_shortens_long_titles_and_preserves_full_title() {
    let dir = common::test_dir();
    let root = dir.path().join("root");
    let home = dir.path().join("home");

    let long_pdf = dir.path().join("gdpr-synth.pdf");
    let raw_long_title = "REGOLAMENTO (UE) 2016/ 679 DEL PARLAMENTO EUROPEO E DEL CONSIGLIO del 27 aprile 2016 \
                          relativo alla protezione delle persone fisiche con riguardo al trattamento dei dati personali, \
                          nonche alla libera circolazione di tali dati (regolamento generale sulla protezione dei dati)";
    fs::write(
        &long_pdf,
        build_pdf(
            raw_long_title,
            &["BT /F1 12 Tf 72 720 Td (Article one protects natural persons regarding data.) Tj ET"],
        ),
    )
    .unwrap(/* t */);

    let short_pdf = dir.path().join("short-synth.pdf");
    let raw_short_title = "Orion Brief 2016/ 679";
    fs::write(
        &short_pdf,
        build_pdf(
            raw_short_title,
            &["BT /F1 12 Tf 72 720 Td (Short brief for Claudio and Gaia.) Tj ET"],
        ),
    )
    .unwrap(/* t */);

    let added = run_json(
        &root,
        &home,
        &[
            "docs",
            "add",
            long_pdf.to_str().unwrap(),
            short_pdf.to_str().unwrap(),
        ],
    );
    let long_doc = &added["documents"][0];
    let short_title = long_doc["title"].as_str().unwrap();
    let full_title = long_doc["full_title"].as_str().unwrap();
    assert!(
        short_title.chars().count() <= 120,
        "title must be <= 120 chars: {short_title}"
    );
    assert!(short_title.starts_with("REGOLAMENTO (UE) 2016/679 DEL PARLAMENTO"));
    assert!(short_title.ends_with('…'));
    assert!(full_title.contains("2016/679"));
    assert!(full_title.ends_with("(regolamento generale sulla protezione dei dati)"));

    let short_doc = &added["documents"][1];
    assert_eq!(short_doc["title"], "Orion Brief 2016/679");
    assert!(short_doc["full_title"].is_null());

    // `docs list --json` and `docs show` preserve `full_title`.
    let listed = run_json(&root, &home, &["docs", "list"]);
    let docs_arr = listed["documents"].as_array().unwrap();
    let found_long = docs_arr
        .iter()
        .find(|d| d["id"] == long_doc["id"])
        .expect(/* t */ "long doc in list");
    assert_eq!(found_long["title"], short_title);
    assert_eq!(found_long["full_title"], full_title);

    let long_id = long_doc["id"].as_str().unwrap();
    let show_text = run_ok(&root, &home, &["docs", "show", long_id]);
    assert!(show_text.contains(short_title), "{show_text}");
    assert!(
        show_text.contains(&format!("full title: {full_title}")),
        "docs show must display full title: {show_text}"
    );
}

#[test]
fn docs_fix_and_rename_cli_text_file_stdin_json_show_and_multilingual_search() {
    let dir = common::test_dir();
    let root = dir.path().join("root");
    let home = dir.path().join("home");

    // 1. Add an English PDF and a German HTML document, both containing date "2016".
    let en_pdf = dir.path().join("orion-charter.pdf");
    fs::write(
        &en_pdf,
        build_pdf(
            "Orion Charter",
            &["BT /F1 12 Tf 72 720 Td (Orion maintenance charter signed in 2016 by Claudio.) Tj ET"],
        ),
    )
    .unwrap(/* t */);
    let de_html = dir.path().join("vertrag.html");
    fs::write(
        &de_html,
        "<!doctype html><html lang=\"de\"><head><title>Wartungsvertrag Orion</title></head>\
         <body><article><h1>Laufzeit</h1>\
         <p>Der Vertrag fuer Gaia gilt ab 2016 ohne Unterbrechung.</p>\
         </article></body></html>",
    )
    .unwrap(/* t */);

    let added = run_json(
        &root,
        &home,
        &[
            "docs",
            "add",
            en_pdf.to_str().unwrap(),
            de_html.to_str().unwrap(),
        ],
    );
    let en_doc_id = added["documents"][0]["id"].as_str().unwrap().to_string();
    let de_doc_id = added["documents"][1]["id"].as_str().unwrap().to_string();
    let en_hash = added["documents"][0]["hash"].as_str().unwrap().to_string();
    let blob_before = fs::read(blob_path(&root, &en_hash)).unwrap(/* t */);

    let en_show = run_json(&root, &home, &["docs", "show", &en_doc_id]);
    let en_pid = en_show["passages"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(en_show["passages"][0]["corrected"], false);

    let de_show = run_json(&root, &home, &["docs", "show", &de_doc_id]);
    let de_pid = de_show["passages"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(de_show["passages"][0]["corrected"], false);

    // 2. Fix English passage via `--text` + `--json`.
    let fixed_en = run_json(
        &root,
        &home,
        &[
            "docs",
            "fix",
            &en_pid,
            "--text",
            "Orion maintenance charter signed in 2018 by Claudio.",
        ],
    );
    assert_eq!(fixed_en["unchanged"], false);
    assert_eq!(fixed_en["corrected"], true);
    assert_eq!(
        fixed_en["text"],
        "Orion maintenance charter signed in 2018 by Claudio."
    );

    // Same text again -> unchanged: true.
    let same_en = run_json(
        &root,
        &home,
        &[
            "docs",
            "fix",
            &en_pid,
            "--text",
            "Orion maintenance charter signed in 2018 by Claudio.",
        ],
    );
    assert_eq!(same_en["unchanged"], true);

    // Empty body is refused with exit code 2.
    let empty_fix = run_cli(&root, &home, &["docs", "fix", &en_pid, "--text", "   "]);
    assert_eq!(empty_fix.status.code(), Some(2));

    // 3. Fix German passage via `--file`, then via stdin!
    let fix_file = dir.path().join("de-fix.txt");
    fs::write(&fix_file, "Der Vertrag fuer Gaia gilt ab 2018 ohne Unterbrechung.\n").unwrap(/* t */);
    let fixed_de = run_json(
        &root,
        &home,
        &["docs", "fix", &de_pid, "--file", fix_file.to_str().unwrap()],
    );
    assert_eq!(fixed_de["unchanged"], false);
    assert_eq!(fixed_de["corrected"], true);

    // Also test stdin mode (piping text without --text / --file).
    let models = home.join("models");
    let mut child = Command::new(engramma_bin())
        .arg("--root")
        .arg(&root)
        .args(["docs", "fix", &de_pid, "--json"])
        .env("HOME", &home)
        .env("ENGRAMMA_MODEL_DIR", &models)
        .env("ENGRAMMA_NO_UPDATE_CHECK", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect(/* t */ "spawn docs fix stdin");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"Der Vertrag fuer Gaia gilt ab 2018 mit Verlaengerung.\n")
        .unwrap(/* t */);
    let stdin_out = child.wait_with_output().expect(/* t */ "wait");
    assert!(
        stdin_out.status.success(),
        "{}",
        String::from_utf8_lossy(&stdin_out.stderr)
    );
    let stdin_json: serde_json::Value =
        serde_json::from_slice(&stdin_out.stdout).expect(/* t */ "json");
    assert_eq!(stdin_json["unchanged"], false);
    assert_eq!(stdin_json["corrected"], true);

    // 4. `docs show` marks corrected passages both in human text and in `--json`.
    let show_en_text = run_ok(&root, &home, &["docs", "show", &en_doc_id]);
    assert!(
        show_en_text.contains("corrected"),
        "docs show must mark corrected passages: {show_en_text}"
    );
    let show_en_json = run_json(&root, &home, &["docs", "show", &en_doc_id]);
    assert_eq!(show_en_json["passages"][0]["corrected"], true);
    assert_eq!(show_en_json["passages"][0]["has_history"], true);

    // 5. Search in English and German finds "2018" and no longer finds "2016".
    let search_2018 = run_json(&root, &home, &["search", "--cell", "docs", "2018"]);
    let hits_2018 = search_2018["hits"].as_array().unwrap(/* t */);
    assert!(
        hits_2018
            .iter()
            .any(|h| h["note"]["id"] == en_pid && h["corrected"] == true)
    );
    assert!(
        hits_2018
            .iter()
            .any(|h| h["note"]["id"] == de_pid && h["corrected"] == true)
    );

    let search_2016 = run_json(&root, &home, &["search", "--cell", "docs", "2016"]);
    assert!(
        search_2016["hits"].as_array().unwrap(/* t */).is_empty(),
        "old date 2016 must no longer match: {search_2016}"
    );

    // 6. `docs rename` updates title and immediately changes passage citations.
    let ren = run_json(
        &root,
        &home,
        &["docs", "rename", &en_doc_id, "Orion Charter (2018)"],
    );
    assert_eq!(ren["unchanged"], false);
    assert_eq!(ren["title"], "Orion Charter (2018)");

    let search_after_rename = run_json(&root, &home, &["search", "--cell", "docs", "Claudio"]);
    let en_hit = search_after_rename["hits"]
        .as_array()
        .unwrap(/* t */)
        .iter()
        .find(|h| h["note"]["id"] == en_pid)
        .expect(/* t */ "renamed doc passage hit");
    assert_eq!(en_hit["cite"]["document"], "Orion Charter (2018)");
    assert!(
        en_hit["citation"]
            .as_str()
            .unwrap()
            .starts_with("Orion Charter (2018)")
    );

    // Original blob never changed.
    assert_eq!(
        fs::read(blob_path(&root, &en_hash)).unwrap(/* t */),
        blob_before
    );
}

#[test]
fn docs_add_reports_scan_and_footer_but_skips_blank() {
    let dir = common::test_dir();
    let root = dir.path().join("root");
    let home = dir.path().join("home");
    let pdf = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../engramma-docs/tests/ocr/misto.pdf"
    );
    let out = run_ok(&root, &home, &["docs", "add", "--no-embed", pdf]);
    assert!(out.contains("OCR candidates: 2, 4"), "{out}");
}
