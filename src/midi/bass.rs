//! Optional monophonic readout of an already-transcribed bass stem.
//! Compare Dettato candidates against the stem's first five partials.
//! Never create a pitch, move an onset or force a scale for this pass.
use super::{Note, RATE};
use crate::Sound;
use rustfft::{FftPlanner, num_complex::Complex32};

const N: usize = 4096;
const STRIDE: usize = 8;
const BIN: f32 = (RATE as f32 / STRIDE as f32) / N as f32;
const GROUP: usize = RATE * 45 / 1000;
fn energy(mag: &[f32], hz: f32) -> f32 {
    let k = hz / BIN;
    let bin = k.floor() as usize;
    let f = k.fract();
    let mut a = (1. - f) * mag[bin] + f * mag[bin + 1];
    // Allow a slight pitch drift within a partial (e.g. a plucked string).
    let width = (k * 0.018) as usize;
    for &x in &mag[bin.saturating_sub(width)..=(bin + width)] {
        a = a.max(x)
    }
    a
}
fn support(mag: &[f32], n: &Note, peak: f32) -> f32 {
    let f = 440. * 2f32.powf((n.pitch as f32 - 69.) / 12.);
    let [a, b, c, d, e] = [1., 2., 3., 4., 5.].map(|h| energy(mag, f * h) / peak);
    if a < 0.055 && b.min(c) < 0.115 {
        return 0.;
    }
    let fundamental =
        a + 0.86 * b + 0.8 * c + 0.34 * d + 0.16 * e + 0.18 * b.min(c) + 0.2 * a.min(b);
    let confidence = 0.72 + 0.28 * n.velocity as f32 / 127.;
    let sub = if f > 52. {
        energy(mag, f * 0.5) / peak
    } else {
        0.
    };
    (fundamental - 0.36 * sub).max(0.) * confidence
}
pub(super) fn line(sound: &Sound, notes: &[Note]) -> Vec<Note> {
    let options = notes
        .iter()
        .filter(|n| (21..=60).contains(&n.pitch))
        .collect::<Vec<_>>();
    if options.is_empty() {
        return vec![];
    }
    let mut planner = FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(N);
    let mut scratch = vec![Complex32::default(); fft.get_inplace_scratch_len()];
    let mut z = [Complex32::default(); N];
    let mut mag = [0f32; N / 2];
    let mut output: Vec<Note> = vec![];
    let mut i = 0;
    while i < options.len() {
        let start = options[i].start;
        let j = i + options[i..].partition_point(|n| n.start <= start + GROUP);
        let group = &options[i..j];
        i = j;
        let duration = group
            .iter()
            .map(|n| n.end)
            .max()
            .unwrap()
            .saturating_sub(start)
            .clamp(RATE / 12, RATE / 4);
        let end = options
            .get(j)
            .map_or(start + duration, |n| n.start.min(start + duration))
            .min(sound.frames());
        if start + RATE / 45 > end {
            continue;
        }
        let data = &sound.pcm[start..end];
        z.fill(Complex32::default());
        let seconds = data.len().div_ceil(STRIDE) as f32;
        for (k, frames) in data.chunks(STRIDE).enumerate() {
            let w = 0.5 - 0.5 * (std::f32::consts::TAU * k as f32 / seconds).cos();
            z[k].re = frames.as_flattened().iter().sum::<f32>() * w / (2. * STRIDE as f32);
        }
        fft.process_with_scratch(&mut z, &mut scratch);
        for (a, v) in mag.iter_mut().zip(&z) {
            *a = v.norm()
        }
        let peak = mag[(24. / BIN) as usize..(290. / BIN) as usize]
            .iter()
            .copied()
            .fold(0., f32::max);
        if peak <= seconds * sound.rms.max(1e-6) * 0.003 {
            continue;
        }
        let mut best = (0., group[0]);
        for &n in group {
            let score = support(&mag, n, peak);
            if score > best.0 {
                best = (score, n)
            }
        }
        if best.0 < 0.32 {
            continue;
        }
        let next = best.1;
        if let Some(prev) = output.last_mut() {
            if prev.end > next.start + RATE / 16
                && next.pitch >= prev.pitch + 12
                && support(&mag, prev, peak) > best.0
            {
                continue;
            }
            prev.end = prev.end.min(next.start);
        }
        output.push(next.clone());
    }
    output
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn single_low_note_keeps_delay_and_repetitions() {
        let start = RATE / 3;
        let audio = Sound::new(
            (0..RATE)
                .map(|i| {
                    let x = if i < start {
                        0.
                    } else {
                        0.5 * ((i - start) as f32 * std::f32::consts::TAU * 55. / RATE as f32).sin()
                    };
                    [x, x]
                })
                .collect(),
        )
        .unwrap();
        let n = |pitch, start| Note {
            pitch,
            start,
            end: RATE,
            velocity: 105,
        };
        let notes = vec![
            n(66, 20),
            n(45, start),
            n(33, start + 10),
            n(58, start + 8000),
            n(33, 2 * start),
        ];
        let clean = line(&audio, &notes);
        assert_eq!(clean.len(), 2);
        assert_eq!(clean[0].start, start + 10);
        assert_eq!(clean[0].pitch, 33);
        assert_eq!(clean[0].end, clean[1].start);
    }
}
