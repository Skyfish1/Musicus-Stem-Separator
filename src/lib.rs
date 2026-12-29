//! Offline, sample-aligned music separation. The app and command line share these paths.
pub mod audio;
pub mod engine;
pub mod export;
pub mod grid;
pub mod midi;
pub mod models;
pub mod player;
use std::{
    io,
    path::{Path, PathBuf},
    process::Child,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
pub type Frame = [f32; 2];
pub const RATE: usize = 44_100;
pub const MAX_TRACKS: usize = 12;
pub const MAX_FRAMES: usize = RATE * 60 * 30;
pub const STANDARD: [&str; 4] = ["Drums", "Bass", "Vocals", "Other"];
pub const SIX: [&str; 6] = ["Drums", "Bass", "Vocals", "Other", "Guitar", "Piano"];
pub const FINE: [&str; 12] = [
    "Drums",
    "Bass",
    "Vocals",
    "Piano",
    "Acoustic Guitar",
    "Electric Guitar",
    "Winds",
    "Pitched Percussion",
    "Keys",
    "Sitar",
    "FX",
    "Strings",
];
pub const PRESETS: [&str; 20] = [
    "Drums",
    "Bass",
    "Vocals",
    "Other",
    "Kick",
    "Snare",
    "Hi-Hats",
    "Percussion",
    "Piano",
    "Keys",
    "Synth",
    "Lead",
    "Guitar",
    "Acoustic Guitar",
    "Electric Guitar",
    "Winds",
    "Strings",
    "Sitar",
    "Backing Vocals",
    "FX",
];
pub const PALETTE: [[u8; 3]; 16] = [
    [255, 128, 86],
    [72, 218, 177],
    [192, 143, 255],
    [99, 183, 255],
    [255, 191, 91],
    [255, 138, 182],
    [224, 139, 83],
    [255, 214, 96],
    [119, 147, 255],
    [123, 211, 208],
    [177, 173, 218],
    [224, 148, 230],
    [206, 179, 141],
    [166, 212, 132],
    [236, 175, 146],
    [211, 219, 227],
];

/// The worker is a separate process. Await its acknowledgement before
/// reporting "Paused" so a long-running inference can finish its current block.
#[derive(Default)]
struct Pause {
    requested: bool,
    since: Option<std::time::Instant>,
    total: std::time::Duration,
}

#[derive(Default)]
pub struct Task {
    boost: bool,
    #[cfg(windows)]
    pub gpu: bool,
    // None keeps the CLI environment and --boost defaults.
    #[cfg(target_os = "macos")]
    pub metal: Option<bool>,
    pause: Mutex<Pause>,
    resume: std::sync::Condvar,
    cancelled: AtomicBool,
    progress: AtomicUsize,
    pub(crate) part: AtomicUsize,
    pub(crate) child: Mutex<Option<Child>>,
}
impl Task {
    pub fn for_inference(boost: bool) -> Self {
        Self {
            boost,
            ..Self::default()
        }
    }
    pub fn threads(&self) -> usize {
        if self.boost {
            std::thread::available_parallelism()
                .map_or(1, usize::from)
                .min(4)
        } else {
            1
        }
    }
    pub fn request_pause(&self, value: bool) {
        let mut state = self.pause.lock().unwrap();
        state.requested = value && !self.cancelled();
        if !state.requested {
            self.resume.notify_all()
        }
    }
    pub fn pause_info(&self) -> (bool, bool, std::time::Duration) {
        let p = self.pause.lock().unwrap();
        (
            p.requested,
            p.since.is_some(),
            p.total + p.since.map(|s| s.elapsed()).unwrap_or_default(),
        )
    }
    pub(crate) fn checkpoint(&self) -> Result<()> {
        let mut state = self.pause.lock().unwrap();
        if state.requested && !self.cancelled() {
            let start = std::time::Instant::now();
            state.since = Some(start);
            while state.requested && !self.cancelled() {
                state = self.resume.wait(state).unwrap()
            }
            state.total += start.elapsed();
            state.since = None;
        }
        self.check()
    }
    pub fn current_part(&self) -> usize {
        self.part.load(Ordering::Acquire)
    }
    pub fn progress(&self) -> f32 {
        self.progress.load(Ordering::Relaxed) as f32 * 0.0001
    }
    pub fn set(&self, x: f32) {
        self.progress
            .store((x.clamp(0., 1.) * 10_000.) as usize, Ordering::Relaxed)
    }
    pub fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
    pub fn check(&self) -> Result<()> {
        if self.cancelled() {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "Cancelled").into());
        }
        Ok(())
    }
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
        self.request_pause(false);
        if let Ok(mut child) = self.child.lock()
            && let Some(worker) = child.as_mut()
        {
            let _ = worker.kill();
        }
    }
}
pub struct Sound {
    pub pcm: Vec<Frame>,
    pub peaks: Vec<f32>,
    pub peak: f32,
    pub rms: f32,
}
impl Sound {
    pub fn new(pcm: Vec<Frame>) -> Result<Arc<Self>> {
        if pcm.is_empty() || pcm.len() > MAX_FRAMES {
            return Err("Audio must contain between one frame and 30 minutes of music.".into());
        }
        let bins = pcm.len().div_ceil(12_000);
        let mut peaks = Vec::with_capacity(pcm.len().div_ceil(bins));
        let mut peak = 0f32;
        let mut energy = 0f64;
        for frames in pcm.chunks(bins) {
            let mut value = 0f32;
            for s in frames {
                if !s[0].is_finite() || !s[1].is_finite() {
                    return Err("Invalid audio samples.".into());
                }
                energy += f64::from(s[0]).powi(2) + f64::from(s[1]).powi(2);
                value = value.max(s[0].abs()).max(s[1].abs())
            }
            peak = peak.max(value);
            peaks.push(value)
        }
        let rms = (energy / (2 * pcm.len()) as f64).sqrt() as f32;
        Ok(Arc::new(Self {
            pcm,
            peaks,
            peak,
            rms,
        }))
    }
    pub fn frames(&self) -> usize {
        self.pcm.len()
    }
    pub fn seconds(&self) -> f64 {
        self.pcm.len() as f64 / RATE as f64
    }
}
#[derive(Clone)]
pub struct Track {
    pub name: String,
    pub default_name: String,
    pub audio: Arc<Sound>,
    /// Original sample rate before project resampling. Drums require >=40 kHz.
    pub input_rate: u32,
    pub color: [u8; 3],
    pub midi: Option<Arc<midi::Part>>,
    /// Last neural output, independent of optional bass filtering or excluding a track.
    pub detected: Option<Arc<midi::Part>>,
}
impl Track {
    pub fn with_input_rate(mut self, hz: u32) -> Self {
        self.input_rate = hz;
        self
    }
    pub fn new(i: usize, name: &str, audio: Arc<Sound>) -> Self {
        Self {
            input_rate: RATE as u32,
            name: name.to_owned(),
            default_name: name.to_owned(),
            audio,
            midi: None,
            detected: None,
            color: PALETTE[i % PALETTE.len()],
        }
    }
}
#[derive(Clone)]
pub struct Session {
    pub path: PathBuf,
    pub title: String,
    pub original: Arc<Sound>,
    pub stems: Vec<Track>,
    pub input_rate: u32,
    pub engine: String,
    pub start: usize,
    pub bpm: f64,
    pub key: Option<grid::Key>,
    pub meter: grid::Meter,
    pub estimate: grid::Estimate,
}
pub fn title(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Song")
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(128)
        .collect()
}
impl Session {
    pub fn from_mix(path: &Path, sound: Arc<Sound>, input_rate: u32) -> Self {
        Self {
            path: path.into(),
            title: title(path),
            original: sound,
            stems: Vec::new(),
            input_rate,
            engine: String::new(),
            start: 0,
            bpm: 120.,
            key: None,
            meter: grid::Meter::default(),
            estimate: grid::Estimate::default(),
        }
    }
    pub fn analyze(&mut self, task: &Task) -> Result<()> {
        self.estimate = grid::analyze(self, task)?;
        self.bpm = self.estimate.bpm.unwrap_or(120.);
        self.key = self.estimate.key;
        Ok(())
    }
    pub fn has_midi(&self) -> bool {
        self.stems.iter().any(|t| t.midi.is_some())
    }
    pub fn tracks(&self) -> usize {
        self.stems.len()
    }
    pub fn frames(&self) -> usize {
        self.original.frames()
    }
    pub fn validate(&self) -> Result<()> {
        if self.stems.is_empty()
            || self.stems.len() > MAX_TRACKS
            || self
                .stems
                .iter()
                .any(|s| s.audio.frames() != self.frames() || s.name.trim().is_empty())
            || !(30.0..=300.0).contains(&self.bpm)
        {
            return Err("Inconsistent track lengths, tempo or names.".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod task_tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn eco_pause_wakes_on_resume_and_cancellation() {
        assert_eq!(Task::default().threads(), 1);
        assert!((1..=4).contains(&Task::for_inference(true).threads()));
        for cancel in [false, true] {
            let task = Task::default();
            task.request_pause(true);
            std::thread::scope(|scope| {
                let worker = scope.spawn(|| task.checkpoint().is_ok());
                let start = std::time::Instant::now();
                while !task.pause_info().1 && start.elapsed() < Duration::from_secs(2) {
                    std::thread::sleep(Duration::from_millis(1))
                }
                let parked = task.pause_info().1;
                if cancel {
                    task.cancel()
                } else {
                    task.request_pause(false)
                }
                assert!(parked);
                assert_eq!(worker.join().unwrap(), !cancel);
                assert!(!task.pause_info().1);
            })
        }
    }
}
