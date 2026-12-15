// SPDX-License-Identifier: Apache-2.0

//! From PDF glyph positions to ordered text lines and semantic blocks.
//!
//! Ported from the `v077a` benchmark (`spikes/prova-letture/src/pdf/righe.rs`):
//! glyphs are clustered onto baselines, split across column/cell gutters,
//! ordered via an XY-cut that cuts vertically only across true prose columns
//! (keeping tables row-by-row), and then grouped into heading, list-item, and
//! paragraph blocks with normalised page bounding boxes.

use crate::BlockKind;
use hayro_interpret::kurbo::Rect;
use std::collections::HashMap;

/// Font identity and stroke style of a glyph or line, used to check that
/// consecutive heading lines share the same typographic style.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct FontStyle {
    pub font_key: u128,
    pub stroked: bool,
}

/// One positioned glyph on a PDF page (origin at top-left, in points).
#[derive(Clone, Debug)]
pub(crate) struct Glyph {
    pub cell: Option<Rect>,
    pub x: f64,
    pub y: f64,
    pub dx: f64,
    pub height: f64,
    pub ch: char,
    pub font_style: FontStyle,
    #[allow(dead_code)]
    pub mapped: bool,
}

/// One reconstructed line segment on a PDF page (origin at top-left, in points).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line {
    cell: Option<Rect>,
    pub text: String,
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub font_height: f64,
    pub font_style: FontStyle,
}

/// One grouped block of lines on a PDF page (still in page points).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PageBlock {
    pub kind: BlockKind,
    pub text: String,
    pub heading_title: Option<String>,
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

/// Cluster glyphs into baseline segments (splitting at wide horizontal gutters
/// between columns or cells), sort each band left-to-right, and order segments
/// in reading order with XY-cut.
#[must_use]
pub(crate) fn lines_from_glyphs(mut glyphs: Vec<Glyph>) -> Vec<Line> {
    if glyphs.is_empty() {
        return Vec::new();
    }
    glyphs.sort_by(|a, b| a.y.total_cmp(&b.y).then_with(|| a.x.total_cmp(&b.x)));
    let mut bands: Vec<Vec<Glyph>> = Vec::new();
    for g in glyphs {
        // Same vertical band when baselines lie within one-third of the band's height.
        let same = bands
            .last_mut()
            .filter(|row| (g.y - row[0].y).abs() <= 0.33 * row[0].height.max(1.0));
        match same {
            Some(row) => row.push(g),
            None => bands.push(vec![g]),
        }
    }
    let mut out = Vec::with_capacity(bands.len());
    for band in &mut bands {
        band.sort_by(|a, b| a.x.total_cmp(&b.x));
    }
    for (row, band) in bands.iter().enumerate() {
        // A tight header gutter can be narrower than a normal column gap.
        // Confirm it against the start of a cell immediately underneath.
        let mut starts = Vec::new();
        if let Some(next) = bands.get(row + 1)
            && next[0].y - band[0].y <= 1.8 * band[0].height
            && next.iter().any(|g| g.ch.is_numeric())
        {
            starts.push(next[0].x);
            for pair in next.windows(2) {
                if pair[1].x - pair[0].x - pair[0].dx > 1.0 * pair[0].height {
                    starts.push(pair[1].x);
                }
            }
        }
        let mut text = String::new();
        let mut end_x = band[0].x;
        let mut prev_h = band[0].height;
        let (mut x0, mut x1) = (f64::MAX, f64::MIN);
        let (mut y0, mut y1) = (f64::MAX, f64::MIN);
        let mut heights: Vec<f64> = Vec::new();
        let mut styles: Vec<FontStyle> = Vec::new();

        let flush = |out: &mut Vec<Line>,
                     text: &mut String,
                     heights: &mut Vec<f64>,
                     styles: &mut Vec<FontStyle>,
                     x0: f64,
                     y0: f64,
                     x1: f64,
                     y1: f64,
                     cell: Option<Rect>| {
            let clean = text.trim().to_string();
            if !clean.is_empty() {
                heights.sort_by(f64::total_cmp);
                let font_height = heights
                    .get(heights.len() / 2)
                    .copied()
                    .unwrap_or_else(|| (y1 - y0).max(1.0));
                let font_style = dominant_font_style(styles);
                out.push(Line {
                    text: clean,
                    cell,
                    x0,
                    y0,
                    x1,
                    y1,
                    font_height,
                    font_style,
                });
            }
            text.clear();
            heights.clear();
            styles.clear();
        };

        for (i, g) in band.iter().enumerate() {
            let h = prev_h.max(g.height).max(1.0);
            let gap = g.x - end_x;
            let aligned = gap > 0.35 * h && starts.len() >= 2 && {
                let j = starts.partition_point(|x| *x < g.x - 0.2 * h);
                starts.get(j).is_some_and(|x| *x <= g.x + 0.2 * h)
            };
            if i > 0 && (gap > h || aligned || band[i - 1].cell != g.cell) {
                flush(
                    &mut out,
                    &mut text,
                    &mut heights,
                    &mut styles,
                    x0,
                    y0,
                    x1,
                    y1,
                    band[i - 1].cell,
                );
                x0 = f64::MAX;
                x1 = f64::MIN;
                y0 = f64::MAX;
                y1 = f64::MIN;
            } else if i > 0 && gap > 0.16 * h && !text.ends_with(' ') && g.ch != ' ' {
                text.push(' ');
            }
            text.push(g.ch);
            if !g.ch.is_whitespace() {
                heights.push(g.height);
                styles.push(g.font_style);
            }
            end_x = g.x + g.dx;
            prev_h = g.height;
            x0 = x0.min(g.x);
            x1 = x1.max(end_x);
            y0 = y0.min(g.y - 0.75 * g.height);
            y1 = y1.max(g.y + 0.25 * g.height);
        }
        flush(
            &mut out,
            &mut text,
            &mut heights,
            &mut styles,
            x0,
            y0,
            x1,
            y1,
            band[band.len() - 1].cell,
        );
    }
    order_pdf_lines(out)
}

