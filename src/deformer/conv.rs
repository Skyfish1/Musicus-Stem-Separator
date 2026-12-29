//! Native band-split convolution, using contiguous [frequency, time, channel] buffers.
//! Adapted from the DeFormer sparse encoder and decoder by Meta.
use super::{T, Weights, math::*};

pub(super) const SPECS: [([usize; 3], [usize; 3]); 2] = [
    ([359, 803, 887], [359, 201, 56]),
    ([108, 242, 266], [108, 61, 17]),
];
const KERNEL: [usize; 3] = [3, 4, 16];
const STRIDE: [usize; 3] = [1, 4, 16];

fn rearrange(w: &[f32], cols: usize, k: usize) -> Vec<f32> {
    // [out, in, k] -> [out, k, in]. Also used for the transposed convolutions.
    let mut r = vec![0.; w.len()];
    for (src, dst) in w.chunks_exact(cols * k).zip(r.chunks_exact_mut(cols * k)) {
        for c in 0..cols {
            for i in 0..k {
                dst[i * cols + c] = src[c * k + i];
            }
        }
    }
    r
}
fn gated(weights: &Weights, x: &mut [f32], prefix: &str, c: usize) {
    let h = c / 4;
    let n1 = weights.pair(&format!("{prefix}.norm_in"));
    let (w, b) = weights.pair(&format!("{prefix}.expand"));
    let w = rearrange(w, c, 3);
    let (wd, bd) = weights.pair(&format!("{prefix}.depthwise"));
    let n2 = weights.pair(&format!("{prefix}.norm_hidden"));
    let pr = weights.pair(&format!("{prefix}.project"));
    let mut normalized = Vec::new();
    let mut patch = Vec::new();
    let mut expanded = Vec::new();
    let mut hidden = Vec::new();
    let mut gated = Vec::new();
    for block in x.chunks_mut(T * c * 12) {
        let samples = block.len() / c;
        normalized.resize(block.len(), 0.);
        norm(block, &mut normalized, n1, T);
        patch.resize(samples * 3 * c, 0.);
        for (src, dst) in normalized
            .chunks_exact(c * T)
            .zip(patch.chunks_exact_mut(c * T * 3))
        {
            for (t, r) in dst.chunks_exact_mut(3 * c).enumerate() {
                let start = t.saturating_sub(1) * c;
                let end = ((t + 2).min(T)) * c;
                let offset = if t == 0 { c } else { 0 };
                r[offset..offset + end - start].copy_from_slice(&src[start..end]);
            }
        }
        expanded.resize(samples * h * 2, 0.);
        hidden.resize(samples * h, 0.);
        gated.resize(samples * h, 0.);
        linear(&patch, (&w, b), &mut expanded, false);
        for (g, r) in gated.chunks_exact_mut(h).zip(expanded.chunks_exact(2 * h)) {
            for i in 0..h {
                g[i] = -r[i + h]
            }
        }
        exp(&mut gated);
        for (g, r) in gated.chunks_exact_mut(h).zip(expanded.chunks_exact(2 * h)) {
            for i in 0..h {
                g[i] = r[i] / (g[i] + 1.);
            }
        }
        for (src, dst) in gated
            .chunks_exact(h * T)
            .zip(hidden.chunks_exact_mut(h * T))
        {
            for t in 0..T {
                for i in 0..h {
                    let mut v = bd[i] + src[t * h + i] * wd[3 * i + 1];
                    if t > 0 {
                        v += src[(t - 1) * h + i] * wd[3 * i];
                    }
                    if t + 1 < T {
                        v += src[(t + 1) * h + i] * wd[3 * i + 2];
                    }
                    dst[t * h + i] = v;
                }
            }
        }
        norm(&hidden, &mut gated, n2, T);
        for (v, &s) in hidden.iter_mut().zip(&gated) {
            *v = -s;
        }
        exp(&mut hidden);
        for (v, &s) in gated.iter_mut().zip(&hidden) {
            *v /= 1. + s;
        }
        linear(&gated, pr, block, true);
    }
}

