// SPDX-License-Identifier: Apache-2.0

//! Splitting a [`ReadDocument`] into citation-anchored [`PassageDraft`]s
//! (DESIGN § 2, stage 3.1).
//!
//! Rules:
//! - Cuts happen on block boundaries; a [`BlockKind::Heading`] opens a new
//!   passage and becomes the `section` of the following passages.
//! - A whole [`BlockKind::Table`] stays in one passage; if it exceeds
//!   `max_tokens`, it is split by rows while repeating the Markdown header and
//!   separator rows in every piece.
//! - A passage never crosses two pages, except when a paragraph continues
//!   across a page break — in which case `anchors` carries both page anchors
//!   (and `anchor` is the first).
//! - Default ceiling: [`DEFAULT_MAX_TOKENS`] (400 tokens). Callers with a
//!   downloaded embedding tokenizer pass it via [`chunk_with`]; [`chunk`]
//!   estimates tokens as `chars.div_ceil(4)`.

use serde::{Deserialize, Serialize};

use crate::{Anchor, Block, BlockKind, ReadDocument};

/// Default token budget per passage (leaves headroom under Granite R2's 512).
pub const DEFAULT_MAX_TOKENS: usize = 400;

/// One passage ready to be stored as a `type: passage` note.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PassageDraft {
    /// Markdown text of this passage.
    pub text: String,
    /// Primary (first) anchor covered by this passage.
    pub anchor: Anchor,
    /// All anchors covered by this passage in reading order
    /// (non-empty; `anchors[0] == anchor`).
    pub anchors: Vec<Anchor>,
    /// Enclosing section heading, slide title, or worksheet name, if any.
    pub section: Option<String>,
}

/// Conservative character-based token estimate (`ceil(chars / 4)`), matching
/// `engramma_core::embed::default_token_estimate`.
#[must_use]
pub fn estimate_tokens(text: &str) -> usize {
    text.chars().count().div_ceil(4)
}

/// Chunk `doc` into passages of at most `max_tokens` estimated tokens
/// (`chars / 4`). Passing `0` uses [`DEFAULT_MAX_TOKENS`].
#[must_use]
pub fn chunk(doc: &ReadDocument, max_tokens: usize) -> Vec<PassageDraft> {
    chunk_with(doc, max_tokens, estimate_tokens)
}

/// Chunk `doc` into passages of at most `max_tokens` tokens, measured with
/// `count_tokens` (for example the downloaded embedding model's tokenizer).
/// Passing `0` uses [`DEFAULT_MAX_TOKENS`].
#[must_use]
pub fn chunk_with<F>(doc: &ReadDocument, max_tokens: usize, count_tokens: F) -> Vec<PassageDraft>
where
    F: Fn(&str) -> usize,
{
    let max_tokens = if max_tokens == 0 {
        DEFAULT_MAX_TOKENS
    } else {
        max_tokens
    };

    let units = build_logical_units(&doc.blocks);
    let mut out = Vec::new();
    let mut builder = DraftBuilder::default();

    for unit in units {
        match unit.kind {
            BlockKind::Field | BlockKind::Slide => {
                builder.flush(&mut out);
                if count_tokens(&unit.text) <= max_tokens {
                    emit_single(&unit, unit.text.clone(), 0..unit.text.len(), &mut out);
                } else {
                    emit_oversized_unit(&unit, max_tokens, &count_tokens, &mut out);
                }
            }
            BlockKind::SheetRange => {
                builder.flush(&mut out);
                emit_table_unit(&unit, max_tokens, &count_tokens, &mut out);
            }
            BlockKind::Heading(_) => {
                builder.flush(&mut out);
                if count_tokens(&unit.text) <= max_tokens {
                    builder.start(&unit);
                } else {
                    emit_oversized_unit(&unit, max_tokens, &count_tokens, &mut out);
                }
            }
            BlockKind::Table if unit.first_page.is_some() => {
                builder.flush(&mut out);
                emit_table_unit(&unit, max_tokens, &count_tokens, &mut out);
            }
            BlockKind::Table => {
                if count_tokens(&unit.text) > max_tokens {
                    builder.flush(&mut out);
                    emit_table_unit(&unit, max_tokens, &count_tokens, &mut out);
                } else if builder.can_append(&unit, max_tokens, &count_tokens) {
                    builder.append(&unit);
                } else {
                    builder.flush(&mut out);
                    builder.start(&unit);
                }
            }
            BlockKind::Paragraph | BlockKind::ListItem | BlockKind::Caption => {
                let crosses = unit.first_page != unit.last_page;
                if count_tokens(&unit.text) > max_tokens {
                    builder.flush(&mut out);
                    emit_oversized_unit(&unit, max_tokens, &count_tokens, &mut out);
                } else if builder.can_append(&unit, max_tokens, &count_tokens) {
                    builder.append(&unit);
                    if crosses {
                        builder.flush(&mut out);
                    }
                } else {
                    builder.flush(&mut out);
                    builder.start(&unit);
                    if crosses {
                        builder.flush(&mut out);
                    }
                }
            }
        }
    }

    builder.flush(&mut out);
    out
}

