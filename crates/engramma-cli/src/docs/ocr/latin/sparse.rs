// SPDX-License-Identifier: Apache-2.0
//! A review-only proposal. Infer column bands and ordinary line pitch
//! from physical lines and complete pairs. Never synthesize spans or fill missing values.
use super::{db::Quad, slanet::bounds};

pub(super) fn recover(
    width: usize,
    boxes: &[Quad],
    texts: &[String],
    order: &[usize],
    lines: &[usize],
    assigned: Option<&[Vec<String>]>,
) -> Option<Vec<Vec<String>>> {
    layout(width, boxes, texts, order, lines, assigned, false)
}

// Separate physical rows only. A shorter gap needs a wrapping decision,
// which belongs to the existing multiline review.
pub(super) fn incomplete(
    boxes: &[Quad],
    texts: &[String],
    order: &[usize],
    lines: &[usize],
) -> Option<Vec<Vec<String>>> {
    if possible_prose(texts) {
        return None;
    }
    layout(2, boxes, texts, order, lines, None, true)
}

fn layout(
    width: usize,
    boxes: &[Quad],
    texts: &[String],
    order: &[usize],
    lines: &[usize],
    assigned: Option<&[Vec<String>]>,
    physical_only: bool,
) -> Option<Vec<Vec<String>>> {
    let rows: Vec<_> = order.chunk_by(|&a, &b| lines[a] == lines[b]).collect();
    if !(4..=64).contains(&rows.len()) || width < 2 {
        return None;
    }
    if physical_only {
        let pairs = rows.iter().filter(|row| row.len() == 2).count();
        if pairs < 3 || pairs == rows.len() {
            return None;
        }
    } else if rows[..2].iter().any(|r| r.len() != width) {
        // Automatic grouping needs two complete starting rows.
        return None;
    }
    let rect = |i: usize| bounds(boxes[i].iter().copied());
    let mut bands = vec![(f64::INFINITY, f64::NEG_INFINITY); width];
    for row in rows.iter().filter(|r| r.len() == width) {
        for (band, &i) in bands.iter_mut().zip(*row) {
            let [x, _, u, _] = rect(i);
            band.0 = band.0.min(x);
            band.1 = band.1.max(u);
        }
    }
    if bands.windows(2).any(|p| p[0].1 >= p[1].0) {
        return None;
    }
    let center = |row: &[usize]| {
        row.iter()
            .map(|&i| {
                let [_, y, _, v] = rect(i);
                (y + v) / 2.
            })
            .sum::<f64>()
            / row.len() as f64
    };
    let pitch = center(rows[1]) - center(rows[0]);
    if pitch <= 0. {
        return None;
    }
    // A missing first cell leaves no reliable starting pair for wrapping.
    // Use two independent intervals only to expose *separate* lines.
    // Keep the original regular-pitch test available for all layouts.
    let supported_pitch = |center: &dyn Fn(&[usize]) -> f64| {
        if rows[0].len() != 1 {
            return false;
        }
        let Some(anchor) = rows.windows(3).find(|run| run.iter().all(|r| r.len() == 2)) else {
            return false;
        };
        let step = center(anchor[1]) - center(anchor[0]);
        step > 0.
            && rows.windows(2).all(|pair| {
                let ratio = (center(pair[1]) - center(pair[0])) / step;
                let min = if pair[1].len() == 1 { 0.3 } else { 0.8 };
                (min..=1.2).contains(&ratio)
            })
    };
    // One or two ambiguous boundaries after a partial header. Only
    // propose physical rows, leaving the join to the reviewer.
    let split_fragments = || {
        let [[head], [a], [b], rest @ ..] = rows.as_slice() else {
            return false;
        };
        let (third, rest) = match rest {
            [[c], tail @ ..] => (Some(*c), tail),
            _ => (None, rest),
        };
        if rest.len() < 3 || rest.iter().any(|r| r.len() != 2) {
            return false;
        }
        let [x, y, u, v] = rect(*a);
        let [l, t, r, d] = rect(*b);
        let touches_left = |x: f64, u: f64| x < bands[0].1 && u > bands[0].0;
        let spans = super::db::projected_spans(boxes);
        let projected = |row: &[usize]| {
            row.iter()
                .map(|&i| (spans[i].0 + spans[i].1) / 2.)
                .sum::<f64>()
                / row.len() as f64
        };
        if touches_left(x, u) == touches_left(l, r) {
            let [h, _, k, _] = rect(*head);
            if touches_left(x, u) == touches_left(h, k)
                || x.max(l) >= u.min(r)
                || super::db::same_level(spans[*a], spans[*b])
            {
                return false;
            }
            // Require a common horizontal intersection, not a chain
            // of pairwise overlaps drifting into the other column.
            if let Some(c) = third {
                // A digit in the header alone can also occur in prose.
                // Require a repeated value opposite the stacked labels.
                let value = usize::from(touches_left(x, u));
                let mut pairs = rest
                    .iter()
                    .map(|row| (texts[row[value]].as_str(), texts[row[1 - value]].as_str()));
                if !pairs.clone().all(|(v, l)| numeric_pair(v, l))
                    && !euro_column(&texts[*head], &mut pairs)
                {
                    return false;
                }
                let [left, _, right, _] = rect(c);
                if touches_left(left, right) != touches_left(x, u)
                    || left.max(x).max(l) >= right.min(u).min(r)
                    || super::db::same_level(spans[*b], spans[c])
                {
                    return false;
                }
            }
            // Only internal breaks can be short. Measure the anchor
            // and every gap in one frame, never selecting gaps individually.
            let stacked_pitch = |at: &dyn Fn(&[usize]) -> f64| {
                let step = at(rest[1]) - at(rest[0]);
                let internal = 1 + usize::from(third.is_some());
                let mut short = false;
                for (i, pair) in rows.windows(2).enumerate() {
                    let ratio = (at(pair[1]) - at(pair[0])) / step;
                    if (1..=internal).contains(&i) {
                        if !(ratio > 0. && ratio <= 1.2) {
                            return false;
                        }
                        short |= ratio < 0.3;
                    } else if !(0.8..=1.2).contains(&ratio) {
                        return false;
                    }
                }
                step > 0. && short
            };
            // A noisy angle can also move an isolated header. Require
            // independent support from both cells of every complete row.
            return stacked_pitch(&center)
                || (rest.iter().all(|row| {
                    let (left, right) = row.split_at(1);
                    (projected(left) - projected(right)).abs()
                        < (center(left) - center(right)).abs()
                }) && stacked_pitch(&projected));
        }
        // Opposite columns may separate only after deskew. Retry all
        // pitch checks in the same frame.
        third.is_none()
            && y.max(t) < v.min(d)
            && spans[*a].1 <= spans[*b].0
            && supported_pitch(&projected)
    };
    if physical_only
        && !rows
            .windows(2)
            .all(|pair| (0.8..=1.2).contains(&((center(pair[1]) - center(pair[0])) / pitch)))
        && !supported_pitch(&center)
        && !split_fragments()
    {
        return None;
    }
    let mut result: Vec<Vec<String>> = vec![];
    let mut previous = center(rows[0]) - pitch;
    let mut wrapped = false;
    let mut depth = 0;
    if assigned.is_some_and(|grid| grid.len() != rows.len()) {
        return None;
    }
    for (line, row) in rows.into_iter().enumerate() {
        let gap = (center(row) - previous) / pitch;
        previous = center(row);
        let join = !physical_only && gap < 0.65;
        if !physical_only
            && (!(0.3..=1.5).contains(&gap)
                || (0.65..0.8).contains(&gap)
                || (join && row.len() >= width))
        {
            return None;
        }
        let mut values = vec![String::new(); width];
        for &i in row {
            let [x, _, u, _] = rect(i);
            let mut candidates = bands
                .iter()
                .enumerate()
                .filter(|(_, (l, r))| x < *r && u > *l);
            let (c, _) = candidates.next()?;
            let text = texts[i].trim();
            if candidates.next().is_some()
                || !values[c].is_empty()
                || matches!(text, "" | "←" | "↑")
            {
                return None;
            }
            values[c] = text.to_owned();
        }
        // Compare physical anchors before attaching any continuations.
        if line < 2 && assigned.is_some_and(|grid| grid[line] != values) {
            return None;
        }
        if join {
            let last = result.last_mut()?;
            depth += 1;
            for (cell, extra) in last.iter_mut().zip(values) {
                if extra.is_empty() {
                    continue;
                }
                if cell.is_empty() || !extra.chars().any(char::is_alphabetic) {
                    return None;
                }
                // Pad skipped lines only when this column resumes. Trailing
                // blanks are implicit, so a number remains a plain number.
                for _ in cell.matches('\n').count()..depth {
                    cell.push('\n');
                }
                cell.push_str(&extra);
            }
            wrapped = true;
        } else {
            depth = 0;
            result.push(values);
        }
    }
    // A shifted row is plausible only if each column still has exactly the
    // same sequence. Reject changed headings, spans and moved columns.
    if let Some(grid) = assigned
        && (0..width).any(|c| {
            let model = grid.iter().map(|r| r[c].as_str()).filter(|v| !v.is_empty());
            let proposed = result
                .iter()
                .flat_map(|r| r[c].lines())
                .filter(|v| !v.is_empty());
            !model.eq(proposed)
        })
    {
        return None;
    }
    ((physical_only || wrapped) && result.len() >= 3).then_some(result)
}

