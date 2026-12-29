//! Local transcription and standard MIDI export.
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Route {
    Notes,
    Drums,
    Bass,
    Skip,
}
impl Route {
    pub fn for_name(name: &str) -> Self {
        let lower = name.to_lowercase();
        let tokens = lower
            .split(|ch: char| !ch.is_alphanumeric())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>();
        // Match instrument words, not fragments in names like "Bride" or "Kitchen".
        let has = |items: &[&str]| tokens.iter().any(|v| items.contains(v));
        let compact = tokens.join("");
        if compact.contains("drumandbass")
            || compact.contains("drumnbass")
            || compact.contains("drumbass")
        {
            return Self::Notes;
        }
        if has(&[
            "drum",
            "drums",
            "drumkit",
            "drumset",
            "kit",
            "kick",
            "kicks",
            "snare",
            "snares",
            "hats",
            "hihat",
            "hihats",
            "clap",
            "claps",
            "cymbal",
            "cymbals",
            "ride",
            "tom",
            "toms",
            "shaker",
            "schlagzeug",
            "tambourine",
            "caja",
            "timpani",
            "conga",
            "congas",
            "bongo",
            "bongos",
            "bassdrum",
            "kickdrum",
            "percussion",
            "perc",
        ]) && !has(&["pitched", "tuned", "melodic"])
        {
            return Self::Drums;
        }
        if compact.contains("hihat") {
            return Self::Drums;
        }
        if has(&[
            "bass",
            "bässe",
            "808",
            "sub",
            "bassline",
            "bassguitar",
            "basslinie",
            "basse",
            "bassgitarre",
            "kontrabass",
            "bajo",
            "basssynth",
        ]) || tokens.iter().any(|v| v.ends_with("bass"))
        {
            return Self::Bass;
        }
        Self::Notes
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Detail {
    Quick,
    Full,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Note {
    pub start: usize,
    pub end: usize,
    pub pitch: u8,
    pub velocity: u8,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Part {
    pub route: Route,
    pub notes: Vec<Note>,
    pub detail: Detail,
    pub program: u8,
    pub engine: String,
}

use crate::{MAX_FRAMES, RATE, Result, Session, Task, engine};
use ort::{session::Session as Model, value::TensorRef};
use std::{
    io::{self, Read, Write},
    sync::Arc,
};
mod bass;
mod decode;
mod drums;
mod features;
mod notes;
mod smf;
pub(crate) use smf::encode_selected;
pub use smf::{PPQ, encode};
#[cfg(test)]
mod tests;
fn open((name, hash): (&str, &str)) -> Result<Model> {
    engine::network(name, hash)
}
fn clean(notes: &mut Vec<Note>, len: usize) {
    notes.retain(|n| n.pitch < 128 && n.velocity > 0 && n.start < n.end && n.start < len);
    notes.sort_by_key(|n| (n.start, n.pitch));
    // MIDI NoteOff has no voice id. Fold exact doubles and end a retriggered
    // pitch just before its new NoteOn, preserving other simultaneous pitches.
    let mut prev: [Option<usize>; 128] = [None; 128];
    let mut count = 0;
    for idx in 0..notes.len() {
        let mut n = notes[idx].clone();
        n.end = n.end.min(len);
        n.velocity = n.velocity.min(127);
        let key = n.pitch as usize;
        if let Some(i) = prev[key] {
            let other = &mut notes[i];
            if n.start - other.start < RATE * 12 / 1000 {
                other.velocity = other.velocity.max(n.velocity);
                other.end = other.end.max(n.end);
                continue;
            }
            other.end = other.end.min(n.start);
        }
        prev[key] = Some(count);
        notes[count] = n;
        count += 1;
    }
    notes.truncate(count);
}

#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub routes: Vec<Route>,
    pub detail: Detail,
}
impl Default for Detail {
    fn default() -> Self {
        Self::Full
    }
}
impl Plan {
    pub fn for_session(s: &Session) -> Self {
        Self {
            routes: s
                .stems
                .iter()
                .map(|t| {
                    if let Some(part) = &t.midi {
                        return part.route;
                    }
                    let route = Route::for_name(&t.name);
                    if route == Route::Drums && t.input_rate < 40000 {
                        Route::Skip
                    } else {
                        route
                    }
                })
                .collect(),
            detail: Detail::Full,
        }
    }
    pub fn count(&self) -> usize {
        self.routes.iter().filter(|r| **r != Route::Skip).count()
    }
}
// Zero-based General MIDI program suggestions. Drum kits use channel 10.
pub fn program(name: &str) -> u8 {
    let lower = name.to_lowercase();
    for (words, value) in [
        ("bassoon|fagott", 70),
        ("bass|bässe|808", 33),
        ("vocal|voice|choir|gesang|vox", 53),
        ("electric guitar|e_guitar|e-gitarre", 27),
        ("guit|gitar", 25),
        ("keys|rhodes|e-piano", 4),
        ("wind|flute|flöte", 73),
        ("brass|horn", 61),
        ("sitar", 104),
        ("string|violin|cello|streicher", 48),
        ("bell|perc|mallet", 11),
        ("synth|lead|arp", 80),
        ("pad", 89),
        ("fx|effect", 98),
    ] {
        if words.split('|').any(|v| lower.contains(v)) {
            return value;
        }
    }
    0
}

fn cached(part: &Part, route: Route, detail: Detail) -> bool {
    (part.route == route || part.route == Route::Notes && route == Route::Bass)
        && (route == Route::Drums || part.detail == detail)
}
/// Each stem is processed on the same clock. The editor receives a new
/// snapshot only on success, so a cancelled re-run leaves the old take intact.
pub fn transcribe(s: &Session, plan: &Plan, task: &Task) -> Result<Session> {
    s.validate()?;
    if plan.routes.len() != s.tracks() || plan.count() == 0 {
        return Err("Choose at least one stem for MIDI.".into());
    }
    let mut out = s.clone();
    let mut pipe = None;
    let weight = |track: &crate::Track, route: Route| -> f32 {
        if route == Route::Skip
            || track
                .detected
                .as_deref()
                .is_some_and(|p| cached(p, route, plan.detail))
        {
            return 0.;
        }
        if route == Route::Drums {
            0.04
        } else if plan.detail == Detail::Quick {
            0.55
        } else {
            1.
        }
    };
    let total = s
        .stems
        .iter()
        .zip(&plan.routes)
        .map(|(t, &r)| weight(t, r))
        .sum::<f32>()
        .max(0.01);
    let mut cost = 0.;
    let mut completed = 0;
    for (track, &route) in out.stems.iter_mut().zip(&plan.routes) {
        task.checkpoint()?;
        if route == Route::Skip {
            track.midi = None;
            continue;
        }
        if route == Route::Drums && track.input_rate < 40000 {
            return Err("Dettato Drums needs audio recorded at 40 kHz or more. Skip the drum track for this source.".into());
        }
        task.part
            .store(completed, std::sync::atomic::Ordering::Release);
        let units = weight(track, route);
        if units > 0. {
            if pipe.is_none() {
                pipe = Some(engine::Pipe::start("midi", task)?)
            }
            let pipe = pipe.as_mut().unwrap();
            let tag = match (route, plan.detail) {
                (Route::Drums, _) => 1,
                (_, Detail::Quick) => 2,
                _ => 3,
            };
            pipe.send.write_all(&[tag])?;
            pipe.send.write_all(&(s.frames() as u32).to_le_bytes())?;
            let mut mono = [0f32; 8192];
            for row in track.audio.pcm.chunks(mono.len()) {
                task.check()?;
                for (v, &[l, r]) in mono.iter_mut().zip(row) {
                    *v = 0.5 * (l + r)
                }
                pipe.send
                    .write_all(bytemuck::cast_slice(&mono[..row.len()]))?;
            }
            pipe.send.flush()?;
            pipe.expect(b"DONE", |p| task.set((cost + p * units) / total))?;
            let mut size = [0; 4];
            pipe.recv.read_exact(&mut size)?;
            let n = u32::from_le_bytes(size) as usize;
            if n > 128 * 1024 * 1024 {
                return Err("MIDI response too large.".into());
            }
            let mut bytes = vec![0; n];
            pipe.recv.read_exact(&mut bytes)?;
            let mut part: Part = serde_json::from_slice(&bytes)?;
            if !cached(&part, route, plan.detail) {
                return Err("MIDI worker returned the wrong instrument type.".into());
            }
            part.program = if route == Route::Drums {
                0
            } else {
                program(&track.name)
            };
            track.detected = Some(Arc::new(part));
        }
        let raw = track.detected.as_ref().ok_or("Missing note analysis.")?;
        track.midi = Some(if route == Route::Bass {
            Arc::new(Part {
                route,
                program: 33,
                notes: bass::line(&track.audio, &raw.notes),
                detail: raw.detail,
                engine: format!("{} · Bass", raw.engine),
            })
        } else {
            raw.clone()
        });
        completed += 1;
        cost += units;
        task.set(cost / total)
    }
    task.check()?;
    task.set(1.);
    Ok(out)
}
/// The parent owns cancellation, the child owns model memory. Never load
/// tensors from a path supplied by a project, a dropped file or a CLI flag.
pub fn worker() -> Result<()> {
    let _rt = engine::Runtime::init()?;
    let mut out = io::stdout().lock();
    let mut input = io::stdin().lock();
    let (mut kit, mut net, mut evidence) = (None, None, None);
    out.write_all(b"OPEN")?;
    out.flush()?;
    let mut tag = [0];
    while input.read(&mut tag)? != 0 {
        let mut n = [0; 4];
        input.read_exact(&mut n)?;
        let len = u32::from_le_bytes(n) as usize;
        if len == 0 || len > MAX_FRAMES || !(1..=3).contains(&tag[0]) {
            return Err("Invalid MIDI worker input.".into());
        }
        let mut x = vec![0f32; len];
        input.read_exact(bytemuck::cast_slice_mut(&mut x))?;
        let route = if tag[0] == 1 {
            Route::Drums
        } else {
            Route::Notes
        };
        let detail = if tag[0] == 2 {
            Detail::Quick
        } else {
            Detail::Full
        };
        let tick = |p: f32| engine::worker_step(&mut input, &mut out, p);
        let (mut notes, engine) = if x.iter().all(|f| f.abs() < 1e-7) {
            (vec![], "Silence".into())
        } else if route == Route::Drums {
            if kit.is_none() {
                kit = Some(open(drums::MODEL)?)
            }
            drums::process(kit.as_mut().unwrap(), &x, tick)?
        } else {
            if net.is_none() {
                net = Some(open(notes::MODEL)?)
            }
            let (ev, label) = if detail == Detail::Full {
                if evidence.is_none() {
                    evidence = Some(open(notes::EVIDENCE)?)
                }
                (evidence.as_mut(), "Dettato + Evidence")
            } else {
                (None, "Dettato")
            };
            (
                notes::process(net.as_mut().unwrap(), ev, &x, tick)?,
                label.to_string(),
            )
        };
        clean(&mut notes, len);
        let data = serde_json::to_vec(&Part {
            route,
            notes,
            detail,
            program: 0,
            engine,
        })?;
        out.write_all(b"DONE")?;
        out.write_all(&(data.len() as u32).to_le_bytes())?;
        out.write_all(&data)?;
        out.flush()?;
    }
    Ok(())
}
