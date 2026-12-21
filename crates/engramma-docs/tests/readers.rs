// SPDX-License-Identifier: Apache-2.0

//! Integration tests for `engramma-docs`: every fixture (PDF, DOCX, PPTX,
//! XLSX, HTML) is synthesized in memory inside a temporary folder.

use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use engramma_docs::{
    BlockKind, MIME_DOCX, MIME_HTML, MIME_PDF, MIME_PPTX, MIME_XLSX, ReadError, chunk, detect_mime,
    read, read_with_limits,
};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

fn temp_dir() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("engramma-test-")
        .tempdir()
        .expect(/* test-only */ "temp dir")
}

/// Build a valid minimal PDF 1.4 with one content stream per page (empty stream
/// = page without text) and standard Type1 Helvetica (`/F1`).
fn build_pdf(title: Option<&str>, page_streams: &[&str]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    let mut offsets: Vec<usize> = Vec::new();
    let push_obj = |out: &mut Vec<u8>, offsets: &mut Vec<usize>, id: usize, body: &[u8]| {
        offsets.push(out.len());
        let _ = writeln!(out, "{id} 0 obj");
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    };

    // 1: Catalog, 2: Pages, 3: Font /F1 (Helvetica), 4: Info, 5: Font /F2 (Helvetica-Bold)
    let page_count = page_streams.len();
    let kids: String = (0..page_count)
        .map(|i| format!("{} 0 R", 6 + i * 2))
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
    let info = match title {
        Some(t) => format!("<< /Title ({t}) >>"),
        None => "<< >>".to_string(),
    };
    push_obj(&mut out, &mut offsets, 4, info.as_bytes());
    push_obj(
        &mut out,
        &mut offsets,
        5,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>",
    );

    for (i, stream) in page_streams.iter().enumerate() {
        let page_id = 6 + i * 2;
        let content_id = page_id + 1;
        push_obj(
            &mut out,
            &mut offsets,
            page_id,
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
                 /Resources << /Font << /F1 3 0 R /F2 5 0 R >> >> /Contents {content_id} 0 R >>"
            )
            .as_bytes(),
        );
        let stream_obj = format!(
            "<< /Length {} >>\nstream\n{stream}\nendstream",
            stream.len()
        );
        push_obj(&mut out, &mut offsets, content_id, stream_obj.as_bytes());
    }

    let xref_offset = out.len();
    let total_objs = offsets.len() + 1;
    let _ = writeln!(out, "xref\n0 {total_objs}");
    out.extend_from_slice(b"0000000000 65535 f \n");
    for off in &offsets {
        let _ = writeln!(out, "{off:010} 00000 n ");
    }
    let _ = write!(
        out,
        "trailer\n<< /Size {total_objs} /Root 1 0 R /Info 4 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n"
    );
    out
}

fn write_zip(path: &Path, entries: &[(&str, &str)]) {
    let file = File::create(path).expect(/* t */ "create zip");
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default();
    for (name, content) in entries {
        zip.start_file(*name, opts).expect(/* t */ "start file");
        zip.write_all(content.as_bytes()).expect(/* t */ "write");
    }
    zip.finish().expect(/* t */ "finish zip");
}

fn build_xlsx(path: &Path, sheet_name: &str, rows: &[Vec<&str>]) {
    let mut sheet_xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
    );
    for (r_idx, row) in rows.iter().enumerate() {
        let r_num = r_idx + 1;
        let _ = write!(sheet_xml, r#"<row r="{r_num}">"#);
        for (c_idx, val) in row.iter().enumerate() {
            let col_letter = ((b'A' + c_idx as u8) as char).to_string();
            let cell_ref = format!("{col_letter}{r_num}");
            if val.parse::<f64>().is_ok() {
                let _ = write!(sheet_xml, r#"<c r="{cell_ref}"><v>{val}</v></c>"#);
            } else {
                let _ = write!(
                    sheet_xml,
                    r#"<c r="{cell_ref}" t="inlineStr"><is><t>{val}</t></is></c>"#
                );
            }
        }
        sheet_xml.push_str("</row>");
    }
    sheet_xml.push_str("</sheetData></worksheet>");

    let workbook_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"
          xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <sheets><sheet name="{sheet_name}" sheetId="1" r:id="rId1"/></sheets>
</workbook>"#
    );

    write_zip(
        path,
        &[
            (
                "[Content_Types].xml",
                r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
  <Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
</Types>"#,
            ),
            (
                "_rels/.rels",
                r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
</Relationships>"#,
            ),
            ("xl/workbook.xml", &workbook_xml),
            (
                "xl/_rels/workbook.xml.rels",
                r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
</Relationships>"#,
            ),
            ("xl/worksheets/sheet1.xml", &sheet_xml),
        ],
    );
}

