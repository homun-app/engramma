use tract_onnx::prelude::*;
fn read(path: &str) -> TractResult<Vec<f32>> {
    Ok(std::fs::read(path)?
        .chunks_exact(4)
        .map(|v| f32::from_le_bytes(v.try_into().unwrap()))
        .collect())
}
fn probe(path: &str) -> TractResult<()> {
    let shape = if path.contains("_det_") {
        [1, 3, 640, 960]
    } else {
        [1, 3, 48, 320]
    };
    let model = tract_onnx::onnx()
        .with_ignore_value_info(true)
        .with_ignore_output_shapes(true)
        .model_for_path(path)?
        .with_input_fact(0, f32::fact(shape).into())?
        .into_optimized()?
        .into_runnable()?;
    let result = model.run(tvec!(Tensor::from_shape(
        &shape,
        &read(if path.contains("_det_") {
            "det.bin"
        } else {
            "rec.bin"
        })?
    )?
    .into()))?;
    let reference = read(&format!("{path}.bin"))?;
    let actual = result[0].to_plain_array_view::<f32>()?;
    assert_eq!(actual.len(), reference.len());
    let max = actual
        .iter()
        .zip(reference)
        .map(|(a, b)| (a - b).abs())
        .fold(0f32, f32::max);
    println!("{path} {:?} max {max:e}", result[0].shape());
    assert!(actual.iter().all(|v| v.is_finite()) && max < 0.001);
    Ok(())
}
fn main() {
    for path in std::env::args().skip(1) {
        probe(&path).unwrap();
    }
}
