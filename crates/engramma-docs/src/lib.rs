// SPDX-License-Identifier: Apache-2.0

//! Document format readers for Engramma (PDF, Word, PowerPoint, Excel, HTML).
//!
//! Each reader extracts structured [`Block`]s in Markdown along with citation
//! [`Anchor`]s (page + normalised bounding box for PDFs, slide number for
//! PowerPoint, sheet range for Excel, selector or offset for HTML).
//!
//! No reader here depends on `engramma-core` or any native C library.

mod chunk;
mod docx;
mod html;
mod ooxml;
mod pdf;
mod pptx;
mod text;
mod xlsx;
pub const MIME_TXT: &str = "text/plain";
pub const MIME_MD: &str = "text/markdown";
pub const MIME_CSV: &str = "text/csv";

/// Only these extensions can be selected by a local folder permission.
pub fn file_mime(path: &Path) -> Option<&'static str> {
    Some(
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "pdf" => MIME_PDF,
            "docx" => MIME_DOCX,
            "xlsx" => MIME_XLSX,
            "pptx" => MIME_PPTX,
            "html" | "htm" | "xhtml" => MIME_HTML,
            "txt" => MIME_TXT,
            "md" | "markdown" => MIME_MD,
            "csv" => MIME_CSV,
            _ => return None,
        },
    )
}

pub use chunk::{DEFAULT_MAX_TOKENS, PassageDraft, chunk, chunk_with, estimate_tokens};

use std::fs::File;
use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};
use whatlang::Lang as WhatLang;

/// Default maximum input file size in bytes (200 MiB).
pub const DEFAULT_MAX_FILE_BYTES: u64 = 200 * 1024 * 1024;
/// Default maximum page/slide count.
pub const DEFAULT_MAX_PAGES: u32 = 2_000;

/// Canonical MIME type for PDF documents.
pub const MIME_PDF: &str = "application/pdf";
/// Canonical MIME type for Word `.docx` documents.
pub const MIME_DOCX: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
/// Canonical MIME type for PowerPoint `.pptx` presentations.
pub const MIME_PPTX: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.presentation";
/// Canonical MIME type for Excel `.xlsx` workbooks.
pub const MIME_XLSX: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
/// Canonical MIME type for HTML pages.
pub const MIME_HTML: &str = "text/html";

/// Semantic kind of an extracted document block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockKind {
    /// Section heading of level 1–6.
    Heading(u8),
    /// Body paragraph (or blockquote / code block).
    Paragraph,
    /// Bullet or numbered list item.
    ListItem,
    /// An identified form field with its own citation and value.
    Field,
    /// Markdown table.
    Table,
    /// Single presentation slide (text plus speaker notes).
    Slide,
    /// Chunk of rows from a spreadsheet worksheet.
    SheetRange,
    /// Figure or table caption.
    Caption,
}

/// Citation anchor locating a [`Block`] inside its source document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Anchor {
    /// 1-based page number; `None` for Word, spreadsheets, slides, and web pages.
    pub page: Option<u32>,
    /// Normalised bounding box `[x0, y0, x1, y1]` in `0.0..=1.0` on the page,
    /// rounded to 4 decimal places.
    pub bbox: Option<[f64; 4]>,
    /// Format-specific locator (`"Sheet1!A1:F40"`, `"slide 3"`, `"#id"`, `"offset:1234"`).
    pub locator: Option<String>,
    /// 0-based reading order across the document.
    pub order: u32,
}

/// One structured block of text extracted from a document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Block {
    /// Semantic kind of this block.
    pub kind: BlockKind,
    /// Block content formatted as Markdown.
    pub text: String,
    /// Position of this block in the original document.
    pub anchor: Anchor,
    /// Enclosing section heading, slide title, or worksheet name, if any.
    pub section: Option<String>,
}

/// Structural evidence from the original PDF, independent of edited passages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PageKind {
    Digital,
    Scan,
    Marginal,
    Blank,
    Graphic,
}

impl PageKind {
    /// Large raster with absent or peripheral text. The image may also be a photo.
    #[must_use]
    pub fn suggests_ocr(self) -> bool {
        matches!(self, Self::Scan | Self::Marginal)
    }
}

/// Complete result of reading one document file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadDocument {
    /// Document title extracted from metadata or markup, if present.
    pub title: Option<String>,
    /// Detected or declared primary language (lowercase ISO 639-1, e.g. `"en"`).
    pub lang: Option<String>,
    /// Total pages (PDF) or slides (PowerPoint); `None` for flowing formats.
    pub pages: Option<u32>,
    /// Extracted blocks in reading order.
    pub blocks: Vec<Block>,
    /// 1-based PDF pages with no text layer.
    pub pages_without_text: Vec<u32>,
    /// One assessment per PDF page, in order. Empty for other formats and old readers.
    #[serde(default)]
    pub page_kinds: Vec<PageKind>,
    /// Reader identifier and version (e.g. `"pdf-text@1"`, `"docx@1"`).
    pub reader: String,
}