#[test]
fn distinguishes_wrapping_in_either_column_from_missing_values() {
    for column in [0, 1] {
        let mut boxes = vec![];
        for (col, y) in [(0, 0), (1, 0), (0, 100), (1, 100), (column, 150), (0, 250)] {
            let (x, y) = ((col * 100) as f64, y as f64);
            boxes.push([[x, y], [x + 40., y], [x + 40., y + 30.], [x, y + 30.]]);
        }
        let mut texts = ["A", "B", "North", "West", "Port", "East"].map(String::from);
        let check = |b: &[Quad], t: &[String]| {
            recover(2, b, t, &[0, 1, 2, 3, 4, 5], &[0, 0, 1, 1, 2, 3], None)
        };
        let rows = check(&boxes, &texts).unwrap();
        assert_eq!(
            rows[1][column],
            if column == 0 {
                "North\nPort"
            } else {
                "West\nPort"
            }
        );
        assert_eq!(rows[2], ["East", ""]);
        let mut model = vec![
            vec!["A".into(), "B".into()],
            vec!["North".into(), "West".into()],
            vec![String::new(); 2],
            vec!["East".into(), String::new()],
        ];
        model[2][column] = "Port".into();
        let assigned = |m: &[Vec<String>]| {
            recover(
                2,
                &boxes,
                &texts,
                &[0, 1, 2, 3, 4, 5],
                &[0, 0, 1, 1, 2, 3],
                Some(m),
            )
        };
        assert_eq!(assigned(&model), Some(rows));
        model[1].swap(0, 1);
        assert!(assigned(&model).is_none());
        texts[4] = "123".into();
        assert!(check(&boxes, &texts).is_none());
        texts[4] = "Port".into();
        boxes[4][1][0] = 130.;
        boxes[4][0][0] = 10.;
        assert!(check(&boxes, &texts).is_none());
    }
}