/// Maps a byte span inside a [`LogicalUnit`]'s text back to its source [`Anchor`].
#[derive(Clone)]
struct SpanAnchor {
    start: usize,
    end: usize,
    anchor: Anchor,
}

/// One or more blocks treated as a single logical unit (a continuing
/// cross-page paragraph merges its consecutive page blocks into one unit).
struct LogicalUnit {
    kind: BlockKind,
    text: String,
    spans: Vec<SpanAnchor>,
    section: Option<String>,
    first_page: Option<u32>,
    last_page: Option<u32>,
}

fn build_logical_units(blocks: &[Block]) -> Vec<LogicalUnit> {
    let mut units: Vec<LogicalUnit> = Vec::new();
    let mut current_section: Option<String> = None;

    for block in blocks {
        let trimmed = block.text.trim();
        if trimmed.is_empty() {
            continue;
        }

        let effective_section = if matches!(block.kind, BlockKind::Heading(_)) {
            let title = strip_heading_prefix(trimmed);
            if !title.is_empty() {
                current_section = Some(title);
            } else if let Some(ref sec) = block.section {
                current_section = Some(sec.clone());
            }
            current_section.clone()
        } else {
            block.section.clone().or_else(|| current_section.clone())
        };

        if let Some(prev) = units.last_mut()
            && is_continuing_paragraph(prev, block, &effective_section)
        {
            let next_start = append_continuation(&mut prev.text, trimmed);
            prev.spans.push(SpanAnchor {
                start: next_start,
                end: prev.text.len(),
                anchor: block.anchor.clone(),
            });
            prev.last_page = block.anchor.page;
            continue;
        }

        let text = trimmed.to_string();
        let len = text.len();
        units.push(LogicalUnit {
            kind: block.kind,
            text,
            spans: vec![SpanAnchor {
                start: 0,
                end: len,
                anchor: block.anchor.clone(),
            }],
            section: effective_section,
            first_page: block.anchor.page,
            last_page: block.anchor.page,
        });
    }

    units
}

fn strip_heading_prefix(text: &str) -> String {
    text.trim_start_matches('#').trim().to_string()
}

fn is_continuing_paragraph(
    prev: &LogicalUnit,
    next: &Block,
    next_section: &Option<String>,
) -> bool {
    if prev.kind != BlockKind::Paragraph || next.kind != BlockKind::Paragraph {
        return false;
    }
    let (Some(p1), Some(p2)) = (prev.last_page, next.anchor.page) else {
        return false;
    };
    if p2 != p1.saturating_add(1) {
        return false;
    }
    if prev.section.is_some() && next_section.is_some() && prev.section != *next_section {
        return false;
    }
    !ends_sentence(&prev.text)
}

