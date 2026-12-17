// SPDX-License-Identifier: Apache-2.0
//! One CPU worker per page. Only parse verified in-memory model bytes.
mod aligned;
mod columns;
mod crop;
mod db;
mod grid;
mod slanet;
mod sparse;
use super::Structure;
use std::{io::Read, path::Path, process::ExitCode, sync::Arc};
use tract_onnx::prelude::*;
type Shape = [usize; 4];
struct Plan {
    shape: Shape,
    model: Arc<TypedRunnableModel>,
    dict: Vec<String>,
}
fn compile(dir: &Path, rec: bool, shape: Shape) -> TractResult<Plan> {
    let bytes = super::components::latin_model(dir, rec)
        .ok_or_else(|| anyhow::anyhow!("missing Latin model"))?;
    let loader = tract_onnx::onnx()
        .with_ignore_value_info(true)
        .with_ignore_output_shapes(true);
    let mut dict = vec![String::new()];
    let proto = loader.proto_model_for_read(&mut bytes.as_slice())?;
    if rec {
        let chars = proto
            .metadata_props
            .iter()
            .find(|p| p.key == "character")
            .expect("embedded alphabet");
        dict.extend(chars.value.lines().map(String::from));
        dict.push(" ".into());
    }
    let model = loader
        .model_for_proto_model(&proto)?
        .with_input_fact(0, f32::fact(shape).into())?
        .into_optimized()?
        .into_runnable()?;
    Ok(Plan { shape, model, dict })
}
fn ctc(values: &[f32], dict: &[String]) -> (String, f32) {
    let (mut text, mut sum, mut count, mut prev) = (String::new(), 0., 0, 0);
    for row in values.chunks_exact(dict.len()) {
        let mut i = 0;
        for j in 1..row.len() {
            if row[j] > row[i] {
                i = j;
            }
        }
        if i != 0 && i != prev {
            text.push_str(&dict[i]);
            sum += row[i];
            count += 1;
        }
        prev = i;
    }
    (text, sum / count.max(1) as f32)
}
fn normalize(gray: &[u8], h: usize, w: usize, pad: usize, rec: bool) -> Vec<f32> {
    let mut v = vec![0.; 3 * h * pad];
    for (i, p) in gray.iter().enumerate() {
        for c in 0..3 {
            let x = *p as f32;
            let unit = if rec { x / 255. } else { x * (1. / 255.) };
            v[(c * h + i / w) * pad + i % w] = (unit - 0.5) * 2.;
        }
    }
    v
}
#[test]
fn repeated_and_blank() {
    let (s, v) = ctc(&[0., 1., 0., 1., 1., 0., 0., 0.8], &["".into(), "è".into()]);
    assert_eq!(s, "èè");
    assert_eq!(v, 0.9);
}
#[test]
fn channels_and_padding() {
    assert_eq!(normalize(&[255], 1, 1, 2, true), [1., 0., 1., 0., 1., 0.]);
}
use anyhow::{Context, ensure};

impl Plan {
    fn run(&self, pixels: &[u8], width: usize) -> TractResult<Vec<f32>> {
        let [_, _, h, pad] = self.shape;
        let rec = self.dict.len() > 1;
        let v = normalize(pixels, h, width, pad, rec);
        let output = self
            .model
            .run(tvec!(Tensor::from_shape(&self.shape, &v)?.into()))?;
        let a = output[0].to_plain_array_view::<f32>()?;
        if rec {
            ensure!(a.shape().last() == Some(&self.dict.len()));
        } else {
            ensure!(a.shape() == [1, 1, h, pad]);
        }
        ensure!(a.iter().all(|v| v.is_finite()));
        Ok(a.iter().copied().collect())
    }
}

use super::pgm;