fn dominant_font_style(styles: &[FontStyle]) -> FontStyle {
    let mut counts: Vec<(FontStyle, usize)> = Vec::new();
    for &st in styles {
        if let Some((_, count)) = counts.iter_mut().find(|(s, _)| *s == st) {
            *count += 1;
        } else {
            counts.push((st, 1));
        }
    }
    counts
        .into_iter()
        .max_by_key(|&(_, count)| count)
        .map(|(st, _)| st)
        .unwrap_or_default()
}

/// Order line segments on a PDF page into reading order using recursive XY-cut.
/// A vertical cut (columns) is accepted only when both halves contain at least
/// 3 lines whose median width fills at least half of their column width, so
/// narrow-cell tables stay row-by-row.
#[must_use]
pub(crate) fn order_pdf_lines(lines: Vec<Line>) -> Vec<Line> {
    order_pdf_lines_with_tol(lines, 2.5)
}

#[must_use]
pub(crate) fn order_pdf_lines_with_tol(lines: Vec<Line>, same_line_pt: f32) -> Vec<Line> {
    let boxes: Vec<[f32; 4]> = lines
        .iter()
        .map(|l| [l.x0 as f32, l.y0 as f32, l.x1 as f32, l.y1 as f32])
        .collect();
    let mut indices: Vec<usize> = (0..boxes.len()).collect();
    let mut out = Vec::with_capacity(indices.len());
    xycut_pdf(&mut indices, &boxes, same_line_pt, &mut out);
    out.into_iter().map(|i| lines[i].clone()).collect()
}

fn best_cut(indices: &[usize], boxes: &[[f32; 4]], axis: usize) -> (f32, f32) {
    let mut intervals: Vec<(f32, f32)> = indices
        .iter()
        .map(|&i| (boxes[i][axis], boxes[i][axis + 2]))
        .collect();
    intervals.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut cur_end = f32::NEG_INFINITY;
    let mut best = (0.0_f32, 0.0_f32);
    for (start, end) in intervals {
        if cur_end.is_finite() && start - cur_end > best.0 {
            best = (start - cur_end, (start + cur_end) / 2.0);
        }
        cur_end = cur_end.max(end);
    }
    best
}

/// Top-to-bottom order grouping bands within `same_line_pt` and sorting each
/// band left-to-right (strict total order).
fn top_down(indices: &[usize], boxes: &[[f32; 4]], same_line_pt: f32, out: &mut Vec<usize>) {
    let mut rest: Vec<usize> = indices.to_vec();
    rest.sort_by(|&a, &b| {
        let (ra, rb) = (&boxes[a], &boxes[b]);
        ra[1]
            .total_cmp(&rb[1])
            .then_with(|| ra[0].total_cmp(&rb[0]))
    });
    let mut i = 0;
    while i < rest.len() {
        let y_ref = boxes[rest[i]][1];
        let mut j = i + 1;
        while j < rest.len() && (boxes[rest[j]][1] - y_ref).abs() <= same_line_pt {
            j += 1;
        }
        rest[i..j].sort_by(|&a, &b| boxes[a][0].total_cmp(&boxes[b][0]));
        out.extend_from_slice(&rest[i..j]);
        i = j;
    }
}

fn is_prose_column(indices: &[usize], boxes: &[[f32; 4]]) -> bool {
    if indices.len() < 3 {
        return false;
    }
    let min_x = indices
        .iter()
        .map(|&i| boxes[i][0])
        .fold(f32::MAX, f32::min);
    let max_x = indices
        .iter()
        .map(|&i| boxes[i][2])
        .fold(f32::MIN, f32::max);
    let width = (max_x - min_x).max(1.0);
    let mut widths: Vec<f32> = indices.iter().map(|&i| boxes[i][2] - boxes[i][0]).collect();
    widths.sort_by(f32::total_cmp);
    let median = widths[widths.len() / 2];
    median >= 0.5 * width
}