#[test]
fn respects_model_spans_and_ambiguous_spacing() {
    let order = [0, 1, 2, 3, 4, 5, 6, 7];
    let lines = [0, 0, 1, 1, 2, 2, 3, 4];
    let texts = ["A", "B", "Bus", "33", "Metro", "55", "Nord", "Sud"].map(String::from);
    let mut grid = [
        ["A", "B"],
        ["Bus", "33"],
        ["Metro", "55"],
        ["Nord", ""],
        ["Sud", ""],
    ]
    .map(|r| r.map(String::from).to_vec());
    let check = |y, rows: &[Vec<String>]| {
        let boxes = [
            (0, -100),
            (1, -100),
            (0, 0),
            (1, 0),
            (0, 100),
            (1, 100),
            (0, y),
            (0, 250),
        ]
        .map(|(x, y)| {
            let (x, y) = ((x * 100) as f64, y as f64);
            [[x, y], [x + 40., y], [x + 40., y + 30.], [x, y + 30.]]
        });
        recover(2, &boxes, &texts, &order, &lines, Some(rows))
    };
    assert_eq!(check(150, &grid).unwrap()[2], ["Metro\nNord", "55"]);
    assert!(check(172, &grid).is_none());
    grid[3][1] = "↑".into();
    assert!(check(150, &grid).is_none());
}

