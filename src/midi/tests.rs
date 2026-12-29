use super::*;
use std::{fs, path::PathBuf};
#[test]
fn clear_retriggers() {
    let n = |start, pitch| Note {
        start,
        end: 4000,
        pitch,
        velocity: 96,
    };
    let mut v = vec![n(2200, 42), n(100, 42), n(100, 44), n(123, 42)];
    clean(&mut v, 3600);
    assert_eq!(v.len(), 3);
    assert_eq!(v[0].end, 2200);
    assert_eq!(v[1].end, 3600);
    assert_eq!(v[2].end, 3600);
}
fn fixture(name: &str) -> PathBuf {
    std::env::var_os("DETTATO_FIXTURES")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("CARGO_TARGET_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("target"))
                .join("separator/det-reference")
        })
        .join(name)
}
fn f32vec(name: &str) -> Vec<f32> {
    fs::read(fixture(name))
        .unwrap()
        .chunks_exact(4)
        .map(|v| f32::from_le_bytes(v.try_into().unwrap()))
        .collect()
}
fn metrics(label: &str, x: &[f32], y: &[f32]) -> f64 {
    assert_eq!(x.len(), y.len());
    let rms = |a: f64| (a / x.len() as f64).sqrt();
    let err = rms(x.iter().zip(y).map(|(a, b)| f64::from(a - b).powi(2)).sum());
    let rel = err / rms(y.iter().map(|a| f64::from(*a).powi(2)).sum());
    eprintln!("{label} RMS {err:.6} relative {rel:.6}");
    rel
}
#[test]
#[ignore = "requires optional reference files and inference runtime"]
fn upstream_match_drums() -> Result<()> {
    let _rt = engine::Runtime::init()?;
    let x = f32vec("drums.f32");
    let f = features::drum_features(&x);
    let ref_f = f32vec("drums_features.f32");
    metrics("drum front", &f, &ref_f);
    let (hits, which) = drums::process(&mut open(drums::MODEL)?, &x, |_| {})?;
    let ref_drums: Vec<serde_json::Value> =
        serde_json::from_slice(&fs::read(fixture("hits.json"))?)?;
    let matched = ref_drums
        .iter()
        .filter(|n| {
            hits.iter().any(|h| {
                h.pitch as u64 == n["pitch"].as_u64().unwrap()
                    && h.start == (n["onset"].as_f64().unwrap() * RATE as f64).round() as usize
            })
        })
        .count();
    eprintln!(
        "{which} {} hits, {matched}/{} matched",
        hits.len(),
        ref_drums.len()
    );
    assert!(matched * 100 >= ref_drums.len() * 95);
    Ok(())
}
#[test]
#[ignore = "requires optional reference files and inference runtime"]
fn upstream_match_pitched() -> Result<()> {
    let _rt = engine::Runtime::init()?;
    let mut net = open(notes::MODEL)?;
    let mut evidence = open(notes::EVIDENCE)?;
    for name in ["Bass", "Other", "Vocals"] {
        let x = f32vec(&format!("{name}.f32"));
        let y = features::mono16(&x, 1.);
        let ref_y = f32vec(&format!("{name}.mono"));
        eprintln!("{name} tuning {:?}", features::tuning(&y));
        metrics("mono16", &y, &ref_y);
        if name == "Bass" {
            let mut front = features::Front::new();
            front.fill(&ref_y, 0);
            metrics("hcqt", &front.features, &f32vec("hcqt.f32"));
        }
        let mut notes = notes::process(&mut net, Some(&mut evidence), &x, |_| {})?;
        let original = notes.len();
        clean(&mut notes, x.len());
        let file = fs::read(fixture(&format!("{name}.repaired.json")))?;
        let reference: serde_json::Value = serde_json::from_slice(&file)?;
        let mut reference = reference["pitch"]
            .as_array()
            .unwrap()
            .iter()
            .zip(reference["onset"].as_array().unwrap())
            .map(|(p, t)| Note {
                pitch: p.as_u64().unwrap() as u8,
                start: (t.as_f64().unwrap() * RATE as f64).round() as usize,
                end: x.len(),
                velocity: 80,
            })
            .collect::<Vec<_>>();
        clean(&mut reference, x.len());
        let found = |n: &Note, list: &[Note]| {
            list.iter()
                .any(|a| a.pitch == n.pitch && a.start.abs_diff(n.start) < RATE * 30 / 1000)
        };
        let m = reference.iter().filter(|n| found(n, &notes)).count();
        let p = notes.iter().filter(|n| found(n, &reference)).count();
        eprintln!(
            "{name} · {original} before merge · {m}/{} upstream · {p}/{} predicted",
            reference.len(),
            notes.len()
        );
        assert!(m * 100 >= reference.len() * 90 && p * 100 >= notes.len() * 90)
    }
    Ok(())
}