fn xycut_pdf(indices: &mut [usize], boxes: &[[f32; 4]], same_line_pt: f32, out: &mut Vec<usize>) {
    if indices.len() <= 3 {
        top_down(indices, boxes, same_line_pt, out);
        return;
    }
    let min_x = indices
        .iter()
        .map(|&i| boxes[i][0])
        .fold(f32::MAX, f32::min);
    let max_x = indices
        .iter()
        .map(|&i| boxes[i][2])
        .fold(f32::MIN, f32::max);
    let (gap_x, cut_x) = best_cut(indices, boxes, 0);
    let (gap_y, cut_y) = best_cut(indices, boxes, 1);
    let rel_x = gap_x / (max_x - min_x).max(1.0);

    // Cut vertically first when a gutter (>= 8 pt and >= 2% of width) separates
    // two genuine prose columns.
    if gap_x >= 8.0 && rel_x >= 0.02 {
        let mut left = Vec::new();
        let mut right = Vec::new();
        for &i in indices.iter() {
            if boxes[i][2] <= cut_x + 0.5 {
                left.push(i);
            } else {
                right.push(i);
            }
        }
        if !left.is_empty()
            && !right.is_empty()
            && is_prose_column(&left, boxes)
            && is_prose_column(&right, boxes)
        {
            xycut_pdf(&mut left, boxes, same_line_pt, out);
            xycut_pdf(&mut right, boxes, same_line_pt, out);
            return;
        }
    }

    // Otherwise cut horizontally on inter-block gaps (>= 4 pt excludes leading).
    if gap_y >= 4.0 {
        let mut above = Vec::new();
        let mut below = Vec::new();
        for &i in indices.iter() {
            if boxes[i][3] <= cut_y + 0.5 {
                above.push(i);
            } else {
                below.push(i);
            }
        }
        if !above.is_empty() && !below.is_empty() {
            xycut_pdf(&mut above, boxes, same_line_pt, out);
            xycut_pdf(&mut below, boxes, same_line_pt, out);
            return;
        }
    }

    top_down(indices, boxes, same_line_pt, out);
}

/// Recognise a compact row of labels followed by a row of aligned values.
/// A missing cell or a shifted column prevents pairing the entire row.
fn form_columns(lines: &[Line]) -> usize {
    let h = lines[0].font_height.max(1.0);
    let count = lines
        .iter()
        .take_while(|l| (l.y0 - lines[0].y0).abs() < 0.3 * h)
        .count();
    if count < 2 || lines.len() < count * 2 {
        return 0;
    }
    let labels = &lines[..count];
    let values = &lines[count..count * 2];
    let dy = values[0].y0 - labels[0].y0;
    if !(0.65 * h..=1.8 * h).contains(&dy)
        || lines
            .get(2 * count)
            .is_some_and(|l| (l.y0 - values[0].y0).abs() < 0.3 * h)
        || !values.iter().any(|v| v.text.chars().any(char::is_numeric))
        || labels
            .windows(2)
            .chain(values.windows(2))
            .any(|w| w[0].x1 >= w[1].x0)
        || labels.iter().zip(values).any(|(l, v)| {
            (v.x0 - l.x0).abs() > 0.25 * h
                || (v.y0 - values[0].y0).abs() > 0.3 * h
                || !l.text.chars().any(char::is_alphabetic)
                || l.text.chars().any(char::is_numeric)
                || l.text.len() > 100
                || v.text.len() > 100
        })
    {
        return 0;
    }
    count
}

fn is_invoice_date(s: &str) -> bool {
    s.len() == 10
        && s.bytes().enumerate().all(|(i, b)| {
            if i == 2 || i == 5 {
                b == b'/'
            } else {
                b.is_ascii_digit()
            }
        })
}

