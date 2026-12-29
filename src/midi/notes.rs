//! Pitched transcription with optional KobiMusic Evidence repair.
//! The only model-time resampling is undone before emitting sample offsets.
use super::*;
use decode::{Candidate, FRAMES, KEYS, State, WIDTH};
pub const MODEL: (&str, &str) = (
    "dettato.onnx",
    "d339489713a18dc3488691ddabafb7f260b6c7122b9eb766909921dff9d1ccb4",
);
pub const EVIDENCE: (&str, &str) = (
    "dettato-evidence.onnx",
    "f81920e2abedb706eac3f91d935cbd7b925df2ab86c8b40523334d9f02dc5db5",
);
#[derive(Clone, Copy, Debug)]
struct Event {
    on: f64,
    off: f64,
    pitch: u8,
    confidence: f32,
    added: bool,
}
fn four(x: f64) -> f64 {
    (x * 10_000.).round_ties_even() * 0.0001
}
impl Event {
    fn original(n: &Candidate) -> Self {
        Self {
            on: four(n.on),
            off: four(n.off),
            pitch: n.pitch,
            confidence: n.conf,
            added: false,
        }
    }
}

fn infer(net: &mut Model, y: &[f32], full: bool, mut tick: impl FnMut(f32)) -> Result<State> {
    let frames = y.len().div_ceil(320);
    let step = if full { 100 } else { 200 };
    let mut state = State::new(frames, full);
    let mut front = features::Front::new();
    let centers = (0..frames + FRAMES / 2).step_by(step);
    let count = centers.len();
    for (i, center) in centers.enumerate() {
        front.fill(y, (center as isize - FRAMES as isize / 2) * 320);
        let tensor =
            TensorRef::from_array_view(([1usize, 9, 800, 288], front.features.as_slice()))?;
        let out = net.run(ort::inputs!["features"=>tensor])?;
        let (shape, maps) = out["maps"].try_extract_tensor::<f32>()?;
        let (hshape, hidden) = out["hidden"].try_extract_tensor::<f32>()?;
        if **shape != [1, FRAMES as i64, KEYS as i64, 6]
            || **hshape != [1, FRAMES as i64, KEYS as i64, WIDTH as i64]
            || maps.iter().any(|x| !x.is_finite())
        {
            return Err("Unexpected output from Dettato.".into());
        }
        state.window(center, step, maps, hidden)?;
        tick((i + 1) as f32 / count as f32)
    }
    Ok(state)
}
fn repair(model: &mut Model, state: &State, notes: &[Candidate]) -> Result<Vec<Event>> {
    let mut all = vec![];
    let mut i = 0;
    while i < notes.len() {
        let origin = (four(notes[i].on) / 8.).floor() * 8.;
        let j = i + notes[i..].partition_point(|n| four(n.on) < origin + 8.);
        let count = j - i;
        let batch = &notes[i..j];
        i = j;
        if origin < 0. || count > 4096 {
            all.extend(batch.iter().map(Event::original));
            continue;
        }
        let mut input = vec![0f32; 773 * count];
        for (n, row) in batch.iter().zip(input.chunks_exact_mut(773)) {
            let on = four(n.on) as f32;
            row[0] = n.pitch as f32;
            row[1] = n.velocity() as f32;
            row[2] = on - origin as f32;
            row[3] = (four(n.off) as f32 - on).max(0.001);
            state.evidence(n, &mut row[4..]);
        }
        let tensor = TensorRef::from_array_view(([1usize, count, 773], input.as_slice()))?;
        let out = model.run(ort::inputs!["features"=>tensor])?;
        let (shape, edits) = out["edits"].try_extract_tensor::<f32>()?;
        if **shape != [1, count as i64, 3, 4] || edits.iter().any(|x| !x.is_finite()) {
            return Err("Unexpected output from Dettato Evidence.".into());
        }
        for (row, note) in edits.chunks_exact(12).zip(batch) {
            for (slot, edit) in row.chunks_exact(4).enumerate() {
                let added = slot != 0;
                if edit[3] < (if added { 0.60 } else { 0.40 }) || !(0.0..8.0).contains(&edit[0]) {
                    continue;
                }
                all.push(Event {
                    on: four(origin + f64::from(edit[0])),
                    off: four(origin + f64::from(edit[1])),
                    pitch: edit[2].round().clamp(0., 127.) as u8,
                    confidence: if added {
                        edit[3]
                    } else {
                        0.75 * note.conf + 0.25 * edit[3]
                    },
                    added,
                });
            }
        }
    }
    // Keep pre-existing voices. Only insert new events in the remaining gaps.
    all.sort_by(|a, b| a.pitch.cmp(&b.pitch).then(a.on.total_cmp(&b.on)));
    let mut keep = vec![true; all.len()];
    for (i, n) in all.iter().enumerate().filter(|(_, n)| n.added) {
        let overlaps = |other: &&Event| other.pitch == n.pitch && (other.on - n.on).abs() < 0.030;
        if all[..i]
            .iter()
            .rev()
            .take_while(overlaps)
            .any(|other| !other.added || other.confidence >= n.confidence)
            || all[i + 1..]
                .iter()
                .take_while(overlaps)
                .any(|other| !other.added || other.confidence > n.confidence)
        {
            keep[i] = false
        }
    }
    Ok(all
        .into_iter()
        .zip(keep)
        .filter_map(|(event, ok)| ok.then_some(event))
        .collect())
}

pub fn process(
    model: &mut Model,
    evidence: Option<&mut Model>,
    x: &[f32],
    mut tick: impl FnMut(f32),
) -> Result<Vec<Note>> {
    let mut y = features::mono16(x, 1.);
    let (delta, strength) = features::tuning(&y);
    let speed = if delta.abs() >= 10. && strength >= 0.12 {
        2f64.powf(-delta / 1200.)
    } else {
        1.
    };
    if speed != 1. {
        y = features::mono16(x, speed);
    }
    tick(0.025);
    let state = infer(model, &y, evidence.is_some(), |p| tick(0.025 + p * 0.925))?;
    let mut raw = state.notes();
    raw.sort_by(|a, b| {
        four(a.on)
            .total_cmp(&four(b.on))
            .then(a.pitch.cmp(&b.pitch))
    });
    let events = if let Some(ev) = evidence {
        repair(ev, &state, &raw)?
    } else {
        raw.iter().map(Event::original).collect()
    };
    tick(0.99);
    // Confidence is not loudness. Combine it with the stem's local dynamics.
    let envelope = x
        .chunks(RATE / 50)
        .map(|row| (row.iter().map(|f| f * f).sum::<f32>() / row.len() as f32).sqrt())
        .collect::<Vec<_>>();
    let peak = envelope.iter().copied().fold(1e-7f32, f32::max);
    let sample =
        |second: f64| ((second.max(0.) * speed * RATE as f64).round() as usize).min(x.len());
    let mut output = vec![];
    for n in events {
        let start = sample(n.on);
        let end = sample(n.off.max(n.on + 0.01));
        if start >= end {
            continue;
        }
        let i = start / (RATE / 50);
        let local = envelope[i..(i + 5).min(envelope.len())]
            .iter()
            .copied()
            .fold(0., f32::max);
        let strength = (local / peak).sqrt();
        let velocity = (22. + n.confidence * 55. + strength * 49.)
            .round()
            .clamp(1., 127.) as u8;
        output.push(Note {
            start,
            end,
            pitch: n.pitch,
            velocity,
        });
    }
    Ok(output)
}
