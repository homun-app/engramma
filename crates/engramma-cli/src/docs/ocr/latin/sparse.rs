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
    regular_only: bool,
) -> Option<Vec<Vec<String>>> {
    let rows: Vec<_> = order.chunk_by(|&a, &b| lines[a] == lines[b]).collect();
    if !(4..=64).contains(&rows.len()) || width < 2 {
        return None;
    }
    if regular_only {
        let pairs = rows.iter().filter(|row| row.len() == 2).count();
        if pairs < 3 || pairs == rows.len() {
            return None;
        }
    } else if rows[..2].iter().any(|r| r.len() != width) {
        // Only the regular layout checks every gap against the first.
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
        if regular_only && !(0.8..=1.2).contains(&gap) {
            return None;
        }
        let join = gap < 0.65;
        if !(0.3..=1.5).contains(&gap) || (0.65..0.8).contains(&gap) || (join && row.len() >= width)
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
    ((regular_only || wrapped) && result.len() >= 3).then_some(result)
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
    rows.len() >= 4
        && (0..2).any(|c| {
            rows[1..].iter().all(|r| {
                !r[c].is_empty()
                    && r[c].bytes().all(|b| b.is_ascii_digit())
                    && r[1 - c].chars().any(char::is_alphabetic)
            })
        })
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