/// Invoice rows may already have been reordered as columns by XY-cut. Recover
/// baselines first, then use the header's geometry to leave missing cells blank.
fn invoice_tables(lines: &[Line]) -> Vec<(Vec<usize>, PageBlock)> {
    let mut ids: Vec<_> = (0..lines.len()).collect();
    ids.sort_by(|&a, &b| lines[a].y0.total_cmp(&lines[b].y0));
    let mut rows: Vec<Vec<usize>> = Vec::new();
    for i in ids {
        if let Some(row) = rows.last_mut() {
            let first = &lines[row[0]];
            if lines[i].y0 - first.y0 <= first.font_height.min(lines[i].font_height) * 0.50 {
                row.push(i);
                continue;
            }
        }
        rows.push(vec![i]);
    }
    for row in &mut rows {
        row.sort_by(|&a, &b| lines[a].x0.total_cmp(&lines[b].x0));
    }
    let mut found = Vec::new();
    let mut next = 0;
    for (r, header) in rows.iter().enumerate() {
        if r < next || !(2..=16).contains(&header.len()) {
            continue;
        }
        let mut headers: Vec<_> = header.iter().map(|&i| lines[i].clone()).collect();
        let names: Vec<_> = headers.iter().map(|l| l.text.to_lowercase()).collect();
        let period = names.windows(2).any(|w| w[0] == "dal" && w[1] == "al")
            && names.iter().any(|n| n.starts_with("prezzo unitario"));
        let desc = if period {
            0
        } else if let Some(idx) = names.iter().position(|name| {
            name.split_whitespace().any(|word| {
                [
                    "descrizion",
                    "description",
                    "articolo",
                    "prodott",
                    "product",
                    "service",
                    "item",
                    "prestazione",
                ]
                .iter()
                .any(|w| word.starts_with(w))
            })
        }) {
            idx
        } else {
            continue;
        };
        if !names.iter().any(|s| {
            [
                "importo",
                "prezzo",
                "amount",
                "price",
                "totale",
                "total",
                "qty",
                "quantit",
                "q.t",
                "unit cost",
                "unit price",
                "costo",
            ]
            .iter()
            .any(|w| s.starts_with(w))
        }) {
            continue;
        }
        let h = headers[0].font_height.max(1.);
        let mut y = headers[0].y0;
        let mut data: Vec<Vec<String>> = Vec::new();
        let mut used = header.clone();
        let mut start_row = r + 1;
        // A utility bill can place two stacked labels beside a centred header.
        if period && r > next && r + 1 < rows.len() {
            let upper = &rows[r - 1];
            let lower = &rows[r + 1];
            let right = headers[headers.len() - 1].x1;
            if upper.len() == 2
                && lower.len() == 2
                && y - lines[upper[0]].y0 < h
                && lines[lower[0]].y0 - y < h
                && lines[upper[0]].x0 > right
                && lines[lower[0]].x0 > right
                && upper
                    .iter()
                    .zip(lower)
                    .all(|(&a, &b)| (lines[a].x0 - lines[b].x0).abs() < h)
                && lines[lower[1]].text.eq_ignore_ascii_case("importo")
            {
                for (&a, &b) in upper.iter().zip(lower) {
                    let mut l = lines[a].clone();
                    l.text = format!("{} {}", l.text, lines[b].text);
                    headers.push(l);
                }
                used.extend(upper);
                used.extend(lower);
                start_row += 1;
            }
        }
        // Keep both languages when a translated header shares the same columns.
        if let Some(other) = rows.get(start_row)
            && other.len() == headers.len()
            && lines[other[0]].y0 - y < 1.8 * h
            && other
                .iter()
                .any(|&i| lines[i].text.to_lowercase().starts_with("prezzo unitario"))
            && names.iter().any(|s| s.starts_with("unit price"))
            && other
                .iter()
                .zip(&headers)
                .all(|(&i, l)| (lines[i].x1 - l.x1).abs().min((lines[i].x0 - l.x0).abs()) < 2. * h)
        {
            for (l, &i) in headers.iter_mut().zip(other) {
                if l.text != lines[i].text {
                    l.text.push_str(" / ");
                    l.text.push_str(&lines[i].text);
                }
            }
            used.extend(other);
            start_row += 1;
            y = lines[other[0]].y0;
        }
        let mut description_x = headers[desc].x0;
        for row in &rows[start_row..] {
            let first = &lines[row[0]];
            if first.y0 - y > 3.2 * h {
                break;
            }
            let label = first.text.to_lowercase();
            // A wrapped billing-period description can end with a single
            // accounting term, without any adjacent amounts.
            if !(period && row.len() == 1 && !label.contains(' '))
                && [
                    "totale",
                    "total",
                    "subtotal",
                    "subtotale",
                    "iva",
                    "vat",
                    "imponibile",
                    "saldo",
                    "tax",
                    "netto",
                    "amount due",
                ]
                .iter()
                .any(|s| {
                    label == *s
                        || label
                            .strip_prefix(s)
                            .is_some_and(|tail| tail.starts_with([' ', ':']))
                })
            {
                break;
            }
            if row.len() == 1 {
                if let Some(last) = data.last_mut()
                    && (first.x0 - description_x).abs() < h
                    && first.y0 - y <= 1.55 * h
                    && !first.text.ends_with(':')
                {
                    last[desc].push(' ');
                    last[desc].push_str(&first.text);
                } else {
                    break;
                }
            } else {
                let mut cells: Vec<_> = row.iter().map(|&i| lines[i].clone()).collect();
                // Some layouts put the line number and product under one heading.
                if desc == 0
                    && cells.len() == headers.len() + 1
                    && cells[0]
                        .text
                        .chars()
                        .all(|c| c.is_ascii_digit() || c == '.')
                    && cells[1].x1 < headers[1].x0
                    && cells[1].x0 - cells[0].x1 < 3. * h
                {
                    let number = cells.remove(0);
                    cells[0].text = format!("{} {}", number.text, cells[0].text);
                }
                // A start date can touch the preceding description. Only split
                // a full date at the expected column, followed by another date.
                if period
                    && headers[1].text.eq_ignore_ascii_case("dal")
                    && cells[0].x1 > headers[1].x0
                    && (cells[1].x0 - headers[2].x0).abs() < h
                    && is_invoice_date(&cells[1].text)
                    && let Some((title, date)) = cells[0].text.rsplit_once(' ')
                    && is_invoice_date(date)
                {
                    let mut from = headers[1].clone();
                    from.text = date.to_string();
                    cells[0].text = title.to_string();
                    cells.insert(1, from);
                }
                if cells.len() > headers.len() {
                    break;
                }
                let mut values = vec![String::new(); headers.len()];
                let mut start = 0;
                for (pos, line) in cells.iter().enumerate() {
                    let end = headers.len() - (cells.len() - pos);
                    let distance = |j: usize| {
                        if j == desc
                            && (j == 0 || line.x0 >= headers[j - 1].x1)
                            && headers.get(j + 1).is_none_or(|next| line.x1 <= next.x0 + h)
                        {
                            return 0.;
                        }
                        (line.x0 - headers[j].x0)
                            .abs()
                            .min((line.x1 - headers[j].x1).abs())
                    };
                    let Some(col) =
                        (start..=end).min_by(|&a, &b| distance(a).total_cmp(&distance(b)))
                    else {
                        break;
                    };
                    if distance(col) > 4. * h {
                        break;
                    }
                    if col == desc {
                        description_x = line.x0;
                    }
                    values[col] = line.text.clone();
                    start = col + 1;
                }
                if values.iter().filter(|v| !v.is_empty()).count() != cells.len()
                    || values[desc].is_empty()
                    || !values
                        .iter()
                        .enumerate()
                        .any(|(i, v)| i != desc && v.chars().any(|c| c.is_ascii_digit()))
                {
                    break;
                }
                data.push(values);
            }
            y = first.y0;
            used.extend(row);
        }
        if data.is_empty() {
            continue;
        }
        next = r
            + 1
            + rows[r + 1..]
                .iter()
                .take_while(|row| lines[row[0]].y0 <= y)
                .count();
        let mut text = String::new();
        let mut push = |cells: Vec<&str>| {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str("| ");
            text.push_str(
                &cells
                    .iter()
                    .map(|s| s.replace('\\', "\\\\").replace('|', "\\|"))
                    .collect::<Vec<_>>()
                    .join(" | "),
            );
            text.push_str(" |");
        };
        push(headers.iter().map(|l| l.text.as_str()).collect());
        push(vec!["---"; headers.len()]);
        for row in &data {
            push(row.iter().map(String::as_str).collect());
        }
        let mut block = PageBlock {
            kind: BlockKind::Table,
            text,
            heading_title: None,
            x0: f64::MAX,
            y0: f64::MAX,
            x1: f64::MIN,
            y1: f64::MIN,
        };
        for &i in &used {
            let l = &lines[i];
            block.x0 = block.x0.min(l.x0);
            block.y0 = block.y0.min(l.y0);
            block.x1 = block.x1.max(l.x1);
            block.y1 = block.y1.max(l.y1);
        }
        found.push((used, block));
    }
    found
}

