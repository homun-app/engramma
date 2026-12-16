// SPDX-License-Identifier: Apache-2.0
type Point = [f64; 2];
pub(super) type Quad = [Point; 4];

fn cross(a: Point, b: Point, c: Point) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

// Outer boundary of each 8-connected component. Holes do not produce boxes.
fn boundaries(pred: &[f32], w: usize, h: usize) -> Vec<Vec<Point>> {
    let stride = w + 2;
    let mut mask = vec![0u8; stride * (h + 2)];
    for (i, &v) in pred.iter().enumerate() {
        if v > 0.3 {
            let k = (i / w + 1) * stride + i % w + 1;
            for j in [k, k + 1, k + stride, k + stride + 1] {
                mask[j] = 1;
            }
        }
    }
    mask[(h + 1) * stride..].fill(0);
    for row in mask.chunks_exact_mut(stride) {
        row[w + 1] = 0;
    }
    let mut result = Vec::new();
    for start in (0..mask.len()).rev() {
        if mask[start] != 1 {
            continue;
        }
        let mut stack = vec![start];
        mask[start] = 2;
        let mut points = Vec::new();
        while let Some(k) = stack.pop() {
            let mut edge = false;
            for row in [k - stride, k, k + stride] {
                for j in [row - 1, row, row + 1] {
                    match mask[j] {
                        0 => edge = true,
                        1 => {
                            mask[j] = 2;
                            stack.push(j);
                        }
                        _ => (),
                    }
                }
            }
            if edge {
                points.push([(k % stride - 1) as f64, (k / stride - 1) as f64]);
            }
        }
        result.push(points);
        if result.len() == 1000 {
            break;
        }
    }
    result
}
fn hull(mut points: Vec<Point>) -> Vec<Point> {
    points.sort_unstable_by(|a, b| a.partial_cmp(b).unwrap());
    let mut result = Vec::new();
    for _ in 0..2 {
        let start = result.len();
        for &p in &points {
            while result.len() >= start + 2
                && cross(result[result.len() - 2], result[result.len() - 1], p) <= 0.
            {
                result.pop();
            }
            result.push(p);
        }
        result.pop();
        points.reverse();
    }
    result
}
#[derive(Clone, Copy)]
struct Rect {
    u: Point,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}