#[test]
fn three_lines_keep_empty_intermediate_slots_and_a_second_group() {
    let points = [
        (0, 0),
        (1, 0),
        (2, 0),
        (0, 100),
        (1, 100),
        (2, 100),
        (0, 200),
        (1, 200),
        (2, 200),
        (1, 250),
        (0, 300),
        (1, 300),
        (0, 400),
        (2, 400),
        (0, 450),
    ];
    let boxes = points.map(|(x, y)| {
        let (x, y) = ((x * 100) as f64, y as f64);
        [[x, y], [x + 40., y], [x + 40., y + 30.], [x, y + 30.]]
    });
    let text = [
        "A", "B", "C", "East", "Port", "54", "South", "City", "86", "of", "Point", "Light", "West",
        "39", "North",
    ]
    .map(String::from);
    let order: Vec<_> = (0..points.len()).collect();
    let rows = recover(
        3,
        &boxes,
        &text,
        &order,
        &[0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 4, 4, 5, 5, 6],
        None,
    )
    .unwrap();
    assert_eq!(rows[2], ["South\n\nPoint", "City\nof\nLight", "86"]);
    assert_eq!(rows[3], ["West\nNorth", "", "39"]);
}

// Without model column boundaries require repeated independent anchors.
// Each column must share a vertical axis across all complete lines, with
// a gutter at least one text height wide between the two bands.
pub(super) fn paired(
    count: usize,
    boxes: &[Quad],
    texts: &[String],
    order: &[usize],
    lines: &[usize],
) -> Option<Vec<Vec<String>>> {
    let rows: Vec<_> = order.chunk_by(|&a, &b| lines[a] == lines[b]).collect();
    if !(count..=count + 1).contains(&rows.len())
        || rows.last()?.len() != 2
        || rows.iter().any(|r| r.len() > 2)
    {
        return None;
    }
    let mut axes = [(f64::NEG_INFINITY, f64::INFINITY); 2];
    let (mut left, mut right, mut height) = (f64::NEG_INFINITY, f64::INFINITY, 0_f64);
    let mut anchors = 0;
    for row in rows.iter().filter(|r| r.len() == 2) {
        anchors += 1;
        for (c, &i) in row.iter().enumerate() {
            let [x, y, u, v] = bounds(boxes[i].iter().copied());
            axes[c].0 = axes[c].0.max(x);
            axes[c].1 = axes[c].1.min(u);
            height = height.max(v - y);
            if c == 0 {
                left = left.max(u);
            } else {
                right = right.min(x);
            }
        }
    }
    if anchors < 3 || right - left < height || axes.iter().any(|(x, u)| x >= u) {
        return None;
    }
    let proposal = recover(2, boxes, texts, order, lines, None)?;
    (rows.len() == count || numeric_pairs(&proposal)).then_some(proposal)
}

// For conflicting structures require a repeated value column. A missing
// value may be exposed by splitting a label, never by moving a number.
pub(super) fn numeric_pairs(rows: &[Vec<String>]) -> bool {
    rows.len() >= 4 && (0..2).any(|c| rows[1..].iter().all(|r| numeric_pair(&r[c], &r[1 - c])))
}

