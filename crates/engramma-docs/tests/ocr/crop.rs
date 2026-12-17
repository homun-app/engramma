//! Isolated BGR crop experiment. Map the destination unit square directly to the quad.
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

/// # Safety
/// Caller supplies disjoint contiguous buffers (3 bytes/pixel) and 8 finite doubles.
/// mode 1 continuous coordinates, 2 bilinear, 3 white outside, 4 half-pixel resize.
#[no_mangle]
pub unsafe extern "C" fn warp(
    src: *const u8,
    w: usize,
    h: usize,
    quad: *const f64,
    dst: *mut u8,
    width: usize,
    height: usize,
    mode: u32,
) -> bool {
    if !(1..=16384).contains(&w)
        || !(1..=16384).contains(&h)
        || !(1..=4096).contains(&width)
        || !(1..=4096).contains(&height)
        || mode > 4
    {
        return false;
    }
    let Some([a, b, c, d, e, f, g, k]) = projection(std::slice::from_raw_parts(quad, 8)) else {
        return false;
    };
    let img = std::slice::from_raw_parts(src, w * h * 3);
    let out = std::slice::from_raw_parts_mut(dst, width * height * 3);
    for j in 0..height {
        let v = j as f64 / height as f64;
        for i in 0..width {
            let u = i as f64 / width as f64;
            let z = 1. + g * u + k * v;
            let coord = |p: f64, n: usize, m: usize, l: usize| {
                if mode == 4 {
                    (n as f64 + 0.5) * m as f64 / l as f64 - 0.5
                } else if mode == 1 {
                    p / z
                } else {
                    (p * 32. / z).round_ties_even() / 32.
                }
            };
            let x = coord(a * u + b * v + c, i, w, width);
            let y = coord(d * u + e * v + f, j, h, height);
            let wx = weights(x - x.floor(), matches!(mode, 2 | 4));
            let wy = weights(y - y.floor(), matches!(mode, 2 | 4));
            let mut rgb = [0.; 3];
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
                    let pos = (cy as usize * w + cx as usize) * 3;
                    for ch in 0..3 {
                        let val = if mode == 3 && (cx != px || cy != py) {
                            255
                        } else {
                            img[pos + ch]
                        };
                        rgb[ch] += ry * rx * val as f64;
                    }
                }
            }
            for ch in 0..3 {
                out[(j * width + i) * 3 + ch] = rgb[ch].round().clamp(0., 255.) as u8;
            }
        }
    }
    true
}

#[test]
fn trapezoid() {
    let [a, b, c, d, e, f, g, k] = projection(&[1., 2., 9., 2., 8., 6., 2., 6.]).unwrap();
    assert_eq!(
        ((a + b + c) / (1. + g + k), (d + e + f) / (1. + g + k)),
        (8., 6.)
    );
    assert!(projection(&[0.; 8]).is_none());
}
#[test]
fn borders() {
    let p = [-1., 0., 1., 0., 1., 1., -1., 1.];
    let mut out = [0; 6];
    for mode in [0, 3] {
        assert!(unsafe {
            warp(
                [42; 3].as_ptr(),
                1,
                1,
                p.as_ptr(),
                out.as_mut_ptr(),
                2,
                1,
                mode,
            )
        });
        assert_eq!(
            out,
            if mode == 0 {
                [42; 6]
            } else {
                [255, 255, 255, 42, 42, 42]
            }
        );
    }
}