pub(super) fn down(w: &Weights, x: &[f32], level: usize) -> (Vec<f32>, Vec<f32>) {
    let (input, output) = SPECS[level];
    let (ci, co) = [(4, 256), (256, 768)][level];
    let mut skip = Vec::with_capacity(output.iter().sum::<usize>() * T * co);
    let lanes = super::lanes();
    let mut offset = 0;
    for band in 0..3 {
        let (nf, no, k, s) = (input[band], output[band], KERNEL[band], STRIDE[band]);
        let pad = ((no - 1) * s + k - nf) / 2;
        let (weight, bias) = w.pair(&format!("encoder.{level}.band_convs.{band}"));
        let weight = rearrange(weight, ci, k);
        let mut buf = vec![0.; no * T * co];
        super::parallel_rows(&mut buf, 8 * T * co, lanes, |start, rows| {
            let mut temp = vec![0.; 8 * T * ci * k];
            for (i, block) in rows.chunks_mut(8 * T * co).enumerate() {
                let i = start + i;
                let z = &mut temp[..block.len() / co * ci * k];
                z.fill(0.);
                for (r, row) in z.chunks_exact_mut(T * ci * k).enumerate() {
                    for j in 0..k {
                        let idx = (i * 8 + r) * s + j;
                        if idx < pad || idx >= nf + pad {
                            continue;
                        }
                        let begin = (offset + idx - pad) * T * ci;
                        let src = &x[begin..begin + T * ci];
                        for (a, b) in src.chunks_exact(ci).zip(row.chunks_exact_mut(ci * k)) {
                            b[j * ci..(j + 1) * ci].copy_from_slice(a);
                        }
                    }
                }
                linear(z, (&weight, bias), block, false);
            }
        });
        super::parallel_rows(&mut buf, 12 * T * co, lanes, |_, rows| {
            for j in 0..3 - band {
                gated(
                    w,
                    rows,
                    &format!("encoder.{level}.band_mixers.{band}.layers.{j}"),
                    co,
                )
            }
            gelu(rows);
        });
        skip.extend_from_slice(&buf);
        offset += nf;
    }
    let (weight, bias) = w.pair(&format!("encoder.{level}.merge"));
    let weight = rearrange(weight, co, 9);
    let mut out = vec![0.; skip.len()];
    super::parallel_rows(&mut out, 4 * T * co, lanes, |start, rows| {
        let mut tmp = vec![0.; T * co * 9 * 4];
        let size = output.iter().sum::<usize>();
        for (i, block) in rows.chunks_mut(T * co * 4).enumerate() {
            let i = start + i;
            let z = &mut tmp[..block.len() * 9];
            z.fill(0.);
            for (j, row) in z.chunks_exact_mut(T * co * 9).enumerate() {
                for k in 0..3 {
                    let f = i * 4 + j + k;
                    if f == 0 || f > size {
                        continue;
                    }
                    let src = &skip[(f - 1) * T * co..f * T * co];
                    for (t, dst) in row.chunks_exact_mut(9 * co).enumerate() {
                        let a = t.saturating_sub(1) * co;
                        let b = (t + 2).min(T) * co;
                        let off = (3 * k + usize::from(t == 0)) * co;
                        dst[off..off + b - a].copy_from_slice(&src[a..b]);
                    }
                }
            }
            linear(z, (&weight, bias), block, false);
        }
    });
    (out, skip)
}

pub(super) fn up(w: &Weights, x: &[f32], level: usize, slot: usize) -> Vec<f32> {
    let (out_bins, in_bins) = SPECS[1 - level];
    let (ci, co) = [(768, 256), (256, 4)][level];
    let mut out = vec![0.; out_bins.iter().sum::<usize>() * T * co];
    let prefix = if level == 0 {
        "upsamplers.0".to_string()
    } else {
        format!("upsamplers.1.slots.{slot}")
    };
    let (mut offset, mut pos) = (0, 0);
    for band in 0..3 {
        let (nf, no, k, s) = (in_bins[band], out_bins[band], KERNEL[band], STRIDE[band]);
        let trim = ((nf - 1) * s + k - no) / 2;
        let (weight, bias) = w.pair(&format!("{prefix}.band_convs.{band}"));
        let weight = rearrange(weight, co, k);
        let src = &x[offset..offset + nf * T * ci];
        let dest = &mut out[pos..pos + no * T * co];
        let mut proj = vec![0.; k * T * co * 8];
        for (b, block) in src.chunks(T * ci * 8).enumerate() {
            let tmp = &mut proj[..block.len() / ci * k * co];
            mat(block, &weight, tmp, ci, false, 1., 0.);
            for (j, row) in tmp.chunks_exact(T * k * co).enumerate() {
                for h in 0..k {
                    let target = (b * 8 + j) * s + h;
                    if target < trim || target >= no + trim {
                        continue;
                    }
                    let dst = &mut dest[(target - trim) * T * co..(target - trim + 1) * T * co];
                    for (r, v) in dst.chunks_exact_mut(co).zip(row.chunks_exact(co * k)) {
                        for (a, &s) in r.iter_mut().zip(&v[h * co..(h + 1) * co]) {
                            *a += s;
                        }
                    }
                }
            }
        }
        add_bias(dest, bias);
        offset += nf * T * ci;
        pos += no * T * co;
    }
    out
}