/// A short clip rectangle is a stronger boundary than reading order.
/// Match only single-line cells sharing the same horizontal edge.
/// An empty cell must never shift the remaining values to the left.
fn clipped_fields(lines: &[Line]) -> (Vec<Option<PageBlock>>, Vec<bool>) {
    let edge = |r: Rect, y: f64| [r.x0, r.x1, y].map(|v| (v * 10.0).round() as i64);
    let mut starts = HashMap::new();
    for (i, line) in lines.iter().enumerate() {
        if let Some(cell) = line.cell {
            starts
                .entry(edge(cell, cell.y0))
                .and_modify(|slot| *slot = None)
                .or_insert(Some(i));
        }
    }
    let mut fields = vec![None; lines.len()];
    let mut consumed = vec![false; lines.len()];
    for (i, line) in lines.iter().enumerate() {
        let Some(cell) = line.cell else { continue };
        if consumed[i] || starts.get(&edge(cell, cell.y0)) != Some(&Some(i)) {
            continue;
        }
        let text = line.text.trim();
        let label = text.trim_end_matches(':').trim();
        if !label.chars().any(char::is_alphabetic) {
            continue;
        }
        let mut field = PageBlock {
            kind: BlockKind::Field,
            text: text.to_owned(),
            heading_title: None,
            x0: line.x0,
            x1: line.x1,
            y0: line.y0,
            y1: line.y1,
        };
        if let Some((key, value)) = text.split_once(": ")
            && !value.trim().is_empty()
            && key.chars().any(char::is_alphabetic)
            && key.len() <= 64
        {
            fields[i] = Some(field);
            continue;
        }
        let Some(&Some(j)) = starts.get(&edge(cell, cell.y1)) else {
            continue;
        };
        let value = &lines[j];
        if j <= i
            || consumed[j]
            || value.text.ends_with(':')
            || value.text.contains(": ")
            || label.chars().any(char::is_numeric)
            || label.len() > 80
            || (!text.ends_with(':') && line.font_style == value.font_style)
        {
            continue;
        }
        field.text = format!("{label}: {}", value.text);
        field.x0 = field.x0.min(value.x0);
        field.x1 = field.x1.max(value.x1);
        field.y1 = field.y1.max(value.y1);
        fields[i] = Some(field);
        consumed[j] = true;
    }
    (fields, consumed)
}