#[test]
fn roles_and_cached_routes() {
    use crate::{Sound, Track};
    let sound = Sound::new(vec![[0.; 2]; RATE]).unwrap();
    let mut s = Session::from_mix("demo.wav".as_ref(), sound.clone(), 44100);
    for (i, name) in ["Drums", "Bass", "Pitched Percussion", "Vocals"]
        .into_iter()
        .enumerate()
    {
        let mut t = Track::new(i, name, sound.clone());
        t.detected = Some(Arc::new(Part {
            route: if i == 0 { Route::Drums } else { Route::Notes },
            notes: vec![],
            detail: Detail::Full,
            program: 0,
            engine: "fixture".into(),
        }));
        s.stems.push(t)
    }
    let mut plan = Plan::for_session(&s);
    assert_eq!(
        plan.routes,
        [Route::Drums, Route::Bass, Route::Notes, Route::Notes]
    );
    let original = transcribe(&s, &plan, &Task::default()).unwrap();
    assert_eq!(original.stems[1].midi.as_ref().unwrap().route, Route::Bass);
    plan.routes[1] = Route::Skip;
    let sparse = transcribe(&original, &plan, &Task::default()).unwrap();
    assert!(sparse.stems[1].midi.is_none());
    plan.routes[1] = Route::Notes;
    let unfiltered = transcribe(&sparse, &plan, &Task::default()).unwrap();
    assert!(Arc::ptr_eq(
        unfiltered.stems[1].midi.as_ref().unwrap(),
        s.stems[1].detected.as_ref().unwrap()
    ));
    let task = Task::default();
    task.cancel();
    assert!(transcribe(&s, &plan, &task).is_err());
    assert!(!s.has_midi());
}
#[test]
#[ignore = "Read a developer MIDI and matching WAV directory to exercise the cached bass pass"]
fn replay_bass() -> Result<()> {
    let dir = PathBuf::from(std::env::var_os("STEM_WAV").ok_or("Missing STEM_WAV")?);
    let notes = PathBuf::from(std::env::var_os("STEM_MIDI").ok_or("Missing STEM_MIDI")?);
    let all: Vec<Part> = serde_json::from_slice(&fs::read(notes)?)?;
    let mut paths = fs::read_dir(dir)?
        .filter_map(|p| p.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|v| v == "wav"))
        .collect::<Vec<_>>();
    paths.sort();
    let s = crate::audio::load(&paths, &Task::default())?;
    assert_eq!(all.len(), s.tracks());
    for (t, m) in s.stems.iter().zip(all) {
        if Route::for_name(&t.name) == Route::Bass {
            let bass = bass::line(&t.audio, &m.notes);
            eprintln!(
                "Bass {} -> {}  {}",
                m.notes.len(),
                bass.len(),
                serde_json::to_string(&bass)?
            );
            assert!(!bass.is_empty());
            assert!(bass.windows(2).all(|a| a[0].end <= a[1].start));
        }
    }
    Ok(())
}

#[test]
fn instrument_names_and_mixed_rates() {
    use crate::{Sound, Track};
    for name in ["02 Bass", "Sub-Bass", "SynthBass", "808", "Bassline"] {
        assert_eq!(Route::for_name(name), Route::Bass)
    }
    for name in [
        "Drum kit",
        "Schlagzeug",
        "Bass Drum",
        "Kick",
        "hi_hats",
        "Percussion",
        "Congas",
    ] {
        assert_eq!(Route::for_name(name), Route::Drums)
    }
    for name in [
        "Kitchen",
        "Bride",
        "Bassoon",
        "Pitched Percussion",
        "Drum & Bass",
        "Melodic Perc",
    ] {
        assert_eq!(Route::for_name(name), Route::Notes)
    }
    assert_eq!(program("Bassoon"), 70);
    let audio = Sound::new(vec![[0.; 2]; 50]).unwrap();
    let mut s = Session::from_mix("demo.wav".as_ref(), audio.clone(), 32000);
    for (i, hz) in [32000, 44100, 48000, 22050].into_iter().enumerate() {
        s.stems
            .push(Track::new(i, "Drums", audio.clone()).with_input_rate(hz))
    }
    let mut plan = Plan::for_session(&s);
    assert_eq!(
        plan.routes,
        [Route::Skip, Route::Drums, Route::Drums, Route::Skip]
    );
    plan.routes[0] = Route::Drums;
    assert!(transcribe(&s, &plan, &Task::default()).is_err());
}

#[test]
#[ignore = "Re-export a cached transcription without re-running any models"]
fn export_cached() -> Result<()> {
    let root = PathBuf::from(std::env::var_os("STEM_WAV").ok_or("Missing STEM_WAV")?);
    let import = std::env::var_os("STEM_MIDI").ok_or("Missing STEM_MIDI")?;
    let dest = PathBuf::from(std::env::var_os("STEM_CACHE_OUT").ok_or("Missing STEM_CACHE_OUT")?);
    let mut files = fs::read_dir(root)?
        .filter_map(|e| e.ok().map(|p| p.path()))
        .filter(|p| p.extension().is_some_and(|v| v == "wav"))
        .collect::<Vec<_>>();
    files.sort();
    let task = Task::default();
    let mut song = crate::audio::load(&files, &task)?;
    let parts: Vec<Part> = serde_json::from_slice(&fs::read(import)?)?;
    assert_eq!(parts.len(), song.tracks());
    for (track, part) in song.stems.iter_mut().zip(parts) {
        track.detected = Some(Arc::new(part))
    }
    if let Ok(bpm) = std::env::var("STEM_BPM") {
        song.bpm = bpm.parse()?
    }
    if let Ok(k) = std::env::var("STEM_KEY") {
        song.key = crate::grid::Key::parse(&k)
    }
    let mut plan = Plan::for_session(&song);
    let mut filtered = transcribe(&song, &plan, &task)?;
    for (name, threshold) in [("complete.mid", 0.), ("focus.mid", 0.008)] {
        for (track, r) in song.stems.iter().zip(&mut plan.routes) {
            if track.audio.rms < threshold
                || track.detected.as_ref().unwrap().notes.is_empty() && threshold > 0.
            {
                *r = Route::Skip
            }
        }
        if threshold > 0. {
            filtered = transcribe(&song, &plan, &task)?
        }
        use std::io::Write;
        let data = encode(&filtered)?;
        fs::File::create_new(dest.join(name))?.write_all(&data)?;
        eprintln!(
            "{name}    {} tracks, {} notes",
            plan.count(),
            filtered
                .stems
                .iter()
                .filter_map(|t| t.midi.as_ref())
                .map(|p| p.notes.len())
                .sum::<usize>()
        );
    }
    Ok(())
}
