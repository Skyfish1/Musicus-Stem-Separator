//! Dettato probability maps to notes. Adapted from KobiMusic's two-voice decoder,
//! Apache-2.0. All frame offsets stay relative to the first input sample.
use super::*;
use half::f16;
pub(super) const KEYS: usize = 88;
pub(super) const WIDTH: usize = 368;
pub(super) const FRAMES: usize = 400;
pub(super) type Map = [f32; 6];
#[derive(Clone, Debug)]
pub(super) struct Candidate {
    pub on: f64,
    pub off: f64,
    pub pitch: u8,
    pub conf: f32,
    pub slot: usize,
}
impl Candidate {
    pub fn velocity(&self) -> u8 {
        (1. + 126. * (self.conf - 0.25) / 0.75)
            .round()
            .clamp(1., 127.) as u8
    }
}
pub(super) struct State {
    pub maps: Vec<Map>,
    pub frames: usize,
    den: Vec<f32>,
    weight: [f32; FRAMES],
    cursor: usize,
    rolling: Vec<f32>,
    live: [bool; KEYS],
    index: Vec<u32>,
    states: Vec<f16>,
}
impl State {
    pub fn new(frames: usize, repair: bool) -> Self {
        Self {
            maps: vec![[0.; 6]; frames * KEYS],
            frames,
            den: vec![0.; frames],
            weight: std::array::from_fn(|j| {
                ((std::f64::consts::PI * (j + 1) as f64 / (FRAMES + 1) as f64)
                    .sin()
                    .powi(2)) as f32
            }),
            cursor: 0,
            rolling: if repair {
                vec![0.; FRAMES * KEYS * WIDTH]
            } else {
                vec![]
            },
            live: [false; KEYS],
            index: if repair {
                vec![u32::MAX; frames * KEYS]
            } else {
                vec![]
            },
            states: vec![],
        }
    }
    /// Weighted hidden activations live for eight seconds. Only keys with a
    /// potential note need to survive for the evidence model's second pass.
    pub fn window(
        &mut self,
        center: usize,
        step: usize,
        maps: &[f32],
        hidden: &[f32],
    ) -> Result<()> {
        let start = center.saturating_sub(FRAMES / 2);
        let end = self.frames.min(center + FRAMES / 2);
        for t in start..end {
            let j = t + FRAMES / 2 - center;
            let gain = self.weight[j];
            self.den[t] += gain;
            let dest = &mut self.maps[t * KEYS..(t + 1) * KEYS];
            let src = &maps[j * KEYS * 6..(j + 1) * KEYS * 6];
            for (x, &y) in dest.as_flattened_mut().iter_mut().zip(src) {
                *x += y * gain;
            }
            if !self.rolling.is_empty() {
                let k = t % FRAMES * KEYS * WIDTH;
                let row = &mut self.rolling[k..k + KEYS * WIDTH];
                let a = j * KEYS * WIDTH;
                for (v, &f) in row.iter_mut().zip(&hidden[a..a + KEYS * WIDTH]) {
                    *v += gain * f;
                }
            }
        }
        let until = (center + step).saturating_sub(FRAMES / 2).min(self.frames);
        for t in self.cursor..until {
            if self.den[t] <= 0. {
                return Err("Uncovered MIDI frame.".into());
            }
            let scale = 1. / self.den[t];
            for key in 0..KEYS {
                let k = t * KEYS + key;
                for p in &mut self.maps[k] {
                    *p *= scale;
                }
                if self.rolling.is_empty() {
                    continue;
                }
                let map = self.maps[k];
                // Even before NMS, any viable start keeps its entire feature span.
                let possible = map[0] >= 0.25 || map[3] >= 0.30;
                self.live[key] |= possible;
                let off = (k % (KEYS * FRAMES)) * WIDTH;
                let block = &mut self.rolling[off..off + WIDTH];
                if self.live[key] {
                    self.index[k] = u32::try_from(self.states.len())?;
                    self.states.try_reserve(WIDTH)?;
                    self.states
                        .extend(block.iter().map(|&x| f16::from_f32(x * scale)));
                }
                block.fill(0.);
                if !possible && t > 0 {
                    let prev = self.maps[k - KEYS];
                    if map[1] < 0.4 && map[4] < 0.4 && prev[1] < 0.4 && prev[4] < 0.4 {
                        self.live[key] = false;
                    }
                }
            }
        }
        self.cursor = until;
        Ok(())
    }
    fn features_at(&self, t: usize, key: usize) -> Option<&[f16]> {
        let idx = self.index[t * KEYS + key];
        if idx == u32::MAX {
            return None;
        }
        self.states.get(idx as usize..idx as usize + WIDTH)
    }
    pub fn notes(&self) -> Vec<Candidate> {
        let n = self.frames;
        let mut all = vec![];
        if n == 0 {
            return all;
        }
        for key in 0..KEYS {
            for slot in 0..2 {
                let on = slot * 3;
                let off = on + 2;
                let get = |i: usize, m: usize| self.maps[i * KEYS + key][m];
                let peak = |t: usize, m: usize, th: f32| {
                    let p = get(t, m);
                    p >= th && (t == 0 || p > get(t - 1, m)) && (t + 1 >= n || p >= get(t + 1, m))
                };
                let refine = |t: usize, m: usize| {
                    let a = get(t.saturating_sub(1), m);
                    let c = get(t, m);
                    let b = get((t + 1).min(n - 1), m);
                    let d = 2. * (c - a.min(b));
                    t as f64
                        + if d <= 1e-6 {
                            0.
                        } else {
                            ((b - a) / d).clamp(-0.5, 0.5) as f64
                        }
                };
                let mut starts = (0..n)
                    .filter(|&i| peak(i, on, if slot == 0 { 0.25 } else { 0.30 }))
                    .collect::<Vec<_>>();
                starts.sort_by(|&a, &b| get(b, on).total_cmp(&get(a, on)));
                let mut taken = vec![false; n];
                starts.retain(|&t| {
                    if taken[t] {
                        return false;
                    }
                    taken[t.saturating_sub(3)..(t + 4).min(n)].fill(true);
                    true
                });
                starts.sort_unstable();
                for (j, &t) in starts.iter().enumerate() {
                    let next = starts.get(j + 1).copied().unwrap_or(n);
                    let lo = (t + 1..n.min(next + 1))
                        .find(|&i| get(i, on + 1) < 0.4 && (i + 1 == n || get(i + 1, on + 1) < 0.4))
                        .unwrap_or(n);
                    let end = (t + 2..n.min(lo.min(next) + 1)).find(|&i| peak(i, off, 0.3));
                    let a = refine(t, on);
                    let b = if let Some(q) = end {
                        refine(q, off)
                    } else if lo <= next {
                        lo as f64 - 0.5
                    } else {
                        refine(next, on)
                    };
                    all.push(Candidate {
                        on: a * 0.02,
                        off: b.max(a + 1.) * 0.02,
                        slot,
                        conf: get(t, on),
                        pitch: (key + 21) as u8,
                    });
                }
            }
        }
        all.sort_by(|a, b| {
            a.on.total_cmp(&b.on)
                .then(a.off.total_cmp(&b.off))
                .then(a.pitch.cmp(&b.pitch))
        });
        all
    }

