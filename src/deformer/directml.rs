// Parameter-free FP32 graphs. Rust supplies the same checked checkpoint slices
// and rotary tables as the CPU implementation. Only used by the benchmark.
use super::attention::{Attention, Mlp};
use crate::Result;
use ort::{
    session::Session,
    value::{Tensor, TensorRef},
};

#[derive(Default)]
pub(super) struct Graphs([Option<Session>; 4]);

impl Graphs {
    pub(super) fn run(
        &mut self,
        x: &mut [f32],
        a: &Attention,
        m: Option<&Mlp>,
        gpu: bool,
    ) -> Result<()> {
        let (t, d) = a.shape();
        let (index, batch, bytes): (usize, usize, &[u8]) = match (t, d, m.is_some()) {
            (2088, 768, false) => (0, 2, include_bytes!("time.onnx")),
            (2232, 768, true) => (1, 2, include_bytes!("freq.onnx")),
            (348, 768, true) => (2, 16, include_bytes!("fusion0.onnx")),
            (348, 256, true) => (3, 16, include_bytes!("fusion1.onnx")),
            _ => return Err("Unsupported attention layout".into()),
        };
        if self.0[index].is_none() {
            self.0[index] = Some(if gpu {
                crate::engine::gpu_session(bytes)?
            } else {
                Session::builder()?
                    .with_intra_threads(4)
                    .map_err(|e| e.to_string())?
                    .commit_from_memory(bytes)?
            });
        }
        let session = self.0[index].as_mut().unwrap();
        let params = a.params(m);
        let mut tail = Vec::new();
        // A stripe uses the same weights and rotary tables for every batch.
        // Keep the binding local: these borrowed slices belong to this layer.
        let mut binding = session.create_binding()?;
        for (i, p) in params.iter().enumerate() {
            let value = TensorRef::from_array_view(([p.len()], *p))?;
            binding.bind_input(format!("p{}", i + 1), &value)?;
        }
        binding.bind_output(
            session.outputs()[0].name(),
            Tensor::from_array(([batch * t, d], vec![0f32; batch * t * d]))?,
        )?;
        for chunk in x.chunks_mut(batch * t * d) {
            let input = if chunk.len() == batch * t * d {
                &*chunk
            } else {
                tail.resize(batch * t * d, 0.);
                tail[..chunk.len()].copy_from_slice(chunk);
                &tail[..]
            };
            let value = TensorRef::from_array_view(([input.len()], input))?;
            binding.bind_input("p0", &value)?;
            let output = session.run_binding(&binding)?;
            let (_, data) = output[0].try_extract_tensor::<f32>()?;
            if data.len() != batch * t * d || !data[..chunk.len()].iter().all(|v| v.is_finite()) {
                return Err("Invalid graph result".into());
            }
            chunk.copy_from_slice(&data[..chunk.len()]);
        }
        Ok(())
    }
}