/// Group ordered lines from one PDF page into paragraph, heading, and list-item
/// blocks using vertical gaps, column jumps, and font-size ratios.
#[must_use]
pub(crate) fn group_lines_into_blocks(lines: &[Line], body_font_height: f64) -> Vec<PageBlock> {
    let mut blocks = Vec::new();
    let tables = invoice_tables(lines);
    if !tables.is_empty() {
        let mut taken = vec![false; lines.len()];
        for (used, _) in &tables {
            for &i in used {
                taken[i] = true;
            }
        }
        let mut bands = vec![Vec::new(); tables.len() + 1];
        for (i, line) in lines.iter().enumerate() {
            if !taken[i] {
                let band = tables.partition_point(|(_, t)| t.y0 <= line.y0);
                bands[band].push(line.clone());
            }
        }
        let mut tables = tables.into_iter();
        for band in bands {
            blocks.extend(group_plain_lines(&band, body_font_height));
            if let Some((_, table)) = tables.next() {
                blocks.push(table);
            }
        }
        return blocks;
    }
    group_plain_lines(lines, body_font_height)
}
fn group_plain_lines(lines: &[Line], body_font_height: f64) -> Vec<PageBlock> {
    if lines.is_empty() {
        return Vec::new();
    }
    let body_h = body_font_height.max(1.0);
    let mut blocks: Vec<PageBlock> = Vec::new();

    let mut cur_lines: Vec<&Line> = Vec::new();
    let flush = |cur: &mut Vec<&Line>, out: &mut Vec<PageBlock>| {
        if cur.is_empty() {
            return;
        }
        let mut text = String::new();
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        let mut heights = Vec::with_capacity(cur.len());
        for line in cur.iter() {
            append_line_text(&mut text, &line.text);
            x0 = x0.min(line.x0);
            y0 = y0.min(line.y0);
            x1 = x1.max(line.x1);
            y1 = y1.max(line.y1);
            heights.push(line.font_height);
        }
        heights.sort_by(f64::total_cmp);
        let med_h = heights[heights.len() / 2];
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            let (kind, md_text, heading_title) = classify_block(trimmed, med_h, body_h);
            out.push(PageBlock {
                kind,
                text: md_text,
                heading_title,
                x0,
                y0,
                x1,
                y1,
            });
        }
        cur.clear();
    };

    let (mut fields, consumed) = clipped_fields(lines);
    let mut remaining = lines;
    while let Some((line, rest)) = remaining.split_first() {
        let i = lines.len() - remaining.len();
        if let Some(field) = fields[i].take() {
            flush(&mut cur_lines, &mut blocks);
            blocks.push(field);
            remaining = rest;
            continue;
        }
        if consumed[i] {
            remaining = rest;
            continue;
        }
        // Test the whole row once. Never pair just its trailing cells.
        if cur_lines
            .last()
            .is_none_or(|prev| (prev.y0 - line.y0).abs() > 0.3 * line.font_height)
        {
            let n = form_columns(remaining);
            if n > 0 && remaining[..2 * n].iter().all(|l| l.cell.is_none()) {
                flush(&mut cur_lines, &mut blocks);
                for (key, value) in remaining[..n].iter().zip(&remaining[n..2 * n]) {
                    blocks.push(PageBlock {
                        kind: BlockKind::Field,
                        text: format!("{}: {}", key.text.trim_end_matches(':'), value.text),
                        heading_title: None,
                        x0: key.x0.min(value.x0),
                        x1: key.x1.max(value.x1),
                        y0: key.y0.min(value.y0),
                        y1: key.y1.max(value.y1),
                    });
                }
                remaining = &remaining[2 * n..];
                continue;
            }
        }
        remaining = rest;
        if let Some(&prev) = cur_lines.last() {
            let start_new = should_break_block(&cur_lines, prev, line, body_h);
            if start_new {
                flush(&mut cur_lines, &mut blocks);
            }
        }
        cur_lines.push(line);
    }
    flush(&mut cur_lines, &mut blocks);
    blocks
}

