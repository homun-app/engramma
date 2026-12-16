use rten_tensor::AsView;
use rten_tensor::Tensor;
use std::fs;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let m = rten::Model::load_file("structure.onnx")?;
    for path in std::env::args().skip(1) {
        let bytes = fs::read(&path)?;
        let mut floats = bytes
            .chunks_exact(4)
            .map(|a| f32::from_le_bytes(a.try_into().unwrap()));
        let h = floats.next().unwrap() as usize;
        let w = floats.next().unwrap() as usize;
        let input = Tensor::from_data(&[1, 3, h, w], floats.collect::<Vec<_>>());
        let start = std::time::Instant::now();
        let out = m.run(vec![(m.input_ids()[0], input.into())], m.output_ids(), None)?;
        println!("{} {:?}", path, start.elapsed());
        for (i, o) in out.into_iter().enumerate() {
            let a: Tensor<f32> = o.try_into()?;
            fs::write(
                format!("{path}.{i}"),
                a.to_vec()
                    .into_iter()
                    .flat_map(f32::to_le_bytes)
                    .collect::<Vec<_>>(),
            )?;
        }
    }
    Ok(())
}
