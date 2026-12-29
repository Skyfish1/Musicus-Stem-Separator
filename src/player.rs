//! A single output stream and one sample clock for the original and all stems.
mod sampler;
use super::{MAX_TRACKS, RATE, Result, Session, Sound};
use cpal::{
    FromSample, SizedSample,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use std::{
    ops::Range,
    sync::{
        Arc,
        atomic::{
            AtomicBool, AtomicU32, AtomicU64, AtomicUsize,
            Ordering::{AcqRel, Acquire, Relaxed, Release},
        },
    },
};

#[derive(Clone, Debug)]
pub struct Monitor {
    pub muted: u16,
    pub solo: u16,
    pub original: bool,
    pub midi: bool,
    pub level: [i8; MAX_TRACKS],
    pub volume: u8,
}
impl Default for Monitor {
    fn default() -> Self {
        Self {
            muted: 0,
            solo: 0,
            original: false,
            midi: false,
            level: [0; MAX_TRACKS],
            volume: 80,
        }
    }
}
impl Monitor {
    pub fn active(&self, i: usize) -> bool {
        (self.solo == 0 || self.solo & (1 << i) != 0) && self.muted & (1 << i) == 0
    }
    pub fn mute(&mut self, i: usize) {
        self.original = false;
        let bit = 1 << i;
        self.muted ^= bit;
        if self.muted & bit != 0 {
            self.solo &= !bit;
        }
    }
    pub fn solo(&mut self, i: usize) {
        self.original = false;
        let bit = 1 << i;
        self.solo ^= bit;
        if self.solo & bit != 0 {
            self.muted &= !bit;
        }
    }
    pub fn audition(&mut self, i: usize) {
        self.original = false;
        self.solo = 1 << i;
        self.muted &= !(1 << i);
    }
    pub fn reset(&mut self) {
        self.muted = 0;
        self.solo = 0;
        self.original = false;
        self.level.fill(0);
    }
}

pub struct Transport {
    pub playing: AtomicBool,
    pub failed: AtomicBool,
    head: AtomicUsize,
    seek: AtomicUsize,
    range: AtomicU64,
    targets: [AtomicU32; MAX_TRACKS + 1],
    meter: AtomicU32,
    midi: AtomicBool,
}
impl Default for Transport {
    fn default() -> Self {
        Self {
            playing: AtomicBool::new(false),
            failed: AtomicBool::new(false),
            head: AtomicUsize::new(0),
            seek: AtomicUsize::new(usize::MAX),
            range: AtomicU64::new(0),
            targets: std::array::from_fn(|_| AtomicU32::new(0)),
            meter: AtomicU32::new(0),
            midi: AtomicBool::new(false),
        }
    }
}
impl Transport {
    pub fn position(&self) -> usize {
        let p = self.seek.load(Acquire);
        if p != usize::MAX {
            p
        } else {
            self.head.load(Acquire)
        }
    }
    pub fn seek(&self, n: usize) {
        self.seek.store(n, Release)
    }
    pub fn is_playing(&self) -> bool {
        self.playing.load(Acquire)
    }
    pub fn pause(&self) {
        self.playing.store(false, Release)
    }
    pub fn play(&self) {
        self.playing.store(true, Release)
    }
    pub fn peak(&self) -> f32 {
        f32::from_bits(self.meter.swap(0, AcqRel))
    }
    pub fn update(&self, m: &Monitor, num: usize, repeat: Option<Range<usize>>) {
        let original = num == 0 || m.original;
        self.midi.store(m.midi && num > 0, Release);
        let volume = (m.volume.min(100) as f32 / 100.).powf(1.6);
        for (i, v) in self.targets.iter().enumerate() {
            let gain = if i == 0 {
                f32::from(original)
            } else if i <= num && m.active(i - 1) && !original {
                10f32.powf(m.level[i - 1] as f32 / 20.)
            } else {
                0.
            };
            v.store((volume * gain).to_bits(), Release);
        }
        self.range.store(
            repeat
                .map(|r| (r.start as u64) << 32 | r.end as u64)
                .unwrap_or(0),
            Release,
        );
    }
}
struct Mixer {
    data: Vec<Arc<Sound>>,
    ctl: Arc<Transport>,
    step: f64,
    pos: f64,
    gains: [f32; MAX_TRACKS + 1],
    ramp: f32,
    score: sampler::Score,
    blend: f32,
}
impl Mixer {
    fn new(s: &Session, ctl: Arc<Transport>, sr: u32) -> Self {
        let data = std::iter::once(s.original.clone())
            .chain(s.stems.iter().map(|t| t.audio.clone()))
            .collect();
        Self {
            data,
            ctl,
            score: sampler::Score::new(s),
            blend: 0.,
            step: RATE as f64 / sr as f64,
            pos: 0.,
            gains: [0.; MAX_TRACKS + 1],
            ramp: (1. / (0.004 * sr as f32)).clamp(0., 1.),
        }
    }
    fn render<T: SizedSample + FromSample<f32>>(&mut self, out: &mut [T], channels: usize) {
        let n = self.data[0].frames();
        let command = self.ctl.seek.swap(usize::MAX, AcqRel);
        let target = f32::from(self.ctl.midi.load(Acquire));
        if command != usize::MAX {
            self.pos = command.min(n) as f64;
            self.gains.fill(0.);
            self.score.reset();
            self.blend = target;
        }
        let range = self.ctl.range.load(Acquire);
        let lo = (range >> 32) as usize;
        let hi = (range as u32 as usize).min(n);
        let cycle = hi > lo;
        let play = self.ctl.is_playing();
        if !play && self.gains.iter().all(|v| *v == 0.) {
            self.ctl.head.store((self.pos as usize).min(n), Release);
            out.fill(T::from_sample(0.));
            return;
        }
        let mut gain = [0.; MAX_TRACKS + 1];
        if play {
            for (v, control) in gain.iter_mut().zip(&self.ctl.targets) {
                *v = f32::from_bits(control.load(Acquire));
            }
        }
        let mut peak = 0f32;
        for frame in out.chunks_exact_mut(channels) {
            if cycle && play && (self.pos >= hi as f64 || self.pos < lo as f64) {
                self.pos = if self.pos < lo as f64 {
                    lo as f64
                } else {
                    lo as f64 + (self.pos - hi as f64) % (hi - lo) as f64
                };
            }
            let i = self.pos as usize;
            if i >= n {
                if play {
                    self.ctl.pause();
                }
                self.gains.fill(0.);
                frame.fill(T::from_sample(0.));
                continue;
            }
            let j = if cycle && i + 1 >= hi {
                lo
            } else {
                (i + 1).min(n - 1)
            };
            let frac = (self.pos - i as f64) as f32;
            let mut val = [0.; 2];
            self.blend += (target - self.blend).clamp(-self.ramp, self.ramp);
            for (k, src) in self.data.iter().enumerate() {
                let g = &mut self.gains[k];
                *g += (gain[k] - *g).clamp(-self.ramp, self.ramp);
                let gain = if k == 0 { *g } else { *g * (1. - self.blend) };
                if gain == 0. {
                    continue;
                }
                let (a, b) = (src.pcm[i], src.pcm[j]);
                for c in 0..2 {
                    val[c] += (a[c] + (b[c] - a[c]) * frac) * gain;
                }
            }
            if self.blend > 0. {
                let instruments = self.score.frame(self.pos, &self.gains);
                for c in 0..2 {
                    val[c] += instruments[c] * self.blend;
                }
            }
            if play {
                self.pos += self.step;
            }
            peak = peak.max(val[0].abs()).max(val[1].abs());
            for (c, v) in frame.iter_mut().enumerate() {
                let sample = if channels == 1 {
                    (val[0] + val[1]) * 0.5
                } else if c < 2 {
                    val[c]
                } else {
                    0.
                };
                *v = T::from_sample(sample.clamp(-1., 1.));
            }
        }
        self.ctl.head.store((self.pos as usize).min(n), Release);
        self.ctl.meter.fetch_max(peak.to_bits(), Relaxed);
    }
}
pub struct Output {
    _stream: cpal::Stream,
}
impl Output {
    pub fn open(s: &Session, control: Arc<Transport>) -> Result<Self> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("No audio output available.")?;
        let format = device.default_output_config()?;
        let cfg = format.config();
        let channels = cfg.channels as usize;
        if channels == 0 || cfg.sample_rate.0 == 0 {
            return Err("Invalid audio output.".into());
        }
        let mut engine = Mixer::new(s, control.clone(), cfg.sample_rate.0);
        macro_rules! stream {
            ($t:ty) => {
                device.build_output_stream(
                    &cfg,
                    move |buf: &mut [$t], _| engine.render(buf, channels),
                    move |_| {
                        control.pause();
                        control.failed.store(true, Release);
                    },
                    None,
                )?
            };
        }
        let stream = match format.sample_format() {
            cpal::SampleFormat::F32 => stream!(f32),
            cpal::SampleFormat::F64 => stream!(f64),
            cpal::SampleFormat::I16 => stream!(i16),
            cpal::SampleFormat::I32 => stream!(i32),
            cpal::SampleFormat::U16 => stream!(u16),
            _ => return Err("Unsupported audio device.".into()),
        };
        stream.play()?;
        Ok(Self { _stream: stream })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::Track;
    fn sample() -> Session {
        let sound = |a, b| Sound::new(vec![[a, b]; RATE]).unwrap();
        let mut s = Session::from_mix("test.wav".as_ref(), sound(0.6, 0.7), RATE as u32);
        s.stems = vec![
            Track::new(0, "Drums", sound(0.2, 0.1)),
            Track::new(1, "Bass", sound(0.3, 0.4)),
        ];
        s
    }
    #[test]
    fn preview_controls() {
        let song = sample();
        let c = Arc::new(Transport::default());
        let mut m = Monitor {
            volume: 100,
            ..Default::default()
        };
        let mut mixer = Mixer::new(&song, c.clone(), RATE as u32);
        let mut buffer = vec![0f32; 1024];
        let mut check = |m: &Monitor, x: f32, y: f32| {
            c.update(m, 2, None);
            mixer.render(&mut buffer, 2);
            assert!((buffer[1022] - x).abs() < 1e-6 && (buffer[1023] - y).abs() < 1e-6);
        };
        check(&m, 0., 0.);
        c.play();
        check(&m, 0.5, 0.5);
        m.mute(0);
        check(&m, 0.3, 0.4);
        m.solo(0);
        check(&m, 0.2, 0.1);
        m.solo(1);
        check(&m, 0.5, 0.5);
        m.audition(1);
        check(&m, 0.3, 0.4);
        m.original = true;
        check(&m, 0.6, 0.7);
        c.pause();
        let p = c.position();
        check(&m, 0., 0.);
        assert_eq!(p, c.position());
        m.reset();
        m.mute(0);
        m.mute(1);
        c.play();
        check(&m, 0., 0.);
        c.seek(RATE - 2);
        check(&m, 0., 0.);
        assert!(!c.is_playing());
    }
    #[test]
    fn musical_preview_switches_with_the_same_clock() {
        use crate::midi::{Detail, Note, Part, Route};
        let mut s = sample();
        for (i, t) in s.stems.iter_mut().enumerate() {
            t.midi = Some(Arc::new(Part {
                route: if i == 0 { Route::Drums } else { Route::Notes },
                notes: vec![Note {
                    start: 4410,
                    end: RATE / 2,
                    pitch: 36,
                    velocity: 115,
                }],
                detail: Detail::Full,
                engine: "test".into(),
                program: 33,
            }))
        }
        let c = Arc::new(Transport::default());
        let mut x = Mixer::new(&s, c.clone(), 44100);
        let mut monitor = Monitor {
            midi: true,
            volume: 100,
            ..Default::default()
        };
        c.seek(0);
        c.update(&monitor, 2, None);
        c.play();
        let mut out = vec![0f32; RATE / 2];
        x.render(&mut out, 2);
        assert!(out[..8820].iter().all(|&v| v == 0.));
        assert!(out[8820..].iter().any(|v| v.abs() > 0.05));
        c.seek(6900);
        let mut copy = [0f32; 2048];
        x.render(&mut copy, 2);
        assert_eq!(&copy[512..], &out[6900 * 2 + 512..6900 * 2 + 2048]);
        monitor.mute(0);
        monitor.mute(1);
        c.update(&monitor, 2, None);
        x.render(&mut copy, 2);
        assert!(copy[500..].iter().all(|&v| v == 0.));
        monitor.original = true;
        c.update(&monitor, 2, None);
        x.render(&mut copy, 2);
        assert_eq!(copy[2046..], [0.6, 0.7]);
        assert_eq!(c.position(), 6900 + 3 * 1024);
    }
    /// Offline validation uses exactly the sampler and controller in the app.
    /// Keep audio devices closed even when a real recording is supplied.
    #[test]
    #[ignore = "Render the monitor to private f32 stereo files from cached parts"]
    fn render_monitor() -> Result<()> {
        use crate::midi::{self, Part, Plan, Route};
        use crate::{Task, audio};
        use std::{fs, io::Write, path::PathBuf};
        let root = PathBuf::from(std::env::var_os("STEM_WAV").ok_or("Missing STEM_WAV")?);
        let dest =
            PathBuf::from(std::env::var_os("STEM_CACHE_OUT").ok_or("Missing STEM_CACHE_OUT")?);
        let input = std::env::var_os("STEM_MIDI").ok_or("Missing STEM_MIDI")?;
        let parts: Vec<Part> = serde_json::from_slice(&fs::read(input)?)?;
        let mut paths = fs::read_dir(root)?
            .filter_map(|e| e.ok().map(|p| p.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "wav"))
            .collect::<Vec<_>>();
        paths.sort();
        let mut s = audio::load(&paths, &Task::default())?;
        assert_eq!(s.tracks(), parts.len());
        for (tr, part) in s.stems.iter_mut().zip(parts) {
            tr.detected = Some(Arc::new(part))
        }
        let plan = Plan::for_session(&s);
        let bass = plan
            .routes
            .iter()
            .position(|&r| r == Route::Bass)
            .ok_or("Need a bass stem")?;
        let rhythm = s
            .stems
            .iter()
            .enumerate()
            .filter(|(i, t)| {
                matches!(plan.routes[*i], Route::Bass | Route::Drums)
                    || t.name.eq_ignore_ascii_case("keys")
            })
            .fold(0u16, |mask, (i, _)| mask | 1 << i);
        for raw in [false, true] {
            let mut p = plan.clone();
            if raw {
                p.routes[bass] = Route::Notes;
            }
            let take = midi::transcribe(&s, &p, &Task::default())?;
            let transport = Arc::new(Transport::default());
            let mut mixer = Mixer::new(&take, transport.clone(), RATE as u32);
            for (name, solo, use_midi) in [
                ("bass", 1 << bass, true),
                ("rhythm", rhythm, true),
                ("audio", rhythm, false),
            ] {
                if !use_midi && raw {
                    continue;
                }
                let state = Monitor {
                    solo,
                    midi: use_midi,
                    volume: 50,
                    ..Default::default()
                };
                transport.seek(0);
                transport.update(&state, take.tracks(), None);
                transport.play();
                let mut frames = vec![0f32; take.frames() * 2];
                for block in frames.chunks_mut(1024) {
                    mixer.render(block, 2)
                }
                assert!(frames.iter().all(|a| a.is_finite() && a.abs() <= 1.));
                assert!(frames.iter().any(|a| a.abs() > 0.001));
                assert_eq!(transport.position(), take.frames());
                let path = dest.join(format!("{name}-{}.f32", if raw { "notes" } else { "line" }));
                let peak = frames.iter().map(|x| x.abs()).fold(0f32, f32::max);
                eprintln!("{} peak {peak:.4}", path.display());
                fs::File::create_new(path)?.write_all(bytemuck::cast_slice(&frames))?;
            }
        }
        Ok(())
    }
    #[test]
    fn clock_and_loop() {
        let c = Arc::new(Transport::default());
        let mut x = Mixer::new(&sample(), c.clone(), 48000);
        c.update(&Monitor::default(), 2, Some(4410..8820));
        c.seek(4410);
        c.play();
        x.render(&mut vec![0f32; 4800 * 2 + 100], 2);
        assert!(c.position().abs_diff(4456) <= 1);
        assert!(c.is_playing());
    }
}