fn should_break_block(cur_lines: &[&Line], prev: &Line, cur: &Line, body_h: f64) -> bool {
    let ref_h = prev.font_height.max(cur.font_height).max(1.0);
    // Column switch (moved upward).
    if cur.y0 < prev.y0 - 0.5 * ref_h {
        return true;
    }
    // Non-overlapping horizontal extents (different columns or side-by-side cells).
    if cur.x0 > prev.x1 + 1.5 * ref_h || cur.x1 + 1.5 * ref_h < prev.x0 {
        return true;
    }
    // Font size jump (heading <-> body transition).
    let prev_heading = prev.font_height >= body_h * 1.22;
    let cur_heading = cur.font_height >= body_h * 1.22;
    if prev_heading != cur_heading {
        return true;
    }
    // New bullet or numbered list item starts its own ListItem block.
    if starts_list_item(&cur.text) {
        return true;
    }
    if prev_heading && cur_heading {
        // Consecutive heading lines merge into a single heading iff they share
        // the same font size (± 0.5 pt), same font style, and normal leading.
        // Centered/indented multi-line headings are NOT broken on left-margin shift.
        let first_h = cur_lines[0].font_height;
        if (prev.font_height - cur.font_height).abs() > 0.5
            || (first_h - cur.font_height).abs() > 0.5
        {
            return true;
        }
        if prev.font_style != cur.font_style {
            return true;
        }
        if cur.y0 - prev.y1 > 0.85 * ref_h {
            return true;
        }
        return false;
    }
    // Large vertical paragraph gap.
    if cur.y0 - prev.y1 > 0.65 * ref_h {
        return true;
    }
    // Significant left-margin shift (beyond a normal paragraph indent).
    let first_x0 = cur_lines[0].x0;
    if (cur.x0 - first_x0).abs() > 3.5 * body_h && (cur.x0 - prev.x0).abs() > 2.0 * body_h {
        return true;
    }
    false
}

/// Join a continuation line onto an existing paragraph buffer, de-hyphenating
/// line-end soft hyphens before a lowercase continuation.
fn append_line_text(buf: &mut String, next: &str) {
    let next = next.trim();
    if next.is_empty() {
        return;
    }
    if buf.is_empty() {
        buf.push_str(next);
        return;
    }
    let next_first_lower = next.chars().next().is_some_and(char::is_lowercase);
    let ends_word_hyphen =
        buf.ends_with('-') && buf.chars().rev().nth(1).is_some_and(char::is_alphabetic);
    if ends_word_hyphen && next_first_lower {
        buf.pop();
        buf.push_str(next);
    } else {
        buf.push(' ');
        buf.push_str(next);
    }
}

fn starts_list_item(text: &str) -> bool {
    let t = text.trim_start();
    t.starts_with("• ")
        || t.starts_with("◦ ")
        || t.starts_with("▪ ")
        || t.starts_with("- ")
        || t.starts_with("* ")
        || t.starts_with("– ")
}

