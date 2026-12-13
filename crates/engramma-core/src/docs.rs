// SPDX-License-Identifier: Apache-2.0

//! Metadata, citation, and query helpers for `document` and `passage` notes
//! (DESIGN §§ 2, 6, stage 3).
//!
//! Shared across the CLI (`engramma docs`, `engramma search`), the MCP server
//! (`memory_search`, `memory_get`), and `engramma serve` so there is one
//! canonical interpretation of `x-blob`, `x-anchor`, `x-section`, `x-document`,
//! `part_of`, citations, and reading-order passage neighbors.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use ulid::Ulid;

use crate::cell::{Cell, bin};
use crate::error::CellError;
use crate::format::yaml::YamlValue;
use crate::format::{Note, NoteType, Status, body};

/// Maximum character length of a document's primary `title` before ingest
/// shortens it and keeps the complete extracted title in `x-full-title`.
pub const MAX_TITLE_CHARS: usize = 120;

/// Metadata stored in a `document` note's `x-blob` extension.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlobMeta {
    /// Lowercase 64-character blake3 hex digest.
    pub hash: String,
    /// Canonical MIME type (e.g. `"application/pdf"`).
    pub mime: String,
    /// File size in bytes.
    pub size: u64,
    /// Page (PDF) or slide (PPTX) count, if applicable.
    pub pages: Option<u32>,
}

/// One anchor location stored inside a `passage` note's `x-anchor` extension.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnchorPoint {
    /// 1-based page number; `None` for flowing formats.
    pub page: Option<u32>,
    /// Normalised bounding box `[x0, y0, x1, y1]` in `0.0..=1.0`, rounded to 4 decimal places.
    pub bbox: Option<[f64; 4]>,
    /// Format-specific locator (`"slide 3"`, `"Sheet1!A1:C10"`, `"#id"`, `"offset:123"`).
    pub locator: Option<String>,
    /// 0-based reading order in the document.
    pub order: u32,
}

/// Parsed `x-anchor` extension of a `passage` note: primary anchor plus any
/// additional anchors covered by the passage (e.g. multi-block or cross-page).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnchorMeta {
    /// First anchor of the passage.
    pub primary: AnchorPoint,
    /// Additional anchors beyond the primary one.
    pub extra: Vec<AnchorPoint>,
}

/// Structured citation attached to a `passage` search hit or `memory_get` response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cite {
    /// Parent document title.
    pub document: String,
    /// Parent document ULID, when resolved.
    pub document_id: Option<String>,
    /// 1-based page number, if any.
    pub page: Option<u32>,
    /// Format-specific locator, if any.
    pub locator: Option<String>,
    /// Primary normalised bounding box `[x0, y0, x1, y1]`, rounded to 4 decimal places.
    pub bbox: Option<[f64; 4]>,
    /// Enclosing section heading, slide title, or worksheet name, if any.
    pub section: Option<String>,
}

/// Combined structured citation and single-line human-readable citation string.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PassageCite {
    /// Structured citation fields.
    pub cite: Cite,
    /// One-line readable citation, e.g. `"Contratto Acme.pdf, p. 4 — Recesso"`.
    pub citation: String,
}

/// Brief reference to an adjacent passage in reading order (`memory_get`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PassageNeighbor {
    /// ULID of the neighboring passage.
    pub id: String,
    /// Leading lines of the neighboring passage (without `## Relations`).
    pub excerpt: String,
}

/// Immediate reading-order neighbors of a passage within its document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PassageNeighbors {
    /// Immediately preceding passage in the same document, if any.
    pub before: Option<PassageNeighbor>,
    /// Immediately following passage in the same document, if any.
    pub after: Option<PassageNeighbor>,
}

/// Look up an `x-*` extension value on `note`.
#[must_use]
pub fn extension<'a>(note: &'a Note, key: &str) -> Option<&'a YamlValue> {
    note.extensions
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v)
}

fn map_get<'a>(entries: &'a [(String, YamlValue)], key: &str) -> Option<&'a YamlValue> {
    entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn yaml_u64(v: &YamlValue) -> Option<u64> {
    match v {
        YamlValue::Int(i) if *i >= 0 => Some(*i as u64),
        _ => None,
    }
}

fn yaml_u32(v: &YamlValue) -> Option<u32> {
    yaml_u64(v).and_then(|n| u32::try_from(n).ok())
}

/// Round a normalised bounding-box coordinate to 4 decimal places (avoiding
/// `-0.0` and `f32 -> f64` serialization noise such as `0.1185000017…`).
#[must_use]
pub fn round_coord(v: f64) -> f64 {
    let r = (v * 10_000.0).round() / 10_000.0;
    if r == 0.0 { 0.0 } else { r }
}

