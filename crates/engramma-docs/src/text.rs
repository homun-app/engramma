// SPDX-License-Identifier: Apache-2.0
use super::{Anchor, Block, BlockKind, MIME_CSV, MIME_MD, ReadDocument, ReadError};
use std::path::Path;

pub(super) fn read(path: &Path, mime: &str) -> Result<ReadDocument, ReadError> {
    let raw = std::fs::read(path)?;
    let input =
        std::str::from_utf8(&raw).map_err(|_| ReadError::Malformed("expected UTF-8".into()))?;
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    if input.chars().any(|c| c.is_control() && !c.is_whitespace()) || input.trim().is_empty() {
        return Err(ReadError::Malformed("expected non-empty text".into()));
    }
    let mut blocks = Vec::new();
    let mut section = None;
    let mut push = |kind, text: &str, locator| -> Result<(), ReadError> {
        if blocks.len() >= 100_000 {
            return Err(ReadError::Malformed("too many text blocks".into()));
        }
        if matches!(kind, BlockKind::Heading(_)) {
            section = Some(
                text.trim_start_matches('#')
                    .trim()
                    .chars()
                    .take(200)
                    .collect(),
            );
        }
        blocks.push(Block {
            kind,
            text: text.to_owned(),
            section: section.clone(),
            anchor: Anchor {
                page: None,
                bbox: None,
                locator: Some(locator),
                order: blocks.len() as u32,
            },
        });
        Ok(())
    };
    let reader = if mime == MIME_CSV {
        // Count separators only outside quoted fields in the first record.
        let mut quoted = false;
        let mut counts = [0usize; 3];
        let delimiters = [b',', b';', b'\t'];
        for b in input.bytes() {
            if b == b'"' {
                quoted = !quoted;
            }
            if !quoted {
                if matches!(b, b'\r' | b'\n') {
                    break;
                }
                if let Some(i) = delimiters.iter().position(|&d| d == b) {
                    counts[i] += 1;
                }
            }
        }
        let delimiter = if counts[1] > counts[0] && counts[1] >= counts[2] {
            b';'
        } else if counts[2] > counts[0] {
            b'\t'
        } else {
            b','
        };
        let mut csv = csv::ReaderBuilder::new()
            .delimiter(delimiter)
            .has_headers(false)
            .from_reader(input.as_bytes());
        let mut record = csv::StringRecord::new();
        let mut row = 0;
        while csv
            .read_record(&mut record)
            .map_err(|_| ReadError::Malformed("invalid CSV record".into()))?
        {
            row += 1;
            let fields = record
                .iter()
                .map(|s| s.replace('|', "\\|").replace(['\n', '\r'], " "))
                .collect::<Vec<_>>();
            push(
                BlockKind::SheetRange,
                &format!("| {} |", fields.join(" | ")),
                format!("record {row}"),
            )?;
        }
        "csv@1"
    } else {
        for (i, line) in input.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let n = line.bytes().take_while(|&b| b == b'#').count();
            let kind = if mime == MIME_MD && (1..=6).contains(&n) && line[n..].starts_with(' ') {
                BlockKind::Heading(n as u8)
            } else {
                BlockKind::Paragraph
            };
            push(kind, line, format!("line {}", i + 1))?;
        }
        if mime == MIME_MD {
            "markdown@1"
        } else {
            "txt@1"
        }
    };
    Ok(ReadDocument {
        title: None,
        lang: None,
        pages: None,
        blocks,
        pages_without_text: vec![],
        page_kinds: vec![],
        reader: reader.into(),
    })
}
