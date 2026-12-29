//! FIS-RoPE, scaled dot-product attention and feed-forward layers.
//! Port of Meta DeFormer-M, modified for native bounded-memory inference.
use super::{Row, Weights, math::*};

pub(super) struct Attention<'a> {
    width: usize,
    length: usize,
    head: usize,
    norm: Row<'a>,
    qkv: Row<'a>,
    output: Row<'a>,
    qscale: &'a [f32],
    kscale: &'a [f32],
    cos: Vec<f32>,
    sin: Vec<f32>,
}
impl<'a> Attention<'a> {
    pub(super) fn new(model: &'a Weights, prefix: &str, streams: usize, tokens: usize) -> Self {
        let norm = model.pair(&format!("{prefix}.norm"));
        let prefix = format!("{prefix}.attn");
        let qscale = model.get(&format!("{prefix}.q_norm.scale"));
        let kscale = model.get(&format!("{prefix}.k_norm.scale"));
        let width = norm.0.len();
        let length = streams * tokens;
        let head = qscale.len();
        let mut cos = Vec::with_capacity(length * head / 2);
        let mut sin = Vec::with_capacity(length * head / 2);
        for pos in 0..length {
            for id in [pos, pos % tokens] {
                for j in 0..head / 4 {
                    let inv = 10_000f32.powf((4 * j) as f32 / head as f32).recip();
                    let (s, c) = (id as f32 * inv).sin_cos();
                    cos.push(c);
                    sin.push(s);
                }
            }
        }
        Self {
            width,
            length,
            head,
            norm,
            qkv: model.pair(&format!("{prefix}.qkv")),
            output: model.pair(&format!("{prefix}.out")),
            qscale,
            kscale,
            cos,
            sin,
        }
    }

    /// Run one independent frequency row or one time slice, always across all slots.
    pub(super) fn run(&self, x: &mut [f32], work: &mut Work) {
        let d = self.width;
        let h = self.head;
        let t = self.length;
        assert_eq!(d * t, x.len());
        work.a.resize(d * t, 0.);
        work.b.resize(d * t * 3, 0.);
        norm(x, &mut work.a, self.norm, 1);
        linear(&work.a, self.qkv, &mut work.b, false);
        let tile = t.min(128);
        work.qkv.resize(h * t * 4, 0.);
        work.scores.resize(tile * t, 0.);
        let (q, kv) = work.qkv.split_at_mut(h * t);
        let (k, vout) = kv.split_at_mut(h * t);
        let (v, output) = vout.split_at_mut(h * t);
        for ch in (0..d).step_by(h) {
            for (i, src) in work.b.chunks_exact(d * 3).enumerate() {
                let range = i * h..(i + 1) * h;
                let cs = &self.cos[i * h / 2..(i + 1) * h / 2];
                let sn = &self.sin[i * h / 2..(i + 1) * h / 2];
                let rot = |a: &[f32], scale: &[f32], r: &mut [f32]| {
                    let rms = rms_inverse(a);
                    for j in 0..h / 2 {
                        let u = a[2 * j] * rms * scale[2 * j];
                        let w = a[2 * j + 1] * rms * scale[2 * j + 1];
                        r[2 * j] = u * cs[j] - w * sn[j];
                        r[2 * j + 1] = w * cs[j] + u * sn[j];
                    }
                };
                rot(&src[ch..ch + h], self.qscale, &mut q[range.clone()]);
                rot(&src[d + ch..d + ch + h], self.kscale, &mut k[range.clone()]);
                v[range].copy_from_slice(&src[2 * d + ch..2 * d + ch + h]);
            }
            for (query, proj) in q.chunks(tile * h).zip(output.chunks_mut(tile * h)) {
                let rows = query.len() / h;
                let scores = &mut work.scores[..rows * t];
                mat(query, k, scores, h, true, (h as f32).sqrt().recip(), 0.);
                softmax(scores, t);
                mat(scores, v, proj, t, false, 1., 0.);
            }
            for (r, s) in work.a.chunks_exact_mut(d).zip(output.chunks_exact(h)) {
                r[ch..ch + h].copy_from_slice(s);
            }
        }
        linear(&work.a, self.output, x, true);
    }
}

#[derive(Default)]
pub(super) struct Work {
    a: Vec<f32>,
    b: Vec<f32>,
    qkv: Vec<f32>,
    scores: Vec<f32>,
}

pub(super) struct Mlp<'a> {
    norm: Row<'a>,
    l1: Row<'a>,
    l2: Row<'a>,
}
impl<'a> Mlp<'a> {
    pub(super) fn new(w: &'a Weights, prefix: &str) -> Self {
        Self {
            norm: w.pair(&format!("{prefix}.norm")),
            l1: w.pair(&format!("{prefix}.mlp.0")),
            l2: w.pair(&format!("{prefix}.mlp.2")),
        }
    }
    pub(super) fn run(&self, x: &mut [f32], work: &mut Work) {
        let d = self.norm.0.len();
        for row in x.chunks_mut(d * 1024) {
            work.a.resize(row.len(), 0.);
            work.b.resize(row.len() / d * self.l1.1.len(), 0.);
            norm(row, &mut work.a, self.norm, 1);
            linear(&work.a, self.l1, &mut work.b, false);
            gelu(&mut work.b);
            linear(&work.b, self.l2, row, true);
        }
    }
}
pub(super) fn parallel(
    x: &mut [f32],
    row: usize,
    threads: usize,
    op: impl Fn(&mut [f32], &mut Work) + Sync,
) {
    let batch = (x.len() / row).div_ceil(threads).max(1);
    assert_eq!(x.len() % row, 0);
    if threads == 1 {
        let mut ws = Work::default();
        for r in x.chunks_exact_mut(row) {
            op(r, &mut ws)
        }
        return;
    }
    std::thread::scope(|scope| {
        let op = &op;
        for group in x.chunks_mut(batch * row) {
            scope.spawn(move || {
                let mut ws = Work::default();
                for r in group.chunks_exact_mut(row) {
                    op(r, &mut ws)
                }
            });
        }
    });
}
