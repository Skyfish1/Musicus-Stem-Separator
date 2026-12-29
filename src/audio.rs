//! Decode supported containers locally. Every channel passes through the same
//! band-limited resampler, anchored at input sample zero.
use crate::{Frame, MAX_FRAMES, MAX_TRACKS, RATE, Result, Session, Sound, Task, Track, title};
use std::{
    f64::consts::PI,
    fs::File,
    io,
    path::{Path, PathBuf},
};
use symphonia::core::{
    audio::SampleBuffer,
    codecs::{CODEC_TYPE_NULL, CODEC_TYPE_OPUS, DecoderOptions},
    errors::Error as SymError,
    formats::{FormatOptions, FormatReader},
    io::MediaSourceStream,
    meta::MetadataOptions,
    probe::Hint,
};

pub const EXTENSIONS: &[&str] = &[
    "wav", "wave", "mp3", "m4a", "mp4", "aac", "flac", "oga", "ogg", "aif", "aiff", "caf", "opus",
    "webm", "mkv",
];
const FILTER: usize = 64;
const STEPS: usize = 1024;
fn kernel(from: usize) -> Vec<[f32; FILTER]> {
    let cut = 0.952 * (RATE as f64 / from as f64).min(1.);
    (0..STEPS)
        .map(|i| {
            let mut taps = [0f32; FILTER];
            let mut sum = 0.;
            for (k, v) in taps.iter_mut().enumerate() {
                let x = k as f64 - (FILTER / 2 - 1) as f64 - i as f64 / STEPS as f64;
                let t = 2. * PI * x / FILTER as f64;
                let w = 0.42 + 0.5 * t.cos() + 0.08 * (2. * t).cos();
                let sinc = if x.abs() < 1e-12 {
                    cut
                } else {
                    (PI * cut * x).sin() / (PI * x)
                };
                *v = (sinc * w) as f32;
                sum += *v;
            }
            for v in &mut taps {
                *v /= sum;
            }
            taps
        })
        .collect()
}
pub fn resample(input: Vec<Frame>, from: usize, task: &Task) -> Result<Vec<Frame>> {
    if !(8000..=384000).contains(&from) || input.is_empty() {
        return Err("Empty audio or unsupported sample rate.".into());
    }
    if from == RATE {
        return Ok(input);
    }
    let n = (input.len() * RATE + from / 2) / from;
    if n > MAX_FRAMES {
        return Err("This recording is longer than 30 minutes.".into());
    }
    let table = kernel(from);
    let mut output = Vec::new();
    output.try_reserve_exact(n)?;
    for i in 0..n {
        if i % 8192 == 0 {
            task.check()?;
        }
        let time = i * from;
        let offset = (time / RATE) as isize - (FILTER / 2 - 1) as isize;
        let k = (time % RATE) * STEPS / RATE;
        let mut v = [0.; 2];
        if offset >= 0 && (offset as usize) + FILTER <= input.len() {
            let frames = &input[offset as usize..offset as usize + FILTER];
            for (&c, xy) in table[k].iter().zip(frames) {
                v[0] += c * xy[0];
                v[1] += c * xy[1];
            }
        } else {
            for (j, &c) in table[k].iter().enumerate() {
                let xy = input[(offset + j as isize).clamp(0, input.len() as isize - 1) as usize];
                v[0] += c * xy[0];
                v[1] += c * xy[1];
            }
        }
        output.push(v);
    }
    Ok(output)
}
/// Read the audio packets only. Opus pre-skip counts 48 kHz samples even
/// for a file encoded from another sample rate. End trim comes from the demuxer.
fn decode_opus(
    reader: &mut dyn FormatReader,
    id: u32,
    head: &[u8],
    task: &Task,
) -> Result<(Vec<Frame>, u32)> {
    if head.len() < 19
        || !head.starts_with(b"OpusHead")
        || head[8] > 15
        || head[18] != 0
        || !matches!(head[9], 1 | 2)
    {
        return Err("Only mono and stereo Opus files are supported.".into());
    }
    let channels = head[9] as usize;
    let mut skip = u16::from_le_bytes([head[10], head[11]]) as usize;
    let gain = 10f32.powf(i16::from_le_bytes([head[16], head[17]]) as f32 / (256. * 20.));
    struct Decoder(std::ptr::NonNull<opusic_sys::OpusDecoder>);
    impl Drop for Decoder {
        fn drop(&mut self) {
            // SAFETY: the handle returned from opus_decoder_create is owned here exactly once.
            unsafe { opusic_sys::opus_decoder_destroy(self.0.as_ptr()) }
        }
    }
    let mut err = 0;
    // SAFETY: validated mono/stereo and a supported sample rate. err is writable.
    let state = unsafe { opusic_sys::opus_decoder_create(48000, channels as i32, &mut err) };
    let decoder = Decoder(std::ptr::NonNull::new(state).ok_or("Opus decoder unavailable.")?);
    let mut output = Vec::new();
    let mut packet_audio = vec![0f32; 5760 * channels];
    loop {
        task.check()?;
        let packet = match reader.next_packet() {
            Ok(packet) => packet,
            Err(SymError::IoError(e)) if e.kind() == io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e.into()),
        };
        if packet.track_id() != id {
            continue;
        }
        if packet.buf().is_empty() {
            return Err("Empty Opus packet.".into());
        }
        let size = i32::try_from(packet.buf().len())?;
        // SAFETY: decoder remains live and exclusive. The nonempty packet slice and the
        // 120 ms output buffer cover the full input length and frame capacity per channel.
        let n = unsafe {
            opusic_sys::opus_decode_float(
                decoder.0.as_ptr(),
                packet.buf().as_ptr(),
                size,
                packet_audio.as_mut_ptr(),
                5760,
                0,
            )
        };
        if !(0..=5760).contains(&n) {
            return Err(format!("Invalid Opus packet ({n}).").into());
        }
        let frames = n as usize;
        let pre_skip = skip.min(frames);
        skip -= pre_skip;
        let start = pre_skip.max(packet.trim_start() as usize).min(frames);
        let end = frames.saturating_sub(packet.trim_end() as usize).max(start);
        if output.len() + end - start > MAX_FRAMES * 48000 / RATE {
            return Err("This recording is longer than 30 minutes.".into());
        }
        output.try_reserve(end - start)?;
        for xy in packet_audio[start * channels..end * channels].chunks_exact(channels) {
            output.push([xy[0] * gain, xy[channels - 1] * gain]);
        }
    }
    Ok((resample(output, 48000, task)?, 48000))
}

