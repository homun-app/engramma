//! Isolated CPU experiment. Coordinates refer to pixel centres.
type Point = [f64; 2];
type Quad = [Point; 4];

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
                for j in row - 1..=row + 1 {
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
fn oriented(points: Vec<Point>, pca: bool) -> Option<Rect> {
    if points.len() < 3 {
        return None;
    }
    if pca {
        let n = points.len() as f64;
        let (mx, my) = (
            points.iter().map(|p| p[0]).sum::<f64>() / n,
            points.iter().map(|p| p[1]).sum::<f64>() / n,
        );
        let (mut diff, mut xy) = (0., 0.);
        for &[x, y] in &points {
            let (a, b) = (x - mx, y - my);
            diff += a * a - b * b;
            xy += 2. * a * b;
        }
        let angle = xy.atan2(diff) / 2.;
        return Some(Rect::fit(&points, [angle.cos(), angle.sin()]));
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
/// # Safety
/// Caller provides w*h finite probabilities and room for 1000 disjoint output quads.
#[no_mangle]
pub unsafe extern "C" fn detect_db(
    pred: *const f32,
    w: usize,
    h: usize,
    dw: usize,
    dh: usize,
    mode: u32,
    out: *mut Quad,
) -> isize {
    if pred.is_null()
        || out.is_null()
        || ![w, h, dw, dh].iter().all(|n| (1..=4096).contains(n))
        || w.max(h) > 960
        || mode > 2
    {
        return -1;
    }
    let pred = unsafe { std::slice::from_raw_parts(pred, w * h) };
    let mut boxes = Vec::new();
    for edge in boundaries(pred, w, h) {
        let Some(r) = oriented(edge, mode == 1) else {
            continue;
        };
        if r.w.min(r.h) < 3. || score(r, pred, w, h) < 0.5 {
            continue;
        }
        let r = r.expand();
        if r.w.min(r.h) >= 5. {
            if let Some(q) = project(r, [w, h], [dw, dh], mode == 2) {
                boxes.push(q);
            }
        }
    }
    order(&mut boxes);
    unsafe { std::ptr::copy_nonoverlapping(boxes.as_ptr(), out, boxes.len()) };
    boxes.len() as isize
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
        let r = oriented(
            vec![[5., 0.], [10., 5.], [5., 10.], [0., 5.], [5., 5.]],
            false,
        )
        .unwrap();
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

/// Group recognized boxes independently of detection. Only the grouping frame
/// is rotated. Source coordinates remain unchanged for crops and citations.
fn rows(boxes: &[Quad], align: bool) -> Vec<usize> {
    let mut angles: Vec<_> = boxes
        .iter()
        .map(|q| (q[1][1] - q[0][1]).atan2(q[1][0] - q[0][0]))
        .collect();
    angles.sort_by(f64::total_cmp);
    let angle = if align && !angles.is_empty() {
        angles[angles.len() / 2]
    } else {
        0.
    };
    let (b, a) = angle.sin_cos();
    let spans: Vec<_> = boxes
        .iter()
        .map(|q| {
            let ys = q.map(|[x, y]| a * y - b * x);
            (
                ys.into_iter().fold(f64::INFINITY, f64::min),
                ys.into_iter().fold(f64::NEG_INFINITY, f64::max),
            )
        })
        .collect();
    let mut indices: Vec<_> = (0..boxes.len()).collect();
    if align {
        indices.sort_by(|&i, &j| spans[i].0.total_cmp(&spans[j].0));
    }
    let mut result = vec![0; boxes.len()];
    let mut first = None;
    let mut group = 0;
    for i in indices {
        let (lo, hi) = spans[i];
        if let Some((top, bottom)) = first {
            if lo >= bottom || hi <= top {
                group += 1;
                first = None;
            }
        }
        first.get_or_insert((lo, hi));
        result[i] = group;
    }
    result
}
/// # Safety
/// Caller provides n input quads and a separate output buffer of n indices.
#[no_mangle]
pub unsafe extern "C" fn group_rows(
    input: *const Quad,
    n: usize,
    align: bool,
    out: *mut usize,
) -> bool {
    if input.is_null() || out.is_null() || n > 1000 {
        return false;
    }
    let groups = rows(unsafe { std::slice::from_raw_parts(input, n) }, align);
    unsafe { std::ptr::copy_nonoverlapping(groups.as_ptr(), out, n) };
    true
}
#[test]
fn slope() {
    let q = [
        [[0., 0.], [10., 2.], [10., 7.], [0., 5.]],
        [[100., 20.], [110., 22.], [110., 27.], [100., 25.]],
    ];
    assert_eq!(rows(&q, false), [0, 1]);
    assert_eq!(rows(&q, true), [0, 0]);
}

#[test]
fn score_excludes_background_and_counts_edges() {
    let rect = Rect {
        u: [1., 0.],
        x: 1.,
        y: 1.,
        w: 1.,
        h: 1.,
    };
    let p = [0., 0., 0., 0., 1., 0., 0., 0., 1.];
    assert_eq!(score(rect, &p, 3, 3), 0.5);
}
#[test]
fn detector_bounds_and_empty_map() {
    let data = [0f32; 64];
    let mut dst = vec![[[0.; 2]; 4]; 1000];
    for (width, expected) in [(0, -1), (961, -1), (8, 0)] {
        let n = unsafe { detect_db(data.as_ptr(), width, 8, 32, 32, 0, dst.as_mut_ptr()) };
        assert_eq!(n, expected);
    }
}