fn read_page(dir: &Path, bytes: &[u8], table: Option<Structure>) -> TractResult<String> {
    let (w, h, img) = pgm(bytes)?;
    let dim =
        |n: usize| ((30. * n as f64 / w.max(h) as f64).round_ties_even() as usize).max(1) * 32;
    let (dw, dh) = (dim(w), dim(h));
    let boxes = {
        let small = crop::sample(img, w, h, dw, dh, None).context("resize")?;
        let map = compile(dir, false, [1, 3, dh, dw])?.run(&small, dw)?;
        db::detect(&map, dw, dh, w, h)
    };
    let mut accepted = Vec::new();
    let mut texts = Vec::new();
    let mut common = None;
    for mut q in boxes {
        let edge = |i: usize, j: usize| (q[i][0] - q[j][0]).hypot(q[i][1] - q[j][1]);
        let mut cw = edge(0, 1).max(edge(2, 3)) as usize;
        let mut ch = edge(1, 2).max(edge(3, 0)) as usize;
        if cw == 0 || ch == 0 {
            continue;
        }
        let original = q;
        if ch * 2 >= cw * 3 {
            q.rotate_left(1);
            std::mem::swap(&mut cw, &mut ch);
        }
        let width = (48 * cw).div_ceil(ch);
        ensure!(width <= 4096);
        let region = crop::sample(img, w, h, cw, ch, Some(q.as_flattened())).context("crop")?;
        let pixels = crop::sample(&region, cw, ch, width, 48, None).context("resize")?;
        // Release unusually wide plans immediately to keep the cache bounded.
        let wide;
        let plan = if width > 320 {
            wide = compile(dir, true, [1, 3, 48, width])?;
            &wide
        } else {
            if common.is_none() {
                common = Some(compile(dir, true, [1, 3, 48, 320])?);
            }
            common.as_ref().context("recognizer")?
        };
        let (text, score) = ctc(&plan.run(&pixels, width)?, &plan.dict);
        if score >= 0.5 && !text.trim().is_empty() {
            accepted.push(original);
            texts.push(text);
        }
    }
    let rows = db::rows(&accepted, table.is_some());
    let mut ids: Vec<_> = (0..texts.len()).collect();
    ids.sort_by(|&i, &j| {
        rows[i]
            .cmp(&rows[j])
            .then_with(|| accepted[i][0][0].total_cmp(&accepted[j][0][0]))
    });
    let mut last = None;
    let mut result = String::new();
    for &i in &ids {
        if !result.is_empty() {
            result.push(if last == Some(rows[i]) { ' ' } else { '\n' });
        }
        result.push_str(texts[i].trim());
        last = Some(rows[i]);
    }
    if let Some(engine) = table {
        let start = std::time::Instant::now();
        let mut column_text = None;
        let grid = match engine {
            Structure::Lines => grid::recognize(img, w, h, &accepted, &texts, &ids)
                .map(|r| (r, super::GridSource::Lines)),
            Structure::Slanet => {
                let bytes = super::components::structure_model(dir).context("SLANet_plus")?;
                let prediction = slanet::infer(bytes, img, w, h)?;
                let ruled = grid::recognize(img, w, h, &accepted, &texts, &ids);
                if ruled.is_none() {
                    column_text = columns::read(&accepted, &texts);
                }
                // Closed edges independently locate the span even if Plus
                // emitted a ragged sequence or a phantom heading.
                if ruled.as_ref().is_some_and(|r| {
                    r.iter()
                        .any(|row| row.len() == 2 && row.iter().any(|v| v == "↑"))
                }) {
                    ruled.map(|r| (r, super::GridSource::Lines))
                } else if ruled.is_none()
                    && prediction.as_ref().is_some_and(|p| p.narrow())
                    && sparse::possible_prose(&texts)
                {
                    // Only offer the extra grid alongside a column reading
                    // when every physical line independently supports a pair.
                    column_text
                        .as_ref()
                        .and_then(|_| aligned::recover(2, &accepted, &texts, &ids, &rows))
                        .map(|r| (r, super::GridSource::Aligned))
                } else {
                    prediction.and_then(|g| g.review(&accepted, &texts, &ids, &rows, || ruled))
                }
            }
        };
        // A plausible assignment can still split a physical pair. Keep
        // both readings, only on open layouts with two distinct bands.
        let open_border = grid::open_border(img, w, h);
        // A clipped frame can hide a real vertical span.
        let incomplete = || {
            if open_border {
                return None;
            }
            sparse::incomplete(&accepted, &texts, &ids, &rows)
        };
        let grid = grid.or_else(|| {
            column_text.as_ref()?;
            incomplete().map(|rows| (rows, super::GridSource::Aligned))
        });
        let aligned_grid = match &grid {
            Some((model, super::GridSource::Slanet | super::GridSource::Aligned))
                if column_text.is_some() && model[0].len() == 2 =>
            {
                aligned::recover(2, &accepted, &texts, &ids, &rows)
                    .or_else(incomplete)
                    .and_then(|pairs| {
                        if &pairs != model {
                            Some(pairs)
                        } else if !open_border {
                            sparse::staggered(pairs, &accepted, &ids, &rows)
                        } else {
                            None
                        }
                    })
            }
            _ => None,
        };
        eprintln!("grid_us={}", start.elapsed().as_micros());
        let (grid, source) = grid.unzip();
        return Ok(serde_json::to_string(&(
            result,
            grid,
            source,
            open_border,
            column_text,
            aligned_grid,
        ))?);
    }
    Ok(result)
}
fn worker() -> TractResult<String> {
    let mut args = std::env::args_os().skip(2);
    let dir = args.next().context("models")?;
    let mut data = Vec::new();
    std::fs::File::open(args.next().context("page")?)?
        .take(4_411_000)
        .read_to_end(&mut data)?;
    read_page(
        Path::new(&dir),
        &data,
        match args.next().as_deref().and_then(|x| x.to_str()) {
            Some("--grid") => Some(Structure::Lines),
            Some("--slanet") => Some(Structure::Slanet),
            _ => None,
        },
    )
}
pub(crate) fn child() -> ExitCode {
    match worker() {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
#[test]
fn bounded_raster() {
    assert!(pgm(b"P5\n2101 1\n255\n").is_err());
    assert!(pgm(b"P5\n2 1\n255\nx").is_err());
    assert_eq!(pgm(b"P5\n1 1\n255\n\n").unwrap().2, b"\n");
}
