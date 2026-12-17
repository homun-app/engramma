// SPDX-License-Identifier: Apache-2.0
//! Alternative reading order for a single clear gutter. Never pair rows here.
use super::{db::Quad, slanet::bounds};

pub(super) fn read(boxes: &[Quad], texts: &[String]) -> Option<String> {
    if boxes.len() < 8 {
        return None;
    }
    let mut blocks: Vec<_> = boxes
        .iter()
        .zip(texts)
        .map(|(q, t)| (bounds(q.iter().copied()), t.trim()))
        .collect();
    let mut heights: Vec<_> = blocks.iter().map(|([_, y, _, v], _)| v - y).collect();
    let gap = *heights
        .select_nth_unstable_by(blocks.len() / 2, f64::total_cmp)
        .1;
    blocks.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
    let mut right = blocks[0].0[2];
    let mut split = None;
    for (i, ([x, _, u, _], _)) in blocks.iter().enumerate().skip(1) {
        if *x - right >= gap && split.replace(i).is_some() {
            return None;
        }
        right = right.max(*u);
    }
    let (left, right) = blocks.split_at_mut(split?);
    let mut columns = Vec::new();
    for column in [left, right] {
        if column.len() < 3 {
            return None;
        }
        column.sort_by(|a, b| a.0[1].total_cmp(&b.0[1]));
        // Multiple fragments on one line need a separate grouping decision.
        if column.windows(2).any(|p| p[1].0[1] - p[0].0[1] < gap / 2.) {
            return None;
        }
        columns.push(
            column
                .iter()
                .map(|(_, t)| *t)
                .collect::<Vec<_>>()
                .join("\n"),
        );
    }
    Some(columns.join("\n\n"))
}

#[test]
fn staggered_columns_preserve_each_fragment_once() {
    let mut boxes = Vec::new();
    for i in 0..4 {
        for x in [80., 0.] {
            let y = i as f64 * 24. + x / 8.;
            boxes.push([[x, y], [x + 40., y], [x + 40., y + 12.], [x, y + 12.]]);
        }
    }
    let texts: Vec<_> = (0..8).map(|i| i.to_string()).collect();
    assert_eq!(
        read(&boxes, &texts).as_deref(),
        Some("1\n3\n5\n7\n\n0\n2\n4\n6")
    );
    boxes[1][1][0] = 90.;
    assert!(read(&boxes, &texts).is_none());
}
