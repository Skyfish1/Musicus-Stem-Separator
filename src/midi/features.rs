//! Front ends adapted to Rust from KobiMusic Dettato 2.0.1 (Apache 2.0).
//! Centered Hann spectra with zero padding and sparse triangular filter banks.
use crate::RATE;
use half::f16;
use rustfft::{Fft, FftPlanner, num_complex::Complex32};
use std::{
    f64::consts::{PI, TAU},
    sync::Arc,
};
const SR: usize = 16_000;
const HOP: usize = 160;
const N_BINS: usize = 288;
const SHIFTS: [usize; 8] = [0, 36, 72, 93, 108, 120, 129, 137];
const TAPS: usize = 600;
// Kaiser-windowed sinc with the same pass band as the 16 kHz training input.
fn bessel0(x: f64) -> f64 {
    let mut sum = 1.;
    let mut v = 1.;
    for i in 1..=34 {
        v *= (x / (2. * i as f64)).powi(2);
        sum += v;
        if v < 1e-14 * sum {
            break;
        }
    }
    sum
}
type Filter = Vec<(usize, f32)>;

pub fn mono16(signal: &[f32], speed: f64) -> Vec<f32> {
    let ratio = RATE as f64 * speed / SR as f64;
    let n = (signal.len() as f64 / ratio).round() as usize;
    let cutoff = 0.956843 / ratio;
    let beta = 15.74;
    let div = bessel0(beta);
    let steps = if speed == 1. { 160 } else { 1024 };
    let bank: Vec<[f32; TAPS]> = (0..steps)
        .map(|i| {
            let mut taps = [0.; TAPS];
            let mut sum = 0.;
            for (j, y) in taps.iter_mut().enumerate() {
                let x = j as f64 - (TAPS / 2 - 1) as f64 - i as f64 / steps as f64;
                let z = x * 2. / TAPS as f64;
                let sinc = if x.abs() < 1e-10 {
                    cutoff
                } else {
                    (PI * x * cutoff).sin() / (PI * x)
                };
                let a = bessel0(beta * (1. - z * z).max(0.).sqrt()) / div * sinc;
                sum += a;
                *y = a as f32;
            }
            for t in &mut taps {
                *t /= sum as f32
            }
            taps
        })
        .collect();
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let stamp = (i as f64 * ratio * steps as f64).round() as usize;
        let offset = (stamp / steps) as isize - (TAPS / 2 - 1) as isize;
        let table = &bank[stamp % steps];
        let mut lanes = [0f32; 8];
        if offset >= 0 && offset as usize + TAPS <= signal.len() {
            let seq = &signal[offset as usize..offset as usize + TAPS];
            for k in (0..TAPS).step_by(8) {
                for j in 0..8 {
                    lanes[j] += seq[k + j] * table[k + j]
                }
            }
        } else {
            for (j, &t) in table.iter().enumerate() {
                if let Some(&x) = signal.get((offset + j as isize) as usize) {
                    lanes[0] += x * t
                }
            }
        }
        out.push(lanes.iter().sum());
    }
    out
}
struct Spec {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    bins: Vec<Complex32>,
    scratch: Vec<Complex32>,
    power: Vec<f32>,
}
impl Spec {
    fn new(n: usize, periodic: bool) -> Self {
        let fft = FftPlanner::new().plan_fft_forward(n);
        let scratch = vec![Complex32::default(); fft.get_inplace_scratch_len()];
        let denom = (n - usize::from(!periodic)) as f64;
        Self {
            fft,
            scratch,
            bins: vec![Complex32::default(); n],
            power: vec![0.; n / 2 + 1],
            window: (0..n)
                .map(|i| (0.5 - 0.5 * (TAU * i as f64 / denom).cos()) as f32)
                .collect(),
        }
    }
    fn spectrum(&mut self, signal: &[f32], pos: usize) -> &[f32] {
        let start = pos.wrapping_sub(self.window.len() / 2);
        for (i, (z, &w)) in self.bins.iter_mut().zip(&self.window).enumerate() {
            *z = Complex32::new(
                signal.get(start.wrapping_add(i)).copied().unwrap_or(0.) * w,
                0.,
            );
        }
        self.fft
            .process_with_scratch(&mut self.bins, &mut self.scratch);
        for (p, z) in self.power.iter_mut().zip(&self.bins) {
            *p = z.norm_sqr()
        }
        &self.power
    }
}
fn triangle(n: usize, spacing: f64, lo: f64, mid: f64, hi: f64, scale: Option<f64>) -> Filter {
    let mut v: Filter = ((lo / spacing).floor() as usize
        ..=((hi / spacing).ceil() as usize).min(n / 2))
        .filter_map(|j| {
            let f = j as f64 * spacing;
            let x = ((f - lo) / (mid - lo)).min((hi - f) / (hi - mid));
            (x > 0.).then_some((j, x as f32))
        })
        .collect();
    let sum = v.iter().map(|x| x.1).sum::<f32>();
    if sum > 0. {
        let gain = scale.map_or_else(|| sum.recip(), |s| s as f32);
        for pair in &mut v {
            pair.1 *= gain
        }
    }
    v
}
fn hcqt_bank(n: usize, bins: usize, low: f64) -> Vec<Filter> {
    let step = SR as f64 / n as f64;
    let r = 2f64.powf(1. / 36.);
    (0..bins)
        .map(|k| {
            let hz = low * 2f64.powf(k as f64 / 36.);
            let width = (hz * (r - 1. / r) * 0.5).max(step);
            triangle(n, step, hz - width, hz, hz + width, None)
        })
        .collect()
}
fn mel(n: usize, sr: usize, count: usize, start: f64, end: f64) -> Vec<Filter> {
    let m = |hz: f64| (1. + hz / 700.).log10();
    let points = (0..count + 2)
        .map(|k| {
            700. * (10f64.powf(m(start) + (m(end) - m(start)) * k as f64 / (count + 1) as f64) - 1.)
        })
        .collect::<Vec<_>>();
    points
        .windows(3)
        .map(|a| {
            triangle(
                n,
                sr as f64 / (n / 2 * 2) as f64,
                a[0],
                a[1],
                a[2],
                Some(2. / (a[2] - a[0])),
            )
        })
        .collect()
}
fn concert() -> Vec<Filter> {
    let s = 16000. / 6144.;
    let h = |k: i32| 36.708 * 2f64.powf(k as f64 / 24.);
    (0..120)
        .map(|k| {
            let mut f = triangle(6144, s, h(k - 1), h(k), h(k + 1), Some(1.));
            let sum = f.iter().map(|x| x.1).sum::<f32>();
            if sum < 1. {
                let j = h(k) / s;
                let t = j.fract() as f32;
                vec![(j as usize, 1. - t), (j as usize + 1, t)]
            } else {
                for a in &mut f {
                    a.1 /= sum
                }
                f
            }
        })
        .collect()
}
fn band(p: &[f32], filter: &Filter) -> f32 {
    (filter.iter().map(|&(j, a)| a * p[j]).sum::<f32>() + 1e-5).ln()
}
pub struct Front {
    long: Spec,
    short: Spec,
    high: Vec<Filter>,
    plain: Vec<Filter>,
    audio: Vec<f32>,
    pub features: Vec<f32>,
}
impl Front {
    pub fn new() -> Self {
        Self {
            long: Spec::new(2048, true),
            short: Spec::new(512, true),
            high: hcqt_bank(2048, 425, 13.75),
            plain: hcqt_bank(512, 288, 27.5),
            audio: vec![0.; 8 * SR],
            features: vec![0.; 9 * 800 * N_BINS],
        }
    }
    /// Features at every 10 ms, clipped at each independent eight-second window.
    pub fn fill(&mut self, signal: &[f32], start: isize) {
        self.audio.fill(0.);
        let offset = (-start).max(0) as usize;
        let src = start.max(0) as usize;
        let len = (self.audio.len() - offset).min(signal.len().saturating_sub(src));
        if len > 0 {
            self.audio[offset..offset + len].copy_from_slice(&signal[src..src + len]);
        }
        let mut v = [0f32; 425];
        for frame in 0..800 {
            let p = self.long.spectrum(&self.audio, frame * HOP);
            for (x, f) in v.iter_mut().zip(&self.high) {
                *x = band(p, f)
            }
            for (lane, &shift) in SHIFTS.iter().enumerate() {
                let k = (lane * 800 + frame) * N_BINS;
                self.features[k..k + N_BINS].copy_from_slice(&v[shift..shift + N_BINS]);
            }
            let p = self.short.spectrum(&self.audio, frame * HOP);
            let k = (8 * 800 + frame) * N_BINS;
            for (x, f) in self.features[k..k + N_BINS].iter_mut().zip(&self.plain) {
                *x = band(p, f)
            }
        }
    }
}
pub fn drum_features(x: &[f32]) -> Vec<f32> {
    let rms = (x.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>() / x.len() as f64).sqrt();
    let gain = (10f64.powf(-18. / 20.) / (rms + 1e-9)) as f32;
    let full = x.iter().map(|&v| v * gain).collect::<Vec<_>>();
    let low = mono16(&full, 1.);
    let t = low.len() / HOP / 2 * 2;
    let mut data = vec![0.; t * 280];
    for (offset, fft, hop, audio, filters) in [
        (0, 512, HOP, &low, mel(512, SR, 128, 20., 7800.)),
        (128, 1411, 441, &full, mel(1411, RATE, 32, 7800., 20000.)),
        (160, 6144, HOP, &low, concert()),
    ] {
        let mut fft = Spec::new(fft, true);
        for (i, row) in data.chunks_exact_mut(280).enumerate() {
            let p = fft.spectrum(audio, i * hop);
            for (x, f) in row[offset..].iter_mut().zip(&filters) {
                *x = f16::from_f32(band(p, f)).to_f32()
            }
        }
    }
    data
}

