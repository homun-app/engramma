// SPDX-License-Identifier: Apache-2.0

//! Excel (`.xlsx`) reader backed by `calamine` (MIT, pure Rust).
//!
//! Each worksheet is emitted as one or more [`BlockKind::SheetRange`] Markdown
//! tables with at most 50 rows per block (header row repeated on every block)
//! and an Excel range locator such as `"Foglio1!A1:C3"`.

use std::path::Path;

use calamine::{Data, Reader, Xlsx, open_workbook};

use crate::{Anchor, Block, BlockKind, ReadDocument, ReadError, format_markdown_table};

const READER_ID: &str = "xlsx@1";
/// Maximum total rows (including the repeated header row) per `SheetRange` block.
const MAX_ROWS_PER_BLOCK: usize = 50;

pub(crate) fn read(path: &Path) -> Result<ReadDocument, ReadError> {
    let mut workbook: Xlsx<_> = open_workbook(path)
        .map_err(|e| ReadError::Malformed(format!("invalid xlsx workbook: {e}")))?;
    let sheet_names = workbook.sheet_names();

    let mut blocks = Vec::new();
    let mut order: u32 = 0;

    for sheet_name in sheet_names {
        let range = workbook
            .worksheet_range(&sheet_name)
            .map_err(|e| ReadError::Malformed(format!("worksheet `{sheet_name}`: {e}")))?;
        let (Some((start_row, start_col)), Some((end_row, end_col))) = (range.start(), range.end())
        else {
            continue;
        };

        let all_rows: Vec<(u32, Vec<String>)> = range
            .rows()
            .enumerate()
            .map(|(idx, row)| {
                let excel_row = start_row + idx as u32;
                let cells: Vec<String> = row.iter().map(format_cell).collect();
                (excel_row, cells)
            })
            .collect();

        if all_rows.is_empty() || all_rows.iter().all(|(_, r)| r.iter().all(|c| c.is_empty())) {
            continue;
        }

        let start_col_label = col_to_excel(start_col);
        let end_col_label = col_to_excel(end_col);
        let sheet_ref = format_sheet_ref(&sheet_name);

        let (header_row_idx, header_cells) = &all_rows[0];
        let data_rows = &all_rows[1..];

        if data_rows.is_empty() {
            let md = format_markdown_table(std::slice::from_ref(header_cells));
            let r1 = header_row_idx + 1;
            blocks.push(Block {
                kind: BlockKind::SheetRange,
                text: md,
                anchor: Anchor {
                    page: None,
                    bbox: None,
                    locator: Some(format!(
                        "{sheet_ref}!{start_col_label}{r1}:{end_col_label}{r1}"
                    )),
                    order,
                },
                section: Some(sheet_name.clone()),
            });
            order = order.saturating_add(1);
            continue;
        }

        // At most MAX_ROWS_PER_BLOCK rows per block including the repeated
        // header row: 1 header + up to (MAX_ROWS_PER_BLOCK - 1) data rows.
        let max_data_rows = MAX_ROWS_PER_BLOCK - 1;
        for (chunk_idx, chunk) in data_rows.chunks(max_data_rows).enumerate() {
            let mut table_rows = Vec::with_capacity(chunk.len() + 1);
            table_rows.push(header_cells.clone());
            for (_, cells) in chunk {
                table_rows.push(cells.clone());
            }
            let md = format_markdown_table(&table_rows);
            let first_row_1 = if chunk_idx == 0 {
                header_row_idx + 1
            } else {
                chunk[0].0 + 1
            };
            let last_row_1 = chunk.last().map(|(r, _)| r + 1).unwrap_or(end_row + 1);
            blocks.push(Block {
                kind: BlockKind::SheetRange,
                text: md,
                anchor: Anchor {
                    page: None,
                    bbox: None,
                    locator: Some(format!(
                        "{sheet_ref}!{start_col_label}{first_row_1}:{end_col_label}{last_row_1}"
                    )),
                    order,
                },
                section: Some(sheet_name.clone()),
            });
            order = order.saturating_add(1);
        }
    }

    Ok(ReadDocument {
        title: None,
        lang: None,
        pages: None,
        blocks,
        pages_without_text: Vec::new(),
        page_kinds: Vec::new(),
        reader: READER_ID.to_string(),
    })
}

fn format_cell(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(s) => s.clone(),
        Data::Int(i) => i.to_string(),
        Data::Float(f) => {
            if f.is_finite() && f.fract() == 0.0 && f.abs() < 1e15 {
                format!("{}", *f as i64)
            } else {
                f.to_string()
            }
        }
        Data::Bool(b) => b.to_string(),
        Data::DateTime(dt) => dt.to_string(),
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.clone(),
        Data::Error(e) => e.to_string(),
    }
}

/// Convert a 0-based column index into Excel letters (`0` → `"A"`, `25` → `"Z"`, `26` → `"AA"`).
fn col_to_excel(mut col: u32) -> String {
    let mut letters = Vec::new();
    loop {
        let rem = (col % 26) as u8;
        letters.push((b'A' + rem) as char);
        if col < 26 {
            break;
        }
        col = col / 26 - 1;
    }
    letters.into_iter().rev().collect()
}

fn format_sheet_ref(name: &str) -> String {
    if name.is_empty()
        || name
            .chars()
            .any(|c| c.is_whitespace() || c == '!' || c == '\'')
    {
        format!("'{}'", name.replace('\'', "''"))
    } else {
        name.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excel_column_letters_convert_correctly() {
        assert_eq!(col_to_excel(0), "A");
        assert_eq!(col_to_excel(2), "C");
        assert_eq!(col_to_excel(25), "Z");
        assert_eq!(col_to_excel(26), "AA");
        assert_eq!(col_to_excel(27), "AB");
        assert_eq!(col_to_excel(701), "ZZ");
        assert_eq!(col_to_excel(702), "AAA");
    }
}