// Evidence for the three-fragment exception only. Compare spelling
// across the entire column without parsing or rewriting the amounts.
fn euro_column<'a>(header: &str, pairs: impl Iterator<Item = (&'a str, &'a str)>) -> bool {
    if !header.eq_ignore_ascii_case("euro") && !header.eq_ignore_ascii_case("eur") && header != "€"
    {
        return false;
    }
    let mut format = None;
    for (value, label) in pairs {
        let prefix = value.starts_with('€');
        let suffix = value.ends_with('€');
        let amount = value
            .strip_prefix('€')
            .or_else(|| value.strip_suffix('€'))
            .unwrap_or(value);
        let Some((whole, cents)) = amount.rsplit_once([',', '.']) else {
            return false;
        };
        let decimal = amount.as_bytes()[whole.len()];
        let grouping = if decimal == b',' { '.' } else { ',' };
        let mut groups = whole.split(grouping).peekable();
        let first = groups.next().unwrap();
        let style = (decimal, prefix, suffix);
        if cents.len() != 2
            || !cents.bytes().all(|c| c.is_ascii_digit())
            || !numeric_pair(first, label)
            || (groups.peek().is_some() && first.len() > 3)
            || !groups.all(|g| g.len() == 3 && g.bytes().all(|c| c.is_ascii_digit()))
            || format.replace(style).is_some_and(|old| old != style)
        {
            return false;
        }
    }
    format.is_some()
}

fn numeric_pair(value: &str, label: &str) -> bool {
    !value.is_empty()
        && value.bytes().all(|b| b.is_ascii_digit())
        && label.chars().any(char::is_alphabetic)
}

// Repeated sentence fragments can form the same bands as table cells.
// Abstain on long runs of phrases without numeric evidence.
pub(super) fn possible_prose(texts: &[String]) -> bool {
    texts.len() >= 8
        && !texts.iter().any(|s| s.chars().any(char::is_numeric))
        && texts
            .iter()
            .filter(|s| s.split_whitespace().nth(1).is_some())
            .count()
            * 4
            >= texts.len() * 3
}

#[test]
fn conflicting_count_requires_three_numeric_anchors_and_only_one_missing_row() {
    let boxes = [
        (0, 0),
        (150, 0),
        (0, 100),
        (150, 100),
        (0, 150),
        (0, 250),
        (150, 250),
        (0, 350),
        (150, 350),
    ]
    .map(|(x, y)| {
        let (x, y) = (x as f64, y as f64);
        [[x, y], [x + 40., y], [x + 40., y + 30.], [x, y + 30.]]
    });
    let mut text = [
        "Name", "Km", "Port", "29", "Bay", "East", "84", "North", "71",
    ]
    .map(String::from);
    let check = |n, t: &[String]| {
        paired(
            n,
            &boxes,
            t,
            &[0, 1, 2, 3, 4, 5, 6, 7, 8],
            &[0, 0, 1, 1, 2, 3, 3, 4, 4],
        )
    };
    assert_eq!(check(4, &text).unwrap()[3], ["North", "71"]);
    assert!(check(3, &text).is_none());
    text[6] = "Bay".into();
    assert!(check(4, &text).is_none());
}

#[test]
fn repeated_phrases_can_be_parallel_prose() {
    let mut phrases = vec!["a little".to_owned(); 9];
    assert!(possible_prose(&phrases));
    phrases[1] = "54".into();
    assert!(!possible_prose(&phrases));
}

#[test]
fn paired_requires_agreement_on_lines_and_separate_stable_columns() {
    let texts = ["Name", "Count", "North", "52", "West", "South", "94"].map(String::from);
    let check = |count, offset, gap| {
        let boxes = [
            (0, 0),
            (gap, 0),
            (0, 100),
            (gap, 100),
            (0, 150),
            (offset, 250),
            (gap, 250),
        ]
        .map(|(x, y)| {
            let (x, y) = (x as f64, y as f64);
            [[x, y], [x + 40., y], [x + 40., y + 30.], [x, y + 30.]]
        });
        paired(
            count,
            &boxes,
            &texts,
            &[0, 1, 2, 3, 4, 5, 6],
            &[0, 0, 1, 1, 2, 3, 3],
        )
    };
    assert_eq!(check(4, 0, 150).unwrap()[1], ["North\nWest", "52"]);
    assert!(check(5, 0, 150).is_none());
    assert!(check(4, 45, 150).is_none());
    assert!(check(4, 0, 50).is_none());
}

