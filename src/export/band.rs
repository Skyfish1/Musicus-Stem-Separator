//! Build an audio-only GarageBand Mac project from a media-free Musicus skeleton.
//! The package contains a single lossless reel and one non-destructive region per
//! channel. Region offsets are sample indices. All playlist positions are zero.
use super::*;
const TEMPLATE: &[u8] = include_bytes!("../../assets/GarageBand/Arrangement.bin");
const CHANNELS: [usize; 12] = [184, 196, 200, 204, 208, 212, 216, 220, 224, 228, 164, 168];
fn get(b: &[u8], p: usize, n: usize) -> usize {
    let mut temp = [0u8; 8];
    temp[..n].copy_from_slice(&b[p..p + n]);
    u64::from_le_bytes(temp) as usize
}
fn put(b: &mut [u8], p: usize, n: usize, value: usize) {
    b[p..p + n].copy_from_slice(&value.to_le_bytes()[..n]);
}
fn label(b: &mut Vec<u8>, off: usize, text: &str) {
    let len = get(b, off - 2, 2);
    let mut name = String::new();
    for ch in text.chars().filter(|c| !c.is_control()) {
        if name.len() + ch.len_utf8() > 100 {
            break;
        }
        name.push(ch)
    }
    let mut bytes = name.into_bytes();
    let size = bytes.len();
    if size % 2 == 1 {
        bytes.push(0)
    }
    b.splice(off..off + len + len % 2, bytes);
    put(b, off - 2, 2, size);
}
fn document(s: &Session) -> Vec<u8> {
    let n = s.tracks();
    let length = s.frames();
    let tempo = (s.bpm * 10000.).round() as usize;
    let mut out = TEMPLATE[..24].to_vec();
    let mut pos = 24;
    while pos < TEMPLATE.len() {
        let sz = get(TEMPLATE, pos + 28, 8) + 36;
        let mut v = TEMPLATE[pos..pos + sz].to_vec();
        pos += sz;
        let id = get(&v, 10, 4);
        let group = get(&v, 6, 4);
        match &v[..4] {
            b"gnoS" => put(&mut v, 146, 4, tempo),
            b"qSvE" if group == 3 && id == 0 => put(&mut v, 52, 4, tempo),
            b"lFuA" => {
                put(&mut v, 468, 8, 4096 + length * n * 6);
                put(&mut v, 526, 4, 4096);
                put(&mut v, 530, 8, length * n);
                put(&mut v, 570, 4, n);
            }
            b"gRuA" => {
                let i = get(&v, 14, 4);
                if i >= n {
                    continue;
                }
                put(&mut v, 42, 8, i * length);
                put(&mut v, 58, 8, length);
                label(&mut v, 112, &s.stems[i].name);
            }
            b"ivnE" if group == 20 => {
                if let Some(i) = CHANNELS[..n].iter().position(|&item| item == id) {
                    label(&mut v, 196, &s.stems[i].name);
                }
            }
            b"qeSM" if group == 23 && id == 4 => {
                let old = get(&v, 52, 2);
                let ticks = (length as u64 * tempo as u64 * 960).div_ceil(600_000 * RATE as u64);
                put(
                    &mut v,
                    110 + old + old % 2,
                    8,
                    (ticks.max(1) << 32) as usize,
                );
                label(&mut v, 54, &s.title);
            }
            b"karT" if group == 23 && id == 4 && sz > 36 => {
                let order = get(&v, 18, 4);
                if order == 12 {
                    put(&mut v, 18, 4, n)
                } else if order >= n {
                    continue;
                }
            }
            b"qSvE" if group == 23 && id == 4 => {
                assert_eq!(sz, 36 + 12 * 80 + 16);
                v.drain(36 + n * 80..36 + 12 * 80);
            }
            _ => {}
        }
        let size = v.len() - 36;
        put(&mut v, 28, 8, size);
        out.extend_from_slice(&v);
    }
    let size = out.len() - 24;
    put(&mut out, 16, 8, size);
    out
}
fn plist(body: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>{body}</dict></plist>"#
    )
}
pub(super) fn create(s: &Session, path: &Path, meter: &mut Meter) -> Result<()> {
    if s.tracks() > CHANNELS.len() {
        return Err("GarageBand export supports up to 12 tracks.".into());
    }
    let variant = path.join("Alternatives/000");
    let media = path.join("Media/Audio Files");
    let resources = path.join("Resources");
    for dir in [&variant, &media, &resources] {
        fs::create_dir_all(dir)?
    }
    let mut f = BufWriter::new(File::create_new(media.join("Stem.wav"))?);
    header(&mut f, s.frames() * s.tracks(), false, true)?;
    for track in &s.stems {
        meter.write(&mut f, &track.audio.pcm, false)?;
    }
    f.flush()?;
    fs::write(variant.join("ProjectData"), document(s))?;
    fs::write(
        variant.join("DisplayState.plist"),
        include_bytes!("../../assets/GarageBand/DisplayState.plist"),
    )?;
    fs::write(
        variant.join("DisplayStateArchive"),
        include_bytes!("../../assets/GarageBand/DisplayStateArchive"),
    )?;
    fs::write(
        path.join("projectData"),
        include_bytes!("../../assets/GarageBand/Legacy.plist"),
    )?;
    fs::write(
        resources.join("ProjectInformation.plist"),
        plist(&format!(
            r#"<key>VariantNames</key><dict><key>0</key><string>{}</string></dict>
<key>VariantNamesV2</key><dict><key>0</key><string>{{PROJECT_NAME}}</string></dict>
<key>projectAssetFlags</key><integer>8409</integer><key>BundleVersion</key><real>2.0</real>"#,
            esc(&s.title)
        )),
    )?;
    fs::write(
        variant.join("MetaData.plist"),
        plist(&format!(
            r#"
<key>Version</key><integer>3</integer><key>SongSignatureNumerator</key><integer>4</integer>
<key>SongSignatureDenominator</key><integer>4</integer><key>SongKey</key><string>C</string>
<key>SongGenderKey</key><string>major</string><key>SignatureKey</key><integer>7</integer>
<key>BeatsPerMinute</key><real>{:.4}</real><key>NumberOfTracks</key><integer>{}</integer>
<key>SampleRate</key><integer>44100</integer><key>AudioFiles</key><array><string>Audio Files/Stem.wav</string></array>
<key>UnusedAudioFiles</key><array/><key>SamplerInstrumentsFiles</key><array/><key>QuicksamplerFiles</key><array/>
<key>PlaybackFiles</key><array/><key>UltrabeatFiles</key><array/><key>ImpulsResponsesFiles</key><array/>
<key>FrameRateIndex</key><integer>1</integer><key>isTimeCodeBased</key><false/>
<key>SurroundModeIndex</key><integer>0</integer><key>SurroundFormatIndex</key><integer>5</integer>"#,
            s.bpm,
            s.tracks()
        )),
    )?;
    Ok(())
}