fn decode(path: &Path, task: &Task) -> Result<(Vec<Frame>, u32)> {
    let file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err("Choose a local audio file.".into());
    }
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|x| x.to_str()) {
        hint.with_extension(ext);
    }
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let options = FormatOptions {
        enable_gapless: true,
        ..Default::default()
    };
    let mut reader = symphonia::default::get_probe()
        .format(&hint, stream, &options, &MetadataOptions::default())?
        .format;
    if let Some(t) = reader
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec == CODEC_TYPE_OPUS)
    {
        let id = t.id;
        let head = t
            .codec_params
            .extra_data
            .as_deref()
            .ok_or("Missing Opus header.")?
            .to_vec();
        return decode_opus(reader.as_mut(), id, &head, task);
    }
    let codecs = symphonia::default::get_codecs();
    let (id, expected, mut decoder) = reader
        .tracks()
        .iter()
        .find_map(|t| {
            if t.codec_params.codec == CODEC_TYPE_NULL {
                return None;
            }
            codecs
                .make(&t.codec_params, &DecoderOptions::default())
                .ok()
                .map(|d| (t.id, t.codec_params.n_frames, d))
        })
        .ok_or("Unsupported audio codec. Try a WAV, MP3, FLAC or AAC file.")?;
    let mut rate = 0;
    let mut output = Vec::new();
    loop {
        task.check()?;
        let packet = match reader.next_packet() {
            Ok(packet) => packet,
            Err(SymError::IoError(e)) if e.kind() == io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e.into()),
        };
        if packet.track_id() != id {
            continue;
        }
        let audio = decoder.decode(&packet)?;
        let spec = *audio.spec();
        if rate != 0 && rate != spec.rate {
            return Err("The sample rate changes mid-song.".into());
        }
        rate = spec.rate;
        if !(8000..=384000).contains(&rate) || !(1..=2).contains(&spec.channels.count()) {
            return Err("Use mono or stereo audio at 8–384 kHz.".into());
        }
        let size = output.len() + audio.frames();
        if size > MAX_FRAMES * rate as usize / RATE {
            return Err("This recording is longer than 30 minutes.".into());
        }
        if audio.frames() == 0 {
            continue;
        }
        let mut buf = SampleBuffer::<f32>::new(audio.frames() as u64, spec);
        buf.copy_interleaved_ref(audio);
        output.try_reserve(size - output.len())?;
        for xy in buf.samples().chunks_exact(spec.channels.count()) {
            if xy.iter().any(|s| !s.is_finite()) {
                return Err("Invalid audio samples.".into());
            }
            output.push([xy[0], xy[xy.len() - 1]]);
        }
    }
    if output.is_empty() {
        return Err("This file contains no playable audio.".into());
    }
    if path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("wav"))
        && expected.is_some_and(|e| e > output.len() as u64 + 2)
    {
        return Err("Incomplete WAV file.".into());
    }
    Ok((resample(output, rate as usize, task)?, rate))
}

