//! Standard MIDI File type 1. Absolute sample positions are converted only once,
//! with the exact integer microseconds/quarter stored in the tempo event.
use super::*;
pub const PPQ: u16 = 960;
fn vlq(buf: &mut Vec<u8>, n: u32) {
    debug_assert!(n <= 0x0fff_ffff);
    for shift in [21, 14, 7] {
        if n >= (1 << shift) {
            buf.push(((n >> shift) & 127) as u8 | 128)
        }
    }
    buf.push((n & 127) as u8)
}
fn meta(buf: &mut Vec<u8>, kind: u8, data: &[u8]) {
    buf.extend([0, 0xff, kind]);
    vlq(buf, data.len() as u32);
    buf.extend(data)
}
fn finish(smf: &mut Vec<u8>, mut tr: Vec<u8>, rest: u32) {
    vlq(&mut tr, rest);
    tr.extend([0xff, 0x2f, 0]);
    smf.extend(b"MTrk");
    smf.extend((tr.len() as u32).to_be_bytes());
    smf.extend(tr)
}
fn tick(sample: usize, us: u32) -> u32 {
    let div = RATE as u64 * us as u64;
    ((sample as u64 * PPQ as u64 * 1_000_000 + div / 2) / div) as u32
}
pub fn encode(s: &Session) -> Result<Vec<u8>> {
    encode_selected(s, None)
}
pub(crate) fn encode_selected(s: &Session, only: Option<usize>) -> Result<Vec<u8>> {
    s.validate()?;
    if let Some(i) = only
        && s.stems.get(i).is_none_or(|t| t.midi.is_none())
    {
        return Err("Track has no MIDI part.".into());
    }
    let count = s.stems.iter().filter(|t| t.midi.is_some()).count();
    if count == 0 {
        return Err("Transcribe at least one stem before exporting MIDI.".into());
    }
    let mut smf = b"MThd\0\0\0\x06\0\x01".to_vec();
    let count = if only.is_some() { 1 } else { count };
    smf.extend((count as u16 + 1).to_be_bytes());
    smf.extend(PPQ.to_be_bytes());
    let us = (60_000_000. / s.bpm).round() as u32;
    let total = tick(s.frames(), us).max(1);
    let mut conductor = vec![];
    meta(&mut conductor, 3, s.title.as_bytes());
    meta(&mut conductor, 0x51, &us.to_be_bytes()[1..]);
    let (num, den) = s.meter.parts();
    let clocks = if den == 8 && num % 3 == 0 { 36 } else { 24 };
    meta(&mut conductor, 0x58, &[num, den.ilog2() as u8, clocks, 8]);
    if let Some(key) = s.key {
        meta(
            &mut conductor,
            0x59,
            &[key.fifths() as u8, key.minor() as u8],
        )
    }
    finish(&mut smf, conductor, total);
    let mut melodic = (0u8..16).filter(|&c| c != 9);
    for (i, track) in s.stems.iter().enumerate() {
        let Some(part) = &track.midi else { continue };
        let channel = if part.route == Route::Drums {
            9
        } else {
            melodic.next().ok_or("Too many pitched channels.")?
        };
        // Assign channels before filtering so individual files match Complete.mid.
        if only.is_some_and(|index| index != i) {
            continue;
        }
        let mut tr = vec![];
        meta(&mut tr, 3, track.name.trim().as_bytes());
        meta(&mut tr, 4, track.name.trim().as_bytes());
        tr.extend([0, 0xff, 0x20, 1, channel]);
        if channel != 9 {
            tr.extend([0, 0xc0 | channel, part.program.min(127)])
        }
        let mut events = Vec::<(u32, u8, u8, u8)>::with_capacity(part.notes.len() * 2);
        let mut previous: [Option<usize>; 128] = [None; 128];
        for n in &part.notes {
            if n.pitch > 127
                || n.start >= n.end
                || n.start >= s.frames()
                || !(1..=127).contains(&n.velocity)
            {
                return Err("Invalid MIDI event.".into());
            }
            let a = tick(n.start, us).min(total - 1);
            let b = tick(n.end.min(s.frames()), us).clamp(a + 1, total);
            if let Some(idx) = previous[n.pitch as usize] {
                if events[idx - 1].0 >= a {
                    return Err("Duplicate or unordered MIDI onset.".into());
                }
                events[idx].0 = events[idx].0.min(a);
            }
            events.push((a, 0x90 | channel, n.pitch, n.velocity));
            previous[n.pitch as usize] = Some(events.len());
            events.push((b, 0x80 | channel, n.pitch, 0));
        }
        events.sort_unstable(); // NoteOff sorts before NoteOn at a shared boundary.
        let mut cursor = 0;
        for (t, cmd, p, v) in events {
            vlq(&mut tr, t - cursor);
            tr.extend([cmd, p, v]);
            cursor = t;
        }
        finish(&mut smf, tr, total - cursor)
    }
    Ok(smf)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_time_drift() {
        for bpm in [30., 85., 103.32, 170., 299.99] {
            let us = (60_000_000f64 / bpm).round() as u32;
            for index in [0, 1, 3200, 271828, MAX_FRAMES - 1, MAX_FRAMES] {
                let t = tick(index, us);
                let seconds = t as f64 * us as f64 / (1e6 * PPQ as f64);
                assert!(
                    (seconds - index as f64 / RATE as f64).abs()
                        <= us as f64 * 0.50001 / (1e6 * PPQ as f64)
                )
            }
        }
    }
    #[test]
    fn delta_lengths() {
        let mut b = vec![];
        for x in [0, 127, 128, 16383, 16384, 0x0fff_ffff] {
            vlq(&mut b, x)
        }
        assert_eq!(
            b,
            vec![0, 127, 129, 0, 255, 127, 129, 128, 0, 255, 255, 255, 127]
        )
    }
}
