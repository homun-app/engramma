// SPDX-License-Identifier: Apache-2.0
fn projection(p: &[f64]) -> Option<[f64; 8]> {
    let [x, y, b, c, d, e, f, g]: [f64; 8] = p.try_into().ok()?;
    let (u, v) = (x - b + d - f, y - c + e - g);
    let det = (b - d) * (g - e) - (c - e) * (f - d);
    if det.abs() < 1e-8 {
        return None;
    }
    let s = (u * (g - e) - v * (f - d)) / det;
    let t = (v * (b - d) - u * (c - e)) / det;
    if s.min(t).min(s + t) <= -1.0 {
        return None;
    }
    Some([
        b - x + s * b,
        f - x + t * f,
        x,
        c - y + s * c,
        g - y + t * g,
        y,
        s,
        t,
    ])
}

fn weights(t: f64, linear: bool) -> [f64; 4] {
    if linear {
        return [0., 1. - t, t, 0.];
    }
    // Keys kernel, a = -0.75
    let a = -0.75 * t * (1. - t) * (1. - t);
    let d = -0.75 * t * t * (1. - t);
    let b = 1. + t * t * (1.25 * t - 2.25);
    [a, b, 1. - a - b - d, d]
}
pub(super) fn sample(
    img: &[u8],
    w: usize,
    h: usize,
    width: usize,
    height: usize,
    quad: Option<&[f64]>,
) -> Option<Vec<u8>> {
    let mut out = vec![0; width * height];
    let [a, b, c, d, e, f, g, k] = match quad {
        Some(q) => projection(q)?,
        None => [0.; 8],
    };
    for j in 0..height {
        let v = j as f64 / height as f64;
        for i in 0..width {
            let u = i as f64 / width as f64;
            let z = 1. + g * u + k * v;
            let coord = |p: f64, n: usize, m: usize, l: usize| {
                if quad.is_none() {
                    (n as f64 + 0.5) * m as f64 / l as f64 - 0.5
                } else {
                    (p * 32. / z).round_ties_even() / 32.
                }
            };
            let x = coord(a * u + b * v + c, i, w, width);
            let y = coord(d * u + e * v + f, j, h, height);
            let wx = weights(x - x.floor(), quad.is_none());
            let wy = weights(y - y.floor(), quad.is_none());
            let mut pixel = 0.;
            for (r, ry) in wy.iter().enumerate() {
                if *ry == 0. {
                    continue;
                }
                let py = y.floor() as i64 + r as i64 - 1;
                let cy = py.clamp(0, h as i64 - 1);
                for (s, rx) in wx.iter().enumerate() {
                    if *rx == 0. {
                        continue;
                    }
                    let px = x.floor() as i64 + s as i64 - 1;
                    let cx = px.clamp(0, w as i64 - 1);
                    pixel += ry * rx * f64::from(img[cy as usize * w + cx as usize]);
                }
            }
            out[j * width + i] = pixel.round().clamp(0., 255.) as u8;
        }
    }
    Some(out)
}
#[test]
fn resize_preserves_gray() {
    assert_eq!(sample(&[42], 1, 1, 3, 2, None).unwrap(), [42; 6]);
    assert!(sample(&[42], 1, 1, 1, 1, Some(&[0.; 8])).is_none());
}