fn ends_sentence(text: &str) -> bool {
    let trimmed = text.trim_end();
    let core = trimmed.trim_end_matches(|c: char| {
        matches!(
            c,
            '"' | '\'' | '”' | '’' | '»' | '›' | ')' | ']' | '}' | '*' | '_'
        )
    });
    core.ends_with(['.', '!', '?', '…', ':'])
}

/// Join a continuing paragraph segment onto `buf`, de-hyphenating a trailing
/// word hyphen before a lowercase continuation. Returns the byte offset where
/// `next` starts in `buf`.
fn append_continuation(buf: &mut String, next: &str) -> usize {
    let next_first_lower = next.chars().next().is_some_and(char::is_lowercase);
    let ends_word_hyphen =
        buf.ends_with('-') && buf.chars().rev().nth(1).is_some_and(char::is_alphabetic);
    if ends_word_hyphen && next_first_lower {
        buf.pop();
        let start = buf.len();
        buf.push_str(next);
        start
    } else {
        buf.push(' ');
        let start = buf.len();
        buf.push_str(next);
        start
    }
}

#[derive(Default)]
struct DraftBuilder {
    text: String,
    anchors: Vec<Anchor>,
    section: Option<String>,
    page: Option<u32>,
    last_kind: Option<BlockKind>,
    crosses_page: bool,
}

impl DraftBuilder {
    fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    fn separator_for(&self, next_kind: BlockKind) -> &'static str {
        if self.last_kind == Some(BlockKind::ListItem) && next_kind == BlockKind::ListItem {
            "\n"
        } else {
            "\n\n"
        }
    }

    fn can_append<F: Fn(&str) -> usize>(
        &self,
        unit: &LogicalUnit,
        max_tokens: usize,
        count_tokens: &F,
    ) -> bool {
        if self.is_empty() || self.crosses_page {
            return false;
        }
        if self.page != unit.first_page {
            return false;
        }
        if self.section != unit.section {
            return false;
        }
        let sep = self.separator_for(unit.kind);
        let mut candidate = String::with_capacity(self.text.len() + sep.len() + unit.text.len());
        candidate.push_str(&self.text);
        candidate.push_str(sep);
        candidate.push_str(&unit.text);
        count_tokens(&candidate) <= max_tokens
    }

    fn start(&mut self, unit: &LogicalUnit) {
        self.text = unit.text.clone();
        self.anchors = unit.spans.iter().map(|s| s.anchor.clone()).collect();
        self.section = unit.section.clone();
        self.page = unit.first_page;
        self.last_kind = Some(unit.kind);
        self.crosses_page = unit.first_page != unit.last_page;
    }

    fn append(&mut self, unit: &LogicalUnit) {
        let sep = self.separator_for(unit.kind);
        self.text.push_str(sep);
        self.text.push_str(&unit.text);
        for span in &unit.spans {
            push_unique_anchor(&mut self.anchors, span.anchor.clone());
        }
        self.last_kind = Some(unit.kind);
        if unit.first_page != unit.last_page {
            self.crosses_page = true;
        }
    }

    fn flush(&mut self, out: &mut Vec<PassageDraft>) {
        if self.text.is_empty() || self.anchors.is_empty() {
            self.clear();
            return;
        }
        let anchor = self.anchors[0].clone();
        out.push(PassageDraft {
            text: std::mem::take(&mut self.text),
            anchor,
            anchors: std::mem::take(&mut self.anchors),
            section: self.section.take(),
        });
        self.clear();
    }

    fn clear(&mut self) {
        self.text.clear();
        self.anchors.clear();
        self.section = None;
        self.page = None;
        self.last_kind = None;
        self.crosses_page = false;
    }
}

fn push_unique_anchor(anchors: &mut Vec<Anchor>, anchor: Anchor) {
    if anchors.last() != Some(&anchor) {
        anchors.push(anchor);
    }
}

