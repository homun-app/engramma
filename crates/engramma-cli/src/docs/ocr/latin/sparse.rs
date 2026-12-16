// SPDX-License-Identifier: Apache-2.0
//! A review-only proposal. Infer column bands and ordinary line pitch
//! from two complete rows. Never synthesize spans or fill missing values.
use super::{db::Quad, slanet::bounds};

pub(super) fn recover(
    width: usize,
    boxes: &[Quad],
    texts: &[String],
    order: &[usize],
    lines: &[usize],
    assigned: Option<&[Vec<String>]>,
) -> Option<Vec<Vec<String>>> {
    let rows: Vec<_> = order.chunk_by(|&a, &b| lines[a] == lines[b]).collect();
    if !(4..=64).contains(&rows.len()) || width < 2 || rows[..2].iter().any(|r| r.len() != width) {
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
    if assigned.is_some_and(|grid| grid.len() != rows.len()) {
        return None;
    }
    for row in rows {
        let gap = (center(row) - previous) / pitch;
        previous = center(row);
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
        // A single continuation per group keeps both interpretations reversible.
        if join {
            let last = result.last_mut()?;
            if last.iter().any(|s| s.contains('\n')) {
                return None;
            }
            for (cell, extra) in last.iter_mut().zip(values) {
                if extra.is_empty() {
                    continue;
                }
                if cell.is_empty() || !extra.chars().any(char::is_alphabetic) {
                    return None;
                }
                cell.push('\n');
                cell.push_str(&extra);
            }
            wrapped = true;
        } else {
            result.push(values);
        }
    }
    // A shifted row is plausible only if each column still has exactly the
    // same sequence. Reject changed headings, spans and moved columns.
    if let Some(grid) = assigned
        && (grid[..2] != result[..2]
            || (0..width).any(|c| {
                let model = grid.iter().map(|r| r[c].as_str()).filter(|v| !v.is_empty());
                let proposed = result.iter().flat_map(|r| r[c].lines());
                !model.eq(proposed)
            }))
    {
        return None;
    }
    (wrapped && result.len() >= 3).then_some(result)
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
