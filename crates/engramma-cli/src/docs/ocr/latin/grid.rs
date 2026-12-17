// SPDX-License-Identifier: Apache-2.0
//! Closed, axis-aligned ruled tables. A missing edge inside the frame
//! connects slots. Reject partial borders and non-rectangular components.
use super::db::Quad;

struct Raster<'a> {
    pixels: &'a [u8],
    w: usize,
    h: usize,
}
impl Raster<'_> {
    fn ink(&self, vertical: bool, k: usize, i: usize) -> bool {
        let (x, y) = if vertical { (k, i) } else { (i, k) };
        self.pixels[y * self.w + x] < 190
    }
    fn lines(&self, v: bool) -> Option<Vec<usize>> {
        let (n, len) = if v {
            (self.w, self.h)
        } else {
            (self.h, self.w)
        };
        let mut out = vec![];
        let mut start = None;
        for k in 0..=n {
            let mut run = 0;
            let found = k < n
                && (0..len).any(|i| {
                    run = if self.ink(v, k, i) { run + 1 } else { 0 };
                    run >= 40.max(len / 5)
                });
            if found {
                start.get_or_insert(k);
            } else if let Some(s) = start.take() {
                let mid = (s + k - 1) / 2;
                if out.last().is_some_and(|&prev| mid - prev < 16) || out.len() >= 65 {
                    return None;
                }
                out.push(mid);
            }
        }
        (out.len() >= 3).then_some(out)
    }
    fn edge(&self, v: bool, k: usize, range: &[usize]) -> Option<bool> {
        let n = range[1] - range[0] - 8;
        let dark = (range[0] + 4..range[1] - 4)
            .filter(|&i| self.ink(v, k, i))
            .count();
        if dark * 10 >= n * 9 {
            Some(true)
        } else if dark * 10 <= n * 2 {
            Some(false)
        } else {
            None
        }
    }
}
struct Grid {
    xs: Vec<usize>,
    ys: Vec<usize>,
    slots: Vec<Vec<String>>,
}
impl Grid {
    fn detect(image: Raster) -> Option<Self> {
        let xs = image.lines(true)?;
        let ys = image.lines(false)?;
        let mut slots = vec![];
        for (r, y) in ys.windows(2).enumerate() {
            let mut row = vec![];
            for (c, x) in xs.windows(2).enumerate() {
                let left = image.edge(true, x[0], y)?;
                let top = image.edge(false, y[0], x)?;
                if (!left && c == 0)
                    || (!top && r == 0)
                    || !image.edge(true, *xs.last()?, y)?
                    || !image.edge(false, *ys.last()?, x)?
                {
                    return None;
                }
                row.push(
                    match (left, top) {
                        (false, true) => "←",
                        (true, false) => "↑",
                        (true, true) => "",
                        _ => return None,
                    }
                    .to_owned(),
                );
            }
            slots.push(row)
        }
        // Only simple horizontal or vertical spans. Reject L-shaped joins.
        for (r, row) in slots.iter().enumerate() {
            for (c, s) in row.iter().enumerate() {
                if (s == "←" && row[c - 1] == "↑") || (s == "↑" && slots[r - 1][c] == "←") {
                    return None;
                }
            }
        }
        Some(Self { xs, ys, slots })
    }
    fn assign(
        mut self,
        boxes: &[Quad],
        texts: &[String],
        order: &[usize],
    ) -> Option<Vec<Vec<String>>> {
        for &i in order {
            let locate = |axis: usize, lines: &[usize]| {
                let center = boxes[i].iter().map(|p| p[axis]).sum::<f64>() / 4.;
                lines
                    .windows(2)
                    .position(|a| center >= a[0] as f64 && center < a[1] as f64)
            };
            let mut r = locate(1, &self.ys)?;
            let mut c = locate(0, &self.xs)?;
            while self.slots[r][c] == "←" {
                c -= 1
            }
            while self.slots[r][c] == "↑" {
                r -= 1
            }
            let slot = &mut self.slots[r][c];
            if !slot.is_empty() {
                slot.push(' ')
            }
            let value = texts[i].trim();
            if matches!(value, "←" | "↑") {
                return None;
            }
            slot.push_str(value);
        }
        Some(self.slots)
    }
}
pub(super) fn recognize(
    img: &[u8],
    w: usize,
    h: usize,
    boxes: &[Quad],
    texts: &[String],
    order: &[usize],
) -> Option<Vec<Vec<String>>> {
    Grid::detect(Raster { pixels: img, w, h })?.assign(boxes, texts, order)
}
#[test]
fn joins_empty_and_clipped() {
    let mut pixels = vec![255; 160 * 160];
    for y in 5..=155 {
        for x in 5..=155 {
            if x == 5
                || x == 155
                || y == 5
                || y == 155
                || x == 55
                || y == 55
                || (x == 105 && y >= 55)
                || (y == 105 && x >= 55)
            {
                pixels[y * 160 + x] = 100
            }
        }
    }
    let boxes = [[[130., 30.]; 4], [[30., 130.]; 4]];
    let values = ["Header".into(), "Value".into()];
    let rows = recognize(&pixels, 160, 160, &boxes, &values, &[0, 1]).unwrap();
    assert_eq!(rows[0], ["", "Header", "←"]);
    assert_eq!(rows[1], ["Value", "", ""]);
    assert_eq!(rows[2], ["↑", "", ""]);
    assert!(recognize(&pixels, 160, 160, &[[[1., 2.]; 4]], &values, &[0]).is_none());
    pixels[5 * 160..6 * 160].fill(255);
    assert!(recognize(&pixels, 160, 160, &boxes, &values, &[0, 1]).is_none());
}

// A clipped frame leaves several parallel rules running into the crop.
// Look only inside the selection. A continuous perpendicular rule at the
// boundary counts as a visible frame, even when only one pixel remains.
pub(super) fn open_border(pixels: &[u8], w: usize, h: usize) -> bool {
    let image = Raster { pixels, w, h };
    [false, true].into_iter().any(|vertical| {
        let (n, len) = if vertical { (w, h) } else { (h, w) };
        let reach = 40.max(len / 5);
        if len < reach {
            return false;
        }
        [false, true].into_iter().any(|end| {
            let at = |i| if end { len - 1 - i } else { i };
            let mut last = None;
            let mut rules = 0;
            let mut continuous = 0;
            for k in 0..n {
                if !image.ink(vertical, k, at(0)) {
                    continuous = 0;
                    continue;
                }
                continuous += 1;
                if continuous >= 40.max(n / 5) {
                    return false;
                }
                if last.is_none_or(|prev| k - prev >= 16)
                    && (1..reach).all(|i| image.ink(vertical, k, at(i)))
                {
                    rules += 1;
                    last = Some(k);
                }
            }
            rules >= 3
        })
    })
}

#[test]
fn three_rules_must_reach_an_open_edge() {
    let mut image = vec![255; 120 * 100];
    for y in [10, 45, 90] {
        image[y * 120 + 10..(y + 1) * 120].fill(0);
    }
    assert!(open_border(&image, 120, 100));
    image[90 * 120 + 119] = 255;
    assert!(!open_border(&image, 120, 100));
    for y in 10..=90 {
        image[y * 120 + 119] = 0;
    }
    assert!(!open_border(&image, 120, 100));
}
