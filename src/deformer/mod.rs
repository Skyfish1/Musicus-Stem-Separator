//! DeFormer-M inference for personal, noncommercial use.
//! Based on Meta Platforms, Inc. and affiliates, CC BY-NC 4.0.
//! Changed to Rust with sample-domain transforms, blocked CPU math, one slot at a
//! time in the decoder and a fixed index for the official v1.0.0 checkpoint.
mod attention;
mod conv;
mod math;
use crate::{Frame, Result};
use attention::*;
use math::*;
use rustfft::{FftPlanner, num_complex::Complex32};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, io::Read};
const T: usize = 174;
const F: usize = 186;
const K: usize = 12;
const C: usize = 768;
const N: usize = 4096;
const HOP: usize = 1024;
pub const WINDOW: usize = 176_400;
use musicus_stems::models::{BYTES, SHA};
type Row<'a> = (&'a [f32], &'a [f32]);
pub struct Weights {
    data: Vec<f32>,
    segments: HashMap<&'static str, (usize, usize)>,
}
impl Weights {
    pub fn open(mut reader: impl Read) -> Result<Self> {
        // A data-only read. Never deserialize the Python pickle in the file.
        let mut data = vec![0f32; BYTES.div_ceil(4)];
        let bytes = &mut bytemuck::cast_slice_mut::<f32, u8>(&mut data)[..BYTES];
        reader.read_exact(bytes)?;
        if format!("{:x}", Sha256::digest(&*bytes)) != SHA {
            return Err("DeFormer-M v1.0.0 failed its file check.".into());
        }
        let mut segments = HashMap::new();
        for line in include_str!("weights.txt").lines() {
            let mut items = line.split_ascii_whitespace();
            let id = items.next().unwrap();
            let offset: usize = items.next().unwrap().parse()?;
            let count: usize = items.next().unwrap().parse()?;
            assert!(offset + count <= BYTES / 4);
            segments.insert(id, (offset, count));
        }
        assert_eq!(segments.len(), 517);
        Ok(Self { data, segments })
    }
    fn get(&self, key: &str) -> &[f32] {
        let (i, n) = self.segments[key];
        &self.data[i..i + n]
    }
    fn pair(&self, key: &str) -> Row<'_> {
        (
            self.get(&format!("{key}.weight")),
            self.get(&format!("{key}.bias")),
        )
    }
}

fn stft(input: &[Frame]) -> Vec<f32> {
    assert_eq!(input.len(), WINDOW);
    let fft = FftPlanner::<f32>::new().plan_fft_forward(N);
    let mut scratch = vec![Complex32::default(); fft.get_inplace_scratch_len()];
    let mut block = vec![Complex32::default(); N];
    let mut out = vec![0.; (N / 2 + 1) * T * 4];
    let padded = (T - 1) * HOP;
    for t in 0..T {
        for channel in 0..2 {
            for (j, s) in block.iter_mut().enumerate() {
                let mut idx = (t * HOP + j).abs_diff(N / 2);
                if idx >= padded {
                    idx = 2 * padded - 2 - idx;
                }
                *s = Complex32::new(
                    if idx < WINDOW {
                        input[idx][channel]
                    } else {
                        0.
                    },
                    0.,
                );
            }
            fft.process_with_scratch(&mut block, &mut scratch);
            for (f, z) in block[..=N / 2].iter().enumerate() {
                let i = (f * T + t) * 4 + channel * 2;
                out[i] = z.re / 64.;
                out[i + 1] = z.im / 64.;
            }
        }
    }
    out
}
fn istft(spec: &[f32]) -> Vec<Frame> {
    let fft = FftPlanner::<f32>::new().plan_fft_inverse(N);
    let mut scratch = vec![Complex32::default(); fft.get_inplace_scratch_len()];
    let mut block = vec![Complex32::default(); N];
    let mut out = vec![[0.; 2]; WINDOW];
    let mut counts = vec![0.; WINDOW];
    for t in 0..T {
        for channel in 0..2 {
            for f in 0..=N / 2 {
                let off = (f * T + t) * 4 + channel * 2;
                let z = Complex32::new(spec[off], spec[off + 1]);
                block[f] = z;
                if f != 0 && f != N / 2 {
                    block[N - f] = z.conj();
                }
            }
            fft.process_with_scratch(&mut block, &mut scratch);
            for (i, v) in block.iter().enumerate() {
                let n = (t * HOP + i).wrapping_sub(N / 2);
                if n < WINDOW {
                    out[n][channel] += v.re / 64.;
                    if channel == 0 {
                        counts[n] += 1.;
                    }
                }
            }
        }
    }
    for (frame, n) in out.iter_mut().zip(counts) {
        frame[0] /= n;
        frame[1] /= n
    }
    out
}