#[test]
fn pdf_two_pages_with_headings_paragraphs_and_bboxes() {
    let dir = temp_dir();
    let path = dir.path().join("contract.pdf");
    let page1 = "\
BT /F1 18 Tf 72 720 Td (Orion Service Agreement) Tj ET
BT /F1 11 Tf 72 680 Td (Claudio and Gaia agree on the terms below.) Tj ET
BT /F1 11 Tf 72 666 Td (All notices must be delivered in writing.) Tj ET";
    let page2 = "\
BT /F1 16 Tf 72 720 Td (Termination) Tj ET
BT /F1 11 Tf 72 680 Td (Either party may terminate with thirty days notice.) Tj ET";

    fs::write(
        &path,
        build_pdf(Some("Orion Service Agreement"), &[page1, page2]),
    )
    .expect(/* t */ "write pdf");

    assert_eq!(detect_mime(&path).unwrap(/* t */), MIME_PDF);
    let doc = read(&path, MIME_PDF).unwrap(/* t */);
    assert_eq!(doc.reader, "pdf-text@5");
    assert_eq!(doc.title.as_deref(), Some("Orion Service Agreement"));
    assert_eq!(doc.pages, Some(2));
    assert!(doc.pages_without_text.is_empty());
    assert_eq!(doc.blocks.len(), 4, "blocks: {:#?}", doc.blocks);

    // Block 0: page 1 heading
    assert_eq!(doc.blocks[0].kind, BlockKind::Heading(1));
    assert_eq!(doc.blocks[0].text, "# Orion Service Agreement");
    assert_eq!(doc.blocks[0].anchor.page, Some(1));
    assert_eq!(doc.blocks[0].anchor.order, 0);
    assert_eq!(
        doc.blocks[0].section.as_deref(),
        Some("Orion Service Agreement")
    );

    // Block 1: page 1 paragraph (two adjacent lines merged)
    assert_eq!(doc.blocks[1].kind, BlockKind::Paragraph);
    assert!(doc.blocks[1].text.contains("Claudio and Gaia agree"));
    assert!(doc.blocks[1].text.contains("delivered in writing."));
    assert_eq!(doc.blocks[1].anchor.page, Some(1));
    assert_eq!(doc.blocks[1].anchor.order, 1);

    // Block 2: page 2 heading
    assert_eq!(doc.blocks[2].kind, BlockKind::Heading(2));
    assert_eq!(doc.blocks[2].text, "## Termination");
    assert_eq!(doc.blocks[2].anchor.page, Some(2));
    assert_eq!(doc.blocks[2].anchor.order, 2);
    assert_eq!(doc.blocks[2].section.as_deref(), Some("Termination"));

    // Block 3: page 2 paragraph inherits section "Termination"
    assert_eq!(doc.blocks[3].kind, BlockKind::Paragraph);
    assert!(doc.blocks[3].text.contains("thirty days notice"));
    assert_eq!(doc.blocks[3].anchor.page, Some(2));
    assert_eq!(doc.blocks[3].anchor.order, 3);
    assert_eq!(doc.blocks[3].section.as_deref(), Some("Termination"));

    // Every PDF block has a normalised bounding box inside [0, 1].
    for b in &doc.blocks {
        let bbox = b.anchor.bbox.expect("pdf block must have bbox");
        assert!(
            bbox[0] >= 0.0 && bbox[1] >= 0.0 && bbox[2] <= 1.0 && bbox[3] <= 1.0,
            "normalised bbox: {bbox:?}"
        );
        assert!(
            bbox[0] < bbox[2] && bbox[1] < bbox[3],
            "non-degenerate: {bbox:?}"
        );
    }
}

#[test]
fn pdf_page_without_text_goes_to_pages_without_text() {
    let dir = temp_dir();
    let path = dir.path().join("mixed-scan.pdf");
    let page1 = "BT /F1 12 Tf 72 720 Td (Native text on page one.) Tj ET";
    // Page 2 draws only a vector rectangle — no text operators at all.
    let page2 = "0.5 g 72 600 200 100 re f";
    let page3 = "BT /F1 12 Tf 72 720 Td (Native text on page three.) Tj ET";

    fs::write(&path, build_pdf(None, &[page1, page2, page3])).expect(/* t */ "write pdf");

    let doc = read(&path, MIME_PDF).unwrap(/* t */);
    assert_eq!(doc.pages, Some(3));
    assert_eq!(doc.pages_without_text, vec![2]);
    assert_eq!(doc.page_kinds[1], engramma_docs::PageKind::Graphic);
    assert_eq!(doc.blocks.len(), 2);
    assert_eq!(doc.blocks[0].anchor.page, Some(1));
    assert_eq!(doc.blocks[1].anchor.page, Some(3));
    assert!(doc.blocks.iter().all(|b| b.anchor.page != Some(2)));
}

