// SPDX-License-Identifier: Apache-2.0
//! Recover a dense rectangle only if every line independently supports
//! the same columns. No guessed empty slots, spans or split words.
use super::db::Quad;

pub(super) fn recover(
    width: usize,
    boxes: &[Quad],
    texts: &[String],
    order: &[usize],
    lines: &[usize],
) -> Option<Vec<Vec<String>>> {
    if width < 2
        || order.len() < 3 * width
        || order.len() > 64 * width
        || !order.len().is_multiple_of(width)
    {
        return None;
    }
    let mut columns = vec![(f64::INFINITY, f64::NEG_INFINITY); width];
    let mut bottom = f64::NEG_INFINITY;
    let mut result = Vec::new();
    let mut previous = None;
    for row in order.chunks_exact(width) {
        if previous.replace(lines[row[0]]) == Some(lines[row[0]]) {
            return None;
        }
        let mut top = f64::NEG_INFINITY;
        let mut base = f64::INFINITY;
        let mut end = bottom;
        let mut values = Vec::new();
        for (c, &i) in row.iter().enumerate() {
            let [x, y, u, v] = super::slanet::bounds(boxes[i].iter().copied());
            let text = texts[i].trim();
            if lines[i] != lines[row[0]] || y <= bottom || matches!(text, "" | "←" | "↑") {
                return None;
            }
            top = top.max(y);
            base = base.min(v);
            end = end.max(v);
            let col = &mut columns[c];
            col.0 = col.0.min(x);
            col.1 = col.1.max(u);
            values.push(text.to_owned());
        }
        if top >= base {
            return None;
        }
        bottom = end;
        result.push(values);
    }
    columns
        .windows(2)
        .all(|pair| pair[0].1 < pair[1].0)
        .then_some(result)
}

#[test]
fn rejects_partial_lines_and_overlapping_columns() {
    let mut boxes = (0..6)
        .map(|i| {
            let (x, y) = ((i % 2 * 60) as f64, (i / 2 * 40) as f64);
            [[x, y], [x + 30., y], [x + 30., y + 20.], [x, y + 20.]]
        })
        .collect::<Vec<_>>();
    let texts = (0..6).map(|i| i.to_string()).collect::<Vec<_>>();
    let order = [0, 1, 2, 3, 4, 5];
    let check = |b: &[Quad], l: &[usize]| recover(2, b, &texts, &order, l);
    let lines = [0, 0, 1, 1, 2, 2];
    assert_eq!(check(&boxes, &lines).unwrap()[1], ["2", "3"]);
    assert!(check(&boxes, &[0, 0, 1, 2, 3, 3]).is_none());
    assert!(check(&boxes, &[0; 6]).is_none());
    boxes[2][1][0] = 62.;
    assert!(check(&boxes, &lines).is_none());
}