fn emit_single(
    unit: &LogicalUnit,
    text: String,
    range: std::ops::Range<usize>,
    out: &mut Vec<PassageDraft>,
) {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }
    let mut anchors = Vec::new();
    for span in &unit.spans {
        if span.start < range.end && span.end > range.start {
            push_unique_anchor(&mut anchors, span.anchor.clone());
        }
    }
    if anchors.is_empty()
        && let Some(first) = unit.spans.first()
    {
        anchors.push(first.anchor.clone());
    }
    if anchors.is_empty() {
        return;
    }
    let anchor = anchors[0].clone();
    out.push(PassageDraft {
        text: trimmed.to_string(),
        anchor,
        anchors,
        section: unit.section.clone(),
    });
}

fn is_md_table_row(line: &str) -> bool {
    let t = line.trim();
    t.starts_with('|') && t.ends_with('|') && t.len() >= 2
}

fn is_md_table_separator(line: &str) -> bool {
    let t = line.trim();
    t.starts_with('|')
        && t.contains('-')
        && t.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

fn emit_table_unit<F: Fn(&str) -> usize>(
    unit: &LogicalUnit,
    max_tokens: usize,
    count_tokens: &F,
    out: &mut Vec<PassageDraft>,
) {
    if count_tokens(&unit.text) <= max_tokens {
        emit_single(unit, unit.text.clone(), 0..unit.text.len(), out);
        return;
    }

    let lines: Vec<&str> = unit.text.lines().collect();
    if lines.len() >= 3 && is_md_table_row(lines[0]) && is_md_table_separator(lines[1]) {
        let header = format!("{}\n{}", lines[0], lines[1]);
        let data_rows = &lines[2..];
        let mut cur_rows: Vec<&str> = Vec::new();

        for &row in data_rows {
            if !cur_rows.is_empty() {
                let mut trial = String::with_capacity(header.len() + row.len() + 32);
                trial.push_str(&header);
                for r in &cur_rows {
                    trial.push('\n');
                    trial.push_str(r);
                }
                trial.push('\n');
                trial.push_str(row);
                if count_tokens(&trial) > max_tokens {
                    let piece = format!("{header}\n{}", cur_rows.join("\n"));
                    emit_table_piece(unit, piece, max_tokens, count_tokens, out);
                    cur_rows.clear();
                }
            }
            cur_rows.push(row);
        }

        if !cur_rows.is_empty() {
            let piece = format!("{header}\n{}", cur_rows.join("\n"));
            emit_table_piece(unit, piece, max_tokens, count_tokens, out);
        }
        return;
    }

    emit_oversized_unit(unit, max_tokens, count_tokens, out);
}

fn emit_table_piece<F: Fn(&str) -> usize>(
    unit: &LogicalUnit,
    piece: String,
    max_tokens: usize,
    count_tokens: &F,
    out: &mut Vec<PassageDraft>,
) {
    if count_tokens(&piece) <= max_tokens {
        emit_single(unit, piece, 0..unit.text.len(), out);
    } else {
        // A single row plus header exceeded `max_tokens`: hard-split so the
        // ceiling holds unconditionally.
        for (s, e) in split_ranges(&piece, 0, piece.len(), max_tokens, count_tokens, 0) {
            emit_single(unit, piece[s..e].to_string(), 0..unit.text.len(), out);
        }
    }
}

fn emit_oversized_unit<F: Fn(&str) -> usize>(
    unit: &LogicalUnit,
    max_tokens: usize,
    count_tokens: &F,
    out: &mut Vec<PassageDraft>,
) {
    let ranges = split_ranges(&unit.text, 0, unit.text.len(), max_tokens, count_tokens, 0);
    for (s, e) in ranges {
        emit_single(unit, unit.text[s..e].to_string(), s..e, out);
    }
}

/// Split `text[start..end]` into trimmed byte-range slices that each satisfy
/// `count_tokens(&text[s..e]) <= max_tokens`, cascading from blank lines →
/// newlines → sentences → words → UTF-8 character boundaries.
fn split_ranges<F: Fn(&str) -> usize>(
    text: &str,
    start: usize,
    end: usize,
    max_tokens: usize,
    count_tokens: &F,
    level: u8,
) -> Vec<(usize, usize)> {
    let Some((s, e)) = trim_range(text, start, end) else {
        return Vec::new();
    };
    if count_tokens(&text[s..e]) <= max_tokens {
        return vec![(s, e)];
    }

    if level >= 4 {
        return split_by_chars(text, s, e, max_tokens, count_tokens);
    }

    let segments = match level {
        0 => split_on_delimiter(text, s, e, "\n\n"),
        1 => split_on_delimiter(text, s, e, "\n"),
        2 => split_on_sentences(text, s, e),
        3 => split_on_whitespace(text, s, e),
        _ => unreachable!(),
    };

    if segments.len() <= 1 {
        return split_ranges(text, s, e, max_tokens, count_tokens, level + 1);
    }

    let mut out = Vec::new();
    let mut cur: Option<(usize, usize)> = None;

    for (seg_s, seg_e) in segments {
        if let Some((run_s, run_e)) = cur {
            if count_tokens(&text[run_s..seg_e]) <= max_tokens {
                cur = Some((run_s, seg_e));
                continue;
            }
            out.push((run_s, run_e));
            cur = None;
        }

        if count_tokens(&text[seg_s..seg_e]) <= max_tokens {
            cur = Some((seg_s, seg_e));
        } else {
            out.extend(split_ranges(
                text,
                seg_s,
                seg_e,
                max_tokens,
                count_tokens,
                level + 1,
            ));
        }
    }

    if let Some(last) = cur {
        out.push(last);
    }
    out
}

fn trim_range(text: &str, mut start: usize, mut end: usize) -> Option<(usize, usize)> {
    let slice = &text[start..end];
    let lead = slice.len() - slice.trim_start().len();
    start += lead;
    let slice = &text[start..end];
    let trail = slice.len() - slice.trim_end().len();
    end -= trail;
    (start < end).then_some((start, end))
}

fn split_on_delimiter(text: &str, start: usize, end: usize, delim: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut pos = start;
    while pos < end {
        if let Some(rel) = text[pos..end].find(delim) {
            let seg_end = pos + rel;
            if let Some(r) = trim_range(text, pos, seg_end) {
                out.push(r);
            }
            pos = seg_end + delim.len();
        } else {
            if let Some(r) = trim_range(text, pos, end) {
                out.push(r);
            }
            break;
        }
    }
    out
}

fn split_on_sentences(text: &str, start: usize, end: usize) -> Vec<(usize, usize)> {
    let slice = &text[start..end];
    let mut out = Vec::new();
    let mut seg_start = start;
    let mut chars = slice.char_indices().peekable();
    while let Some((idx, ch)) = chars.next() {
        if matches!(ch, '.' | '!' | '?' | '…') {
            let after_punct = idx + ch.len_utf8();
            if let Some(&(_, next_ch)) = chars.peek()
                && next_ch.is_whitespace()
            {
                let seg_end = start + after_punct;
                if let Some(r) = trim_range(text, seg_start, seg_end) {
                    out.push(r);
                }
                seg_start = seg_end;
            }
        }
    }
    if let Some(r) = trim_range(text, seg_start, end) {
        out.push(r);
    }
    out
}

fn split_on_whitespace(text: &str, start: usize, end: usize) -> Vec<(usize, usize)> {
    let slice = &text[start..end];
    let mut out = Vec::new();
    let mut word_start: Option<usize> = None;
    for (idx, ch) in slice.char_indices() {
        if ch.is_whitespace() {
            if let Some(ws) = word_start.take() {
                out.push((start + ws, start + idx));
            }
        } else if word_start.is_none() {
            word_start = Some(idx);
        }
    }
    if let Some(ws) = word_start {
        out.push((start + ws, end));
    }
    out
}

fn split_by_chars<F: Fn(&str) -> usize>(
    text: &str,
    start: usize,
    end: usize,
    max_tokens: usize,
    count_tokens: &F,
) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut pos = start;
    while pos < end {
        let Some((s, e)) = trim_range(text, pos, end) else {
            break;
        };
        if count_tokens(&text[s..e]) <= max_tokens {
            out.push((s, e));
            break;
        }
        // Collect char end offsets within `s..e` and binary-search the longest
        // prefix that fits within `max_tokens`.
        let offsets: Vec<usize> = text[s..e]
            .char_indices()
            .map(|(i, c)| s + i + c.len_utf8())
            .collect();
        let mut lo = 1_usize; // Always advance at least one character.
        let mut hi = offsets.len();
        while lo < hi {
            let mid = lo + (hi - lo).div_ceil(2);
            if count_tokens(&text[s..offsets[mid - 1]]) <= max_tokens {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        let split_end = offsets[lo - 1];
        out.push((s, split_end));
        pos = split_end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn anchor(page: Option<u32>, order: u32) -> Anchor {
        Anchor {
            page,
            bbox: page.map(|_| [0.1, 0.2, 0.9, 0.3]),
            locator: None,
            order,
        }
    }

    fn doc_with(blocks: Vec<Block>) -> ReadDocument {
        ReadDocument {
            title: Some("Orion Handbook".into()),
            lang: Some("en".into()),
            pages: Some(2),
            blocks,
            pages_without_text: Vec::new(),
            page_kinds: Vec::new(),
            reader: "pdf-text@1".into(),
        }
    }

    #[test]
    fn heading_opens_new_passage_and_sets_section() {
        let doc = doc_with(vec![
            Block {
                kind: BlockKind::Heading(1),
                text: "# Overview".into(),
                anchor: anchor(Some(1), 0),
                section: None,
            },
            Block {
                kind: BlockKind::Paragraph,
                text: "First section body.".into(),
                anchor: anchor(Some(1), 1),
                section: None,
            },
            Block {
                kind: BlockKind::Heading(2),
                text: "## Termination".into(),
                anchor: anchor(Some(1), 2),
                section: None,
            },
            Block {
                kind: BlockKind::Paragraph,
                text: "Either party may terminate with 30 days notice.".into(),
                anchor: anchor(Some(1), 3),
                section: None,
            },
        ]);

        let drafts = chunk(&doc, 400);
        assert_eq!(drafts.len(), 2, "second heading must open a new passage");
        assert_eq!(drafts[0].section.as_deref(), Some("Overview"));
        assert!(drafts[0].text.contains("# Overview"));
        assert!(drafts[0].text.contains("First section body."));
        assert_eq!(drafts[0].anchor.order, 0);
        assert_eq!(drafts[0].anchors.len(), 2);

        assert_eq!(drafts[1].section.as_deref(), Some("Termination"));
        assert!(drafts[1].text.contains("## Termination"));
        assert!(drafts[1].text.contains("30 days notice"));
        assert_eq!(drafts[1].anchor.order, 2);
    }

    #[test]
    fn long_table_splits_by_rows_repeating_header() {
        let mut table = String::from("| Item | Owner | Amount |\n| --- | --- | --- |");
        for i in 1..=25 {
            table.push_str(&format!("\n| Deliverable {i:02} | Gaia | {i}00 EUR |"));
        }

        let doc = doc_with(vec![Block {
            kind: BlockKind::Table,
            text: table,
            anchor: Anchor {
                page: None,
                bbox: None,
                locator: Some("Budget!A1:C26".into()),
                order: 0,
            },
            section: Some("Budget".into()),
        }]);

        let max_tokens = 60;
        let drafts = chunk(&doc, max_tokens);
        assert!(
            drafts.len() >= 3,
            "expected table to split into multiple chunks, got {}",
            drafts.len()
        );
        for d in &drafts {
            assert!(
                estimate_tokens(&d.text) <= max_tokens,
                "passage exceeded budget: {} > {max_tokens}\n{}",
                estimate_tokens(&d.text),
                d.text
            );
            assert!(
                d.text
                    .starts_with("| Item | Owner | Amount |\n| --- | --- | --- |\n"),
                "every table chunk must repeat header + separator: {}",
                d.text
            );
            assert_eq!(d.section.as_deref(), Some("Budget"));
        }
        let combined: String = drafts
            .iter()
            .map(|d| d.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(combined.contains("Deliverable 01"));
        assert!(combined.contains("Deliverable 25"));
    }

    #[test]
    fn no_passage_exceeds_max_tokens_even_on_huge_blocks() {
        let long_para = (0..120)
            .map(|i| format!("word{i} establishes clause detail"))
            .collect::<Vec<_>>()
            .join(" ");
        let unbroken = "x".repeat(500);
        let doc = doc_with(vec![
            Block {
                kind: BlockKind::Paragraph,
                text: long_para,
                anchor: anchor(Some(1), 0),
                section: Some("Clauses".into()),
            },
            Block {
                kind: BlockKind::Paragraph,
                text: unbroken,
                anchor: anchor(Some(1), 1),
                section: Some("Clauses".into()),
            },
        ]);

        let max_tokens = 40;
        let drafts = chunk(&doc, max_tokens);
        assert!(drafts.len() > 5);
        for d in &drafts {
            assert!(
                estimate_tokens(&d.text) <= max_tokens,
                "exceeded ceiling ({} > {max_tokens}): {:?}",
                estimate_tokens(&d.text),
                d.text
            );
        }
    }

    #[test]
    fn cross_page_continuing_paragraph_carries_both_anchors() {
        let a1 = Anchor {
            page: Some(1),
            bbox: Some([0.1, 0.85, 0.9, 0.95]),
            locator: None,
            order: 0,
        };
        let a2 = Anchor {
            page: Some(2),
            bbox: Some([0.1, 0.05, 0.9, 0.15]),
            locator: None,
            order: 1,
        };
        let a3 = Anchor {
            page: Some(2),
            bbox: Some([0.1, 0.2, 0.9, 0.3]),
            locator: None,
            order: 2,
        };
        let doc = doc_with(vec![
            Block {
                kind: BlockKind::Paragraph,
                text: "The lessee must notify the lessor at least thirty".into(),
                anchor: a1.clone(),
                section: Some("Notice".into()),
            },
            Block {
                kind: BlockKind::Paragraph,
                text: "days prior to the renewal date.".into(),
                anchor: a2.clone(),
                section: Some("Notice".into()),
            },
            Block {
                kind: BlockKind::Paragraph,
                text: "A separate paragraph on page two.".into(),
                anchor: a3.clone(),
                section: Some("Notice".into()),
            },
        ]);

        let drafts = chunk(&doc, 400);
        assert_eq!(drafts.len(), 2, "got: {drafts:?}");
        assert_eq!(
            drafts[0].text,
            "The lessee must notify the lessor at least thirty days prior to the renewal date."
        );
        assert_eq!(drafts[0].anchor, a1);
        assert_eq!(drafts[0].anchors, vec![a1, a2]);
        assert_eq!(drafts[1].text, "A separate paragraph on page two.");
        assert_eq!(drafts[1].anchor, a3);
        assert_eq!(drafts[1].anchors, vec![a3]);
    }

    #[test]
    fn completed_sentence_does_not_cross_page_boundary() {
        let doc = doc_with(vec![
            Block {
                kind: BlockKind::Paragraph,
                text: "Page one ends with a period.".into(),
                anchor: anchor(Some(1), 0),
                section: Some("Intro".into()),
            },
            Block {
                kind: BlockKind::Paragraph,
                text: "Page two begins a fresh paragraph.".into(),
                anchor: anchor(Some(2), 1),
                section: Some("Intro".into()),
            },
        ]);

        let drafts = chunk(&doc, 400);
        assert_eq!(drafts.len(), 2);
        assert_eq!(drafts[0].anchor.page, Some(1));
        assert_eq!(drafts[0].anchors.len(), 1);
        assert_eq!(drafts[1].anchor.page, Some(2));
        assert_eq!(drafts[1].anchors.len(), 1);
    }

    #[test]
    fn cross_page_hyphenated_word_is_dehyphenated() {
        let doc = doc_with(vec![
            Block {
                kind: BlockKind::Paragraph,
                text: "Either party may termi-".into(),
                anchor: anchor(Some(1), 0),
                section: None,
            },
            Block {
                kind: BlockKind::Paragraph,
                text: "nate this agreement.".into(),
                anchor: anchor(Some(2), 1),
                section: None,
            },
        ]);
        let drafts = chunk(&doc, 400);
        assert_eq!(drafts.len(), 1);
        assert_eq!(drafts[0].text, "Either party may terminate this agreement.");
        assert_eq!(drafts[0].anchors.len(), 2);
    }

    #[test]
    fn slides_and_sheet_ranges_stay_isolated() {
        let doc = ReadDocument {
            title: Some("Deck".into()),
            lang: Some("en".into()),
            pages: Some(2),
            blocks: vec![
                Block {
                    kind: BlockKind::Slide,
                    text: "# Slide One\n\nIntro bullet".into(),
                    anchor: Anchor {
                        page: None,
                        bbox: None,
                        locator: Some("slide 1".into()),
                        order: 0,
                    },
                    section: Some("Slide One".into()),
                },
                Block {
                    kind: BlockKind::Slide,
                    text: "# Slide Two\n\nSecond bullet".into(),
                    anchor: Anchor {
                        page: None,
                        bbox: None,
                        locator: Some("slide 2".into()),
                        order: 1,
                    },
                    section: Some("Slide Two".into()),
                },
            ],
            pages_without_text: Vec::new(),
            page_kinds: Vec::new(),
            reader: "pptx@1".into(),
        };
        let drafts = chunk(&doc, 400);
        assert_eq!(drafts.len(), 2);
        assert_eq!(drafts[0].anchor.locator.as_deref(), Some("slide 1"));
        assert_eq!(drafts[1].anchor.locator.as_deref(), Some("slide 2"));
    }

    #[test]
    fn chunk_with_uses_custom_token_counter() {
        let doc = doc_with(vec![
            Block {
                kind: BlockKind::Paragraph,
                text: "one two three".into(),
                anchor: anchor(Some(1), 0),
                section: None,
            },
            Block {
                kind: BlockKind::Paragraph,
                text: "four five six".into(),
                anchor: anchor(Some(1), 1),
                section: None,
            },
        ]);
        // Word counter with ceiling 4 forces the two 3-word paragraphs apart.
        let drafts = chunk_with(&doc, 4, |s| s.split_whitespace().count());
        assert_eq!(drafts.len(), 2);
        assert_eq!(drafts[0].text, "one two three");
        assert_eq!(drafts[1].text, "four five six");
    }

    #[test]
    fn whole_table_fits_in_one_passage_without_splitting_against_preceding_text() {
        let table = "| A | B |\n| --- | --- |\n| 1 | 2 |\n| 3 | 4 |";
        let doc = doc_with(vec![
            Block {
                kind: BlockKind::Paragraph,
                text: "A moderately sized intro paragraph before the table.".into(),
                anchor: anchor(Some(1), 0),
                section: Some("Data".into()),
            },
            Block {
                kind: BlockKind::Table,
                text: table.into(),
                anchor: anchor(Some(1), 1),
                section: Some("Data".into()),
            },
        ]);
        // Budget fits each alone (14 tokens / 13 tokens) but not both together (28 > 20).
        let drafts = chunk(&doc, 20);
        assert_eq!(drafts.len(), 2);
        assert_eq!(drafts[1].text, table);
    }
}