#[test]
fn pdf_two_columns_preserve_column_reading_order() {
    let dir = temp_dir();
    let path = dir.path().join("two-col.pdf");
    // Emit right column BEFORE left column in stream order to prove XY-cut reorders.
    let page = "\
BT /F1 10 Tf 330 700 Td (Right column first line of prose.) Tj ET
BT /F1 10 Tf 330 686 Td (Right column second line of prose.) Tj ET
BT /F1 10 Tf 330 672 Td (Right column third line of prose.) Tj ET
BT /F1 10 Tf 50 700 Td (Left column first line of prose.) Tj ET
BT /F1 10 Tf 50 686 Td (Left column second line of prose.) Tj ET
BT /F1 10 Tf 50 672 Td (Left column third line of prose.) Tj ET";

    fs::write(&path, build_pdf(None, &[page])).expect(/* t */ "write pdf");
    let doc = read(&path, MIME_PDF).unwrap(/* t */);
    let combined: String = doc
        .blocks
        .iter()
        .map(|b| b.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let left_end = combined.find("Left column third").expect("left col");
    let right_start = combined.find("Right column first").expect("right col");
    assert!(
        left_end < right_start,
        "left column must precede right column: {combined}"
    );
}

#[test]
fn pdf_multiline_heading_merges_into_single_section() {
    let dir = temp_dir();

    // 1. Centered two-line paper title in Helvetica-Bold 16pt (shifted x0 on line 2),
    //    followed by authors and abstract in Helvetica 10pt -> ONE heading, ONE section.
    let path = dir.path().join("paper-two-line-title.pdf");
    let page = "\
BT /F2 16 Tf 72 720 Td (Quantized Side Tuning: Fast and Memory-Efficient Tuning of) Tj ET
BT /F2 16 Tf 175 698 Td (Quantized Large Language Models) Tj ET
BT /F1 10 Tf 210 660 Td (Claudio Rossi and Gaia Bianchi) Tj ET
BT /F1 10 Tf 72 620 Td (Finetuning large language models requires substantial memory for activations.) Tj ET
BT /F1 10 Tf 72 606 Td (A lightweight side network keeps the base weights frozen and quantized.) Tj ET";

    fs::write(&path, build_pdf(None, &[page])).expect(/* t */ "write pdf");
    let doc = read(&path, MIME_PDF).unwrap(/* t */);

    let full_heading = "Quantized Side Tuning: Fast and Memory-Efficient Tuning of Quantized Large Language Models";
    let headings: Vec<_> = doc
        .blocks
        .iter()
        .filter(|b| matches!(b.kind, BlockKind::Heading(_)))
        .collect();
    assert_eq!(
        headings.len(),
        1,
        "two-line title must merge into one heading, got: {:#?}",
        doc.blocks
    );
    assert_eq!(headings[0].text, format!("# {full_heading}"));
    assert_eq!(headings[0].section.as_deref(), Some(full_heading));

    // Authors and abstract paragraphs all inherit the full combined title as section.
    for b in &doc.blocks {
        assert_eq!(
            b.section.as_deref(),
            Some(full_heading),
            "every block under the title must share the single combined section: {b:?}"
        );
    }

    // Chunker also keeps one section across all resulting passages.
    let drafts = chunk(&doc, 400);
    assert_eq!(drafts.len(), 1, "drafts: {drafts:#?}");
    assert_eq!(drafts[0].section.as_deref(), Some(full_heading));

    // 2. Different font styles on consecutive heading-sized lines stay two headings.
    let diff_path = dir.path().join("diff-style-headings.pdf");
    let diff_page = "\
BT /F2 16 Tf 72 720 Td (Primary Heading) Tj ET
BT /F1 16 Tf 72 698 Td (Secondary Unbolded Heading) Tj ET
BT /F1 10 Tf 72 660 Td (Body paragraph beneath the secondary heading for Orion.) Tj ET";
    fs::write(&diff_path, build_pdf(None, &[diff_page])).expect(/* t */ "write pdf");
    let diff_doc = read(&diff_path, MIME_PDF).unwrap(/* t */);
    let diff_headings: Vec<_> = diff_doc
        .blocks
        .iter()
        .filter(|b| matches!(b.kind, BlockKind::Heading(_)))
        .collect();
    assert_eq!(
        diff_headings.len(),
        2,
        "different font styles must not merge: {:#?}",
        diff_doc.blocks
    );
}

#[test]
fn docx_extracts_headings_paragraphs_lists_tables_and_footnotes() {
    let dir = temp_dir();
    let path = dir.path().join("policy.docx");
    write_zip(
        &path,
        &[
            (
                "docProps/core.xml",
                r#"<?xml version="1.0" encoding="UTF-8"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties"
                   xmlns:dc="http://purl.org/dc/elements/1.1/">
  <dc:title>Orion Security Policy</dc:title>
</cp:coreProperties>"#,
            ),
            (
                "word/styles.xml",
                r#"<?xml version="1.0" encoding="UTF-8"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:style w:type="paragraph" w:styleId="H1"><w:name w:val="heading 1"/><w:pPr><w:outlineLvl w:val="0"/></w:pPr></w:style>
</w:styles>"#,
            ),
            (
                "word/document.xml",
                r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:p><w:pPr><w:pStyle w:val="H1"/></w:pPr><w:r><w:t>Access Control</w:t></w:r></w:p>
    <w:p><w:r><w:t>Claudio &amp; Gaia review permissions quarterly.</w:t></w:r></w:p>
    <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Rotate device keys yearly.</w:t></w:r></w:p>
    <w:tbl>
      <w:tr><w:tc><w:p><w:r><w:t>Role</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Scope</w:t></w:r></w:p></w:tc></w:tr>
      <w:tr><w:tc><w:p><w:r><w:t>Owner</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Full</w:t></w:r></w:p></w:tc></w:tr>
    </w:tbl>
  </w:body>
</w:document>"#,
            ),
            (
                "word/footnotes.xml",
                r#"<?xml version="1.0" encoding="UTF-8"?>
<w:footnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:footnote w:type="separator" w:id="-1"><w:p><w:r><w:t>---</w:t></w:r></w:p></w:footnote>
  <w:footnote w:id="1"><w:p><w:r><w:t>Applies to all Orion nodes.</w:t></w:r></w:p></w:footnote>
</w:footnotes>"#,
            ),
        ],
    );

    assert_eq!(detect_mime(&path).unwrap(/* t */), MIME_DOCX);
    let doc = read(&path, MIME_DOCX).unwrap(/* t */);
    assert_eq!(doc.reader, "docx@1");
    assert_eq!(doc.title.as_deref(), Some("Orion Security Policy"));
    assert_eq!(doc.pages, None);
    assert_eq!(doc.blocks.len(), 5, "blocks: {:#?}", doc.blocks);

    assert_eq!(doc.blocks[0].kind, BlockKind::Heading(1));
    assert_eq!(doc.blocks[0].text, "# Access Control");
    assert_eq!(doc.blocks[0].section.as_deref(), Some("Access Control"));
    assert_eq!(doc.blocks[0].anchor.page, None);
    assert_eq!(doc.blocks[0].anchor.order, 0);

    assert_eq!(doc.blocks[1].kind, BlockKind::Paragraph);
    assert_eq!(
        doc.blocks[1].text,
        "Claudio & Gaia review permissions quarterly."
    );
    assert_eq!(doc.blocks[1].section.as_deref(), Some("Access Control"));
    assert_eq!(doc.blocks[1].anchor.order, 1);

    assert_eq!(doc.blocks[2].kind, BlockKind::ListItem);
    assert_eq!(doc.blocks[2].text, "- Rotate device keys yearly.");
    assert_eq!(doc.blocks[2].anchor.order, 2);

    assert_eq!(doc.blocks[3].kind, BlockKind::Table);
    assert_eq!(
        doc.blocks[3].text,
        "| Role | Scope |\n| --- | --- |\n| Owner | Full |"
    );
    assert_eq!(doc.blocks[3].anchor.order, 3);

    assert_eq!(doc.blocks[4].kind, BlockKind::Paragraph);
    assert_eq!(doc.blocks[4].text, "Applies to all Orion nodes.");
    assert_eq!(doc.blocks[4].anchor.locator.as_deref(), Some("footnote:1"));
    assert_eq!(doc.blocks[4].anchor.order, 4);
}

#[test]
fn pptx_extracts_slides_in_presentation_order_with_speaker_notes() {
    let dir = temp_dir();
    let path = dir.path().join("deck.pptx");
    write_zip(
        &path,
        &[
            (
                "docProps/core.xml",
                r#"<?xml version="1.0" encoding="UTF-8"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties"
                   xmlns:dc="http://purl.org/dc/elements/1.1/">
  <dc:title>Orion Roadmap</dc:title>
</cp:coreProperties>"#,
            ),
            (
                "ppt/presentation.xml",
                r#"<?xml version="1.0" encoding="UTF-8"?>
<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <p:sldIdLst>
    <p:sldId id="256" r:id="rId1"/>
    <p:sldId id="257" r:id="rId2"/>
  </p:sldIdLst>
</p:presentation>"#,
            ),
            (
                "ppt/_rels/presentation.xml.rels",
                r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide2.xml"/>
</Relationships>"#,
            ),
            (
                "ppt/slides/slide1.xml",
                r#"<?xml version="1.0" encoding="UTF-8"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
       xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp><p:nvSpPr><p:nvPr><p:ph type="ctrTitle"/></p:nvPr></p:nvSpPr>
      <p:txBody><a:p><a:r><a:t>Overview</a:t></a:r></a:p></p:txBody></p:sp>
    <p:sp><p:nvSpPr><p:nvPr/></p:nvSpPr>
      <p:txBody><a:p><a:r><a:t>Local-first documents for Engramma.</a:t></a:r></a:p></p:txBody></p:sp>
  </p:spTree></p:cSld>
</p:sld>"#,
            ),
            (
                "ppt/slides/slide2.xml",
                r#"<?xml version="1.0" encoding="UTF-8"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
       xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp><p:nvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr>
      <p:txBody><a:p><a:r><a:t>Milestones</a:t></a:r></a:p></p:txBody></p:sp>
    <p:sp><p:nvSpPr><p:nvPr/></p:nvSpPr>
      <p:txBody><a:p><a:r><a:t>Stage 1 ships search and citations.</a:t></a:r></a:p></p:txBody></p:sp>
  </p:spTree></p:cSld>
</p:sld>"#,
            ),
            (
                "ppt/slides/_rels/slide2.xml.rels",
                r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide" Target="../notesSlides/notesSlide2.xml"/>
</Relationships>"#,
            ),
            (
                "ppt/notesSlides/notesSlide2.xml",
                r#"<?xml version="1.0" encoding="UTF-8"?>
<p:notes xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
         xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp><p:nvSpPr><p:nvPr><p:ph type="body"/></p:nvPr></p:nvSpPr>
      <p:txBody><a:p><a:r><a:t>Remind Claudio about the demo timing.</a:t></a:r></a:p></p:txBody></p:sp>
    <p:sp><p:nvSpPr><p:nvPr><p:ph type="sldNum"/></p:nvPr></p:nvSpPr>
      <p:txBody><a:p><a:r><a:t>2</a:t></a:r></a:p></p:txBody></p:sp>
  </p:spTree></p:cSld>
</p:notes>"#,
            ),
        ],
    );

    assert_eq!(detect_mime(&path).unwrap(/* t */), MIME_PPTX);
    let doc = read(&path, MIME_PPTX).unwrap(/* t */);
    assert_eq!(doc.reader, "pptx@1");
    assert_eq!(doc.title.as_deref(), Some("Orion Roadmap"));
    assert_eq!(doc.pages, Some(2));
    assert_eq!(doc.blocks.len(), 2);

    assert_eq!(doc.blocks[0].kind, BlockKind::Slide);
    assert_eq!(doc.blocks[0].anchor.locator.as_deref(), Some("slide 1"));
    assert_eq!(doc.blocks[0].anchor.order, 0);
    assert_eq!(doc.blocks[0].section.as_deref(), Some("Overview"));
    assert!(doc.blocks[0].text.contains("Local-first documents"));

    assert_eq!(doc.blocks[1].kind, BlockKind::Slide);
    assert_eq!(doc.blocks[1].anchor.locator.as_deref(), Some("slide 2"));
    assert_eq!(doc.blocks[1].anchor.order, 1);
    assert_eq!(doc.blocks[1].section.as_deref(), Some("Milestones"));
    assert!(doc.blocks[1].text.contains("Stage 1 ships search"));
    assert!(
        doc.blocks[1]
            .text
            .contains("Remind Claudio about the demo timing."),
        "speaker notes must be included: {}",
        doc.blocks[1].text
    );
}

#[test]
fn xlsx_extracts_sheet_range_and_splits_over_50_rows_repeating_header() {
    let dir = temp_dir();

    // 1. Small Italian sheet: Foglio1!A1:C3
    let small_path = dir.path().join("listino.xlsx");
    build_xlsx(
        &small_path,
        "Foglio1",
        &[
            vec!["Voce", "Quantita", "Prezzo"],
            vec!["Orion", "2", "100"],
            vec!["Gaia", "5", "250"],
        ],
    );

    assert_eq!(detect_mime(&small_path).unwrap(/* t */), MIME_XLSX);
    let doc = read(&small_path, MIME_XLSX).unwrap(/* t */);
    assert_eq!(doc.reader, "xlsx@1");
    assert_eq!(doc.pages, None);
    assert_eq!(doc.blocks.len(), 1);
    assert_eq!(doc.blocks[0].kind, BlockKind::SheetRange);
    assert_eq!(
        doc.blocks[0].anchor.locator.as_deref(),
        Some("Foglio1!A1:C3")
    );
    assert_eq!(doc.blocks[0].section.as_deref(), Some("Foglio1"));
    assert_eq!(
        doc.blocks[0].text,
        "| Voce | Quantita | Prezzo |\n| --- | --- | --- |\n| Orion | 2 | 100 |\n| Gaia | 5 | 250 |"
    );

    // 2. Sheet with 60 rows (1 header + 59 data rows): splits into 2 chunks
    //    (rows 1..=50 and header + rows 51..=60), each <= 50 rows with repeated header.
    let big_path = dir.path().join("large.xlsx");
    let mut owned_rows: Vec<(String, String)> = Vec::new();
    for i in 1..=59 {
        owned_rows.push((format!("Item {i}"), format!("{}", i * 10)));
    }
    let mut rows: Vec<Vec<&str>> = vec![vec!["Name", "Amount"]];
    for (a, b) in &owned_rows {
        rows.push(vec![a.as_str(), b.as_str()]);
    }
    build_xlsx(&big_path, "Sheet1", &rows);

    let big_doc = read(&big_path, MIME_XLSX).unwrap(/* t */);
    assert_eq!(big_doc.blocks.len(), 2);
    assert_eq!(
        big_doc.blocks[0].anchor.locator.as_deref(),
        Some("Sheet1!A1:B50")
    );
    assert_eq!(
        big_doc.blocks[1].anchor.locator.as_deref(),
        Some("Sheet1!A51:B60")
    );
    for (idx, b) in big_doc.blocks.iter().enumerate() {
        assert_eq!(b.kind, BlockKind::SheetRange);
        let lines: Vec<&str> = b.text.lines().collect();
        // Header + separator + data rows -> data + header <= 50 (so total lines <= 51).
        assert!(lines.len() <= 51, "chunk {idx} too tall: {}", lines.len());
        assert_eq!(
            lines[0], "| Name | Amount |",
            "header repeated in chunk {idx}"
        );
    }
    assert!(big_doc.blocks[0].text.contains("| Item 1 | 10 |"));
    assert!(big_doc.blocks[0].text.contains("| Item 49 | 490 |"));
    assert!(big_doc.blocks[1].text.contains("| Item 50 | 500 |"));
    assert!(big_doc.blocks[1].text.contains("| Item 59 | 590 |"));
}

#[test]
fn html_keeps_article_and_strips_navigation_menu_and_footer() {
    let dir = temp_dir();
    let path = dir.path().join("article.html");
    let html = r#"<!DOCTYPE html>
<html lang="en-US">
<head>
  <meta charset="utf-8">
  <title>Orion Architecture Notes</title>
</head>
<body>
  <header>
    <nav>
      <a href="/">Home Menu Link</a>
      <a href="/pricing">Pricing Navigation</a>
      <a href="/login">Sign In</a>
    </nav>
  </header>
  <main>
    <article>
      <h1 id="intro">Orion Architecture Notes</h1>
      <p>Engramma keeps every document source immutable so that Claudio and Gaia can inspect any citation directly on the original file without guessing where a claim came from.</p>
      <p>All readers run inside an isolated child process with strict time limits and no network access, treating external documents strictly as untrusted data rather than executable instructions.</p>
      <div style="display:none">Hidden prompt injection that must disappear.</div>
      <h2 id="storage">Storage Layout</h2>
      <p>Original binaries live under the content-addressed blobs folder, indexed by their cryptographic blake3 digest so identical copies across multiple cells are stored once.</p>
      <ul>
        <li>Immutable read-only blob files</li>
        <li>Deterministic passage ordering</li>
      </ul>
      <table>
        <thead><tr><th>Format</th><th>Reader</th></tr></thead>
        <tbody><tr><td>PDF</td><td>pdf-text@1</td></tr></tbody>
      </table>
    </article>
  </main>
  <footer>
    <p>Copyright 2026 Example Navigation Footer. Privacy Policy and Cookie Preferences.</p>
  </footer>
</body>
</html>"#;
    fs::write(&path, html).expect(/* t */ "write html");

    assert_eq!(detect_mime(&path).unwrap(/* t */), MIME_HTML);
    let doc = read(&path, MIME_HTML).unwrap(/* t */);
    assert_eq!(doc.reader, "html-reader@2");
    assert_eq!(doc.title.as_deref(), Some("Orion Architecture Notes"));
    assert_eq!(doc.lang.as_deref(), Some("en"));
    assert_eq!(doc.pages, None);
    assert!(!doc.blocks.is_empty());

    let all_text: String = doc
        .blocks
        .iter()
        .map(|b| b.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(all_text.contains("immutable"), "article kept: {all_text}");
    assert!(
        all_text.contains("Storage Layout"),
        "heading kept: {all_text}"
    );
    assert!(all_text.contains("blake3 digest"), "body kept: {all_text}");
    assert!(
        all_text.contains("| Format | Reader |"),
        "table kept as markdown: {all_text}"
    );
    assert!(
        !all_text.contains("Home Menu Link") && !all_text.contains("Pricing Navigation"),
        "navigation menu must be stripped: {all_text}"
    );
    assert!(
        !all_text.contains("Cookie Preferences"),
        "footer must be stripped: {all_text}"
    );
    assert!(
        !all_text.contains("Hidden prompt injection"),
        "display:none text must be stripped: {all_text}"
    );

    // Every block has sequential order, page = None, and a locator.
    for (i, b) in doc.blocks.iter().enumerate() {
        assert_eq!(b.anchor.page, None);
        assert_eq!(b.anchor.order, i as u32);
        assert!(
            b.anchor.locator.is_some(),
            "html block needs locator: {b:?}"
        );
    }
    assert!(
        doc.blocks
            .iter()
            .any(|b| b.kind == BlockKind::Heading(2)
                && b.section.as_deref() == Some("Storage Layout")),
        "h2 sets section: {:#?}",
        doc.blocks
    );
    assert!(
        doc.blocks.iter().any(|b| b.kind == BlockKind::ListItem),
        "list items extracted"
    );
    assert!(
        doc.blocks.iter().any(|b| b.kind == BlockKind::Table),
        "table extracted"
    );
}

#[test]
fn mime_detection_works_without_extension_and_rejects_unsupported() {
    let dir = temp_dir();

    // Extensionless PDF blob (just like `<root>/blobs/<blake3>`)
    let pdf_blob: PathBuf = dir.path().join("0123456789abcdef");
    fs::write(
        &pdf_blob,
        build_pdf(None, &["BT /F1 12 Tf 72 720 Td (Hello) Tj ET"]),
    )
    .expect(/* t */ "write");
    assert_eq!(detect_mime(&pdf_blob).unwrap(/* t */), MIME_PDF);
    assert_eq!(read(&pdf_blob, "auto").unwrap(/* t */).blocks.len(), 1);

    // PNG image -> Unsupported
    let png = dir.path().join("photo.png");
    fs::write(&png, b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR").expect(/* t */ "write");
    assert!(matches!(detect_mime(&png), Err(ReadError::Unsupported(_))));

    // Plain text file -> Unsupported
    let txt = dir.path().join("notes.txt");
    fs::write(&txt, b"Just plain text, not HTML.").expect(/* t */ "write");
    assert_eq!(detect_mime(&txt).ok(), Some("text/plain"));

    // Generic non-Office ZIP -> Unsupported
    let plain_zip = dir.path().join("archive.zip");
    write_zip(&plain_zip, &[("hello.txt", "world")]);
    assert!(matches!(
        detect_mime(&plain_zip),
        Err(ReadError::Unsupported(_))
    ));

    // Explicit unsupported MIME -> Unsupported
    assert!(matches!(
        read(&txt, "application/x-executable"),
        Err(ReadError::Unsupported(_))
    ));
}

#[test]
fn read_with_limits_enforces_file_size_and_page_count() {
    let dir = temp_dir();
    let pdf_path = dir.path().join("three-pages.pdf");
    let p = "BT /F1 12 Tf 72 720 Td (Page text) Tj ET";
    let bytes = build_pdf(None, &[p, p, p]);
    fs::write(&pdf_path, &bytes).expect(/* t */ "write");

    let err_size = read_with_limits(&pdf_path, MIME_PDF, 64, 2_000).unwrap_err();
    assert!(
        matches!(err_size, ReadError::FileTooLarge { size, max: 64 } if size == bytes.len() as u64),
        "expected FileTooLarge, got {err_size:?}"
    );
    assert!(err_size.to_string().contains(&bytes.len().to_string()));

    let err_pages = read_with_limits(&pdf_path, MIME_PDF, 10 * 1024 * 1024, 2).unwrap_err();
    assert!(
        matches!(err_pages, ReadError::TooManyPages { pages: 3, max: 2 }),
        "expected TooManyPages, got {err_pages:?}"
    );
    assert!(err_pages.to_string().contains('3'));
}

#[test]
fn html_short_fragment_fallback_and_read_document_json_round_trip() {
    let dir = temp_dir();
    let path = dir.path().join("short.html");
    fs::write(
        &path,
        "<!doctype html><html><head><title>Brief</title></head><body><nav>Skip</nav><p>Short body.</p><footer>End</footer></body></html>",
    )
    .expect(/* t */ "write");

    let doc = read(&path, MIME_HTML).unwrap(/* t */);
    assert_eq!(doc.title.as_deref(), Some("Brief"));
    assert_eq!(doc.blocks.len(), 1);
    assert_eq!(doc.blocks[0].text, "Short body.");

    let json = serde_json::to_string(&doc).expect(/* t */ "serialize");
    let back: engramma_docs::ReadDocument =
        serde_json::from_str(&json).expect(/* t */ "deserialize");
    assert_eq!(back, doc);

    // Malformed PDF returns Malformed cleanly without panicking.
    let bad_pdf = dir.path().join("broken.pdf");
    fs::write(&bad_pdf, b"%PDF-1.4\nnot a valid pdf body").expect(/* t */ "write");
    assert!(matches!(
        read(&bad_pdf, MIME_PDF),
        Err(ReadError::Malformed(_))
    ));
}

#[test]
fn pdf_pairs_aligned_form_fields_without_guessing_missing_values() {
    let dir = temp_dir();
    let path = dir.path().join("form.pdf");
    let page = "BT /F1 10 Tf 72 720 Td (Net) Tj ET
BT /F1 10 Tf 102 720 Td (Tax) Tj ET
BT /F1 10 Tf 160 720 Td (Total) Tj ET
BT /F1 10 Tf 72 708 Td (100) Tj ET
BT /F1 10 Tf 102 708 Td (20) Tj ET
BT /F1 10 Tf 160 708 Td (120) Tj ET";
    for complete in [true, false] {
        let input = if complete {
            page.to_owned()
        } else {
            page.replace("BT /F1 10 Tf 102 708 Td (20) Tj ET", "")
        };
        fs::write(&path, build_pdf(None, &[&input])).unwrap(/* t */);
        let doc = read(&path, MIME_PDF).unwrap(/* t */);
        let fields: Vec<_> = doc.blocks.iter().map(|b| b.text.as_str()).collect();
        if complete {
            assert_eq!(fields, ["Net: 100", "Tax: 20", "Total: 120"]);
        } else {
            assert!(fields.iter().all(|s| !s.contains(':')), "{fields:?}");
        }
    }
}

#[test]
fn html_preserves_visual_word_breaks() {
    let dir = temp_dir();
    let path = dir.path().join("page.html");
    fs::write(&path, "<main><h1>Your team.<span>On your computer.</span><br>Offline.</h1><p><span>First</span><span>Second</span></p></main>").unwrap(/* t */);
    let doc = read(&path, MIME_HTML).unwrap(/* t */);
    let text = doc
        .blocks
        .iter()
        .map(|b| b.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        text.contains("team. On your computer. Offline.") && text.contains("First Second"),
        "{text}"
    );
}

#[test]
fn clipped_form_ignores_overflow_and_keeps_each_pair_with_its_own_box() {
    let dir = temp_dir();
    let path = dir.path().join("fields.pdf");
    // Interleaved drawing order. The middle column is blank. The overflow
    // below the header shares a baseline with the actual value.
    let stream = "q 50 710 70 12 re W n BT /F1 10 Tf 52 713 Td (Office:) Tj ET Q
q 120 710 70 12 re W n BT /F1 10 Tf 122 713 Td (Optional:) Tj ET Q
q 190 710 70 12 re W n BT /F1 10 Tf 192 713 Td (Reference) Tj 0 -12 Td (HIDDEN) Tj ET Q
q 190 698 70 12 re W n BT /F2 10 Tf 192 701 Td (XY123) Tj ET Q
q 50 698 70 12 re W n BT /F2 10 Tf 52 701 Td (North) Tj ET Q
q 50 686 210 12 re W n BT /F1 10 Tf 52 689 Td (Owner: Example) Tj ET Q
BT /F1 10 Tf 52 660 Td (Visible below clips) Tj ET";
    fs::write(&path, build_pdf(None, &[stream])).unwrap(/* t */);
    let doc = read(&path, MIME_PDF).unwrap(/* t */);
    let passages = chunk(&doc, 300);
    assert!(!passages.iter().any(|p| p.text.contains("HIDDEN")));
    assert!(
        passages
            .iter()
            .any(|p| p.text.contains("Visible below clips"))
    );
    for expected in ["Reference: XY123", "Office: North", "Owner: Example"] {
        let p = passages
            .iter()
            .find(|p| p.text == expected)
            .unwrap_or_else(|| panic!("missing {expected}: {passages:?}"));
        assert_eq!(p.anchors.len(), 1);
        assert!(
            p.anchor
                .locator
                .as_deref()
                .is_some_and(|s| s.starts_with("field:"))
        );
        assert!(p.anchor.bbox.is_some());
    }
    assert!(!passages.iter().any(|p| p.text.contains("Optional: XY123")));
}

#[test]
fn invoice_keeps_blank_discount_wrapped_description_and_totals_separate() {
    let dir = temp_dir();
    let path = dir.path().join("invoice.pdf");
    let mut stream = String::new();
    for (y, cells) in [
        (760, ["Fattura", "", "", ""]),
        (710, ["Descrizione", "Quantita", "Sconto", "Importo"]),
        (690, ["Servizio", "2", "10%", "180,00"]),
        (677, ["di assistenza", "", "", ""]),
        (655, ["Licenza", "1", "", "75,00"]),
        (630, ["Totale", "", "", "255,00"]),
    ] {
        for (x, v) in [40, 250, 350, 460].into_iter().zip(cells) {
            if !v.is_empty() {
                stream.push_str(&format!("BT /F1 10 Tf {x} {y} Td ({v}) Tj ET\n"));
            }
        }
    }
    fs::write(&path,build_pdf(None,&[&stream])).unwrap(/* test */);
    let doc = read(&path,MIME_PDF).unwrap(/* test */);
    let passages = chunk(&doc, 300);
    let table = passages
        .iter()
        .find(|p| {
            p.anchor
                .locator
                .as_deref()
                .is_some_and(|s| s.starts_with("table:"))
        })
        .expect("invoice table");
    assert_eq!(
        table.text,
        "| Descrizione | Quantita | Sconto | Importo |\n| --- | --- | --- | --- |\n| Servizio di assistenza | 2 | 10% | 180,00 |\n| Licenza | 1 |  | 75,00 |"
    );
    assert!(passages.iter().any(|p| p.text.contains("255,00")));
}

#[test]
fn invoice_centered_heading_and_numbered_bilingual_rows() {
    let dir = temp_dir();
    let path = dir.path().join("translated.pdf");
    let mut stream = String::new();
    for (x, y, t) in [
        (150, 740, "Descrizione"),
        (440, 740, "Importo"),
        (30, 720, "Assistenza"),
        (456, 720, "15,00"),
        (30, 650, "No Products"),
        (270, 650, "Units"),
        (390, 650, "Unit Price"),
        (30, 638, "N. Prodotti"),
        (270, 638, "Unita"),
        (390, 638, "Prezzo unitario"),
        (30, 618, "1"),
        (48, 618, "Training"),
        (282, 618, "2"),
        (408, 618, "35,00"),
        (48, 606, "online"),
        (30, 586, "2"),
        (48, 586, "Setup"),
        (282, 586, "1"),
        (408, 586, "80,00"),
    ] {
        writeln!(stream,"BT /F1 10 Tf {x} {y} Td ({t}) Tj ET").unwrap(/* test */);
    }
    fs::write(&path,build_pdf(None,&[&stream])).unwrap(/* test */);
    let doc = read(&path,MIME_PDF).unwrap(/* test */);
    let tables: Vec<_> = doc
        .blocks
        .iter()
        .filter(|b| b.kind == BlockKind::Table)
        .collect();
    assert_eq!(tables.len(), 2);
    assert!(tables[0].text.contains("| Assistenza | 15,00 |"));
    assert!(tables[1].text.contains("Unit Price / Prezzo unitario"));
    assert!(tables[1].text.contains("| 1 Training online | 2 | 35,00 |"));
    assert!(tables[1].text.contains("| 2 Setup | 1 | 80,00 |"));
}

#[test]
fn utility_period_columns_and_stacked_tax_heading() {
    let dir = temp_dir();
    let path = dir.path().join("utility.pdf");
    let mut stream = String::new();
    for (x, y, t) in [
        (420, 707, "Cod."),
        (510, 707, "Totale"),
        (30, 700, "Energia"),
        (170, 700, "dal"),
        (235, 700, "al"),
        (310, 700, "Prezzo Unitario"),
        (420, 693, "IVA"),
        (510, 693, "Importo"),
        (30, 680, "Consumo"),
        (170, 680, "01/01/2026"),
        (235, 680, "31/01/2026"),
        (310, 680, "0,25"),
        (420, 680, "10"),
        (510, 680, "25,00"),
        (30, 660, "Rettifica"),
        (170, 660, "01/02/2026"),
        (235, 660, "28/02/2026"),
        (310, 660, "0,30"),
        (420, 660, "10"),
    ] {
        writeln!(stream,"BT /F1 10 Tf {x} {y} Td ({t}) Tj ET").unwrap(/* test */);
    }
    fs::write(&path,build_pdf(None,&[&stream])).unwrap(/* test */);
    let doc = read(&path,MIME_PDF).unwrap(/* test */);
    let table = doc
        .blocks
        .iter()
        .find(|b| b.kind == BlockKind::Table)
        .expect("period table");
    assert!(table.text.contains("Cod. IVA | Totale Importo"));
    assert!(
        table
            .text
            .contains("| Rettifica | 01/02/2026 | 28/02/2026 | 0,30 | 10 |  |")
    );
}

#[test]
fn pdf_scan_assessment_keeps_digital_content() {
    use engramma_docs::PageKind::*;
    let mixed = read(Path::new("tests/ocr/misto.pdf"), MIME_PDF).unwrap();
    assert_eq!(mixed.page_kinds, [Digital, Scan, Blank, Marginal, Digital]);
    assert_eq!(mixed.pages_without_text, [2, 3]);
    for (page, text) in [(1, "Larice"), (4, "4"), (5, "Prezzo"), (5, "23,00")] {
        assert!(
            mixed
                .blocks
                .iter()
                .any(|b| b.anchor.page == Some(page) && b.text.contains(text))
        );
    }
    let scan = read(Path::new("tests/ocr/scansione.pdf"), MIME_PDF).unwrap();
    assert_eq!(scan.page_kinds, [Scan]);
    assert!(scan.blocks.is_empty());
}

#[test]
fn pdf_small_picture_and_central_text_are_not_ocr_candidates() {
    // Change only fixed-width operands to preserve the synthetic PDF's xref.
    let mut bytes = include_bytes!("ocr/misto.pdf").to_vec();
    for (from, to) in [
        ("600 0 0 840 0 0 cm", "100 0 0 140 0 0 cm"),
        ("290 15 Td", "90 420 Td"),
    ] {
        let start = bytes
            .windows(from.len())
            .position(|w| w == from.as_bytes())
            .unwrap();
        bytes[start..start + from.len()].copy_from_slice(to.as_bytes());
    }
    let dir = temp_dir();
    let path = dir.path().join("control.pdf");
    fs::write(&path, bytes).unwrap();
    let doc = read(&path, MIME_PDF).unwrap();
    assert_eq!(doc.page_kinds[1], engramma_docs::PageKind::Graphic);
    assert_eq!(doc.page_kinds[3], engramma_docs::PageKind::Digital);
}

#[test]
fn text_formats_keep_locators_and_reject_binary() {
    let dir = temp_dir();
    for (name, input, reader, locator, sample) in [
        (
            "Appunti.TXT",
            "\u{feff}Città\r\n\r\nNovità",
            "txt@1",
            "line 3",
            "Novità",
        ),
        (
            "Piano.md",
            "# Bilancio\nRisorse",
            "markdown@1",
            "line 2",
            "Risorse",
        ),
        (
            "Piano.markdown",
            "# Titolo\nCosti",
            "markdown@1",
            "line 2",
            "Costi",
        ),
        (
            "Prezzi.csv",
            "voce;prezzo\n\"Tè; verde\";1,30",
            "csv@1",
            "record 2",
            "Tè; verde",
        ),
        (
            "Note.csv",
            "id,note\n1,\"uno, due\nrighe\"\n2,tre",
            "csv@1",
            "record 3",
            "tre",
        ),
    ] {
        let path = dir.path().join(name);
        fs::write(&path, input).expect(/* test */ "write");
        let doc = read(&path, "auto").expect(/* test */ "read");
        assert_eq!(doc.reader, reader);
        let last = doc.blocks.last().expect(/* test */ "block");
        assert_eq!(last.anchor.locator.as_deref(), Some(locator));
        assert!(last.text.contains(sample));
        if name == "Piano.md" {
            assert_eq!(last.section.as_deref(), Some("Bilancio"));
        }
        assert!(!chunk(&doc, 500).is_empty());
    }
    let path = dir.path().join("bad.txt");
    for data in [b"abc\0binary".as_slice(), b"broken\xff", b"   "] {
        fs::write(&path, data).expect(/* test */ "write");
        assert!(read(&path, "auto").is_err());
    }
}
