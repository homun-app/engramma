// SPDX-License-Identifier: Apache-2.0
//! Pinned SLANet_plus ONNX export. Decode token IDs, never interpret HTML.
use super::super::GridSource;
use super::{crop, db::Quad};
use anyhow::{Context, Result, ensure};
use rten_tensor::{AsView, Tensor};

const SIDE: usize = 488;
struct Cell {
    row: usize,
    col: usize,
    bounds: [f64; 4],
}
pub(super) struct Grid {
    rows: Vec<Vec<String>>,
    cells: Vec<Cell>,
}

pub(super) fn infer(bytes: Vec<u8>, gray: &[u8], w: usize, h: usize) -> Result<Option<Grid>> {
    let side = w.max(h);
    let width = (w * SIDE / side).max(1);
    let height = (h * SIDE / side).max(1);
    let scaled = crop::sample(gray, w, h, width, height, None).context("resize")?;
    let mut data = vec![0f32; 3 * SIDE * SIDE];
    for (i, p) in scaled.into_iter().enumerate() {
        for (c, (mean, std)) in [(0.485, 0.229), (0.456, 0.224), (0.406, 0.225)]
            .into_iter()
            .enumerate()
        {
            data[(c * SIDE + i / width) * SIDE + i % width] =
                ((p as f64 / 255. - mean) / std) as f32;
        }
    }
    let model = rten::Model::load(bytes)?;
    let input = Tensor::from_data(&[1, 3, SIDE, SIDE], data);
    let mut out = model
        .run(
            vec![(model.input_ids()[0], input.into())],
            model.output_ids(),
            None,
        )?
        .into_iter();
    let polygons: Tensor<f32> = out.next().context("polygons")?.try_into()?;
    let scores: Tensor<f32> = out.next().context("scores")?.try_into()?;
    let (points, values) = (polygons.to_vec(), scores.to_vec());
    ensure!(
        points.len() % 8 == 0
            && values.len() == points.len() / 8 * 50
            && values.iter().chain(&points).all(|x| x.is_finite())
    );
    let ids: Vec<_> = values
        .chunks_exact(50)
        .map(|row| (0..50).max_by(|&a, &b| row[a].total_cmp(&row[b])).unwrap())
        .collect();
    Ok(decode(&ids, &points, side))
}

pub(super) fn bounds(points: impl Iterator<Item = [f64; 2]>) -> [f64; 4] {
    let mut b = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for [x, y] in points {
        b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)]
    }
    b
}

fn decode(ids: &[usize], points: &[f32], side: usize) -> Option<Grid> {
    let mut slots = std::collections::BTreeMap::new();
    let mut cells = Vec::new();
    let (mut r, mut i, mut width) = (0, 0, 0);
    while ids.get(i) == Some(&5) {
        if r >= 64 {
            return None;
        }
        i += 1;
        let mut c = 0;
        while ids.get(i) != Some(&6) {
            while slots.contains_key(&(r, c)) {
                c += 1
            }
            let pos = i * 8;
            let (mut dx, mut dy) = (1, 1);
            match *ids.get(i)? {
                48 => i += 1,
                7 => {
                    // <td, optional colspan / rowspan (2..20), >, </td>
                    i += 1;
                    while let Some(&v @ 10..=47) = ids.get(i) {
                        if v < 29 {
                            dx = v - 8
                        } else {
                            dy = v - 27
                        }
                        i += 1;
                    }
                    if ids.get(i..i + 2)? != [8, 9] {
                        return None;
                    }
                    i += 2;
                }
                _ => return None,
            }
            if c + dx > 64 || r + dy > 64 || (dx > 1 && dy > 1) {
                return None;
            }
            let rect = bounds(
                points
                    .get(pos..pos + 8)?
                    .chunks_exact(2)
                    .map(|p| [p[0] as f64 * side as f64, p[1] as f64 * side as f64]),
            );
            if rect[0] >= rect[2] || rect[1] >= rect[3] {
                return None;
            }
            cells.push(Cell {
                row: r,
                col: c,
                bounds: rect,
            });
            for y in r..r + dy {
                for x in c..c + dx {
                    let mark = if y > r {
                        "↑"
                    } else if x > c {
                        "←"
                    } else {
                        ""
                    };
                    if slots.insert((y, x), mark).is_some() {
                        return None;
                    }
                }
            }
            c += dx;
            width = width.max(c);
        }
        r += 1;
        i += 1;
    }
    if ids.get(i) != Some(&49) || width < 2 || r < 2 || slots.len() != width * r {
        return None;
    }
    let mut rows = vec![vec![String::new(); width]; r];
    for ((y, x), s) in slots {
        *rows.get_mut(y)?.get_mut(x)? = s.into()
    }
    Some(Grid { rows, cells })
}