/// Circular residual pitch estimate in cents relative to A440.
/// Dettato applies this only to clearly detuned recordings.
pub fn tuning(x: &[f32]) -> (f64, f64) {
    const N: usize = 8192;
    if x.len() < N {
        return (0., 0.);
    }
    let low = 1200. * (65f64 / 440.).log2();
    let high = 1200. * (1000f64 / 440.).log2();
    let n = ((high - low) / 5.).ceil() as usize;
    let mut fft = Spec::new(N, false);
    let mut salience = vec![0f32; n];
    let mut spec = vec![0f32; N / 2 + 1];
    let mut cx = 0f64;
    let mut cy = 0f64;
    let mut total = 0f64;
    let harmonics = (0..n)
        .map(|i| {
            let k0 = 65. * 2f64.powf(i as f64 / 240.) * N as f64 / SR as f64;
            std::array::from_fn::<_, 6, _>(|h| {
                let b = k0 * (h + 1) as f64;
                (b as usize, b.fract() as f32, 0.85f32.powi(h as i32))
            })
        })
        .collect::<Vec<_>>();
    for t in (0..=x.len() - N).step_by(1024) {
        for (s, p) in spec.iter_mut().zip(fft.spectrum(x, t + N / 2)) {
            *s = p.sqrt().sqrt();
        }
        for (value, hs) in salience.iter_mut().zip(&harmonics) {
            *value = hs
                .iter()
                .map(|&(j, f, w)| w * ((1. - f) * spec[j] + f * spec[j + 1]))
                .sum::<f32>();
        }
        let threshold = salience.iter().copied().fold(0., f32::max) * 0.5;
        for (i, v) in salience.windows(3).enumerate() {
            let (a, b, c) = (v[0], v[1], v[2]);
            if b <= a || b < c || b <= threshold {
                continue;
            }
            let dx = (0.5 * (a - c) / (a - 2. * b + c - 1e-12)).clamp(-1., 1.);
            let angle = TAU * (low + 5. * (i as f64 + 1. + dx as f64)) / 100.;
            cx += angle.cos() * b as f64;
            cy += angle.sin() * b as f64;
            total += b as f64;
        }
    }
    if total < 1e-8 {
        return (0., 0.);
    }
    (cy.atan2(cx) * 100. / TAU, cx.hypot(cy) / total)
}