fn expand(w: &Weights, encoded: &[f32]) -> Vec<f32> {
    let mut h = vec![0.; encoded.len() * K];
    let embed = w.get("bottleneck.embed");
    let project = w.pair("bottleneck.expand");
    let mut tmp = vec![0.; T * K * C];
    for (src, dst) in encoded
        .chunks_exact(T * C)
        .zip(h.chunks_exact_mut(T * K * C))
    {
        linear(src, project, &mut tmp, false);
        for (slot, r) in dst.chunks_exact_mut(T * C).enumerate() {
            let bias = &embed[slot * C..(slot + 1) * C];
            for (t, row) in r.chunks_exact_mut(C).enumerate() {
                let offset = (t * K + slot) * C;
                for ((v, &e), &a) in row.iter_mut().zip(bias).zip(&tmp[offset..offset + C]) {
                    *v = a + e;
                }
            }
        }
    }
    h
}
fn block(w: &Weights, i: usize, h: &mut [f32], threads: usize, tick: &mut impl FnMut(f32)) {
    let prefix = format!("bottleneck.blocks.{i}");
    let time = Attention::new(w, &format!("{prefix}.time_attn"), K, T);
    let freq = Attention::new(w, &format!("{prefix}.freq_attn"), K, F);
    let mlp = Mlp::new(w, &format!("{prefix}.mlp"));
    for (j, part) in h.chunks_mut(32 * K * T * C).enumerate() {
        parallel(part, K * T * C, threads, |x, work| time.run(x, work));
        tick(0.36 * ((j + 1) * 32).min(F) as f32 / F as f32);
    }
    // Transpose only a short time stripe. This keeps the complete attention
    // sequence across the twelve instrument slots, with bounded scratch space.
    let stripe = 12;
    let mut scratch = vec![0.; stripe * K * F * C];
    for t0 in (0..T).step_by(stripe) {
        let len = (T - t0).min(stripe);
        let work = &mut scratch[..len * K * F * C];
        for f in 0..F {
            for k in 0..K {
                for t in 0..len {
                    let src = (((f * K + k) * T) + t0 + t) * C;
                    let dst = ((t * K + k) * F + f) * C;
                    work[dst..dst + C].copy_from_slice(&h[src..src + C]);
                }
            }
        }
        parallel(work, K * F * C, threads, |x, ws| {
            freq.run(x, ws);
            mlp.run(x, ws)
        });
        for f in 0..F {
            for k in 0..K {
                for t in 0..len {
                    let src = ((t * K + k) * F + f) * C;
                    let dst = (((f * K + k) * T) + t0 + t) * C;
                    h[dst..dst + C].copy_from_slice(&work[src..src + C]);
                }
            }
        }
        tick(0.36 + 0.64 * (t0 + len) as f32 / T as f32);
    }
}

fn fuse(w: &Weights, x: &[f32], skip: &[f32], stage: usize, threads: usize) -> Vec<f32> {
    let d = if stage == 0 { C } else { 256 };
    let prefix = format!("fusions.{stage}");
    let attn = Attention::new(w, &format!("{prefix}.attn"), 2, T);
    let mlp = Mlp::new(w, &format!("{prefix}.mlp"));
    let proj = w.pair(&format!("{prefix}.proj"));
    let mut output = vec![0.; x.len()];
    let mut scratch = vec![0.; 16 * 2 * T * d];
    let mut tmp = vec![0.; T * d * 2];
    for (i, out) in output.chunks_mut(16 * T * d).enumerate() {
        let stripe = &mut scratch[..out.len() * 2];
        for (j, r) in stripe.chunks_exact_mut(2 * T * d).enumerate() {
            let off = (16 * i + j) * T * d;
            r[..T * d].copy_from_slice(&x[off..off + T * d]);
            r[T * d..].copy_from_slice(&skip[off..off + T * d]);
        }
        parallel(stripe, 2 * T * d, threads, |x, ws| {
            attn.run(x, ws);
            mlp.run(x, ws)
        });
        for (dst, row) in out
            .chunks_exact_mut(T * d)
            .zip(stripe.chunks_exact(2 * T * d))
        {
            for (t, r) in tmp.chunks_exact_mut(2 * d).enumerate() {
                r[..d].copy_from_slice(&row[t * d..(t + 1) * d]);
                r[d..].copy_from_slice(&row[(T + t) * d..(T + t + 1) * d]);
            }
            linear(&tmp, proj, dst, false);
        }
    }
    output
}
fn contract(w: &Weights, h: &[f32], slot: usize) -> Vec<f32> {
    let projection = w.pair("bottleneck.contract");
    let scale = &w.get("bottleneck.affine_scale")[slot * C..(slot + 1) * C];
    let shift = &w.get("bottleneck.affine_shift")[slot * C..(slot + 1) * C];
    let mut out = vec![0.; F * T * C];
    for (f, r) in out.chunks_exact_mut(T * C).enumerate() {
        let off = (f * K + slot) * T * C;
        linear(&h[off..off + T * C], projection, r, false);
        for sample in r.chunks_exact_mut(C) {
            for j in 0..C {
                sample[j] = sample[j] * scale[j] + shift[j]
            }
        }
    }
    out
}
pub fn separate(w: &Weights, input: &[Frame], mut tick: impl FnMut(f32)) -> Vec<Vec<Frame>> {
    let threads = crate::engine::worker_threads();
    let (x, skip0) = conv::down(w, &stft(input), 0);
    tick(0.01);
    let (encoded, skip1) = conv::down(w, &x, 1);
    drop(x);
    let mut h = expand(w, &encoded);
    drop(encoded);
    tick(0.03);
    for i in 0..12 {
        block(w, i, &mut h, threads, &mut |part| {
            tick(0.03 + 0.84 * (i as f32 + part) / 12.)
        });
    }
    let mut stems = Vec::with_capacity(K);
    for slot in 0..K {
        let z = contract(w, &h, slot);
        let y = fuse(w, &z, &skip1, 0, threads);
        drop(z);
        let a = conv::up(w, &y, 0, slot);
        drop(y);
        let b = fuse(w, &a, &skip0, 1, threads);
        drop(a);
        let spec = conv::up(w, &b, 1, slot);
        stems.push(istft(&spec));
        tick(0.87 + 0.13 * (slot + 1) as f32 / K as f32);
    }
    stems
}

#[cfg(test)]
mod tests;
