// Lab-only ABI for contiguous BGR crops. One worker per engine.
use std::{cell::RefCell, sync::Arc};
use tract_onnx::prelude::*;
type Shape = [usize; 4];
struct Plan {
    shape: Shape,
    model: Arc<TypedRunnableModel>,
    dict: Vec<String>,
}
thread_local! {
    static CACHE: RefCell<Vec<(usize, Plan)>> = const { RefCell::new(Vec::new()) };
}
fn compile(id: usize, shape: Shape) -> TractResult<Plan> {
    let path = [
        "ch_PP-OCRv5_det_mobile.onnx",
        "latin_PP-OCRv5_rec_mobile.onnx",
        "PP-OCRv6_det_tiny.onnx",
        "PP-OCRv6_rec_tiny.onnx",
    ][id];
    let loader = tract_onnx::onnx()
        .with_ignore_value_info(true)
        .with_ignore_output_shapes(true);
    let mut dict = vec![String::new()];
    if id % 2 == 1 {
        let proto = loader.proto_model_for_path(path)?;
        let chars = proto
            .metadata_props
            .iter()
            .find(|p| p.key == "character")
            .expect("embedded alphabet");
        dict.extend(chars.value.lines().map(String::from));
        dict.push(" ".into());
    }
    eprintln!("{path} {shape:?} classes {}", dict.len());
    let model = loader
        .model_for_path(path)?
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
fn normalize(bgr: &[u8], h: usize, w: usize, pad: usize, rec: bool) -> Vec<f32> {
    let mut v = vec![0.; 3 * h * pad];
    for (i, p) in bgr.chunks_exact(3).enumerate() {
        for c in 0..3 {
            let x = p[c] as f32;
            let unit = if rec { x / 255. } else { x * (1. / 255.) };
            v[(c * h + i / w) * pad + i % w] = (unit - 0.5) * 2.;
        }
    }
    v
}
// Safety: caller owns disjoint buffers of 3*h*w bytes and capacity aligned
// floats. Returns detector map or mean score followed by UTF-8 bytes.
#[no_mangle]
pub unsafe extern "C" fn infer(
    id: usize,
    h: usize,
    w: usize,
    pad: usize,
    input: *const u8,
    output: *mut f32,
    capacity: usize,
) -> isize {
    std::panic::catch_unwind(|| {
        CACHE.with(|cache| {
            assert!(id < 4 && h > 0 && h <= 960 && w > 0 && w <= pad && pad <= 4096);
            let rec = id % 2 == 1;
            let shape = [1, 3, h, pad];
            let mut cache = cache.borrow_mut();
            if !cache.iter().any(|(i, p)| *i == id && p.shape == shape) {
                // Keep the detector and the common 320-wide recognizer hot.
                cache.retain(|(i, p)| *i != id || (rec && p.shape[3] == 320));
                cache.push((id, compile(id, shape).unwrap()));
            }
            let plan = &cache
                .iter()
                .find(|(i, p)| *i == id && p.shape == shape)
                .unwrap()
                .1;
            let v = normalize(std::slice::from_raw_parts(input, 3 * h * w), h, w, pad, rec);
            let out = plan
                .model
                .run(tvec!(Tensor::from_shape(&shape, &v).unwrap().into()))
                .unwrap();
            let arr = out[0].to_plain_array_view::<f32>().unwrap();
            let a = arr.as_slice().unwrap();
            assert!(a.iter().all(|v| v.is_finite()));
            if rec {
                assert_eq!(arr.shape().last(), Some(&plan.dict.len()));
                let (s, score) = ctc(a, &plan.dict);
                assert!(4 + s.len() <= capacity * 4);
                output.write(score);
                std::ptr::copy_nonoverlapping(s.as_ptr(), output.add(1).cast(), s.len());
                s.len() as isize
            } else {
                assert_eq!(arr.shape(), &[1, 1, h, w]);
                assert!(a.len() <= capacity);
                std::ptr::copy_nonoverlapping(a.as_ptr(), output, a.len());
                a.len() as isize
            }
        })
    })
    .unwrap_or(-1)
}
#[test]
fn repeated_and_blank() {
    let (s, v) = ctc(&[0., 1., 0., 1., 1., 0., 0., 0.8], &["".into(), "è".into()]);
    assert_eq!(s, "èè");
    assert_eq!(v, 0.9);
}
#[test]
fn channels_and_padding() {
    assert_eq!(
        normalize(&[255, 0, 255], 1, 1, 2, true),
        [1., 0., -1., 0., 1., 0.]
    );
}
