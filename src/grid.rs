//! Session-wide suggestions. Tempo never rescales samples and key never changes pitch.
use super::{Frame, RATE, Result, Session, Task};
use rustfft::{FftPlanner, num_complex::Complex32};
use std::{f32::consts::TAU, sync::Arc};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    pc: u8,
    minor: bool,
}
impl Key {
    pub fn new(pc: u8, minor: bool) -> Self {
        Self { pc: pc % 12, minor }
    }
    pub fn minor(self) -> bool {
        self.minor
    }
    pub fn index(self) -> usize {
        self.pc as usize + 12 * self.minor as usize
    }
    pub fn root(self) -> &'static str {
        let names = if self.minor {
            [
                "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "Bb", "B",
            ]
        } else {
            [
                "C", "Db", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
            ]
        };
        names[self.pc as usize]
    }
    pub fn name(self) -> String {
        format!("{}{}", self.root(), if self.minor { "m" } else { "" })
    }
    pub fn fifths(self) -> i8 {
        let tonic = (self.pc + if self.minor { 3 } else { 0 }) % 12;
        [0, -5, 2, -3, 4, -1, 6, 1, -4, 3, -2, 5][tonic as usize]
    }
    pub fn parse(text: &str) -> Option<Self> {
        let s = text.trim().replace('♭', "b").replace('♯', "#");
        let mut chars = s.chars();
        let root = match chars.next()?.to_ascii_uppercase() {
            'C' => 0,
            'D' => 2,
            'E' => 4,
            'F' => 5,
            'G' => 7,
            'A' => 9,
            'B' | 'H' => 11,
            _ => return None,
        };
        let other = chars.as_str();
        let (pc, suffix) = if let Some(s) = other.strip_prefix('#') {
            ((root + 1) % 12, s)
        } else if let Some(s) = other.strip_prefix('b') {
            ((root + 11) % 12, s)
        } else {
            (root, other)
        };
        let minor = if suffix.trim() == "M" {
            false
        } else {
            match suffix.trim().to_lowercase().as_str() {
                "" | "maj" | "major" | "dur" => false,
                "m" | "min" | "minor" | "moll" => true,
                _ => return None,
            }
        };
        Some(Self::new(pc, minor))
    }
    pub fn all() -> impl Iterator<Item = Key> {
        (0..24).map(|i| Key::new(i % 12, i >= 12))
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Meter {
    #[default]
    Four,
    Three,
    Six,
    Twelve,
}
impl Meter {
    pub fn parts(self) -> (u8, u8) {
        match self {
            Self::Four => (4, 4),
            Self::Three => (3, 4),
            Self::Six => (6, 8),
            Self::Twelve => (12, 8),
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Four => "4/4",
            Self::Three => "3/4",
            Self::Six => "6/8",
            Self::Twelve => "12/8",
        }
    }
}
#[derive(Debug, Clone, Copy, Default)]
pub struct Estimate {
    pub bpm: Option<f64>,
    pub tempo_strength: f32,
    pub key: Option<Key>,
    pub alternative: Option<Key>,
    pub key_margin: f32,
}
struct Spectrum {
    fft: Arc<dyn rustfft::Fft<f32>>,
    window: Vec<f32>,
    data: Vec<Complex32>,
    scratch: Vec<Complex32>,
}
impl Spectrum {
    fn new(n: usize) -> Self {
        let fft = FftPlanner::new().plan_fft_forward(n);
        let scratch = vec![Complex32::default(); fft.get_inplace_scratch_len()];
        Self {
            fft,
            window: (0..n)
                .map(|i| 0.5 - 0.5 * (TAU * i as f32 / n as f32).cos())
                .collect(),
            data: vec![Complex32::default(); n],
            scratch,
        }
    }
    fn transform(&mut self, x: &[Frame]) -> &[Complex32] {
        for ((v, &w), &[a, b]) in self.data.iter_mut().zip(&self.window).zip(x) {
            *v = Complex32::new((a + b) * w * 0.5, 0.);
        }
        self.fft
            .process_with_scratch(&mut self.data, &mut self.scratch);
        &self.data[..self.data.len() / 2]
    }
}

/// Average positive spectral changes across a song. A short adaptive baseline
/// removes slow level changes before evaluating periodicity at several beat lags.
fn tempo(audio: &[Frame], task: &Task) -> Result<(Option<f64>, f32)> {
    const N: usize = 1024;
    const HOP: usize = 220;
    if audio.len() < RATE * 3 {
        return Ok((None, 0.));
    }
    let mut fft = Spectrum::new(N);
    let mut prev = [0f32; 350];
    let mut prev2 = prev;
    let mut onset = Vec::with_capacity(audio.len() / HOP);
    for (i, t) in (0..=audio.len() - N).step_by(HOP).enumerate() {
        if i % 250 == 0 {
            task.check()?
        }
        let bins = fft.transform(&audio[t..t + N]);
        let mut novelty = 0.;
        for k in 1..prev.len() {
            let v = (1. + bins[k].norm() * 6.).ln();
            let d = (v - prev2[k]).max(0.);
            novelty += d * if k <= 6 { 4. } else { 1. };
            prev2[k] = prev[k];
            prev[k] = v;
        }
        onset.push(if i > 1 { novelty } else { 0. });
    }
    let n = onset.len();
    let mut prefix = vec![0.; n + 1];
    for (i, &v) in onset.iter().enumerate() {
        prefix[i + 1] = prefix[i] + v as f64;
    }
    for (i, p) in onset.iter_mut().enumerate() {
        let a = i.saturating_sub(19);
        let b = (i + 20).min(n);
        *p = (*p - ((prefix[b] - prefix[a]) / (b - a) as f64) as f32)
            .max(0.)
            .sqrt()
    }
    let energy = onset.iter().map(|v| v * v).sum::<f32>();
    if energy < 0.001 {
        return Ok((None, 0.));
    }
    let frames = RATE as f64 / HOP as f64;
    let maxlag = ((frames * 5.1) as usize).min(n * 2 / 3);
    let mut corr = vec![0f64; maxlag + 1];
    for (lag, v) in corr.iter_mut().enumerate().skip(1) {
        if lag % 128 == 0 {
            task.check()?
        }
        let mut lanes = [0f32; 8];
        let mut i = 0;
        while i + lag + 8 <= n {
            for j in 0..8 {
                lanes[j] += onset[i + j] * onset[i + j + lag]
            }
            i += 8
        }
        let mut dot = lanes.iter().sum::<f32>();
        while i + lag < n {
            dot += onset[i] * onset[i + lag];
            i += 1;
        }
        *v = (dot / energy) as f64 * (n as f64 / (n - lag) as f64).sqrt();
    }
    let at = |lag: f64| {
        let k = lag.floor() as usize;
        if k < 2 || k + 2 >= corr.len() {
            return 0.;
        }
        let f = lag - k as f64;
        let avg = |i: usize| 0.6 * corr[i] + 0.2 * (corr[i - 1] + corr[i + 1]);
        (1. - f) * avg(k) + f * avg(k + 1)
    };
    let score = |bpm: f64| {
        let d = frames * 60. / bpm;
        let prior = 1. - 0.15 * ((bpm / 117.).log2()).powi(2);
        let raw =
            at(d) + 0.67 * at(d * 2.) + 0.32 * at(d * 3.) + 0.48 * at(d * 4.) + 0.12 * at(d / 2.);
        prior * raw
    };
    let mut best = 0.;
    let mut target = 0.;
    for k in 550..=2050 {
        let bpm = k as f64 * 0.1;
        let value = score(bpm);
        if value > best {
            best = value;
            target = bpm
        }
    }
    if best < 0.33 {
        return Ok((None, 0.));
    }
    // Estimate sub-frame periods using several peaks, with greater weight for longer lags.
    let mut sum = 0.;
    let mut weight = 0.;
    for m in 1..=8 {
        let lag = frames * 60. * m as f64 / target;
        let k = lag.round() as usize;
        if k + 4 >= maxlag {
            break;
        }
        let k = (k - 3..=k + 3)
            .max_by(|&i, &j| corr[i].total_cmp(&corr[j]))
            .unwrap();
        let (a, b, c) = (corr[k - 1], corr[k], corr[k + 1]);
        let dx = (0.5 * (a - c) / (a - 2. * b + c - 1e-12)).clamp(-0.5, 0.5);
        let estimate = frames * 60. * m as f64 / (k as f64 + dx);
        if (estimate - target).abs() > 1.1 {
            continue;
        }
        let w = b * b * (m as f64).powf(1.1);
        sum += estimate * w;
        weight += w;
    }
    if weight > 1e-4 {
        target = sum / weight
    }
    let bpm = if (target - target.round()).abs() < 0.17 {
        target.round()
    } else {
        (target * 100.).round() / 100.
    };
    Ok((Some(bpm), (best / 1.65).clamp(0., 1.) as f32))
}

fn hist(audio: &[Frame], task: &Task) -> Result<([f64; 12], [f64; 12])> {
    const N: usize = 16384;
    let mut fft = Spectrum::new(N);
    let mut chroma = [0.; 12];
    let mut bass = [0.; 12];
    let mut mags = vec![0f32; 800];
    if audio.len() < N {
        return Ok((chroma, bass));
    }
    for (i, t) in (0..=audio.len() - N).step_by(4410).enumerate() {
        if i % 100 == 0 {
            task.check()?
        }
        let bins = fft.transform(&audio[t..t + N]);
        for (a, b) in mags.iter_mut().zip(bins) {
            *a = b.norm();
        }
        let mut pitches = [0f64; 12];
        let mut low = [0f64; 12];
        let max = mags.iter().copied().fold(0., f32::max);
        if max < 0.05 {
            continue;
        }
        for j in 10..mags.len() - 1 {
            let (a, b, c) = (mags[j - 1], mags[j], mags[j + 1]);
            if b <= a || b < c || b < max * 0.032 {
                continue;
            }
            let delta = (0.5 * (a - c) / (a - 2. * b + c - 1e-8)).clamp(-0.5, 0.5);
            let hz = (j as f64 + delta as f64) * RATE as f64 / N as f64;
            let p = 69. + 12. * (hz / 440.).log2();
            let class = (p.round() as i32).rem_euclid(12) as usize;
            let sharp = ((2. * b - a - c) / (b + 1e-9)).clamp(0., 1.);
            let score = (b as f64 / max as f64).powf(0.7)
                * sharp as f64
                * (1. - (p - p.round()).abs() * 1.45);
            pitches[class] = pitches[class].max(score);
            if hz < 145. {
                low[class] = low[class].max(score)
            }
        }
        let total = pitches.iter().sum::<f64>();
        if total < 0.15 {
            continue;
        }
        for k in 0..12 {
            chroma[k] += pitches[k] / total.sqrt();
            bass[k] += low[k];
        }
    }
    Ok((chroma, bass))
}
/// Pearson correlation against a profile rotated to the candidate tonic.
fn fit(v: &[f64; 12], pc: usize, profile: &[f64; 12]) -> f64 {
    let avg = profile.iter().sum::<f64>() / 12.;
    let mean = v.iter().sum::<f64>() / 12.;
    let mut num = 0.;
    let mut den = 0.;
    let mut xv = 0.;
    for (i, &p) in profile.iter().enumerate() {
        let x = v[(i + pc) % 12] - mean;
        num += x * (p - avg);
        den += (p - avg) * (p - avg);
        xv += x * x;
    }
    num / (den * xv).sqrt().max(1e-8)
}
fn key(mut v: [f64; 12], mut bass: [f64; 12]) -> (Option<Key>, Option<Key>, f32) {
    let sum = v.iter().sum::<f64>();
    // A lone tone or two-note interval is not enough to infer a mode.
    if sum < 1. || v.iter().filter(|&&a| a >= 0.04 * sum).count() < 3 {
        return (None, None, 0.);
    }
    let low = bass.iter().sum::<f64>().max(0.01);
    for (x, b) in v.iter_mut().zip(&mut bass) {
        *x /= sum;
        *b /= low
    }
    let mut ranking = vec![];
    for k in Key::all() {
        let pc = k.pc as usize;
        let profile = if k.minor {
            [
                6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17,
            ]
        } else {
            [
                6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88,
            ]
        };
        // Blend two tonal profiles and a smaller scale-coverage term. A
        // strong overtone should not decide the third of a whole recording.
        let tonal = if k.minor {
            [5., 2., 3.5, 4.5, 2., 4., 2., 4.5, 3.5, 2., 4., 1.5]
        } else {
            [5., 2., 3.5, 2., 4.5, 4., 2., 4.5, 2., 3.5, 1.5, 4.]
        };
        let scale = if k.minor {
            [1., 0., 1., 1., 0., 1., 0., 1., 1., 0., 1., 0.]
        } else {
            [1., 0., 1., 0., 1., 1., 0., 1., 0., 1., 0., 1.]
        };
        let focus = 0.75 * fit(&v, pc, &profile) + 0.25 * fit(&v, pc, &tonal);
        let coverage = 0.15 * fit(&v, pc, &scale) + 0.075 * fit(&bass, pc, &scale);
        let score = (focus + coverage + 0.48 * bass[pc] + 0.14 * bass[(pc + 7) % 12]) / 1.225;
        ranking.push((score, k));
    }
    ranking.sort_by(|a, b| b.0.total_cmp(&a.0));
    if ranking[0].0 < 0.37 {
        return (None, None, 0.);
    }
    (
        Some(ranking[0].1),
        Some(ranking[1].1),
        (ranking[0].0 - ranking[1].0) as f32,
    )
}
pub fn analyze(song: &Session, task: &Task) -> Result<Estimate> {
    let clip = &song.original.pcm;
    let (bpm, tempo_strength) = tempo(clip, task)?;
    let (c, b) = hist(clip, task)?;
    let (key, alternative, key_margin) = key(c, b);
    Ok(Estimate {
        bpm,
        tempo_strength,
        key,
        alternative,
        key_margin,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys_and_signatures() {
        assert_eq!(Key::parse("D minor").unwrap().fifths(), -1);
        assert_eq!(Key::parse("F#").unwrap().fifths(), 6);
        for k in Key::all() {
            assert_eq!(Key::parse(&k.name()), Some(k));
        }
        assert_eq!(Key::parse("fake"), None);
    }
    #[test]
    fn no_key_from_silence_or_one_tone() {
        let mut audio = vec![[0.; 2]; RATE * 3];
        for hz in [0., 440.] {
            for (i, s) in audio.iter_mut().enumerate() {
                *s = [(i as f32 * TAU * hz / RATE as f32).sin() * 0.3; 2]
            }
            let (v, b) = hist(&audio, &Task::default()).unwrap();
            assert_eq!(key(v, b).0, None)
        }
        assert_eq!(Key::parse("FM").unwrap().name(), "F");
        assert_eq!(Key::parse("fm").unwrap().name(), "Fm");
    }
    #[test]
    fn repeated_clicks() {
        let mut x = vec![[0.; 2]; RATE * 14];
        for i in (0..x.len() - 110).step_by(RATE / 2) {
            for k in 0..110 {
                x[i + k] = [0.8 * (k as f32 * 0.33).sin(); 2]
            }
        }
        let bpm = tempo(&x, &Task::default()).unwrap().0.unwrap();
        assert!((bpm - 120.).abs() < 0.3, "{bpm}");
        assert!(
            tempo(&vec![[0.; 2]; RATE * 7], &Task::default())
                .unwrap()
                .0
                .is_none()
        );
    }
}

#[cfg(test)]
mod evaluation {
    use super::*;
    use std::path::PathBuf;
    #[test]
    #[ignore = "Set MUSICUS_GRID_CORPUS to Musicus demo output, separated by platform path separators"]
    fn grid_corpus() -> Result<()> {
        let task = Task::default();
        let mut paths = vec![];
        for root in std::env::split_paths(
            &std::env::var_os("MUSICUS_GRID_CORPUS").ok_or("Missing MUSICUS_GRID_CORPUS")?,
        ) {
            if root.is_file() {
                paths.push(root);
                continue;
            }
            for item in root.read_dir()? {
                let p: PathBuf = item?.path();
                if p.is_dir()
                    && let Some(n) = p.file_name()
                {
                    let file = p.join(n).with_extension("wav");
                    if file.is_file() {
                        paths.push(file)
                    }
                }
            }
        }
        paths.sort();
        for path in paths {
            let song = crate::audio::load(std::slice::from_ref(&path), &task)?;
            let features = hist(&song.original.pcm, &task)?;
            let est = song.estimate;
            let preset = path.with_extension("musicus.json");
            let (k, tempo, mode) = if preset.exists() {
                let info: serde_json::Value = serde_json::from_slice(&std::fs::read(preset)?)?;
                let text = std::fs::read_to_string(path.with_extension("md"))?;
                let mode = text
                    .lines()
                    .next()
                    .unwrap()
                    .split_whitespace()
                    .last()
                    .unwrap()
                    .to_owned();
                (info["root"].as_u64(), info["bpm"].as_u64(), mode)
            } else {
                (None, None, String::new())
            };
            println!(
                "GRID {}",
                serde_json::json!({"name":song.title,"bpm":est.bpm,
                "key":est.key.map(|k|k.index()),"other":est.alternative.map(|k|k.index()),"margin":est.key_margin,
                "target_tonic":k,"target_tempo":tempo,"mode":mode,"chroma":features.0,"bass":features.1})
            );
        }
        Ok(())
    }
}