/// Round all four coordinates of a normalised bounding box to 4 decimal places.
#[must_use]
pub fn round_bbox(b: [f64; 4]) -> [f64; 4] {
    [
        round_coord(b[0]),
        round_coord(b[1]),
        round_coord(b[2]),
        round_coord(b[3]),
    ]
}

fn yaml_f64(v: &YamlValue) -> Option<f64> {
    match v {
        YamlValue::Float(f) if f.is_finite() => Some(*f),
        YamlValue::Int(i) => Some(*i as f64),
        _ => None,
    }
}

fn parse_bbox(v: &YamlValue) -> Option<[f64; 4]> {
    let YamlValue::Seq(items) = v else {
        return None;
    };
    if items.len() != 4 {
        return None;
    }
    Some(round_bbox([
        yaml_f64(&items[0])?,
        yaml_f64(&items[1])?,
        yaml_f64(&items[2])?,
        yaml_f64(&items[3])?,
    ]))
}

fn parse_anchor_point(v: &YamlValue) -> Option<AnchorPoint> {
    let YamlValue::Map(entries) = v else {
        return None;
    };
    let page = map_get(entries, "page").and_then(yaml_u32);
    let bbox = map_get(entries, "bbox").and_then(parse_bbox);
    let locator = map_get(entries, "locator")
        .and_then(YamlValue::as_str)
        .map(str::to_string);
    let order = map_get(entries, "order").and_then(yaml_u32).unwrap_or(0);
    Some(AnchorPoint {
        page,
        bbox,
        locator,
        order,
    })
}

/// Parse `x-blob` from a `document` note.
#[must_use]
pub fn parse_blob_meta(note: &Note) -> Option<BlobMeta> {
    let YamlValue::Map(entries) = extension(note, "x-blob")? else {
        return None;
    };
    let hash = map_get(entries, "hash")
        .and_then(YamlValue::as_str)?
        .to_string();
    let mime = map_get(entries, "mime")
        .and_then(YamlValue::as_str)
        .unwrap_or("application/octet-stream")
        .to_string();
    let size = map_get(entries, "size").and_then(yaml_u64).unwrap_or(0);
    let pages = map_get(entries, "pages").and_then(yaml_u32);
    Some(BlobMeta {
        hash,
        mime,
        size,
        pages,
    })
}

/// Parse `x-anchor` from a `passage` note.
#[must_use]
pub fn parse_anchor_meta(note: &Note) -> Option<AnchorMeta> {
    let val = extension(note, "x-anchor")?;
    let primary = parse_anchor_point(val)?;
    let extra = if let YamlValue::Map(entries) = val
        && let Some(YamlValue::Seq(items)) = map_get(entries, "extra")
    {
        items.iter().filter_map(parse_anchor_point).collect()
    } else {
        Vec::new()
    };
    Some(AnchorMeta { primary, extra })
}