    pub fn evidence(&self, note: &Candidate, out: &mut [f32]) {
        assert_eq!(out.len(), 769);
        let key = (note.pitch - 21) as usize;
        let a = ((note.on * 50.).round_ties_even() as usize).min(self.frames - 1);
        let b = ((note.off * 50.).round_ties_even() as usize).clamp(a + 1, self.frames);
        let span = b - a;
        let own = note.slot * 3;
        let other = 3 - own;
        let at = |t: usize, m: usize| self.maps[t.min(self.frames - 1) * KEYS + key][m];
        let before = |offset: isize| a.saturating_add_signed(offset);
        for (j, k) in (-2..=2).enumerate() {
            out[j] = at(before(k), own)
        }
        for j in 0..8 {
            out[5 + j] = at(a + j * span / 8, own + 1);
        }
        for (j, k) in [1, 3, 6, 12].into_iter().enumerate() {
            out[13 + j] = at(b - 1 + k, own + 1)
        }
        out[17] = (a.saturating_sub(5)..a)
            .map(|t| at(t, own + 1))
            .fold(0., f32::max);
        for t in a + 1..(b + 12).min(self.frames) {
            let p = at(t, own + 2);
            if p > out[18] {
                out[18] = p;
                out[19] = ((t - a) as f32 / span as f32).min(2.);
            }
        }
        out[20] = at(b - 1, own + 2);
        out[21] = (-1..=1).map(|t| at(before(t), other)).fold(0., f32::max);
        out[22] = at(a, other + 1);
        out[23] = (0..4).map(|j| at(a + j * span / 4, other + 1)).sum::<f32>() / 4.;
        out[24] = note.slot as f32;
        for (i, offset) in [-1isize, 1, -12, 12, 19, 24].into_iter().enumerate() {
            let k = key.wrapping_add_signed(offset);
            if k < KEYS {
                out[25 + i] = (-1..=1)
                    .map(|t| self.maps[before(t).min(self.frames - 1) * KEYS + k][0])
                    .fold(0., f32::max)
            }
        }
        let mut initial = [0f32; WIDTH];
        let mut average = [0f32; WIDTH];
        for t in a..b {
            if let Some(row) = self.features_at(t, key) {
                for (d, &value) in row.iter().enumerate() {
                    let f = value.to_f32();
                    if t == a {
                        initial[d] = f
                    }
                    average[d] += f
                }
            }
        }
        for x in &mut average {
            *x /= span as f32
        }
        for (j, row) in [initial, average].iter().enumerate() {
            let mean = row.iter().sum::<f32>() / WIDTH as f32;
            let sd =
                (row.iter().map(|x| (*x - mean).powi(2)).sum::<f32>() / WIDTH as f32).sqrt() + 1e-6;
            out[31 + j] = sd.ln();
            for (i, x) in row.iter().enumerate() {
                out[33 + j * WIDTH + i] =
                    (((x - mean) / sd).clamp(-3.96, 3.96) * 32.).round_ties_even() / 32.;
            }
        }
        for x in &mut out[..33] {
            *x = f16::from_f32(*x).to_f32();
        }
    }
}