#[test]
fn isolated_lines_need_regular_spacing_and_a_single_column() {
    let order = [0, 1, 2, 3, 4, 5, 6, 7];
    let lines = [0, 0, 1, 1, 2, 3, 4, 4];
    let texts = ["A", "B", "C", "D", "E", "F", "G", "H"].map(String::from);
    let read = |x, y| {
        let boxes = [
            (0, 0),
            (100, 0),
            (0, 100),
            (100, 100),
            (x, y),
            (100, 300),
            (0, 400),
            (100, 400),
        ]
        .map(|(x, y)| {
            let (x, y) = (x as f64, y as f64);
            [[x, y], [x + 40., y], [x + 40., y + 30.], [x, y + 30.]]
        });
        incomplete(&boxes, &texts, &order, &lines)
    };
    let grid = read(0, 200).unwrap();
    assert_eq!(grid[2], ["E", ""]);
    assert_eq!(grid[3], ["", "F"]);
    assert!(read(0, 150).is_none());
    assert!(read(0, 170).is_none());
    assert!(read(50, 200).is_none());
}

#[test]
fn regular_blanks_can_precede_the_complete_anchors() {
    let boxes = [
        (100, 0),
        (0, 100),
        (0, 200),
        (100, 200),
        (0, 300),
        (100, 300),
        (0, 400),
        (100, 400),
    ]
    .map(|(x, y)| {
        let (x, y) = (x as f64, y as f64);
        [[x, y], [x + 40., y], [x + 40., y + 30.], [x, y + 30.]]
    });
    let text = ["11", "Bay", "A", "12", "B", "13", "C", "14"].map(String::from);
    let order = [0, 1, 2, 3, 4, 5, 6, 7];
    let lines = [0, 1, 2, 2, 3, 3, 4, 4];
    let grid = incomplete(&boxes, &text, &order, &lines).unwrap();
    assert_eq!(grid[0], ["", "11"]);
    assert_eq!(grid[1], ["Bay", ""]);
    assert!(incomplete(&boxes, &text, &order[..6], &lines).is_none());
    assert!(recover(2, &boxes, &text, &order, &lines, None).is_none());
}

#[test]
fn short_partial_lines_need_a_leading_blank_and_independent_pitch() {
    let texts = ["Count", "Bay", "52", "A", "11", "B", "12", "C", "13"].map(String::from);
    let read = |gap, last| {
        let boxes = [
            (1, 0),
            (0, 100),
            (1, 100 + gap),
            (0, 200 + gap),
            (1, 200 + gap),
            (0, 300 + gap),
            (1, 300 + gap),
            (0, last + gap),
            (1, last + gap),
        ]
        .map(|(x, y)| {
            let (x, y) = ((x * 100) as f64, y as f64);
            [[x, y], [x + 40., y], [x + 40., y + 30.], [x, y + 30.]]
        });
        incomplete(
            &boxes,
            &texts,
            &[0, 1, 2, 3, 4, 5, 6, 7, 8],
            &[0, 1, 2, 3, 3, 4, 4, 5, 5],
        )
    };
    for gap in [30, 45, 70] {
        let grid = read(gap, 400).unwrap();
        assert_eq!(grid[1], ["Bay", ""]);
        assert_eq!(grid[2], ["", "52"]);
    }
    assert!(read(29, 400).is_none());
    assert!(read(45, 470).is_none());
}

// Both readings agree, but padding can make two offset words in different
// columns touch. Keep their shared row and offer one reversible split.
// Only consider a leading blank followed by complete physical pairs.
pub(super) fn staggered(
    mut grid: Vec<Vec<String>>,
    boxes: &[Quad],
    order: &[usize],
    lines: &[usize],
) -> Option<Vec<Vec<String>>> {
    use super::db::same_level;
    if grid.len() < 5 || !grid[0].iter().any(String::is_empty) {
        return None;
    }
    // Measure against the page axes used for the pitch above. A global
    // tilt would offset multiple pairs, in which case we abstain.
    let span = |i: usize| {
        let [_, top, _, bottom] = bounds(boxes[i].iter().copied());
        (top, bottom)
    };
    let mut split = None;
    for (i, row) in order
        .chunk_by(|&a, &b| lines[a] == lines[b])
        .enumerate()
        .skip(1)
    {
        let &[a, b] = row else { return None };
        if !same_level(span(a), span(b)) && split.replace((i, span(a).0 > span(b).0)).is_some() {
            return None;
        }
    }
    let (i, right_first) = split?;
    let later = usize::from(!right_first);
    let mut extra = vec![String::new(); 2];
    extra[later] = std::mem::take(&mut grid[i][later]);
    grid.insert(i + 1, extra);
    Some(grid)
}