impl Grid {
    pub(super) fn review(
        self,
        boxes: &[Quad],
        texts: &[String],
        order: &[usize],
        lines: &[usize],
        ruled: impl FnOnce() -> Option<Vec<Vec<String>>>,
    ) -> Option<(Vec<Vec<String>>, GridSource)> {
        let width = self.rows[0].len();
        let assigned = self.assign(boxes, texts, order, lines);
        // An empty spanning heading can be a model artifact on borderless tables.
        if let Some(rows) = &assigned
            && !(rows[0][0].is_empty() && rows[0][1..].iter().all(|v| v == "←"))
        {
            if rows.iter().flatten().any(String::is_empty)
                && let Some(proposal) =
                    super::sparse::recover(width, boxes, texts, order, lines, Some(rows))
            {
                return Some(match ruled() {
                    Some(grid) => (grid, GridSource::Lines),
                    None => (proposal, GridSource::Sparse),
                });
            }
            return assigned.map(|r| (r, GridSource::Slanet));
        }
        ruled()
            .map(|r| (r, GridSource::Lines))
            .or_else(|| {
                super::aligned::recover(width, boxes, texts, order, lines)
                    .map(|r| (r, GridSource::Aligned))
            })
            .or_else(|| assigned.map(|r| (r, GridSource::Slanet)))
            .or_else(|| {
                super::sparse::recover(width, boxes, texts, order, lines, None)
                    .map(|r| (r, GridSource::Sparse))
            })
    }

    fn assign(
        mut self,
        boxes: &[Quad],
        texts: &[String],
        order: &[usize],
        lines: &[usize],
    ) -> Option<Vec<Vec<String>>> {
        // Flattening distinct Latin lines can silently move a value to another label.
        // Require independent evidence before proposing a grid.
        let mut assigned = std::collections::BTreeMap::new();
        for &i in order {
            let [x, y, u, v] = bounds(boxes[i].iter().copied());
            let score = |cell: &Cell| {
                let [l, t, a, b] = cell.bounds;
                let overlap = (u.min(a) - x.max(l)).max(0.) * (v.min(b) - y.max(t)).max(0.);
                let distance = (x + u - l - a).powi(2) + (y + v - t - b).powi(2);
                (overlap, distance)
            };
            let best = self.cells.iter().max_by(|p, q| {
                let (a, d) = score(p);
                let (b, e) = score(q);
                a.total_cmp(&b).then_with(|| e.total_cmp(&d))
            })?;
            if score(best).0 <= 0. || matches!(texts[i].trim(), "↑" | "←") {
                return None;
            }
            if assigned
                .insert((best.row, best.col), lines[i])
                .is_some_and(|line| line != lines[i])
            {
                return None;
            }
            let value = &mut self.rows[best.row][best.col];
            if !value.is_empty() {
                value.push(' ')
            }
            value.push_str(texts[i].trim());
        }
        Some(self.rows)
    }
}
#[test]
fn spans_and_invalid_sequences() {
    let ids = [5, 7, 29, 8, 9, 7, 10, 8, 9, 6, 5, 48, 48, 6, 49];
    let points = [0., 0., 1., 0., 1., 1., 0., 1.].repeat(ids.len());
    let g = decode(&ids, &points, 100).unwrap();
    assert_eq!(g.rows[0], ["", "", "←"]);
    assert_eq!(g.rows[1], ["↑", "", ""]);
    assert!(decode(&ids[..13], &points, 100).is_none());
    assert!(decode(&ids, &points[..60], 100).is_none());
}

#[test]
fn keep_words_on_one_line_but_never_flatten_two_lines() {
    let grid = || Grid {
        rows: vec![vec![String::new()]],
        cells: vec![Cell {
            row: 0,
            col: 0,
            bounds: [0., 0., 100., 100.],
        }],
    };
    let boxes = [[[1., 1.], [10., 1.], [10., 10.], [1., 10.]]; 2];
    let words = ["North".to_owned(), "Port".to_owned()];
    assert_eq!(
        grid().assign(&boxes, &words, &[0, 1], &[0, 0]).unwrap()[0][0],
        "North Port"
    );
    assert!(grid().assign(&boxes, &words, &[0, 1], &[0, 1]).is_none());
}