/// Errors returned by document readers and the isolated child runner.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ReadError {
    /// Underlying filesystem error.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    /// Unsupported MIME type or unrecognised file format.
    #[error("unsupported document type: {0}")]
    Unsupported(String),
    /// File size exceeded the configured limit before reading.
    #[error("file too large: {size} bytes exceeds limit of {max} bytes")]
    FileTooLarge {
        /// Actual file size in bytes.
        size: u64,
        /// Configured ceiling in bytes.
        max: u64,
    },
    /// Page or slide count exceeded the configured limit before reading.
    #[error("too many pages: {pages} exceeds limit of {max} pages")]
    TooManyPages {
        /// Page or slide count found in the document.
        pages: u32,
        /// Configured ceiling.
        max: u32,
    },
    /// The isolated reader child exceeded its time budget and was killed.
    #[error("timed out after {secs} s while reading document")]
    Timeout {
        /// Timeout ceiling in seconds.
        secs: u64,
    },
    /// The isolated reader child exited abnormally or returned unreadable output.
    #[error("reader process failed: {0}")]
    ChildFailed(String),
    /// The file matched a supported type but could not be parsed.
    #[error("malformed document: {0}")]
    Malformed(String),
}

/// Detect the canonical MIME type of `path` from its leading bytes and file
/// extension.
///
/// # Errors
/// [`ReadError::Io`] if the file cannot be opened; [`ReadError::Unsupported`]
/// when the format is not one of PDF, DOCX, PPTX, XLSX, TXT, Markdown, CSV, or HTML.
pub fn detect_mime(path: &Path) -> Result<&'static str, ReadError> {
    let mut file = File::open(path)?;
    let mut head = [0_u8; 4096];
    let n = file.read(&mut head)?;
    let sample = &head[..n];

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase());

    // 1. PDF magic bytes (`%PDF-`, allowing a leading UTF-8 BOM or whitespace).
    let trimmed = strip_bom_and_ws(sample);
    if trimmed.starts_with(b"%PDF-") {
        return Ok(MIME_PDF);
    }

    // 2. ZIP container: distinguish OOXML packages by their entry names so
    //    extensionless blob files and renamed archives are handled accurately.
    if sample.starts_with(b"PK\x03\x04") || sample.starts_with(b"PK\x05\x06") {
        if let Some(mime) = ooxml::sniff_ooxml_mime(path)? {
            return Ok(mime);
        }
        return Err(ReadError::Unsupported(
            ext.unwrap_or_else(|| "application/zip".to_string()),
        ));
    }

    if let Some(mime @ (MIME_TXT | MIME_MD | MIME_CSV)) = file_mime(path) {
        return Ok(mime);
    }
    // 3. HTML: magic markup prefix, or `.html`/`.htm`/`.xhtml` extension with
    //    non-binary text content.
    if looks_like_html(trimmed) {
        return Ok(MIME_HTML);
    }
    if matches!(ext.as_deref(), Some("html" | "htm" | "xhtml")) && !sample.contains(&0) {
        return Ok(MIME_HTML);
    }

    Err(ReadError::Unsupported(
        ext.unwrap_or_else(|| "unknown".to_string()),
    ))
}

/// Read a document at `path` using the given `mime` type and the default size
/// and page limits (`200 MiB`, `2 000` pages).
///
/// Passing an empty `mime`, `"auto"`, or `"application/octet-stream"` triggers
/// automatic detection via [`detect_mime`].
///
/// # Errors
/// [`ReadError`] on unsupported format, limit violation, I/O error, or
/// malformed input.
pub fn read(path: &Path, mime: &str) -> Result<ReadDocument, ReadError> {
    read_with_limits(path, mime, DEFAULT_MAX_FILE_BYTES, DEFAULT_MAX_PAGES)
}

/// Read a document with explicit byte and page ceilings.
///
/// # Errors
/// [`ReadError`] on unsupported format, limit violation, I/O error, or
/// malformed input.
pub fn read_with_limits(
    path: &Path,
    mime: &str,
    max_file_bytes: u64,
    max_pages: u32,
) -> Result<ReadDocument, ReadError> {
    let meta = std::fs::metadata(path)?;
    if meta.len() > max_file_bytes {
        return Err(ReadError::FileTooLarge {
            size: meta.len(),
            max: max_file_bytes,
        });
    }

    let base_mime = mime
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let resolved: &str = match base_mime.as_str() {
        "" | "auto" | "application/octet-stream" => detect_mime(path)?,
        other => other,
    };

    let mut doc = match resolved {
        MIME_TXT | MIME_MD | MIME_CSV => text::read(path, resolved)?,
        MIME_PDF => pdf::read(path, max_pages)?,
        MIME_DOCX => docx::read(path)?,
        MIME_PPTX => pptx::read(path, max_pages)?,
        MIME_XLSX => xlsx::read(path)?,
        MIME_HTML | "application/xhtml+xml" => html::read(path)?,
        other => return Err(ReadError::Unsupported(other.to_string())),
    };

    if doc.lang.is_none() {
        doc.lang = detect_lang_from_blocks(&doc.blocks);
    }
    Ok(doc)
}