#[test]
fn staggered_pair_preserves_vertical_order_and_other_values() {
    let check = |offset, second| {
        let boxes = [
            (1, 0),
            (0, 100),
            (1, 100 + offset),
            (0, 200),
            (1, 200 + second),
            (0, 300),
            (1, 300),
            (0, 400),
            (1, 400),
        ]
        .map(|(x, y)| {
            let (x, y) = ((x * 100) as f64, y as f64);
            [[x, y], [x + 40., y], [x + 40., y + 40.], [x, y + 40.]]
        });
        let lines = [0, 1, 1, 2, 2, 3, 3, 4, 4];
        let order = [0, 1, 2, 3, 4, 5, 6, 7, 8];
        let texts = ["Count", "Bay", "52", "A", "11", "B", "12", "C", "13"].map(String::from);
        let grid = incomplete(&boxes, &texts, &order, &lines)?;
        staggered(grid, &boxes, &order, &lines)
    };
    assert!(check(20, 0).is_none());
    assert!(check(21, 21).is_none());
    let grid = check(21, 0).unwrap();
    assert_eq!(grid[1], ["Bay", ""]);
    assert_eq!(grid[2], ["", "52"]);
    assert_eq!(grid[3], ["A", "11"]);
    assert_eq!(check(-21, 0).unwrap()[1], ["", "52"]);
}

#[test]
fn retry_pitch_only_for_complementary_db_split() {
    let texts = ["Line", "73", "Tram", "A", "11", "B", "12", "C", "13"].map(String::from);
    let read = |slope: f64, column: f64, last: f64| {
        let boxes = [
            (0., 0.),
            (column, 100.),
            (0., 127.),
            (400., 227.),
            (0., 227.),
            (400., 327.),
            (0., 327.),
            (400., last),
            (0., last),
        ]
        .map(|(x, y)| {
            [
                [x, y],
                [x + 40., y + slope],
                [x + 40., y + 32. + slope],
                [x, y + 32.],
            ]
        });
        let lines = super::db::rows(&boxes, true);
        incomplete(&boxes, &texts, &[0, 1, 2, 4, 3, 6, 5, 8, 7], &lines)
    };
    let grid = read(1., 400., 427.).unwrap();
    assert_eq!(grid[1], ["", "73"]);
    assert_eq!(grid[2], ["Tram", ""]);
    assert!(read(1., 400., 490.).is_none());
    assert!(read(1., 0., 427.).is_none());
    assert!(read(0., 400., 427.).is_none());
}

#[test]
fn stacked_slot_needs_opposite_header_and_regular_outer_gaps() {
    let texts = ["Count", "Hill", "Top", "A", "11", "B", "12", "C", "13"].map(String::from);
    let read = |head, x, gap, last| {
        let boxes = [
            (head, 0),
            (0, 100),
            (x, 100 + gap),
            (0, 227),
            (100, 227),
            (0, 327),
            (100, 327),
            (0, last),
            (100, last),
        ]
        .map(|(x, y)| {
            let (x, y) = (x as f64, y as f64);
            [[x, y], [x + 40., y], [x + 40., y + 40.], [x, y + 40.]]
        });
        let lines = super::db::rows(&boxes, true);
        incomplete(&boxes, &texts, &[0, 1, 2, 3, 4, 5, 6, 7, 8], &lines)
    };
    let grid = read(100, 0, 27, 427).unwrap();
    assert_eq!(grid[1], ["Hill", ""]);
    assert_eq!(grid[2], ["Top", ""]);
    assert!(read(0, 0, 27, 427).is_none());
    assert!(read(100, 0, 19, 427).is_none());
    assert!(read(100, 0, 27, 490).is_none());
}

