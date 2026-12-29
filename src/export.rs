//! Dry, phase-aligned export. Monitoring never changes a saved track.
use super::{Frame, RATE, Result, Session, Task};
use std::{
    fmt::Write as FmtWrite,
    fs::{self, File},
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};
mod band;
mod bundle;

#[derive(Clone, Copy)]
pub struct Formats {
    pub bundle: bool,
    pub wav: bool,
    pub apple: bool,
    pub dawproject: bool,
    pub float: bool,
    pub midi: bool,
}
impl Default for Formats {
    fn default() -> Self {
        Self {
            bundle: false,
            wav: true,
            apple: cfg!(target_os = "macos"),
            dawproject: cfg!(windows),
            float: false,
            midi: false,
        }
    }
}
impl Formats {
    pub fn all() -> Self {
        Self {
            bundle: false,
            wav: true,
            apple: true,
            dawproject: true,
            float: false,
            midi: false,
        }
    }
    fn resolved(self, s: &Session) -> Self {
        if self.bundle {
            Self {
                bundle: true,
                wav: true,
                apple: false,
                dawproject: true,
                float: self.float,
                midi: s.has_midi(),
            }
        } else {
            self
        }
    }
    pub fn count(&self) -> usize {
        if self.bundle {
            return 1;
        }
        self.wav as usize + self.apple as usize + self.dawproject as usize + self.midi as usize
    }
    fn audio_passes(&self) -> usize {
        self.wav as usize + self.apple as usize + self.dawproject as usize
    }
    pub fn size(self, s: &Session) -> u64 {
        self.resolved(s).estimated_bytes(s)
    }
    fn estimated_bytes(&self, s: &Session) -> u64 {
        let midi = if self.midi {
            96 + s
                .stems
                .iter()
                .filter_map(|t| {
                    t.midi
                        .as_ref()
                        .map(|m| (48 + t.name.len() * 2 + m.notes.len() * 10) as u64)
                })
                .sum::<u64>()
        } else {
            0
        };
        (if self.bundle { midi * 2 + 8192 } else { midi })
            + ((if self.wav {
                if self.float { 8 } else { 6 }
            } else {
                0
            } + 6 * (self.apple as usize + self.dawproject as usize))
                * s.tracks()
                * s.frames()) as u64
    }
}
pub fn filename(input: &str) -> String {
    let mut name = String::new();
    for ch in input.trim().chars() {
        if name.len() + ch.len_utf8() > 80 {
            break;
        }
        name.push(if ch.is_control() || "/\\:?*\"<>|".contains(ch) {
            '_'
        } else {
            ch
        });
    }
    let n = name.trim_matches([' ', '.']);
    if n.is_empty() {
        return "Musicus".to_string();
    }
    let bare = n.split('.').next().unwrap().to_ascii_uppercase();
    let reserved = matches!(bare.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((bare.starts_with("COM") || bare.starts_with("LPT"))
            && bare.len() == 4
            && bare.as_bytes()[3].is_ascii_digit());
    if reserved {
        format!("_{n}")
    } else {
        n.to_owned()
    }
}
fn esc(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() && !matches!(c, '\u{fffe}' | '\u{ffff}'))
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
fn header(w: &mut impl Write, n: usize, float: bool, apple: bool) -> Result<()> {
    let size: u32 = (n * if float { 8 } else { 6 }).try_into()?;
    let offset: u32 = if apple {
        4096
    } else if float {
        56
    } else {
        44
    };
    let riff = size.checked_add(offset - 8).ok_or("WAV exceeds 4 GiB")?;
    w.write_all(b"RIFF")?;
    w.write_all(&riff.to_le_bytes())?;
    w.write_all(b"WAVE")?;
    if apple {
        w.write_all(b"JUNK")?;
        w.write_all(&28u32.to_le_bytes())?;
        w.write_all(&riff.to_le_bytes())?;
        w.write_all(&[0u8; 24])?;
    }
    w.write_all(b"fmt ")?;
    w.write_all(&(if apple { 40u32 } else { 16 }).to_le_bytes())?;
    w.write_all(
        &(if apple {
            65534u16
        } else if float {
            3
        } else {
            1
        })
        .to_le_bytes(),
    )?;
    w.write_all(&2u16.to_le_bytes())?;
    w.write_all(&(RATE as u32).to_le_bytes())?;
    let block: u16 = if float { 8 } else { 6 };
    w.write_all(&(RATE as u32 * block as u32).to_le_bytes())?;
    w.write_all(&block.to_le_bytes())?;
    w.write_all(&(block * 4).to_le_bytes())?;
    if apple {
        w.write_all(&[
            22, 0, 24, 0, 3, 0, 0, 0, 1, 0, 0, 0, 0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113,
        ])?;
        w.write_all(b"FLLR")?;
        w.write_all(&3984u32.to_le_bytes())?;
        w.write_all(&[0; 3984])?;
    } else if float {
        w.write_all(b"fact")?;
        w.write_all(&4u32.to_le_bytes())?;
        w.write_all(&(n as u32).to_le_bytes())?;
    }
    w.write_all(b"data")?;
    w.write_all(&size.to_le_bytes())?;
    Ok(())
}

pub fn factor(s: &Session) -> f32 {
    let high = s.stems.iter().map(|v| v.audio.peak).fold(0., f32::max);
    if high >= 1. { 0.99998 / high } else { 1. }
}
struct Meter<'a> {
    task: &'a Task,
    done: usize,
    total: usize,
    scale: f32,
}
impl Meter<'_> {
    fn write(&mut self, w: &mut impl Write, samples: &[Frame], float: bool) -> Result<()> {
        let mut data = Vec::with_capacity(16384 * 6);
        for block in samples.chunks(16384) {
            self.task.check()?;
            if float {
                w.write_all(bytemuck::cast_slice(block))?;
            } else {
                data.clear();
                for &v in block.as_flattened() {
                    let q = (v * (self.scale * 8_388_608.))
                        .round()
                        .clamp(-8_388_608., 8_388_607.) as i32;
                    data.extend_from_slice(&q.to_le_bytes()[..3]);
                }
                w.write_all(&data)?;
            }
            self.done += block.len();
            self.task.set(self.done as f32 / self.total as f32);
        }
        Ok(())
    }
}
fn track_name(s: &Session, i: usize) -> String {
    format!("{:02} {}.wav", i + 1, filename(&s.stems[i].name))
}
fn project_xml(s: &Session) -> String {
    let seconds = s.original.seconds();
    let beats = seconds * s.bpm / 60.;
    let (num, den) = s.meter.parts();
    let mut xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<Project version="1.0">
<Application name="Musicus Stem Separator" version="{}"/>
<Transport><Tempo unit="bpm" min="20" max="666" value="{}" id="tempo" name="Tempo"/><TimeSignature numerator="{num}" denominator="{den}" id="meter"/></Transport>
<Structure>
"#,
        env!("CARGO_PKG_VERSION"),
        s.bpm
    );
    let mut arrangement = String::new();
    for (i, tr) in s.stems.iter().enumerate() {
        let [r, g, b] = tr.color;
        let color = format!("#{r:02X}{g:02X}{b:02X}");
        let name = esc(&tr.name);
        let path = esc(&track_name(s, i));
        writeln!(
            xml,
            r#"<Track contentType="audio" loaded="true" id="t{i}" name="{name}" color="{color}">
<Channel audioChannels="2" destination="main" role="regular" solo="false" id="ch{i}">
<Mute value="false" id="m{i}"/><Pan unit="normalized" min="0" max="1" value="0.5" id="pan{i}"/>
<Volume unit="linear" min="0" max="2" value="1" id="v{i}"/></Channel></Track>"#
        )
        .unwrap();
        writeln!(arrangement,r#"<Lanes id="lane{i}" track="t{i}"><Clips id="c{i}">
<Clip time="0" duration="{beats:.12}" contentTimeUnit="seconds" playStart="0" name="{name}" color="{color}">
<Audio timeUnit="seconds" channels="2" duration="{seconds:.12}" sampleRate="44100" id="a{i}"><File path="audio/{path}"/></Audio>
</Clip></Clips></Lanes>"#).unwrap();
    }
    xml.push_str(
        r#"<Track contentType="audio" loaded="true" id="master" name="Master">
<Channel audioChannels="2" role="master" solo="false" id="main">
<Mute value="false" id="mute"/><Pan unit="normalized" min="0" max="1" value="0.5" id="pan"/>
<Volume unit="linear" min="0" max="2" value="1" id="vol"/></Channel></Track>
</Structure><Arrangement id="arr"><Lanes timeUnit="beats" id="lanes">"#,
    );
    xml.push_str(&arrangement);
    xml.push_str(r#"<Lanes track="master" id="masterlane"><Clips id="mixclips"/></Lanes></Lanes></Arrangement><Scenes/></Project>"#);
    xml
}
fn dawproject(s: &Session, path: &Path, meter: &mut Meter) -> Result<()> {
    let mut zip = ZipWriter::new(BufWriter::new(File::create_new(path)?));
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    zip.start_file("project.xml", opts)?;
    zip.write_all(project_xml(s).as_bytes())?;
    zip.start_file("metadata.xml", opts)?;
    write!(
        zip,
        r#"<?xml version="1.0" encoding="UTF-8"?><MetaData><Title>{}</Title><Comment>Musicus · {}</Comment></MetaData>"#,
        esc(&s.title),
        esc(&s.engine)
    )?;
    for (i, track) in s.stems.iter().enumerate() {
        zip.start_file(format!("audio/{}", track_name(s, i)), opts)?;
        header(&mut zip, s.frames(), false, false)?;
        meter.write(&mut zip, &track.audio.pcm, false)?;
    }
    zip.finish()?.flush()?;
    Ok(())
}

/// Write only into a new staging directory. Cancellation cannot modify an earlier export.
pub fn save(s: &Session, dest: &Path, format: Formats, task: &Task) -> Result<PathBuf> {
    s.validate()?;
    task.check()?;
    if !dest.is_dir() || format.count() == 0 {
        return Err("Select an output folder and at least one format.".into());
    }
    let format = format.resolved(s);
    let folder = tempfile::Builder::new()
        .prefix(".musicus-")
        .tempdir_in(dest)?;
    let root = folder.path();
    let stem = filename(&s.title);
    let mut meter = Meter {
        task,
        done: 0,
        total: s.frames() * s.tracks() * format.audio_passes(),
        scale: factor(s),
    };
    if format.bundle {
        bundle::write(s, root, &stem, format, &meter)?;
    } else if format.midi {
        let file = crate::midi::encode(s)?;
        fs::write(root.join(format!("{stem}.mid")), file)?;
    }
    if format.wav {
        let wav = root.join(if format.bundle { "Audio" } else { "WAV" });
        fs::create_dir(&wav)?;
        for (i, t) in s.stems.iter().enumerate() {
            let mut out = BufWriter::new(File::create_new(wav.join(track_name(s, i)))?);
            header(&mut out, s.frames(), format.float, false)?;
            meter.write(&mut out, &t.audio.pcm, format.float)?;
            out.flush()?;
        }
    }
    if format.dawproject {
        dawproject(s, &root.join(format!("{stem}.dawproject")), &mut meter)?
    }
    if format.apple {
        band::create(s, &root.join(format!("{stem}.band")), &mut meter)?
    }
    task.check()?;
    let suffix = if format.bundle {
        "Universal Studio Bundle"
    } else {
        "Stems"
    };
    for index in 1u32..10000 {
        let label = if index == 1 {
            format!("{stem} - {suffix}")
        } else {
            format!("{stem} - {suffix} ({index})")
        };
        let path = dest.join(label);
        match fs::create_dir(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
        let entries = fs::read_dir(root)?.collect::<io::Result<Vec<_>>>()?;
        let mut moved = Vec::new();
        for entry in entries {
            let target = path.join(entry.file_name());
            if let Err(e) = fs::rename(entry.path(), &target) {
                for (a, b) in moved {
                    let _ = fs::rename(a, b);
                }
                let _ = fs::remove_dir(&path);
                return Err(e.into());
            }
            moved.push((target, entry.path()));
        }
        task.set(1.);
        return Ok(path);
    }
    Err("Could not reserve a new output folder.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Sound, Track,
        grid::{Key, Meter as Signature},
        midi::{Detail, Note, Part, Route},
    };
    #[test]
    fn aligned_and_safe_exports() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let audio = Sound::new(vec![[1.2, -0.4]; RATE / 5])?;
        let mut song = Session::from_mix("CON.wav".as_ref(), audio.clone(), 44100);
        song.bpm = 85.25;
        song.meter = Signature::Six;
        song.key = Key::parse("Dm");
        for (i, name) in ["Kick & Snare", "Bass / 🎵", "AUX"].into_iter().enumerate() {
            let mut t = Track::new(i, name, audio.clone());
            if i < 2 {
                t.midi = Some(std::sync::Arc::new(Part {
                    route: if i == 0 { Route::Drums } else { Route::Bass },
                    detail: Detail::Full,
                    program: 33,
                    engine: String::from("test"),
                    notes: vec![Note {
                        start: 800,
                        end: 1200,
                        pitch: 36,
                        velocity: 91,
                    }],
                }))
            }
            song.stems.push(t);
        }
        let mut formats = Formats::all();
        formats.midi = true;
        let output = save(&song, temp.path(), formats, &Task::default())?;
        assert!(output.ends_with("_CON - Stems"));
        let midi = fs::read(output.join("_CON.mid"))?;
        assert_eq!(&midi[8..14], &[0, 1, 0, 3, 3, 192]);
        assert!(midi.windows(7).any(|w| w == [0xff, 0x58, 4, 6, 3, 36, 8]));
        assert!(midi.windows(5).any(|w| w == [0xff, 0x59, 2, 255, 1]));
        assert!(output.join("WAV/03 _AUX.wav").is_file());
        assert!(
            output
                .join("_CON.band/Alternatives/000/ProjectData")
                .is_file()
        );
        assert!(output.join("_CON.dawproject").is_file());
        let xml = project_xml(&song);
        assert!(
            xml.contains("Kick &amp; Snare") && xml.contains("numerator=\"6\" denominator=\"8\"")
        );
        formats.wav = false;
        formats.apple = false;
        formats.dawproject = false;
        let again = save(&song, temp.path(), formats, &Task::default())?;
        assert_ne!(output, again);
        assert_eq!(fs::read_dir(&again)?.count(), 1);
        assert_eq!(fs::read(again.join("_CON.mid"))?, midi);
        formats.wav = true;
        formats.float = true;
        formats.midi = false;
        let third = save(&song, temp.path(), formats, &Task::default())?;
        let wav = fs::read(third.join("WAV/02 Bass _ 🎵.wav"))?;
        assert_eq!(f32::from_le_bytes(wav[56..60].try_into().unwrap()), 1.2);
        let cancel = Task::default();
        cancel.cancel();
        assert!(save(&song, temp.path(), formats, &cancel).is_err());
        assert_eq!(fs::read_dir(temp.path())?.count(), 3);
        Ok(())
    }
}
