# Musicus Stem Separator · User guide

[Deutsches Handbuch](Guide-DE.md) · [Installation](../README.md#install) · [Licenses](../CREDITS.md) · [Command line](#command-line)

## Installation and first launch

Download the application ZIP for your platform from [Releases](https://github.com/Skyfish1/Musicus-Stem-Separator/releases/latest) and extract it completely. Compare its SHA-256 checksum with `SHA256SUMS.txt`. Use `shasum -a 256 filename.zip` on Mac or `Get-FileHash filename.zip` in PowerShell. Only open files from sources you trust.

* **Apple Silicon Mac running macOS 13.3 or later** — Drag the app into Applications. It is locally signed and unnotarized.
* **Windows x64** — Run `Musicus Stem Separator.exe`. Keep the helper, six ONNX files and DirectML folder alongside it. The executables are unsigned.

Switch languages with **EN** or **DE** at the top. Click the Musicus logo or Help, then **User guide** to open this page in your browser. For offline reading, find `docs/Guide.md` in the ZIP (inside the Mac app under `Contents/Resources/`).

Choose **Close** to skip the optional model. **Don’t ask again** saves that preference. Fast, Guitar & piano and MIDI work offline straight away. **Best quality** uses DeFormer-M. The model and its helper are for noncommercial use only under [CC BY-NC 4.0](https://creativecommons.org/licenses/by-nc/4.0/). The checkpoint is excluded from the package. Review the terms before selecting **Download**. Musicus uses the system curl to fetch about 610 MB from Hugging Face and verifies SHA-256. Your audio stays on your computer.

To install or retry later, choose **Musicus logo → Manage model**. Check free disk space, connectivity and curl if the transfer fails. To uninstall the model, close the app and delete only `deformer_m.pt` from the following folder.

- macOS — `~/Library/Application Support/Musicus Stem Separator/Models/`
- Windows — `%LOCALAPPDATA%\Musicus Stem Separator\Models\`

![Optional model setup](Setup.png)

## Quick start

1. Select **Choose audio** or drop a file onto the window. Open several equal-length tracks together to go straight to the mixer and skip separation.
2. Try **Fast** first. Drag across the waveform to select a passage or click the time range and enter a start and end such as `0:54` and `1:19`. Click **Separate stems**. The original stays intact.
3. Click a track’s **triangle** to hear it alone. **S** combines solos and **M** mutes. Click a name to choose a suggestion or type your own. Switch between **Original** and **Stems** at the same playback position.
4. Click **Transcribe MIDI** or press **N**. Assign **Notes**, **Bass**, **Drums** or **Skip** to each track. Start with the clearest parts. Gold dots mark quiet tracks where the model may pick up bleed.
5. Check the tempo and key. **½** and **×2** switch between interpretations such as 85 and 170 BPM while preserving the recorded timing. After transcription, listen in **MIDI** and hover over notes to inspect pitch, start time, length and velocity.
6. Click **Export**. Check the outputs under **Individual formats** or choose **Universal Studio Bundle**, then **Choose folder**. Each export gets a new folder. For MIDI alone, deselect the audio formats.

For **one instrument**, use **Audio → MIDI** directly. This produces a single track even for a full mix. Separate the stems first for individual parts.

## Processing and controls

On Windows, choose **GPU** or **CPU** at the lower left. **Eco** uses one CPU thread and **Boost** allows up to four. **GPU** with **Boost** gave the fastest measured performance. If a GPU job fails, switch to CPU and retry.

On Apple Silicon with macOS 15 or later, choose **Best quality** (DeFormer-M). Click **CPU** beside **Eco** at the lower left to switch to **GPU** (Metal). The button shows your selection. **Eco** and **Boost** control CPU threads independently. Other separation modes dim the GPU button and restore your preference when you switch back. MIDI stays on the CPU. Changes apply to the next job. **Pause** takes effect after the current block. Wait for **Paused** before assuming processing has stopped. **Resume** continues from that point. **Cancel** stops the worker and keeps the previous completed result. Work in progress lives in memory. Export before closing.

| Mode | Outputs | Best suited to |
| --- | --- | --- |
| Fast, HT-Demucs | Drums, Bass, Vocals, Other | First passes and longer songs |
| Guitar & piano, HT-Demucs 6s | The four groups plus Guitar and Piano | Bands and piano accompaniment |
| Best quality, DeFormer-M | Drums, Bass, Vocals, Piano, Acoustic Guitar, Electric Guitar, Winds, Pitched Percussion, Keys, Sitar, FX, Strings | Short passages with several layers |

**DeFormer-M** processes four-second windows in two-second steps. A single window may take several minutes on CPU. A 25-second excerpt needs twelve windows. The twelve output groups describe possible sources. Some may be absent or contain only faint residue. Compare modes to see which works best for your mix.

## Mixer and shortcuts

![Audition, rename and mix tracks](Mixer.png)

| Key | Action |
| --- | --- |
| Space, Home | Play or pause, return to selection start |
| L, Z | Loop selection, zoom in or back out |
| Left or right arrow | Jump five seconds |
| Up or down arrow, M, S | Select a track, mute, solo |
| A, N | Compare with original, transcribe or switch to MIDI |
| F2 | Rename selected track |
| ⌘O, ⌘E on Mac or Ctrl+O, Ctrl+E on Windows | Open, export |

The selection **before separation** sets the result length. The selection **in the mixer** controls looping and zoom. Export includes the entire separated passage. Mute, solo and level changes affect monitoring only.

## MIDI transcription

![Routing, half and double tempo, key and meter](MIDI-Setup.png)

| Control | What it does |
| --- | --- |
| Notes | Polyphonic Dettato transcription for vocals, chords, synths and other pitched parts |
| Bass | Extracts a low monophonic line by comparing the fundamental and four overtones. Try **Notes** for double stops or high bass runs. |
| Drums | Dettato Drums maps kit and orchestral percussion to MIDI channel 10. The source file for this track needs a sample rate of at least 40 kHz. |
| Skip | Omits the part from MIDI and keeps the audio track. |
| Skip quiet | Skips parts below about −42 dBFS RMS for this MIDI pass. Re-enable any quiet part you want to keep. |

**Quick** uses less overlap between pitch-analysis windows. **Detailed** checks detected notes with Dettato Evidence. Drums use a separate model. Musicus suggests routing based on tracks and names. At the same detail level you can switch between Bass and Notes without rerunning inference for the last completed analysis in the open project.

**Tempo and key** are estimated once from the loaded mix or the sum of multiple files. The [Dettato pipeline](https://github.com/kobimusic/dettato/blob/097b0bd3061ff367e36d4f9a1b9970aa0a62ae1a/src/dettato/pipeline.py#L46-L61) normally uses 120 BPM for timing. Musicus analyses rhythm and pitch separately without an additional AI model.

A **?** indicates an uncertain key or the fallback tempo of 120 BPM. Choose **None** to omit the key. Key metadata leaves pitches unchanged. Set the meter manually, starting at 4/4. One fixed tempo applies to the entire file. Musicus does not detect downbeats, pickups, tempo changes or key changes automatically. Free performances retain their timing in seconds but can drift against the bar grid.

## Files for your DAW

[DAW compatibility and versions](../README.md#which-format-should-i-use)

### Universal Studio Bundle

Choose **Export → Universal Studio Bundle → Choose folder**. In the new folder, open `Import Instructions.html` for your track list and offline import instructions in English. `Session.json` records tempo, meter, key, duration, start position in the original and file paths.

![Universal Studio Bundle](Bundle.png)

* **Ableton Live, FL Studio and Pro Tools** — Set the tempo and place all WAVs from `Audio/` on separate tracks at the session start. Disable automatic time stretching.
* **Bitwig Studio, Studio One, Cubase, Cubasis, VST Live and n-Track Studio** — Open the DAWproject file in a compatible version. It already contains the audio tracks.
* **GarageBand and Logic Pro for Mac** — Use the WAVs or select the experimental GarageBand project under **Individual formats**.
* **MIDI** — Press **N** to transcribe before exporting. Import either `MIDI/Complete.mid` or the individual files. Without transcription there is no MIDI folder. Skipped parts remain available as audio.

### Individual formats

![Individual formats](Export.png)

* **WAV** creates numbered stereo files at 44.1 kHz with a shared start. For 24-bit PCM, Musicus lowers all tracks together if needed to avoid clipping any channel. 32-bit float preserves model levels including peaks above 0 dBFS.
* **GarageBand** creates a self-contained macOS project with named audio regions. The tracks are stored consecutively in `Media/Audio Files/Stem.wav`. Each region reads its own portion and starts at zero. The project uses the selected tempo. The template uses 4/4 and C major and leaves the audio unchanged. This proprietary format is experimental.
* **Logic Pro for Mac** can [open GarageBand projects directly](https://support.apple.com/guide/logicpro/lgcpa8854ca7/mac). Choose **File → Open** (⌘O) and select the exported `.band` project. The experimental Musicus export has not been tested in Logic Pro. Keep the separate WAV files as a backup.
* **DAWproject** stores named audio channels, embedded audio, tempo and meter in a self-contained project.
* **MIDI** creates a separate `.mid` alongside the audio projects. It contains a tempo track and one named track per selected stem, in Standard MIDI File Type 1 with 960 ticks per quarter note. Import at the project start with matching tempo. Some DAWs hide empty tracks.

Preview uses the Musicus sample bank. MIDI carries notes, estimated velocities and instrument suggestions. Choose sounds in the DAW. The file omits recorded voices, lyrics, effects and audio. Timing offsets survive within the detection resolution. There is no automatic quantization. Check for missing, extra or incorrectly assigned notes after separation and transcription.

## Input and limits

Musicus accepts many unprotected mono and stereo recordings in WAV, AIFF, FLAC, MP3, AAC/M4A, Ogg, Opus and WebM/MKV, depending on the codec. The limits are 30 minutes per file, twelve equal-length tracks and 150 track-minutes per separation. Memory use and processing time can become substantial before these limits.

## Command line

Use `Musicus Stem Separator.app/Contents/MacOS/MusicusStemSeparator`, the Windows EXE or the Cargo binary shown here. Create the destination folder first. Each export gets its own new subfolder.

```sh
musicus-stems --analyze song.wav
musicus-stems --collect Results Drums.wav Bass.wav Keys.wav --bundle --midi-fast
musicus-stems --split fast song.wav Results --bundle
musicus-stems --split fast song.wav Results 54 79 --midi-fast --bpm 170 --key Dm
musicus-stems --split six song.wav Results --midi --skip-quiet
musicus-stems --split quality song.wav Results 62 66
musicus-stems --collect Results Drums.wav Bass.wav Keys.wav --midi
musicus-stems --midi Results Drums.wav Bass.wav Keys.wav --meter 4/4 --bpm 85 --key none
```

`--analyze` reports one JSON object per song. `--split` and `--collect` write all three audio formats by default. Add `--bundle` to either command for a Universal Studio Bundle instead. Add `--midi` or `--midi-fast` for multitrack MIDI and, in a bundle, individual MIDI files too.

Leading `--midi` exports MIDI alone and accepts a single file. This mode does not accept `--bundle`. `--quick` selects faster transcription. `--skip-quiet` omits quiet parts from MIDI. `--raw-notes` disables the monophonic bass filter. Track names guide automatic assignment. Use the MIDI dialog for manual routing.

`--title` sets the session name. `--bpm` accepts 30–300 quarter notes per minute, `--meter` accepts 4/4, 3/4, 6/8 or 12/8, and `--key` accepts names like C, Eb, F#m or none. Without `--boost` the default is one inference thread.

[Validation, reproducibility and limitations](QA.md)