fn strip_bom_and_ws(mut bytes: &[u8]) -> &[u8] {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        bytes = rest;
    }
    while let Some((&b, rest)) = bytes.split_first() {
        if b.is_ascii_whitespace() {
            bytes = rest;
        } else {
            break;
        }
    }
    bytes
}

fn looks_like_html(trimmed: &[u8]) -> bool {
    if trimmed.is_empty() || trimmed.contains(&0) {
        return false;
    }
    let prefix_len = trimmed.len().min(64);
    let Ok(s) = std::str::from_utf8(&trimmed[..prefix_len]) else {
        return false;
    };
    let lower = s.to_ascii_lowercase();
    lower.starts_with("<!doctype html")
        || lower.starts_with("<html")
        || lower.starts_with("<head")
        || lower.starts_with("<body")
        || lower.starts_with("<article")
        || lower.starts_with("<main")
}

/// Detect the primary ISO 639-1 language code from extracted blocks using
/// `whatlang`. Requires enough text and a reliable classification so tiny
/// fixtures do not produce noisy guesses.
pub(crate) fn detect_lang_from_blocks(blocks: &[Block]) -> Option<String> {
    let mut sample = String::new();
    for b in blocks {
        if sample.len() >= 4_000 {
            break;
        }
        if !sample.is_empty() {
            sample.push('\n');
        }
        sample.push_str(&b.text);
    }
    if sample.chars().filter(|c| c.is_alphabetic()).count() < 24 {
        return None;
    }
    let info = whatlang::detect(&sample)?;
    if !info.is_reliable() {
        return None;
    }
    whatlang_to_iso639_1(info.lang()).map(str::to_string)
}

pub(crate) fn normalize_lang_tag(raw: &str) -> Option<String> {
    let primary = raw
        .trim()
        .split(['-', '_'])
        .next()
        .map(|s| s.trim().to_ascii_lowercase())?;
    if primary.len() == 2 && primary.bytes().all(|b| b.is_ascii_alphabetic()) {
        Some(primary)
    } else {
        None
    }
}

fn whatlang_to_iso639_1(l: WhatLang) -> Option<&'static str> {
    match l {
        WhatLang::Ita => Some("it"),
        WhatLang::Eng => Some("en"),
        WhatLang::Fra => Some("fr"),
        WhatLang::Deu => Some("de"),
        WhatLang::Spa => Some("es"),
        WhatLang::Por => Some("pt"),
        WhatLang::Nld => Some("nl"),
        WhatLang::Pol => Some("pl"),
        WhatLang::Rus => Some("ru"),
        WhatLang::Jpn => Some("ja"),
        WhatLang::Cmn => Some("zh"),
        WhatLang::Kor => Some("ko"),
        WhatLang::Ara => Some("ar"),
        _ => None,
    }
}

/// Escape a cell string for inclusion in a GFM Markdown table row (single line).
pub(crate) fn escape_md_table_cell(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_space = false;
    for ch in raw.trim().chars() {
        match ch {
            '|' => {
                out.push_str("\\|");
                prev_space = false;
            }
            '\r' | '\n' | '\t' => {
                if !prev_space && !out.is_empty() {
                    out.push(' ');
                    prev_space = true;
                }
            }
            ' ' => {
                if !prev_space {
                    out.push(' ');
                    prev_space = true;
                }
            }
            c => {
                out.push(c);
                prev_space = false;
            }
        }
    }
    out.trim_end().to_string()
}

/// Format a non-empty list of rows as a GFM Markdown table. The first row is
/// treated as the header row; short rows are padded to the widest row.
pub(crate) fn format_markdown_table(rows: &[Vec<String>]) -> String {
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
    if rows.is_empty() || cols == 0 {
        return String::new();
    }
    let mut out = String::new();
    let write_row = |out: &mut String, row: &[String]| {
        out.push('|');
        for c in 0..cols {
            let cell = row.get(c).map(String::as_str).unwrap_or("");
            out.push(' ');
            out.push_str(&escape_md_table_cell(cell));
            out.push_str(" |");
        }
        out.push('\n');
    };
    write_row(&mut out, &rows[0]);
    out.push('|');
    for _ in 0..cols {
        out.push_str(" --- |");
    }
    out.push('\n');
    for row in &rows[1..] {
        write_row(&mut out, row);
    }
    if out.ends_with('\n') {
        out.pop();
    }
    out
}