/// Parse `x-section` from a `passage` note.
#[must_use]
pub fn parse_section(note: &Note) -> Option<String> {
    extension(note, "x-section")
        .and_then(YamlValue::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Parse `x-reader` from a `document` note.
#[must_use]
pub fn parse_reader(note: &Note) -> Option<String> {
    extension(note, "x-reader")
        .and_then(YamlValue::as_str)
        .map(str::to_string)
}

/// Parse `x-full-title` from a `document` note when the extracted title
/// exceeded [`MAX_TITLE_CHARS`] and was shortened on ingest.
#[must_use]
pub fn parse_full_title(note: &Note) -> Option<String> {
    extension(note, "x-full-title")
        .and_then(YamlValue::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Collapse line breaks and runs of whitespace into single ASCII spaces, and
/// normalize spurious spaces around `/` only between ASCII digits
/// (`"2016/ 679"` or `"2016 / 679"` → `"2016/679"`).
#[must_use]
pub fn normalize_title_spaces(raw: &str) -> String {
    let collapsed = raw
        .replace(['\r', '\n'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    normalize_digit_slashes(&collapsed)
}

fn normalize_digit_slashes(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '/' {
            let prev_is_digit = out
                .trim_end_matches(' ')
                .chars()
                .last()
                .is_some_and(|c| c.is_ascii_digit());
            let mut next = i + 1;
            while next < chars.len() && chars[next] == ' ' {
                next += 1;
            }
            let next_is_digit = next < chars.len() && chars[next].is_ascii_digit();
            if prev_is_digit && next_is_digit {
                while out.ends_with(' ') {
                    out.pop();
                }
                out.push('/');
                i = next;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Normalize a document title and shorten it when it exceeds [`MAX_TITLE_CHARS`]
/// (120 Unicode scalar values).
///
/// Returns `(title, full_title)`:
/// - When the normalized title has at most 120 characters, `title` is unchanged
///   and `full_title` is `None`.
/// - When longer than 120 characters, `full_title` preserves `Some(normalized)`
///   and `title` is shortened at the first natural boundary within 120
///   characters (sentence end, `" - "`, `" — "`, or a non-inline `'('`), or
///   otherwise at a word boundary within 120 characters with `'…'`.
#[must_use]
pub fn shorten_title(raw: &str) -> (String, Option<String>) {
    let normalized = normalize_title_spaces(raw);
    if normalized.chars().count() <= MAX_TITLE_CHARS {
        return (normalized, None);
    }

    if let Some(cut) = first_natural_title_boundary(&normalized, MAX_TITLE_CHARS) {
        let short = normalized[..cut].trim().to_string();
        if !short.is_empty() && short.chars().count() <= MAX_TITLE_CHARS {
            return (short, Some(normalized));
        }
    }

    // Fallback: cut on a word boundary so `short + '…'` is at most MAX_TITLE_CHARS.
    let limit = MAX_TITLE_CHARS.saturating_sub(1);
    let max_byte = normalized
        .char_indices()
        .nth(limit)
        .map(|(idx, _)| idx)
        .unwrap_or(normalized.len());
    let mut end = max_byte;
    let next_is_ws = normalized[max_byte..]
        .chars()
        .next()
        .is_none_or(char::is_whitespace);
    if !next_is_ws
        && let Some(space) = normalized[..max_byte].rfind(char::is_whitespace)
        && space > 0
    {
        end = space;
    }
    let short = format!("{}…", normalized[..end].trim_end());
    (short, Some(normalized))
}

fn first_natural_title_boundary(s: &str, max_chars: usize) -> Option<usize> {
    let mut best: Option<usize> = None;
    let mut consider = |cut: usize| {
        let prefix = s[..cut].trim();
        let len = prefix.chars().count();
        if (1..=max_chars).contains(&len) && best.is_none_or(|prev| cut < prev) {
            best = Some(cut);
        }
    };

    // 1. Subtitle dashes: " - " and " — "
    for sep in [" - ", " — "] {
        if let Some(pos) = s.find(sep)
            && s[..pos].trim().chars().count() >= 3
        {
            consider(pos);
        }
    }

    // 2. Sentence end (`.`, `!`, `?` followed by whitespace)
    for (idx, ch) in s.char_indices() {
        if !matches!(ch, '.' | '!' | '?') {
            continue;
        }
        let end = idx + ch.len_utf8();
        let followed_by_ws = s[end..].chars().next().is_some_and(char::is_whitespace);
        if !followed_by_ws {
            continue;
        }
        let prefix = s[..end].trim();
        let len = prefix.chars().count();
        if len > max_chars {
            break;
        }
        if ch == '.' {
            // Avoid cutting on short abbreviations/initials like "Dr.", "Art.", "U.S."
            let word_before = s[..idx]
                .rsplit(|c: char| !c.is_alphanumeric())
                .next()
                .unwrap_or("");
            if len < 10 || word_before.chars().count() <= 1 {
                continue;
            }
        } else if len < 3 {
            continue;
        }
        consider(end);
        break;
    }

    // 3. Opening parenthesis `(` (skipping short inline tags like `(UE)` or `(2026)`
    //    when more title text continues after the closing `)`).
    for (idx, ch) in s.char_indices() {
        if ch != '(' {
            continue;
        }
        let prefix = s[..idx].trim();
        let len = prefix.chars().count();
        if len > max_chars {
            break;
        }
        if len < 3 {
            continue;
        }
        let after = &s[idx + 1..];
        let is_short_inline_tag = after.find(')').is_some_and(|close| {
            let inside = &after[..close];
            let trailing = after[close + 1..].trim();
            !inside.contains('(') && inside.chars().count() <= 12 && !trailing.is_empty()
        });
        if is_short_inline_tag {
            continue;
        }
        consider(idx);
        break;
    }

    best
}

/// Parse `x-added-from` (`"file"` or `"url"`) from a `document` note.
#[must_use]
pub fn parse_added_from(note: &Note) -> Option<String> {
    extension(note, "x-added-from")
        .and_then(YamlValue::as_str)
        .map(str::to_string)
}

/// Parse `x-pages-without-text` from a `document` note.
#[must_use]
pub fn parse_pages_without_text(note: &Note) -> Vec<u32> {
    let Some(YamlValue::Seq(items)) = extension(note, "x-pages-without-text") else {
        return Vec::new();
    };
    items.iter().filter_map(yaml_u32).collect()
}

/// Parse `x-document` (parent document ULID) from a `passage` note.
#[must_use]
pub fn parse_document_id(note: &Note) -> Option<Ulid> {
    extension(note, "x-document")
        .and_then(YamlValue::as_str)
        .and_then(|s| Ulid::from_string(s).ok())
}

/// Extract the `part_of:: [[...]]` target title from a `passage` note's body.
#[must_use]
pub fn part_of_title(note: &Note) -> Option<String> {
    let analysis = body::analyze(&note.body).ok()?;
    analysis
        .relations
        .into_iter()
        .find(|r| r.rel == "part_of")
        .map(|r| r.dst)
}

/// Short human label for a canonical document MIME type.
#[must_use]
pub fn short_mime_label(mime: &str) -> &'static str {
    match mime {
        "application/pdf" => "pdf",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => "docx",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation" => "pptx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => "xlsx",
        "text/html" | "application/xhtml+xml" => "html",
        _ => "file",
    }
}

/// Strip the trailing `## Relations` block (where `part_of:: [[...]]` lives)
/// from a passage body for display and excerpts.
#[must_use]
pub fn strip_relations_section(body_text: &str) -> String {
    let mut cut: Option<usize> = None;
    let mut offset = 0_usize;
    for line in body_text.split_inclusive('\n') {
        let trimmed = line.trim();
        if trimmed == "## Relations" || trimmed == "# Relations" {
            cut = Some(offset);
        } else if trimmed.starts_with("# ") || trimmed.starts_with("## ") {
            // A later heading after `## Relations`: do not strip.
            cut = None;
        }
        offset += line.len();
    }
    match cut {
        Some(idx) => body_text[..idx].trim_end().to_string(),
        None => body_text.trim_end().to_string(),
    }
}

/// Leading lines of a passage body (without `## Relations`), truncated cleanly
/// to `max_chars` Unicode scalar values.
#[must_use]
pub fn passage_excerpt(body_text: &str, max_chars: usize) -> String {
    let clean = strip_relations_section(body_text);
    let mut lines: Vec<&str> = Vec::new();
    for line in clean.lines() {
        let t = line.trim();
        if !t.is_empty() {
            lines.push(t);
            if lines.len() >= 2 {
                break;
            }
        }
    }
    let joined = lines.join("\n");
    let count = joined.chars().count();
    if count <= max_chars || max_chars == 0 {
        return joined;
    }
    let take = max_chars.saturating_sub(1);
    let mut end = joined
        .char_indices()
        .nth(take)
        .map(|(i, _)| i)
        .unwrap_or(joined.len());
    // Step back to a word boundary when convenient.
    if let Some(space) = joined[..end].rfind(char::is_whitespace)
        && space > end / 2
    {
        end = space;
    }
    format!("{}…", joined[..end].trim_end())
}

/// Format a one-line human-readable citation from `cite` and any extra page
/// numbers covered by a cross-page passage.
#[must_use]
pub fn format_citation(cite: &Cite, extra_pages: &[u32]) -> String {
    let mut out = cite.document.clone();
    let location = if let Some(page) = cite.page {
        let min_p = extra_pages
            .iter()
            .copied()
            .chain(std::iter::once(page))
            .min()
            .unwrap_or(page);
        let max_p = extra_pages
            .iter()
            .copied()
            .chain(std::iter::once(page))
            .max()
            .unwrap_or(page);
        if max_p > min_p {
            Some(format!("pp. {min_p}–{max_p}"))
        } else {
            Some(format!("p. {page}"))
        }
    } else {
        cite.locator
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };

    if let Some(ref loc) = location {
        if !out.is_empty() {
            out.push_str(", ");
        }
        out.push_str(loc);
    }

    if let Some(sec) = cite
        .section
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let dup_doc = sec == cite.document;
        let dup_sheet_locator = location.as_deref().is_some_and(|loc| {
            loc == sec
                || loc.starts_with(&format!("{sec}!"))
                || loc.starts_with(&format!("'{sec}'!"))
        });
        if !dup_doc && !dup_sheet_locator {
            if !out.is_empty() {
                out.push_str(" — ");
            }
            out.push_str(sec);
        }
    }

    out
}

/// Sanitize a document title for `part_of:: [[<target>]]` (cannot contain
/// `[`, `]`, `|`, or line breaks).
#[must_use]
pub fn sanitize_relation_target(title: &str) -> String {
    title
        .chars()
        .map(|c| match c {
            '[' | ']' | '|' | '\r' | '\n' => ' ',
            other => other,
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn passage_belongs_to_doc(passage: &Note, doc: &Note) -> bool {
    if let Some(pid) = parse_document_id(passage) {
        return pid == doc.id;
    }
    let Some(target) = part_of_title(passage) else {
        return false;
    };
    let doc_title = doc.display_title();
    target == doc_title
        || target.eq_ignore_ascii_case(doc_title)
        || target == sanitize_relation_target(doc_title)
}

fn load_notes_by_sql(conn: &rusqlite::Connection, sql: &str) -> Result<Vec<Note>, CellError> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let mut out = Vec::new();
    for row in rows {
        let (fm, body_text) = row?;
        let val: serde_json::Value = serde_json::from_str(&fm)
            .map_err(|e| CellError::Db(format!("corrupt frontmatter_json: {e}")))?;
        let mut note =
            Note::from_json(&val).map_err(|e| CellError::Db(format!("corrupt note json: {e}")))?;
        note.body = body_text;
        out.push(note);
    }
    Ok(out)
}

impl Cell {
    /// All living `document` notes in this cell, newest first.
    ///
    /// # Errors
    /// [`CellError::Db`] on SQL failure.
    pub fn documents(&self) -> Result<Vec<Note>, CellError> {
        let inner = self
            .inner
            .lock()
            .map_err(|_| CellError::Db("cell mutex poisoned".into()))?;
        let sql = format!(
            "SELECT n.frontmatter_json, n.body FROM notes n
             WHERE n.type = 'document' AND n.status = 'active' AND {}
             ORDER BY n.created_at DESC, n.id DESC",
            bin::not_in_bin("n")
        );
        load_notes_by_sql(&inner.conn, &sql)
    }

    /// Find a living `document` note in this cell referencing `hash` in `x-blob`.
    ///
    /// # Errors
    /// [`CellError::Db`] on SQL failure.
    pub fn find_document_by_blob_hash(&self, hash: &str) -> Result<Option<Note>, CellError> {
        let docs = self.documents()?;
        Ok(docs
            .into_iter()
            .find(|doc| parse_blob_meta(doc).is_some_and(|b| b.hash == hash)))
    }

    /// All living (`active`) `passage` notes belonging to `doc`, ordered by
    /// `x-anchor.order` ascending (tie-broken by ULID).
    ///
    /// # Errors
    /// [`CellError::Db`] on SQL failure.
    pub fn passages_of_document(&self, doc: &Note) -> Result<Vec<Note>, CellError> {
        let inner = self
            .inner
            .lock()
            .map_err(|_| CellError::Db("cell mutex poisoned".into()))?;
        let sql = format!(
            "SELECT n.frontmatter_json, n.body FROM notes n
             WHERE n.type = 'passage' AND n.status = 'active' AND {}
             ORDER BY n.id",
            bin::not_in_bin("n")
        );
        let mut passages: Vec<Note> = load_notes_by_sql(&inner.conn, &sql)?
            .into_iter()
            .filter(|p| passage_belongs_to_doc(p, doc))
            .collect();
        passages.sort_by_key(|p| {
            let order = parse_anchor_meta(p)
                .map(|a| a.primary.order)
                .unwrap_or(u32::MAX);
            (order, p.id)
        });
        Ok(passages)
    }

    /// All non-purged `passage` notes belonging to `doc` (any status: active,
    /// superseded, quarantined, or deleted tombstones), used by `docs forget`
    /// so nothing is left behind after purging a document.
    ///
    /// # Errors
    /// [`CellError::Db`] on SQL failure.
    pub fn all_passages_of_document(&self, doc: &Note) -> Result<Vec<Note>, CellError> {
        let inner = self
            .inner
            .lock()
            .map_err(|_| CellError::Db("cell mutex poisoned".into()))?;
        let sql = "SELECT frontmatter_json, body FROM notes WHERE type = 'passage' ORDER BY id";
        let mut passages: Vec<Note> = load_notes_by_sql(&inner.conn, sql)?
            .into_iter()
            .filter(|p| passage_belongs_to_doc(p, doc))
            .collect();
        passages.sort_by_key(|p| {
            let order = parse_anchor_meta(p)
                .map(|a| a.primary.order)
                .unwrap_or(u32::MAX);
            (order, p.id)
        });
        Ok(passages)
    }

    /// Count living (`active`) passages per living `document` note in one pass.
    ///
    /// # Errors
    /// [`CellError::Db`] on SQL failure.
    pub fn passage_counts_by_document(&self) -> Result<HashMap<Ulid, usize>, CellError> {
        let docs = self.documents()?;
        let inner = self
            .inner
            .lock()
            .map_err(|_| CellError::Db("cell mutex poisoned".into()))?;
        let sql = format!(
            "SELECT n.frontmatter_json, n.body FROM notes n
             WHERE n.type = 'passage' AND n.status = 'active' AND {}",
            bin::not_in_bin("n")
        );
        let passages = load_notes_by_sql(&inner.conn, &sql)?;
        drop(inner);

        let mut counts: HashMap<Ulid, usize> = docs.iter().map(|d| (d.id, 0)).collect();
        for p in &passages {
            if let Some(pid) = parse_document_id(p) {
                if let Some(slot) = counts.get_mut(&pid) {
                    *slot += 1;
                }
            } else if let Some(doc) = docs.iter().find(|d| passage_belongs_to_doc(p, d))
                && let Some(slot) = counts.get_mut(&doc.id)
            {
                *slot += 1;
            }
        }
        Ok(counts)
    }

    /// Resolve the parent living `document` note of a `passage`, if present.
    ///
    /// # Errors
    /// [`CellError::Db`] on SQL failure.
    pub fn parent_document_of(&self, passage: &Note) -> Result<Option<Note>, CellError> {
        if let Some(pid) = parse_document_id(passage)
            && let Ok(doc) = self.get(&pid)
            && doc.note_type == NoteType::Document
            && doc.status != Status::Deleted
        {
            return Ok(Some(doc));
        }
        let Some(target) = part_of_title(passage) else {
            return Ok(None);
        };
        let docs = self.documents()?;
        Ok(docs.into_iter().find(|d| {
            let t = d.display_title();
            target == t || target.eq_ignore_ascii_case(t) || target == sanitize_relation_target(t)
        }))
    }

    /// Build the structured [`Cite`] and readable one-line `citation` for a
    /// `passage` note.
    ///
    /// # Errors
    /// [`CellError::Db`] on SQL failure.
    pub fn passage_cite(&self, passage: &Note) -> Result<PassageCite, CellError> {
        let parent = self.parent_document_of(passage)?;
        let (document, document_id) = match parent {
            Some(doc) => (doc.display_title().to_string(), Some(doc.id.to_string())),
            None => {
                let fallback = part_of_title(passage).unwrap_or_else(|| {
                    passage
                        .source
                        .strip_prefix("file:")
                        .unwrap_or(&passage.source)
                        .to_string()
                });
                (fallback, parse_document_id(passage).map(|u| u.to_string()))
            }
        };
        let anchor = parse_anchor_meta(passage);
        let (page, locator, bbox, extra_pages) = match anchor {
            Some(a) => {
                let extra_pages: Vec<u32> = a.extra.iter().filter_map(|e| e.page).collect();
                (
                    a.primary.page,
                    a.primary.locator,
                    a.primary.bbox,
                    extra_pages,
                )
            }
            None => (None, None, None, Vec::new()),
        };
        let section = parse_section(passage);
        let cite = Cite {
            document,
            document_id,
            page,
            locator,
            bbox,
            section,
        };
        let citation = format_citation(&cite, &extra_pages);
        Ok(PassageCite { cite, citation })
    }

    /// Return the immediately preceding and following passages of `passage` in
    /// reading order within its parent document (`memory_get`).
    ///
    /// # Errors
    /// [`CellError::Db`] on SQL failure.
    pub fn passage_neighbors(&self, passage: &Note) -> Result<PassageNeighbors, CellError> {
        let Some(doc) = self.parent_document_of(passage)? else {
            return Ok(PassageNeighbors {
                before: None,
                after: None,
            });
        };
        let ordered = self.passages_of_document(&doc)?;
        let Some(pos) = ordered.iter().position(|p| p.id == passage.id) else {
            return Ok(PassageNeighbors {
                before: None,
                after: None,
            });
        };
        let to_neighbor = |n: &Note| PassageNeighbor {
            id: n.id.to_string(),
            excerpt: passage_excerpt(&n.body, 200),
        };
        let before = pos
            .checked_sub(1)
            .and_then(|i| ordered.get(i))
            .map(to_neighbor);
        let after = ordered.get(pos + 1).map(to_neighbor);
        Ok(PassageNeighbors { before, after })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::{At, Confidence};
    use time::OffsetDateTime;

    fn now() -> At {
        At(OffsetDateTime::from_unix_timestamp(1_810_000_000).unwrap(/* t */))
    }

    #[test]
    fn format_citation_handles_pdf_docx_pptx_xlsx_and_cross_page() {
        let pdf = Cite {
            document: "Contratto Acme.pdf".into(),
            document_id: Some("01A".into()),
            page: Some(4),
            locator: None,
            bbox: Some([0.1, 0.2, 0.9, 0.4]),
            section: Some("Recesso".into()),
        };
        assert_eq!(
            format_citation(&pdf, &[]),
            "Contratto Acme.pdf, p. 4 — Recesso"
        );
        assert_eq!(
            format_citation(&pdf, &[5]),
            "Contratto Acme.pdf, pp. 4–5 — Recesso"
        );

        let docx = Cite {
            document: "Orion Guide".into(),
            document_id: None,
            page: None,
            locator: None,
            bbox: None,
            section: Some("Overview".into()),
        };
        assert_eq!(format_citation(&docx, &[]), "Orion Guide — Overview");

        let xlsx = Cite {
            document: "Budget.xlsx".into(),
            document_id: None,
            page: None,
            locator: Some("Sheet1!A1:C10".into()),
            bbox: None,
            section: Some("Sheet1".into()),
        };
        assert_eq!(format_citation(&xlsx, &[]), "Budget.xlsx, Sheet1!A1:C10");

        let pptx = Cite {
            document: "Deck.pptx".into(),
            document_id: None,
            page: None,
            locator: Some("slide 2".into()),
            bbox: None,
            section: Some("Roadmap".into()),
        };
        assert_eq!(format_citation(&pptx, &[]), "Deck.pptx, slide 2 — Roadmap");
    }

    #[test]
    fn strip_relations_and_passage_neighbors_in_reading_order() {
        let dir = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .unwrap(/* t */);
        let cell = Cell::create_documents(&dir.path().join("docs.sqlite"), "docs", "user@cli")
            .unwrap(/* t */);

        let doc_id = crate::id::new_ulid().unwrap(/* t */);
        let doc = Note {
            id: doc_id,
            note_type: NoteType::Document,
            title: Some("Orion Policy.pdf".into()),
            body: "Pages: 3.\n".into(),
            tags: vec![],
            scope: None,
            lang: None,
            source: "file:orion-policy.pdf".into(),
            confidence: Confidence::External,
            status: Status::Active,
            valid_from: None,
            valid_to: None,
            supersedes: vec![],
            created_at: now(),
            updated_at: now(),
            extensions: vec![(
                "x-blob".into(),
                YamlValue::Map(vec![
                    ("hash".into(), YamlValue::Str("aa".repeat(32))),
                    ("mime".into(), YamlValue::Str("application/pdf".into())),
                    ("size".into(), YamlValue::Int(1024)),
                    ("pages".into(), YamlValue::Int(3)),
                ]),
            )],
        };

        let make_passage = |order: u32, page: u32, text: &str| Note {
            id: crate::id::new_ulid().unwrap(/* t */),
            note_type: NoteType::Passage,
            title: None,
            body: format!("{text}\n\n## Relations\n- part_of:: [[Orion Policy.pdf]]\n"),
            tags: vec![],
            scope: None,
            lang: None,
            source: "file:orion-policy.pdf".into(),
            confidence: Confidence::External,
            status: Status::Active,
            valid_from: None,
            valid_to: None,
            supersedes: vec![],
            created_at: now(),
            updated_at: now(),
            extensions: vec![
                ("x-document".into(), YamlValue::Str(doc_id.to_string())),
                (
                    "x-anchor".into(),
                    YamlValue::Map(vec![
                        ("page".into(), YamlValue::Int(i64::from(page))),
                        (
                            "bbox".into(),
                            YamlValue::Seq(vec![
                                YamlValue::Float(0.1),
                                YamlValue::Float(0.2),
                                YamlValue::Float(0.9),
                                YamlValue::Float(0.3),
                            ]),
                        ),
                        ("locator".into(), YamlValue::Null),
                        ("order".into(), YamlValue::Int(i64::from(order))),
                    ]),
                ),
                ("x-section".into(), YamlValue::Str("Notice".into())),
            ],
        };

        let p0 = make_passage(0, 1, "First passage body.");
        let p1 = make_passage(1, 2, "Second passage body.");
        let p2 = make_passage(2, 3, "Third passage body.");
        cell.put_notes(&[doc.clone(), p2.clone(), p0.clone(), p1.clone()], "user@cli")
            .unwrap(/* t */);

        assert!(
            cell.find_document_by_blob_hash(&"aa".repeat(32))
                .unwrap(/* t */)
                .is_some()
        );
        let cite = cell.passage_cite(&p1).unwrap(/* t */);
        assert_eq!(cite.cite.document, "Orion Policy.pdf");
        assert_eq!(
            cite.cite.document_id.as_deref(),
            Some(doc_id.to_string().as_str())
        );
        assert_eq!(cite.cite.page, Some(2));
        assert_eq!(cite.cite.section.as_deref(), Some("Notice"));
        assert_eq!(cite.citation, "Orion Policy.pdf, p. 2 — Notice");

        let n1 = cell.passage_neighbors(&p1).unwrap(/* t */);
        assert_eq!(
            n1.before.as_ref().map(|b| b.id.as_str()),
            Some(p0.id.to_string().as_str())
        );
        assert_eq!(
            n1.before.as_ref().map(|b| b.excerpt.as_str()),
            Some("First passage body.")
        );
        assert_eq!(
            n1.after.as_ref().map(|a| a.id.as_str()),
            Some(p2.id.to_string().as_str())
        );
        assert_eq!(
            n1.after.as_ref().map(|a| a.excerpt.as_str()),
            Some("Third passage body.")
        );

        let n0 = cell.passage_neighbors(&p0).unwrap(/* t */);
        assert!(n0.before.is_none());
        assert!(n0.after.is_some());
    }

    #[test]
    fn shorten_title_leaves_short_titles_unchanged_and_normalizes_digit_slashes() {
        let short = "Quantized Side Tuning: Fast and Memory-Efficient Tuning of Quantized Large Language Models";
        assert!(short.chars().count() <= MAX_TITLE_CHARS);
        assert_eq!(shorten_title(short), (short.to_string(), None));

        // Exactly 120 chars stays unchanged.
        let exact = "a".repeat(MAX_TITLE_CHARS);
        assert_eq!(shorten_title(&exact), (exact, None));

        // Digit/slash normalization applies ONLY between digits.
        assert_eq!(
            shorten_title("Regolamento (UE) 2016/ 679 del Parlamento"),
            ("Regolamento (UE) 2016/679 del Parlamento".to_string(), None)
        );
        assert_eq!(
            normalize_title_spaces("Directive 2016 / 679 and 95/ 46/ CE — Input / Output"),
            "Directive 2016/679 and 95/46/ CE — Input / Output"
        );
    }

    #[test]
    fn shorten_title_cuts_at_natural_boundaries_or_word_boundary_preserving_full_title() {
        // 1. GDPR-style long title: `(UE)` inline tag is skipped, `2016/ 679` normalized,
        //    falls back cleanly to word boundary <= 120 with ellipsis.
        let gdpr = "REGOLAMENTO (UE) 2016/ 679 DEL PARLAMENTO EUROPEO E DEL CONSIGLIO del 27 aprile 2016 \
                    relativo alla protezione delle persone fisiche con riguardo al trattamento dei dati personali, \
                    nonché alla libera circolazione di tali dati (regolamento generale sulla protezione dei dati)";
        let (short, full) = shorten_title(gdpr);
        assert!(short.chars().count() <= MAX_TITLE_CHARS, "short: {short}");
        assert!(short.starts_with("REGOLAMENTO (UE) 2016/679 DEL PARLAMENTO"));
        assert!(short.ends_with('…'), "expected ellipsis fallback: {short}");
        let full = full.expect("full_title must be preserved");
        assert!(full.contains("2016/679"));
        assert!(full.ends_with("(regolamento generale sulla protezione dei dati)"));

        // 2. Long parenthetical subtitle within 120 chars cuts before `(`.
        let paren = "General Data Protection Regulation (Regulation (EU) 2016/ 679 of the European Parliament \
                     and of the Council of 27 April 2016 on the protection of natural persons)";
        let (short, full) = shorten_title(paren);
        assert_eq!(short, "General Data Protection Regulation");
        assert!(full.unwrap().contains("2016/679"));

        // 3. Sentence boundary within 120 chars.
        let sentence = "Orion Architecture Guide. Detailed specification of every storage table, sync frame, \
                        and verification invariant across all supported desktop platforms.";
        let (short, full) = shorten_title(sentence);
        assert_eq!(short, "Orion Architecture Guide.");
        assert_eq!(full.as_deref(), Some(sentence));

        // 4. Hyphen separator ` - ` within 120 chars.
        let dash = "Orion Security Charter - Complete Threat Model, Encryption Boundaries, and Device \
                    Revocation Guarantees for Distributed Memory Cells";
        let (short, full) = shorten_title(dash);
        assert_eq!(short, "Orion Security Charter");
        assert_eq!(full.as_deref(), Some(dash));

        // 5. Em-dash separator ` — ` within 120 chars.
        let emdash = "Orion Operations Manual (2026) — Comprehensive Deployment Procedures, Backup Schedules, \
                      and Recovery Verification Across All Cluster Nodes";
        let (short, full) = shorten_title(emdash);
        assert_eq!(short, "Orion Operations Manual (2026)");
        assert_eq!(full.as_deref(), Some(emdash));

        // 6. Picks the FIRST natural boundary when several appear within 120 chars.
        let multi = "Orion Guide - Part One. Extended Notes (with many extra clauses pushing this title \
                     comfortably past one hundred and twenty characters in total)";
        let (short, full) = shorten_title(multi);
        assert_eq!(short, "Orion Guide");
        assert_eq!(full.as_deref(), Some(multi));
    }

    #[test]
    fn bbox_rounding_eliminates_f32_noise_and_keeps_at_most_four_decimals() {
        let noisy = [
            f64::from(0.1185_f32),
            f64::from(0.3894_f32),
            f64::from(0.4886_f32),
            f64::from(0.6427_f32),
        ];
        let rounded = round_bbox(noisy);
        assert_eq!(rounded, [0.1185, 0.3894, 0.4886, 0.6427]);
        assert_eq!(
            serde_json::to_string(&rounded).unwrap(/* t */),
            "[0.1185,0.3894,0.4886,0.6427]"
        );
        // -0.0 normalizes to 0.0
        assert_eq!(round_coord(-0.00001).to_bits(), 0.0_f64.to_bits());

        // YAML parsing also rounds noisy stored coordinates.
        let yaml = YamlValue::Seq(noisy.iter().map(|&v| YamlValue::Float(v)).collect());
        assert_eq!(parse_bbox(&yaml), Some([0.1185, 0.3894, 0.4886, 0.6427]));
    }
}
