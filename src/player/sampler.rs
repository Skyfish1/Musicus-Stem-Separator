//! Playback-only sample rack. Prepare the score outside the audio callback.
//! Positions, envelopes and seeks are functions of the original 44.1 kHz clock.
use crate::{
    MAX_TRACKS, RATE, Session,
    midi::{Note, Part, Route},
};
use std::sync::LazyLock;

#[derive(Clone, Copy)]
struct Take {
    key: f32,
    layer: u8,
    pcm: &'static [u8],
}
impl Take {
    #[inline]
    fn at(self, pos: f64) -> f32 {
        let i = pos as usize * 2;
        let Some(&[a, b, c, d]) = self.pcm.get(i..).and_then(|s| s.first_chunk::<4>()) else {
            return 0.;
        };
        let x = i16::from_le_bytes([a, b]) as f32;
        let y = i16::from_le_bytes([c, d]) as f32;
        (x + (y - x) * pos.fract() as f32) / 32768.
    }
}
static BANK: LazyLock<[Vec<Take>; 13]> = LazyLock::new(|| {
    let mut bank: [Vec<Take>; 13] = std::array::from_fn(|_| vec![]);
    let mut data = include_bytes!("../../assets/preview.pcm").as_slice();
    while !data.is_empty() {
        let kind = data[0] as usize;
        let layer = data[1];
        let key = f32::from_le_bytes(data[2..6].try_into().unwrap());
        let size = u32::from_le_bytes(data[6..10].try_into().unwrap()) as usize;
        let (pcm, rest) = data[10..].split_at(2 * size);
        bank[kind].push(Take { key, layer, pcm });
        data = rest;
    }
    bank
});
/// Keep a GM kit intelligible even when its exact articulation isn't sampled.
fn drum(key: u8) -> (u8, f64, f32) {
    match key {
        35 | 36 => (36, if key == 36 { 1. } else { 0.9 }, 1.25),
        37 => (37, 1., 0.83),
        38 | 40 => (38, if key == 38 { 1. } else { 1.08 }, 0.95),
        39 => (38, 1.16, 0.92),
        41 | 43 => (41, if key == 41 { 1. } else { 1.1 }, 0.9),
        45 | 47 | 50 => (key, 1., 0.83),
        48 => (47, 1.09, 0.83),
        42 | 44 => (42, if key == 42 { 1. } else { 0.92 }, 0.52),
        46 => (46, 1., 0.44),
        49 | 52 | 55 | 57 => (49, 1., 0.5),
        51 | 53 | 59 => (49, 1.19, 0.42),
        54 => (54, 1., 0.65),
        56 => (56, 1., 0.68),
        60..=66 => (64, 2f64.powf((key as f64 - 64.) / 12.), 0.75),
        69 | 70 | 73 | 74 | 82 => (70, 1., 0.52),
        _ => (37, 1.14, 0.64),
    }
}
struct Voice {
    track: usize,
    start: usize,
    end: usize,
    stop: usize,
    release: f32,
    rate: f64,
    sample: Take,
    close: Option<Take>,
    volume: f32,
    pan: [f32; 2],
}
impl Voice {
    fn new(track: usize, part: &Part, n: &Note, volume: f32) -> Self {
        let velocity = n.velocity as f32 / 127.;
        let (sample, close, rate, weight, hold, tail) = if part.route == Route::Drums {
            let (key, speed, weight) = drum(n.pitch);
            let layer = u8::from(n.velocity >= 88);
            let take = |idx: usize| {
                BANK[idx]
                    .iter()
                    .find(|s| s.key == key as f32 && s.layer == layer)
                    .copied()
            };
            let close = if key == 36 {
                take(11)
            } else if key == 38 {
                take(12)
            } else {
                None
            };
            let hold = match key {
                42 => 0.060,
                46 => 0.25,
                49 => 1.25,
                36 => 0.34,
                _ => 0.26,
            };
            let release = if key == 49 { 0.5 } else { 0.14 };
            (
                take(10).unwrap(),
                close,
                speed,
                weight,
                (hold * RATE as f32) as usize,
                release,
            )
        } else {
            let (kind, weight, tail) = match part.program {
                8..=15 => (8, 0.51, 0.26),
                24..=26 => (4, 0.61, 0.14),
                27..=31 | 104 => (3, 0.58, 0.11),
                32..=39 => (1, 0.82, 0.057),
                40..=51 | 88..=95 => (5, 0.48, 0.27),
                56..=63 => (6, 0.49, 0.13),
                64..=79 => (7, 0.48, 0.14),
                96..=103 => (9, 0.41, 0.3),
                _ => (0, 0.58, 0.19),
            };
            let layer = u8::from(kind == 0 && n.velocity >= 88);
            let sample = *BANK[kind]
                .iter()
                .filter(|v| v.layer == layer)
                .min_by(|a, b| {
                    (a.key - n.pitch as f32)
                        .abs()
                        .total_cmp(&(b.key - n.pitch as f32).abs())
                })
                .unwrap();
            let rate = 2f64.powf((n.pitch as f64 - sample.key as f64) / 12.);
            (sample, None, rate, weight, n.end - n.start, tail)
        };
        let rate = rate * 32_000. / RATE as f64;
        let end = n.start + hold;
        let release = (tail * RATE as f32) as usize;
        let duration = ((sample.pcm.len() / 2) as f64 / rate) as usize;
        let stop = (end + release).min(n.start + duration);
        let pan = if part.route == Route::Drums || part.program == 33 {
            0.
        } else {
            ((track * 7) % 11) as f32 * 0.025 - 0.125
        };
        Self {
            track,
            start: n.start,
            end,
            stop,
            release: 1. / release as f32,
            rate,
            sample,
            close,
            volume: volume * weight * velocity.powf(1.35),
            pan: [1. - pan, 1. + pan],
        }
    }
    #[inline]
    fn at(&self, pos: f64) -> f32 {
        let frame = pos - self.start as f64;
        let x = frame * self.rate;
        let mut y = self.sample.at(x);
        if let Some(mic) = self.close {
            y = y * 0.46 + mic.at(x) * 0.82
        }
        let release = ((pos - self.end as f64) as f32 * self.release).clamp(0., 1.);
        let attack = (frame as f32 / 48.).min(1.);
        let fade = ((self.stop as f64 - pos) as f32 / 110.).clamp(0., 1.);
        let gain = attack * fade * (1. - release).powi(2) * self.volume;
        y * gain
    }
}
const VOICES: usize = 192;
#[derive(Default)]
pub(super) struct Score {
    voices: Vec<Voice>,
    running: Vec<usize>,
    next: usize,
    last: Option<f64>,
    latest: Vec<usize>,
}
impl Score {
    pub fn new(song: &Session) -> Self {
        if !song.has_midi() {
            return Self::default();
        }
        let mut voices = vec![];
        for (index, track) in song.stems.iter().enumerate() {
            let Some(part) = &track.midi else { continue };
            let volume = (track.audio.peak / 0.40).clamp(0.01, 1.).sqrt() * 0.53;
            voices.extend(
                part.notes
                    .iter()
                    .map(|n| Voice::new(index, part, n, volume)),
            )
        }
        voices.sort_by_key(|v| v.start);
        let mut max = 0;
        let latest = voices
            .iter()
            .map(|v| {
                max = max.max(v.stop);
                max
            })
            .collect();
        Self {
            voices,
            latest,
            running: Vec::with_capacity(VOICES),
            next: 0,
            last: None,
        }
    }
    pub fn reset(&mut self) {
        self.last = None
    }
    #[inline]
    pub fn frame(&mut self, pos: f64, gains: &[f32; MAX_TRACKS + 1]) -> [f32; 2] {
        let t = pos as usize;
        if self.last.is_none_or(|last| last > pos || pos - last > 8.) {
            self.next = self.latest.partition_point(|&end| end <= t);
            self.running.clear();
        } else {
            self.running.retain(|&i| self.voices[i].stop > t);
        }
        self.last = Some(pos);
        while self.next < self.voices.len() && self.voices[self.next].start <= t {
            if self.voices[self.next].stop > t {
                if self.running.len() == VOICES {
                    self.running.swap_remove(0);
                }
                self.running.push(self.next)
            }
            self.next += 1;
        }
        let mut y = [0f32; 2];
        for &idx in &self.running {
            let v = &self.voices[idx];
            let vol = gains[v.track + 1];
            if vol <= 0. {
                continue;
            }
            let amp = v.at(pos) * vol;
            y[0] += amp * v.pan[0];
            y[1] += amp * v.pan[1]
        }
        for v in &mut y {
            if v.abs() > 0.76 {
                *v = v.signum() * (0.76 + 0.24 * ((v.abs() - 0.76) / 0.24).tanh())
            }
        }
        y
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn kit_coverage() {
        for n in 27..88 {
            for layer in 0..2 {
                assert!(
                    BANK[10]
                        .iter()
                        .any(|v| v.key == drum(n).0 as f32 && v.layer == layer)
                );
            }
        }
    }
}
