//! Relative paths keep the exported directory movable between machines.
use super::*;
use crate::midi;
use serde_json::json;

pub(super) fn write(
    s: &Session,
    root: &Path,
    stem: &str,
    format: Formats,
    meter: &Meter<'_>,
) -> Result<()> {
    let complete = format.midi.then_some("MIDI/Complete.mid");
    if let Some(path) = complete {
        fs::create_dir(root.join("MIDI"))?;
        fs::write(root.join(path), midi::encode(s)?)?;
    }
    let mut tracks = Vec::new();
    let mut rows = String::new();
    for (i, t) in s.stems.iter().enumerate() {
        meter.task.checkpoint()?;
        let file = track_name(s, i);
        let audio = format!("Audio/{file}");
        let part = if t.midi.is_some() {
            let path = format!("MIDI/{}.mid", file.trim_end_matches(".wav"));
            fs::write(root.join(&path), midi::encode_selected(s, Some(i))?)?;
            Some(path)
        } else {
            None
        };
        tracks.push(json!({"number":i+1,"name":t.name,"audio":audio,"midi":part,
            "notes":t.midi.as_ref().map(|p|p.notes.len()),"start_frame":0}));
        write!(
            rows,
            "<tr><td>{}</td><td>{}</td><td>{}</td></tr>",
            esc(&t.name),
            esc(&file),
            part.as_ref().map_or_else(|| "—".into(), |p| esc(p))
        )
        .unwrap();
    }
    let (num, den) = s.meter.parts();
    let key = s.key.map(|k| k.name());
    let project = format!("{stem}.dawproject");
    let encoding = if format.float {
        "32-bit float"
    } else {
        "24-bit PCM"
    };
    let signature = format!("{num}/{den}");
    let manifest = json!({
        "schema_version":1, "title":s.title,"bpm":s.bpm,"key":key,"time_signature":signature,
        "sample_rate_hz":RATE,"channels":2,"frames":s.frames(),"source_offset_frames":s.start,
        "duration_seconds":s.original.seconds(),"audio_format":encoding,
        "wav_gain":if format.float {1.0}else{meter.scale},"project_gain":meter.scale,
        "dawproject":project,"midi":complete,"tracks":tracks
    });
    fs::write(
        root.join("Session.json"),
        serde_json::to_vec_pretty(&manifest)?,
    )?;
    let midi_hint = if format.midi {
        "Import MIDI/Complete.mid once for all transcribed parts, or use individual MIDI files. Start at bar 1 and assign instruments. Drums use channel 10. Mute matching audio to avoid doubling."
    } else {
        "This export contains audio only. To include editable notes, transcribe tracks in Musicus with N and export the bundle again."
    };
    let html = format!(
        r#"<!doctype html><html lang="en"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{title} · Musicus</title><style>
body{{margin:3rem auto;padding:0 5%;max-width:56rem;font:16px/1.55 system-ui;color:#212639;overflow-wrap:anywhere}}
header{{color:#b43c13;font-weight:700;letter-spacing:.1em}}h1{{margin:.3em 0}}h2{{margin:1.5em 0 .4em}}
table{{border-collapse:collapse;width:100%;table-layout:fixed}}th,td{{text-align:left;border-bottom:1px solid #d7dae3;padding:.5em}}
strong{{color:#234f60}}aside{{background:#edf7f6;padding:1em;border-left:4px solid #228577}}
</style><header>MUSICUS / UNIVERSAL STUDIO BUNDLE</header><h1>{title}</h1>
<aside><strong>{bpm} BPM · {signature} · {key} · 44.1 kHz stereo · {encoding}</strong><br>
Set the tempo and meter first. Place every file from Audio on its own track at bar 1. Leave stretching off to preserve timing. The exported passage starts at zero.</aside>
<h2>Choose one audio import method</h2>
<p><strong>DAWproject</strong> · Open or import <b>{project}</b> in Bitwig Studio, Studio One, Cubase, Cubasis, VST Live or n-Track Studio with DAWproject support. The project already contains the audio. Use the WAV files if the project does not open.</p>
<p><strong>Ableton Live</strong> · Drag the WAVs into Arrangement View. Hold Cmd on Mac or Ctrl on Windows while dropping to create separate tracks. Check that Warp is off.</p>
<p><strong>FL Studio</strong> · Drop each WAV on a separate Playlist track at the same starting position.</p>
<p><strong>Pro Tools</strong> · Use File → Import → Audio. Select the WAV files and place them on new tracks at Session Start.</p>
<p><strong>GarageBand and Logic Pro for Mac</strong> · Drag the WAVs onto separate audio tracks. For an experimental .band project, choose the separate GarageBand export in Musicus.</p>
<h2>Editable notes</h2><p>{midi_hint}</p>
<h2>Track list</h2><table><thead><tr><th>Track</th><th>Audio</th><th>MIDI</th></tr></thead><tbody>{rows}</tbody></table>
<p>Session.json contains timing, gain and relative file paths. Keep the bundle together when moving it.</p></html>"#,
        title = esc(&s.title),
        bpm = s.bpm,
        key = esc(key.as_deref().unwrap_or("Key unspecified")),
        project = esc(&project)
    );
    fs::write(root.join("Import Instructions.html"), html)?;
    Ok(())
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
    fn bundle_round_trip() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let sound = Sound::new(vec![[1.25, -0.2]; RATE])?;
        let mut s = Session::from_mix("Song.wav".as_ref(), sound.clone(), 44100);
        s.title = "<Song> & Mix".into();
        s.bpm = 85.25;
        s.key = Key::parse("Dm");
        s.meter = Signature::Six;
        s.start = RATE * 3;
        for name in ["Piano", "Bass / Lead", "<script>", "Drums"] {
            s.stems.push(Track::new(s.tracks(), name, sound.clone()));
        }
        let mut options = Formats {
            bundle: true,
            ..Formats::default()
        };
        let first = save(&s, tmp.path(), options, &Task::default())?;
        assert!(!first.join("MIDI").exists());
        assert!(!first.join("_Song_ & Mix.band").exists());
        let html = fs::read_to_string(first.join("Import Instructions.html"))?;
        assert!(
            html.contains("audio only")
                && !html.contains("<script>")
                && html.contains("&lt;script&gt;")
        );
        for i in [0, 1, 3] {
            s.stems[i].midi = Some(std::sync::Arc::new(Part {
                route: if i == 3 { Route::Drums } else { Route::Notes },
                detail: Detail::Full,
                program: 2,
                engine: "test".into(),
                notes: vec![Note {
                    start: 999,
                    end: 1400,
                    pitch: 40,
                    velocity: 99,
                }],
            }));
        }
        options.float = true;
        let path = save(&s, tmp.path(), options, &Task::default())?;
        assert_ne!(path, first);
        let data: serde_json::Value =
            serde_json::from_slice(&fs::read(path.join("Session.json"))?)?;
        assert_eq!(data["key"], "Dm");
        assert_eq!(data["time_signature"], "6/8");
        assert_eq!(data["source_offset_frames"], RATE * 3);
        assert_eq!(data["bpm"], 85.25);
        assert_eq!(data["tracks"][1]["midi"], "MIDI/02 Bass _ Lead.mid");
        assert!(data["tracks"][2]["midi"].is_null());
        assert_eq!(fs::read_dir(path.join("MIDI"))?.count(), 4);
        let complete = fs::read(path.join("MIDI/Complete.mid"))?;
        assert_eq!(complete, midi::encode(&s)?);
        assert!(path.join(data["dawproject"].as_str().unwrap()).is_file());
        for (i, t) in data["tracks"].as_array().unwrap().iter().enumerate() {
            let wav = fs::read(path.join(t["audio"].as_str().unwrap()))?;
            assert_eq!(f32::from_le_bytes(wav[56..60].try_into().unwrap()), 1.25);
            if let Some(file) = t["midi"].as_str() {
                let part = fs::read(path.join(file))?;
                assert_eq!(&part[8..14], &[0, 1, 0, 2, 3, 192]);
                let channel = if i == 3 { 9 } else { i as u8 };
                assert!(part.windows(3).any(|w| w == [0x90 | channel, 40, 99]));
                let start = 22 + u32::from_be_bytes(part[18..22].try_into().unwrap()) as usize;
                assert!(
                    complete
                        .windows(part.len() - start)
                        .any(|w| w == &part[start..])
                );
            }
        }
        Ok(())
    }
}
