//! Dettato Drums by KobiMusic (Apache 2.0). Combined ONNX for the kit,
//! three orchestral experts and their router. Bounded overlap on long files.
use super::*;
const DIM: usize = 257;
pub const MODEL: (&str, &str) = (
    "dettato-drums.onnx",
    "49a735a4561d86709ddaa18fd94f1d77ad2d8561f7045d8c9f3b62d990d7031e",
);
pub fn process(
    model: &mut Model,
    x: &[f32],
    mut tick: impl FnMut(f32),
) -> Result<(Vec<Note>, String)> {
    if x.len() < RATE / 10 {
        return Ok((vec![], "Dettato Drums".into()));
    }
    let input = features::drum_features(x);
    tick(0.08);
    let n = input.len() / 560;
    let mut data = vec![0.; n * DIM];
    let mut router = 0.;
    // The 50 Hz attention matrix is quadratic. Keep 5 s of context on
    // either side of each 45 s page for long tracks, once per sample.
    const PAGE: usize = 2250;
    let pages = if n <= PAGE + 500 { n } else { PAGE };
    for i in (0..n).step_by(pages) {
        let start = i.saturating_sub(250);
        let end = (i + pages + 250).min(n);
        let count = (n - i).min(pages);
        let tensor = TensorRef::from_array_view((
            [1usize, (end - start) * 2, 280],
            &input[start * 560..end * 560],
        ))?;
        let out = model.run(ort::inputs!["features"=>tensor])?;
        let (shape, hits) = out["hits"].try_extract_tensor::<f32>()?;
        let (_, mix) = out["router"].try_extract_tensor::<f32>()?;
        if mix.len() != 1
            || **shape != [1, (end - start) as i64, DIM as i64]
            || !mix[0].is_finite()
            || hits.iter().any(|p| !p.is_finite())
        {
            return Err("Unexpected output from Dettato Drums.".into());
        }
        router += mix[0] * (count as f32 / n as f32);
        data[i * DIM..(i + count) * DIM]
            .copy_from_slice(&hits[(i - start) * DIM..(i - start + count) * DIM]);
        tick(0.08 + 0.92 * (i + count) as f32 / n as f32)
    }
    Ok((
        peaks(&data, router, x.len()),
        format!(
            "Dettato Drums · {}",
            if router < 0.5 { "Kit" } else { "Orchestral" }
        ),
    ))
}
fn peaks(data: &[f32], router: f32, length: usize) -> Vec<Note> {
    let mut notes = vec![];
    let n = data.len() / DIM;
    let kit = router < 0.5;
    for &(first, count, offset, vel) in &[
        (
            27usize,
            61,
            if kit { 0 } else { 122 },
            if kit { 61 } else { 183 },
        ),
        (41, 13, 244, 244),
    ] {
        if offset == 244 && kit {
            continue;
        }
        let mut last = [-10i64; 61];
        for t in 0..n {
            for (j, prev) in last.iter_mut().enumerate().take(count) {
                let idx = offset + j;
                let p = data[t * DIM + idx];
                if p < 0.5
                    || t as i64 - *prev < 3
                    || p < data[t.saturating_sub(1) * DIM + idx]
                    || p < data[(t + 1).min(n - 1) * DIM + idx]
                {
                    continue;
                }
                *prev = t as i64;
                let start = t * RATE / 50;
                let pitch = (first + j) as u8;
                if offset == 244
                    && notes.iter().any(|other: &Note| {
                        other.pitch == pitch && other.start.abs_diff(start) <= RATE / 25
                    })
                {
                    continue;
                }
                let v = data[t * DIM + vel + j].clamp(if offset == 244 { 0.30 } else { 0.05 }, 1.);
                let velocity = (v * 1000.).round() / 1000.;
                notes.push(Note {
                    start,
                    end: (start + RATE / 10).min(length),
                    pitch,
                    velocity: (127. * velocity).round() as u8,
                });
            }
        }
    }
    notes.sort_by_key(|n| n.start);
    notes
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drum_keys_and_retrigger() {
        let mut map = vec![0.; DIM * 20];
        for i in [0, 2, 5, 14] {
            map[i * DIM + 9] = 0.9;
            map[i * DIM + 61 + 9] = 0.8;
        }
        let hits = peaks(&map, 0.1, RATE);
        assert_eq!(hits.len(), 3);
        assert_eq!(hits[0].pitch, 36);
        assert_eq!(hits[1].start, RATE / 10);
        map[122 + 14] = 0.9;
        map[244] = 0.9;
        let orchestra = peaks(&map, 0.9, RATE);
        assert_eq!(orchestra.len(), 1);
        assert_eq!(orchestra[0].pitch, 41)
    }
}