pub fn load(paths: &[PathBuf], task: &Task) -> Result<Session> {
    if paths.is_empty() || paths.len() > MAX_TRACKS {
        return Err("Choose one song or up to 12 aligned audio tracks.".into());
    }
    let mut stems = Vec::new();
    let mut sum: Vec<Frame> = Vec::new();
    let mut rate = 0;
    for (i, path) in paths.iter().enumerate() {
        task.check()?;
        let (pcm, sr) = decode(path, task).map_err(|e| format!("{} · {e}", title(path)))?;
        if paths.len() == 1 {
            let mut song = Session::from_mix(path, Sound::new(pcm)?, sr);
            task.set(0.75);
            song.analyze(task)?;
            task.set(1.);
            return Ok(song);
        }
        if i == 0 {
            sum.resize(pcm.len(), [0.; 2]);
        }
        rate = rate.max(sr);
        if sum.len() != pcm.len() {
            return Err("For multitrack import all files must have the same duration.".into());
        }
        for (s, f) in sum.iter_mut().zip(&pcm) {
            s[0] += f[0];
            s[1] += f[1];
        }
        let name = title(path);
        let name = if name
            .as_bytes()
            .get(0..2)
            .is_some_and(|p| p.iter().all(u8::is_ascii_digit))
            && name.as_bytes().get(2) == Some(&b' ')
        {
            &name[3..]
        } else {
            &name
        };
        stems.push(Track::new(i, name, Sound::new(pcm)?).with_input_rate(sr));
        task.set((i + 1) as f32 / paths.len() as f32);
    }
    let mut s = Session::from_mix(&paths[0], Sound::new(sum)?, rate);
    s.stems = stems;
    s.engine = "WAV".into();
    s.title = paths[0]
        .parent()
        .and_then(|v| v.file_name())
        .and_then(|x| x.to_str())
        .unwrap_or("Stems")
        .to_string();
    s.validate()?;
    s.analyze(task)?;
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resampling_alignment() {
        let mut a = vec![[0.5, -0.5]; 48000];
        a[24000] = [1., -1.];
        let b = resample(a, 48000, &Task::default()).unwrap();
        assert_eq!(b.len(), RATE);
        assert_eq!(
            b.iter()
                .enumerate()
                .max_by(|a, b| a.1[0].total_cmp(&b.1[0]))
                .unwrap()
                .0,
            22050
        );
        assert!(b.iter().all(|s| s[0] == -s[1]));
        assert!((b[100][0] - 0.5).abs() < 0.00001);
    }
    #[test]
    #[ignore = "Requires audio and a matching PCM reference as environment variables"]
    fn compare_decode() {
        let task = Task::default();
        let read = |key| {
            decode(&PathBuf::from(std::env::var_os(key).unwrap()), &task)
                .unwrap()
                .0
        };
        let a = read("STEM_INPUT");
        let b = read("STEM_REFERENCE");
        let (mut e, mut r) = (0., 0.);
        for (u, v) in a.as_flattened().iter().zip(b.as_flattened()) {
            e += f64::from(*u - *v).powi(2);
            r += f64::from(*v).powi(2);
        }
        let rel = (e / r).sqrt();
        eprintln!(
            "{} frames compared to {}. Relative RMS {:.3} dB",
            a.len(),
            b.len(),
            20. * rel.log10()
        );
        assert_eq!(a.len(), b.len());
        assert!(rel < 0.02, "decode mismatch: {rel}");
    }
    #[test]
    fn invalid_samples() {
        assert!(Sound::new(vec![[f32::NAN, 0.]]).is_err());
    }
}