fn classify_block(text: &str, block_h: f64, body_h: f64) -> (BlockKind, String, Option<String>) {
    if block_h >= body_h * 1.22 && text.chars().count() <= 240 {
        let level: u8 = if block_h >= body_h * 1.5 { 1 } else { 2 };
        let hashes = "#".repeat(level as usize);
        return (
            BlockKind::Heading(level),
            format!("{hashes} {text}"),
            Some(text.to_string()),
        );
    }
    for bullet in ["• ", "◦ ", "▪ ", "– "] {
        if let Some(rest) = text.strip_prefix(bullet) {
            return (BlockKind::ListItem, format!("- {}", rest.trim()), None);
        }
    }
    if text.starts_with("- ") || text.starts_with("* ") {
        return (BlockKind::ListItem, text.to_string(), None);
    }
    (BlockKind::Paragraph, text.to_string(), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glyph(x: f64, y: f64, ch: char) -> Glyph {
        Glyph {
            cell: None,
            x,
            y,
            dx: 5.0,
            height: 10.0,
            ch,
            font_style: FontStyle::default(),
            mapped: true,
        }
    }

    #[test]
    fn two_columns_read_left_column_before_right_column() {
        // Left column at x=50..75, right column at x=120..145 (3 lines each).
        let g = vec![
            glyph(120.0, 100.0, 'd'),
            glyph(125.0, 100.0, 'e'),
            glyph(135.0, 100.0, 'r'),
            glyph(50.0, 112.0, 'b'),
            glyph(55.0, 112.0, 'i'),
            glyph(65.0, 112.0, 'l'),
            glyph(50.0, 100.0, 'a'),
            glyph(55.0, 100.0, 's'),
            glyph(65.0, 100.0, 'q'),
            glyph(120.0, 112.0, 'f'),
            glyph(125.0, 112.0, 'g'),
            glyph(135.0, 112.0, 't'),
            glyph(50.0, 124.0, 'c'),
            glyph(55.0, 124.0, 'o'),
            glyph(65.0, 124.0, 'm'),
            glyph(120.0, 124.0, 'h'),
            glyph(125.0, 124.0, 'u'),
            glyph(135.0, 124.0, 'v'),
        ];
        let lines = lines_from_glyphs(g);
        let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(texts, vec!["as q", "bi l", "co m", "de r", "fg t", "hu v"]);
        assert!(lines[0].x1 <= 75.5 && lines[3].x0 >= 120.0);
    }

    #[test]
    fn inserts_missing_space_at_word_gap() {
        let g = vec![
            glyph(10.0, 20.0, 'c'),
            glyph(15.0, 20.0, 'a'),
            glyph(17.0, 20.0, 's'),
            glyph(27.0, 20.0, 'a'),
        ];
        assert_eq!(lines_from_glyphs(g)[0].text, "cas a");
    }

    #[test]
    fn groups_heading_paragraphs_and_dehyphenates() {
        let lines = vec![
            Line {
                cell: None,
                text: "Termination".into(),
                x0: 50.0,
                y0: 50.0,
                x1: 180.0,
                y1: 68.0,
                font_height: 18.0,
                font_style: FontStyle {
                    font_key: 1,
                    stroked: false,
                },
            },
            Line {
                cell: None,
                text: "Either party may termi-".into(),
                x0: 50.0,
                y0: 85.0,
                x1: 240.0,
                y1: 95.0,
                font_height: 10.0,
                font_style: FontStyle::default(),
            },
            Line {
                cell: None,
                text: "nate this agreement.".into(),
                x0: 50.0,
                y0: 98.0,
                x1: 210.0,
                y1: 108.0,
                font_height: 10.0,
                font_style: FontStyle::default(),
            },
            Line {
                cell: None,
                text: "• Notice must be written.".into(),
                x0: 50.0,
                y0: 125.0,
                x1: 220.0,
                y1: 135.0,
                font_height: 10.0,
                font_style: FontStyle::default(),
            },
        ];
        let blocks = group_lines_into_blocks(&lines, 10.0);
        assert_eq!(blocks.len(), 3);
        assert_eq!(blocks[0].kind, BlockKind::Heading(1));
        assert_eq!(blocks[0].text, "# Termination");
        assert_eq!(blocks[0].heading_title.as_deref(), Some("Termination"));
        assert_eq!(blocks[1].kind, BlockKind::Paragraph);
        assert_eq!(blocks[1].text, "Either party may terminate this agreement.");
        assert_eq!(blocks[2].kind, BlockKind::ListItem);
        assert_eq!(blocks[2].text, "- Notice must be written.");
    }

    #[test]
    fn multiline_centered_heading_merges_only_with_matching_size_style_and_leading() {
        let bold = FontStyle {
            font_key: 42,
            stroked: false,
        };
        let regular = FontStyle {
            font_key: 7,
            stroked: false,
        };
        // Centered 2-line title (x0 shifts by > 100pt) with same size (± 0.5pt),
        // same style, and normal leading -> merges into ONE heading.
        let merged = group_lines_into_blocks(
            &[
                Line {
                    cell: None,
                    text: "Quantized Side Tuning: Fast and Memory-Efficient Tuning of".into(),
                    x0: 72.0,
                    y0: 60.0,
                    x1: 540.0,
                    y1: 76.0,
                    font_height: 16.0,
                    font_style: bold,
                },
                Line {
                    cell: None,
                    text: "Quantized Large Language Models".into(),
                    x0: 175.0,
                    y0: 84.0,
                    x1: 437.0,
                    y1: 100.0,
                    font_height: 16.2,
                    font_style: bold,
                },
            ],
            10.0,
        );
        assert_eq!(merged.len(), 1, "expected one merged heading: {merged:#?}");
        assert_eq!(merged[0].kind, BlockKind::Heading(1));
        assert_eq!(
            merged[0].heading_title.as_deref(),
            Some(
                "Quantized Side Tuning: Fast and Memory-Efficient Tuning of Quantized Large Language Models"
            )
        );

        // Different font style -> stays two separate headings.
        let diff_style = group_lines_into_blocks(
            &[
                Line {
                    cell: None,
                    text: "Main Title".into(),
                    x0: 72.0,
                    y0: 60.0,
                    x1: 300.0,
                    y1: 76.0,
                    font_height: 16.0,
                    font_style: bold,
                },
                Line {
                    cell: None,
                    text: "Subtitle Line".into(),
                    x0: 72.0,
                    y0: 82.0,
                    x1: 300.0,
                    y1: 98.0,
                    font_height: 16.0,
                    font_style: regular,
                },
            ],
            10.0,
        );
        assert_eq!(diff_style.len(), 2);

        // Different font size (> 0.5 pt) -> stays two separate headings.
        let diff_size = group_lines_into_blocks(
            &[
                Line {
                    cell: None,
                    text: "Main Title".into(),
                    x0: 72.0,
                    y0: 60.0,
                    x1: 300.0,
                    y1: 78.0,
                    font_height: 18.0,
                    font_style: bold,
                },
                Line {
                    cell: None,
                    text: "Section Heading".into(),
                    x0: 72.0,
                    y0: 84.0,
                    x1: 300.0,
                    y1: 98.0,
                    font_height: 14.0,
                    font_style: bold,
                },
            ],
            10.0,
        );
        assert_eq!(diff_size.len(), 2);

        // Large vertical gap (> normal leading) -> stays two separate headings.
        let large_gap = group_lines_into_blocks(
            &[
                Line {
                    cell: None,
                    text: "First Heading".into(),
                    x0: 72.0,
                    y0: 60.0,
                    x1: 300.0,
                    y1: 76.0,
                    font_height: 16.0,
                    font_style: bold,
                },
                Line {
                    cell: None,
                    text: "Second Heading".into(),
                    x0: 72.0,
                    y0: 110.0,
                    x1: 300.0,
                    y1: 126.0,
                    font_height: 16.0,
                    font_style: bold,
                },
            ],
            10.0,
        );
        assert_eq!(large_gap.len(), 2);
    }
}
