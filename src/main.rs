#![cfg_attr(windows, windows_subsystem = "windows")]
use musicus_stems::{
    RATE, Result, Task, audio,
    engine::{self, Mode},
    export, midi,
};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    time::Instant,
};
mod ui;
#[allow(dead_code)]
mod widgets;

const USAGE: &str = "--split fast|six|quality INPUT OUTPUT_DIR [START_SEC END_SEC] [--midi|--midi-fast] [--bpm N] [--key Dm|none] [--boost]\n--collect OUTPUT_DIR AUDIO1 AUDIO2 ... [--midi] or --midi OUTPUT_DIR AUDIO... [--quick] [--raw-notes] [--skip-quiet] [--bpm N] [--key Dm|none]\n--analyze AUDIO...\nExport options: --bundle (split/collect), --title NAME --meter 4/4|3/4|6/8|12/8\n--boost allows up to four inference threads and DeFormer GPU acceleration on supported Macs. Default is Eco (one).";
fn cli(input: &[OsString]) -> Result<()> {
    let midi_only = input[0] == "--midi";
    let mut midi = midi_only;
    let mut quick = false;
    let mut raw = false;
    let mut skip_quiet = false;
    let mut bpm = None;
    let mut key = None;
    let mut name = None;
    let mut bundle = false;
    let mut boost = false;
    let mut meter = None;
    let mut list = vec![input[0].clone()];
    let mut tail = input[1..].iter();
    while let Some(flag) = tail.next() {
        match flag.to_str().unwrap_or("") {
            "--midi" => midi = true,
            "--bundle" if !midi_only => bundle = true,
            "--boost" => boost = true,
            "--raw-notes" => {
                midi = true;
                raw = true
            }
            "--skip-quiet" => {
                midi = true;
                skip_quiet = true
            }
            "--quick" | "--midi-fast" => {
                quick = true;
                midi = true
            }
            "--bpm" => {
                let n = tail
                    .next()
                    .ok_or("Missing BPM")?
                    .to_string_lossy()
                    .parse::<f64>()?;
                if !(30.0..=300.).contains(&n) {
                    return Err("Choose a tempo between 30 and 300 BPM.".into());
                }
                bpm = Some((n * 100.).round() / 100.)
            }
            "--meter" => {
                use musicus_stems::grid::Meter;
                meter = Some(match tail.next().and_then(|s| s.to_str()) {
                    Some("4/4") => Meter::Four,
                    Some("3/4") => Meter::Three,
                    Some("6/8") => Meter::Six,
                    Some("12/8") => Meter::Twelve,
                    _ => return Err("Choose 4/4, 3/4, 6/8 or 12/8.".into()),
                });
            }
            "--key" => {
                let k = tail.next().ok_or("Missing key")?.to_string_lossy();
                key = Some(if k == "none" {
                    None
                } else {
                    Some(musicus_stems::grid::Key::parse(&k).ok_or("Use C, Am, Eb, F#m, etc.")?)
                });
            }
            "--title" => {
                name = Some(
                    tail.next()
                        .ok_or("Missing title")?
                        .to_string_lossy()
                        .to_string(),
                )
            }
            "--" => {
                list.extend(tail.cloned());
                break;
            }
            x if x.starts_with("--") => return Err(USAGE.into()),
            _ => list.push(flag.clone()),
        }
    }
    let args = list.as_slice();
    if let Some(dir) = args.get(if args[0] == "--split" { 3 } else { 1 })
        && !Path::new(dir).is_dir()
    {
        return Err("Choose an existing output directory.".into());
    }
    let task = Task::for_inference(boost);
    let start = Instant::now();
    let (mut song, dir) =
        if (args[0] == "--collect" && args.len() >= 4) || (midi_only && args.len() >= 3) {
            let list = args[2..].iter().map(PathBuf::from).collect::<Vec<_>>();
            (audio::load(&list, &task)?, Path::new(&args[1]))
        } else if args[0] == "--split" && matches!(args.len(), 4 | 6) {
            let mode = Mode::parse(&args[1].to_string_lossy())?;
            let song = audio::load(&[PathBuf::from(&args[2])], &task)?;
            let range = if args.len() == 6 {
                let pos = |x: &OsString| -> Result<usize> {
                    let n = x.to_string_lossy().parse::<f64>()?;
                    if !n.is_finite() || n < 0. {
                        return Err("Invalid time".into());
                    }
                    Ok((n * RATE as f64).round() as usize)
                };
                pos(&args[4])?..pos(&args[5])?
            } else {
                0..song.frames()
            };
            if range.is_empty() || range.end > song.frames() {
                return Err("Choose a non-empty selection inside the recording.".into());
            }
            eprintln!(
                "{} · {:.3} s · {} windows",
                mode.model(),
                range.len() as f64 / RATE as f64,
                mode.starts(range.len()).len()
            );
            eprintln!("{} CPU thread(s)", task.threads());
            let result = engine::separate(&song, range, mode, &task)?;
            eprintln!("Inference {:.3}s", start.elapsed().as_secs_f64());
            (result, Path::new(&args[3]))
        } else {
            return Err(USAGE.into());
        };
    if song.stems.is_empty() && midi_only {
        song.stems.push(
            musicus_stems::Track::new(0, &song.title, song.original.clone())
                .with_input_rate(song.input_rate),
        );
    }
    if let Some(m) = meter {
        song.meter = m
    }
    if let Some(n) = bpm {
        song.bpm = n
    }
    if let Some(k) = key {
        song.key = k
    }
    if let Some(t) = name {
        song.title = t
    }
    eprintln!(
        "Grid {:.2} BPM · {} · {}",
        song.bpm,
        song.meter.label(),
        song.key.map_or_else(|| "No key".to_string(), |k| k.name())
    );
    for tr in &song.stems {
        eprintln!(
            "{:18} peak={:6.3} RMS={:6.1} dBFS",
            tr.name,
            tr.audio.peak,
            20. * tr.audio.rms.max(1e-9).log10()
        );
    }
    if midi {
        let mut plan = midi::Plan::for_session(&song);
        if quick {
            plan.detail = midi::Detail::Quick
        }
        if plan.count() != song.tracks() {
            eprintln!("Skipping drum detection below 40 kHz.")
        }
        for (track, route) in song.stems.iter().zip(&mut plan.routes) {
            if raw && *route == midi::Route::Bass {
                *route = midi::Route::Notes
            }
            if skip_quiet && track.audio.rms < 0.008 {
                *route = midi::Route::Skip
            }
        }
        let t = Instant::now();
        eprintln!(
            "Transcribing {} parts · {:?} · {} CPU thread(s)",
            plan.count(),
            plan.detail,
            task.threads()
        );
        song = midi::transcribe(&song, &plan, &task)?;
        for tr in &song.stems {
            if let Some(p) = &tr.midi {
                eprintln!("{:18} {} notes · {}", tr.name, p.notes.len(), p.engine)
            }
        }
        eprintln!("MIDI inference {:.3}s", t.elapsed().as_secs_f64());
    }
    let mut formats = export::Formats::all();
    formats.bundle = bundle;
    formats.midi = midi;
    if midi_only {
        formats.wav = false;
        formats.apple = false;
        formats.dawproject = false;
    }
    let out = export::save(&song, dir, formats, &task)?;
    println!("{}", out.display());
    Ok(())
}
fn main() {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    let key = args.first().and_then(|s| s.to_str()).unwrap_or("");
    if key == "--help" || key == "-h" {
        println!("Musicus Stem Separator\n{USAGE}");
        return;
    }
    if key == "--analyze" {
        for file in &args[1..] {
            match audio::load(&[PathBuf::from(file)], &Task::default()) {
                Ok(s) => {
                    let est = s.estimate;
                    println!(
                        "{}",
                        serde_json::json!({
                            "title":s.title,"bpm":est.bpm,"tempo_strength":est.tempo_strength,
                            "key":est.key.map(|k|k.name()),"key_margin":est.key_margin,
                            "alternative":est.alternative.map(|k|k.name()),
                        })
                    )
                }
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1)
                }
            }
        }
        return;
    }
    if key == "--icon" && (args.len() == 2 || args.len() == 3) {
        let size = args
            .get(2)
            .and_then(|s| s.to_str()?.parse::<u32>().ok())
            .unwrap_or(1024)
            .clamp(16, 2048);
        if let Err(e) = ui::save_icon(Path::new(&args[1]), size) {
            eprintln!("{e}");
            std::process::exit(1)
        }
        return;
    }
    if key == "--musicus-worker" {
        let mode = args.get(1).and_then(|s| s.to_str()).unwrap_or("");
        let result = if mode == "midi" {
            midi::worker()
        } else {
            Mode::parse(mode).and_then(engine::worker)
        };
        if let Err(err) = result {
            engine::worker_error(&err.to_string());
            std::process::exit(1)
        }
        return;
    }
    if key.starts_with("--") {
        if let Err(e) = cli(&args) {
            eprintln!("Musicus · {e}");
            std::process::exit(1)
        }
    } else if let Err(e) = ui::run(args.into_iter().map(PathBuf::from).collect()) {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