#[test]
fn stacked_retry_needs_consistent_slope_and_full_pitch() {
    let texts = ["Count", "Lake", "Green", "A", "11", "B", "12", "C", "13"].map(String::from);
    let read = |slope: f64, shift: f64, last: f64| {
        let boxes = [
            (400., -25.),
            (0., 100.),
            (0., 127.),
            (0., 227.),
            (400., 227. + shift),
            (0., 327.),
            (400., 327. + shift),
            (0., last),
            (400., last + shift),
        ]
        .map(|(x, y)| {
            [
                [x, y],
                [x + 40., y + slope],
                [x + 40., y + 40. + slope],
                [x, y + 40.],
            ]
        });
        let lines = super::db::rows(&boxes, true);
        incomplete(&boxes, &texts, &[0, 1, 2, 3, 4, 5, 6, 7, 8], &lines)
    };
    assert!(read(-2.5, 0., 427.).is_none());
    assert!(read(-2.5, -25., 450.).is_none());
    assert!(read(0., -25., 427.).is_none());
    let grid = read(-2.5, -25., 427.).unwrap();
    assert_eq!(grid[1], ["Lake", ""]);
    assert_eq!(grid[2], ["Green", ""]);
}

#[test]
fn three_stacked_labels_need_one_shared_band_and_regular_outer_gaps() {
    let texts = ["Count", "A", "B", "C", "D", "11", "E", "12", "F", "13"].map(String::from);
    let read_with = |texts: &[String], first, second, x, last| {
        let end = 100 + first + second;
        let boxes = [
            (100, 0),
            (0, 100),
            (20, 100 + first),
            (x, end),
            (0, end + 100),
            (100, end + 100),
            (0, end + 200),
            (100, end + 200),
            (0, end + last),
            (100, end + last),
        ]
        .map(|(x, y)| {
            let (x, y) = (x as f64, y as f64);
            [[x, y], [x + 40., y], [x + 40., y + 40.], [x, y + 40.]]
        });
        let lines = super::db::rows(&boxes, true);
        incomplete(&boxes, texts, &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9], &lines)
    };
    let prose = ["Page 7", "A", "B", "C", "D", "go", "E", "to", "F", "sea"].map(String::from);
    assert!(read_with(&prose, 27, 26, 0, 300).is_none());
    let mut prices =
        ["Euro", "A", "B", "C", "D", "7,48", "E", "3,69", "F", "5,21"].map(String::from);
    let grid = read_with(&prices, 27, 26, 0, 300).unwrap();
    assert_eq!(grid[4..], [["D", "7,48"], ["E", "3,69"], ["F", "5,21"]]);
    assert!(!numeric_pairs(&grid[3..]));
    for bad in [
        "3.69", "369", "3,6", "3,69€", "3,690", "03/06/26", "A3,69", "3.69,00", "3,6O", "1.",
    ] {
        prices[7] = bad.into();
        assert!(read_with(&prices, 27, 26, 0, 300).is_none(), "{bad}");
    }
    let read = |a, b, x, last| read_with(&texts, a, b, x, last);
    for (a, b) in [(27, 26), (27, 30), (100, 27)] {
        let grid = read(a, b, 0, 300).unwrap();
        assert_eq!(&grid[1..4], &[["A", ""], ["B", ""], ["C", ""]]);
        assert_eq!(grid[4], ["D", "11"]);
    }
    assert!(read(27, 27, 40, 300).is_none());
    assert!(read(27, 27, 100, 300).is_none());
    assert!(read(27, 121, 0, 300).is_none());
    assert!(read(27, 27, 0, 321).is_none());
}

#[test]
fn amounts_need_a_currency_heading_and_consistent_notation() {
    for values in [
        ["€1.234,56", "€0,00", "€12,34"],
        ["1,234.56€", "0.00€", "12.34€"],
    ] {
        let pairs = values.into_iter().map(|v| (v, "Label"));
        assert!(euro_column("EUR", pairs.clone()));
        assert!(!euro_column("Section 7", pairs.clone()));
        assert!(!euro_column("Euro", pairs.chain([("0.00€", "123")])));
    }
}