impl Rect {
    fn fit(points: &[Point], [a, b]: Point) -> Self {
        let (mut x, mut y, mut r, mut d) = (
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        );
        for &[i, j] in points {
            let (s, t) = (a * i + b * j, a * j - b * i);
            x = x.min(s);
            y = y.min(t);
            r = r.max(s);
            d = d.max(t);
        }
        Self {
            u: [a, b],
            x,
            y,
            w: r - x,
            h: d - y,
        }
    }
    fn expand(self) -> Self {
        let m = 1.6 * self.w * self.h / (2. * (self.w + self.h));
        Self {
            x: self.x - m,
            y: self.y - m,
            w: self.w + 2. * m,
            h: self.h + 2. * m,
            ..self
        }
    }
    fn corners(self) -> Quad {
        let Self {
            u: [a, b],
            x,
            y,
            w,
            h,
        } = self;
        [[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
            .map(|[s, t]| [a * s - b * t, b * s + a * t])
    }
}
fn oriented(points: Vec<Point>) -> Option<Rect> {
    if points.len() < 3 {
        return None;
    }
    let poly = hull(points);
    // Exact minimum among hull edge directions, quadratic in hull vertices.
    poly.iter()
        .zip(poly.iter().cycle().skip(1))
        .map(|(p, q)| {
            let (x, y) = (q[0] - p[0], q[1] - p[1]);
            let len = x.hypot(y);
            Rect::fit(&poly, [x / len, y / len])
        })
        .min_by(|a, b| (a.w * a.h).total_cmp(&(b.w * b.h)))
}
fn score(rect: Rect, pred: &[f32], w: usize, h: usize) -> f64 {
    let q = rect.corners();
    let range = |axis: usize, limit: usize| {
        let vals = q.map(|p| p[axis]);
        (vals.into_iter().fold(f64::INFINITY, f64::min).floor() as usize)
            ..=(vals.into_iter().fold(0., f64::max).ceil() as usize).min(limit - 1)
    };
    let [a, b] = rect.u;
    let (mut sum, mut n) = (0., 0usize);
    let xs = range(0, w);
    for y in range(1, h) {
        for x in xs.clone() {
            let (i, j) = (x as f64, y as f64);
            let (s, t) = (a * i + b * j - rect.x, a * j - b * i - rect.y);
            if s >= -1e-8 && t >= -1e-8 && s <= rect.w + 1e-8 && t <= rect.h + 1e-8 {
                sum += pred[y * w + x] as f64;
                n += 1;
            }
        }
    }
    sum / n.max(1) as f64
}
fn project(rect: Rect, src: [usize; 2], dst: [usize; 2], trunc: bool) -> Option<Quad> {
    let mut q = rect.corners();
    for p in &mut q {
        for k in 0..2 {
            let v = p[k] * dst[k] as f64 / src[k] as f64;
            p[k] = (if trunc {
                v.trunc()
            } else {
                v.round_ties_even()
            })
            .clamp(0., (dst[k] - 1) as f64);
        }
    }
    q.sort_by(|a, b| a[0].total_cmp(&b[0]));
    if q[0][1] > q[1][1] {
        q.swap(0, 1);
    }
    if q[2][1] > q[3][1] {
        q.swap(2, 3);
    }
    q = [q[0], q[2], q[3], q[1]];
    let dist = |i: usize| (q[i][0] - q[0][0]).hypot(q[i][1] - q[0][1]);
    (dist(1) >= 4.
        && dist(3) >= 4.
        && (0..4).all(|i| cross(q[i], q[(i + 1) % 4], q[(i + 2) % 4]) > 0.))
    .then_some(q)
}

fn order(boxes: &mut [Quad]) {
    boxes.sort_by_key(|q| q[0][1] as i32);
    let mut start = 0;
    for end in 1..=boxes.len() {
        if end == boxes.len() || boxes[end][0][1] - boxes[end - 1][0][1] >= 10. {
            boxes[start..end].sort_by_key(|q| q[0][0] as i32);
            start = end;
        }
    }
}
pub(super) fn detect(pred: &[f32], w: usize, h: usize, dw: usize, dh: usize) -> Vec<Quad> {
    let mut boxes = Vec::new();
    for edge in boundaries(pred, w, h) {
        let Some(r) = oriented(edge) else {
            continue;
        };
        if r.w.min(r.h) < 3. || score(r, pred, w, h) < 0.5 {
            continue;
        }
        let r = r.expand();
        if r.w.min(r.h) >= 5.
            && let Some(q) = project(r, [w, h], [dw, dh], false)
        {
            boxes.push(q);
        }
    }
    order(&mut boxes);
    boxes
}

pub(super) fn same_level((a, b): (f64, f64), (c, d): (f64, f64)) -> bool {
    b.min(d) - a.max(c) >= (b - a).min(d - c) * 0.5
}

/// Group recognized boxes independently of detection. Only the grouping frame
/// is rotated. Source coordinates remain unchanged for crops and citations.
pub(super) fn rows(boxes: &[Quad], table: bool) -> Vec<usize> {
    group_rows(boxes, table, &projected_spans(boxes))
}

pub(super) fn projected_spans(boxes: &[Quad]) -> Vec<(f64, f64)> {
    let mut angles: Vec<_> = boxes
        .iter()
        .map(|q| (q[1][1] - q[0][1]).atan2(q[1][0] - q[0][0]))
        .collect();
    angles.sort_by(f64::total_cmp);
    let angle = if !angles.is_empty() {
        angles[angles.len() / 2]
    } else {
        0.
    };
    let (b, a) = angle.sin_cos();
    boxes
        .iter()
        .map(|q| {
            let ys = q.map(|[x, y]| a * y - b * x);
            (
                ys.into_iter().fold(f64::INFINITY, f64::min),
                ys.into_iter().fold(f64::NEG_INFINITY, f64::max),
            )
        })
        .collect()
}

fn group_rows(boxes: &[Quad], table: bool, spans: &[(f64, f64)]) -> Vec<usize> {
    let mut indices: Vec<_> = (0..boxes.len()).collect();
    indices.sort_by(|&i, &j| spans[i].0.total_cmp(&spans[j].0));
    let mut result = vec![0; boxes.len()];
    let mut current: Vec<usize> = Vec::new();
    let mut group = 0;
    for i in indices {
        let (lo, hi) = spans[i];
        // Padding can make wrapped words touch. Require horizontal overlap
        // too, so sloping headers in different columns remain on one line.
        let stacked = |&j: &usize| {
            if same_level(spans[i], spans[j]) {
                return false;
            }
            let left = |k: usize| boxes[k][0][0].min(boxes[k][3][0]);
            let right = |k: usize| boxes[k][1][0].max(boxes[k][2][0]);
            left(i).max(left(j)) < right(i).min(right(j))
        };
        if let Some(&first) = current.first()
            && (lo >= spans[first].1
                || hi <= spans[first].0
                || (table && current.iter().any(stacked)))
        {
            group += 1;
            current.clear();
        }
        current.push(i);
        result[i] = group;
    }
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn diagonal_and_edge() {
        let mut p = [0.; 25];
        p[0] = 0.3;
        p[6] = 1.;
        p[18] = 1.;
        p[24] = 1.;
        let groups = boundaries(&p, 5, 5);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].len(), 8);
        assert!(!groups[0].contains(&[0., 0.]));
    }
    #[test]
    fn diamond() {
        let r = oriented(vec![[5., 0.], [10., 5.], [5., 10.], [0., 5.], [5., 5.]]).unwrap();
        assert!((r.w * r.h - 50.).abs() < 1e-8);
        assert!((r.expand().w / r.w - 1.8).abs() < 1e-8);
    }
    #[test]
    fn ties_clip_and_truncation() {
        let r = Rect {
            u: [1., 0.],
            x: 1.,
            y: 3.,
            w: 18.,
            h: 18.,
        };
        let q = project(r, [20, 20], [10, 10], false).unwrap();
        assert_eq!(q[0], [0., 2.]);
        assert_eq!(q[2], [9., 9.]);
        assert_eq!(project(r, [20, 20], [10, 10], true).unwrap()[0], [0., 1.]);
    }
    #[test]
    fn row_chain() {
        let mut q = [
            [[30., 0.]; 4],
            [[15., 9.]; 4],
            [[10., 18.]; 4],
            [[2., 28.]; 4],
        ];
        order(&mut q);
        assert_eq!(q.map(|p| p[0][0]), [10., 15., 30., 2.]);
    }
}

#[test]
fn separate_wrapped_lines_despite_detector_padding() {
    let rect = |x: f64, y: f64| [[x, y], [x + 40., y], [x + 40., y + 40.], [x, y + 40.]];
    let boxes = [rect(0., 35.), rect(2., 0.), rect(100., 6.)];
    assert_eq!(rows(&boxes, true), [1, 0, 0]);
    assert_eq!(rows(&boxes, false), [0, 0, 0]);
    assert_eq!(rows(&[rect(0., 35.), rect(100., 0.)], true), [0, 0]);
}
