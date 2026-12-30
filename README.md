# Musicus Stem Separator 1.4.2

[Watch the 40-second demo on YouTube](https://youtu.be/nWQdiPyEX-0) · [Download Musicus for Mac and Windows](https://github.com/Skyfish1/Musicus-Stem-Separator/releases/tag/v1.4.2)

Split a recording into stems, listen to each part and turn selected tracks into editable MIDI. Choose individual formats or take the whole session to your DAW with the Universal Studio Bundle. Audio processing runs locally.

**New in 1.4.2** — Open the Musicus logo or Help and click **User guide** for the full English manual. Switch to **DE** and choose **Handbuch** for the same instructions in German. Both guides are also included in the downloads for offline use.

**Windows GPU performance** — DeFormer-M processed a four-second stereo excerpt in **33.46 seconds on a GeForce RTX 5070 Ti** with GPU + Boost, compared with **578.06 seconds** on a Ryzen 7 7800X3D using four CPU workers. That is **17.28× the throughput** for this window, excluding model loading. All twelve stems passed the numerical comparison. [See the measurements and limits](docs/QA.md#windows-gpu-benchmarks).

[English guide](docs/Guide.md) · [Deutsches Handbuch](docs/Guide-DE.md) · [Build from source](docs/Build.md) · [Command line](docs/Guide.md#command-line) · [Credits](CREDITS.md)

![Six tracks with MIDI preview](docs/MIDI.png)

## Install

Choose your platform under **Releases** on GitHub. Download the application ZIP and extract it completely. The GitHub source archives are for developers. No Python, account, plug-ins or GPU are required.

| Platform | Download | Launch |
| --- | --- | --- |
| Apple Silicon, macOS 13.3 or later | `Musicus-Stem-Separator-macOS.zip` | Drag **Musicus Stem Separator.app** to Applications and open it. |
| Windows x64 | `Musicus-Stem-Separator-Windows-x64.zip` | Keep the extracted folder together and run **Musicus Stem Separator.exe**. Keep the helper, six ONNX files and DirectML folder beside it. |

The Mac app is ad-hoc signed and unnotarized. Windows binaries are unsigned. Your system may block launch. Verify the ZIP against the release’s `SHA256SUMS.txt` with `shasum -a 256 filename.zip` on macOS or `Get-FileHash filename.zip` in PowerShell. Only open software from a source you trust. [Test coverage and platform limits](docs/QA.md)

## Choose a processing device

- **Windows** — Select **GPU** and **Boost** at the lower left for maximum throughput. DirectML accelerates Fast, Guitar & piano and DeFormer-M. The device button switches between GPU and CPU. Eco uses one CPU worker and Boost allows up to four. GPU jobs also use the CPU. If separation fails, switch to CPU and retry.
- **Apple Silicon** — The app starts in Eco on CPU. Metal requires macOS 15 or later and DeFormer-M. **Boost** allows up to four CPU workers independently of the device choice. Fast and Guitar & piano use CPU. Hover over the dimmed GPU button for details.
- **Both platforms** — MIDI transcription stays on the CPU. Try a short passage before committing to a long twelve-stem job. A complete song can still take considerable time.

## First launch

Choose **EN** for English. **Close** continues offline. **Don’t ask again** saves that preference. **Fast** (four stems), **Guitar & piano** (six stems), all three Dettato MIDI models and preview instruments are included.

![Optional model setup with offline choices](docs/Setup.png)

**Best quality** uses the optional 12-source [DeFormer-M model](https://huggingface.co/facebook/DeFormer). The model and its separate inference helper are for **noncommercial use only** under [CC BY-NC 4.0](https://creativecommons.org/licenses/by-nc/4.0/). The checkpoint is absent from every package. Review the terms before clicking **Download**. Musicus requests about 610 MB from Hugging Face using the system curl and verifies SHA-256 before installation. No audio is uploaded.

Click the **Musicus logo → Manage model** to install or reinstall later. If a transfer fails, check free space, connectivity and system curl, then retry. To remove the model, close Musicus and delete only `deformer_m.pt` from the appropriate folder.

- macOS — `~/Library/Application Support/Musicus Stem Separator/Models/`
- Windows — `%LOCALAPPDATA%\Musicus Stem Separator\Models\`

## Try a short passage

1. Drop a song you have permission to use. Drag across the waveform to select 10–20 seconds. Choose **Fast → Separate stems**.
2. Click **S** on bass and drums to hear them together. Press **A** to compare with the original at the same position.
3. Press **N** for MIDI. Choose Notes, Bass, Drums or Skip for each track. Check the tempo before exporting.
4. Choose **Export** and a destination. Each export creates a new folder. Save before closing. Solo, mute and preview gain have no effect on exported audio.

![Listening to separated stems](docs/Mixer.png)

Start small with DeFormer. Four seconds can take several minutes. Quiet stems may contain leakage and MIDI needs review. For long material, use Fast or select an excerpt.

## Universal Studio Bundle

Choose **Export → Universal Studio Bundle → Choose folder**. Open **Import Instructions.html** locally for your track list and DAW-specific steps. No account or network connection is needed. Each export gets a new folder.

![Universal Studio Bundle with audio and transcribed MIDI](docs/Bundle.png)

| Inside the bundle | What you get |
| --- | --- |
| `Audio/` | One aligned stereo WAV per stem at 44.1 kHz. Choose 24-bit PCM for compatibility or 32-bit float for original levels. |
| `*.dawproject` | Named audio tracks with embedded 24-bit media, tempo and meter. Import this **or** the WAVs to avoid doubled audio. |
| `MIDI/Complete.mid` | All transcribed parts in one multitrack Standard MIDI File. |
| `MIDI/01 Drums.mid`, etc. | Separate files for the same parts, with matching timing and channel assignments. |
| `Session.json` | BPM, key if known, meter, duration, source offset, gain and relative file paths. |
| `Import Instructions.html` | Offline guide with this session’s settings and track names. |

**MIDI is optional.** Press **N** to transcribe before exporting if you want notes. Skipped tracks retain their audio. Without a transcription, the bundle omits the MIDI folder. The DAWproject includes a second copy of the audio, so allow space for both.

## Which format should I use?

| Destination | Recommended import |
| --- | --- |
| Bitwig Studio 5.0.9+, Studio One 6.5+, Cubase 14+, Cubasis 3.7.1+, VST Live 2.2+, n-Track Studio 10.2.2+ | Open or import the self-contained **DAWproject**. |
| [Ableton Live](https://help.ableton.com/hc/en-us/articles/360000843404-Importing-and-exporting-stems) | Drop WAVs into Arrangement View with Cmd (Mac) or Ctrl (Windows) for separate tracks. Turn off Warp to preserve timing. |
| [FL Studio](https://www.image-line.com/fl-studio-learning/fl-studio-online-manual/html/playlist_audioclip.htm) | Place each WAV on a separate Playlist track at bar 1. |
| [Pro Tools](https://apps.avid.com/ProToolsHelp/versioncurrent/enu/Content/Pro%20Tools%20Reference%20Guide/Part3_Sessions_Projects_Tracks/Importing_Audio_Files_and_Clips_Using_th.htm) | Use **File → Import → Audio** and place the files on new tracks at Session Start. |
| GarageBand and Logic Pro for Mac | Import the WAVs or choose the separate experimental **GarageBand** project export. |

Versions follow the [DAWproject support list](https://github.com/bitwig/dawproject#daw-support). These are format compatibility targets. Musicus exports have not been tested in every DAW. For WAV imports, set tempo and meter first and align all files at the same start. Add MIDI separately and assign instruments. Musicus does not write native Ableton, FL Studio or Pro Tools sessions.

**Export → Individual formats** lets you choose WAV, GarageBand, DAWproject and multitrack MIDI separately. The previous Bitwig option is now called **DAWproject**.

![Individual export formats](docs/Export.png)

## Open a project in Logic Pro

**Logic Pro for Mac** can [open GarageBand projects directly](https://support.apple.com/guide/logicpro/lgcpa8854ca7/mac). Choose **File → Open** (⌘O) and select the exported `.band` project. Musicus’s GarageBand export is experimental and has not been tested in Logic Pro. Export aligned WAVs alongside it as a backup.

## License and attribution

Copyright © 2026 Christian Schrinner. The original Musicus Stem Separator application code and documentation use the [MIT License](LICENSE). Keep the copyright and permission notices with copies or substantial portions. Third-party components retain their own terms. The full distribution contains the separately licensed noncommercial DeFormer helper. Read [component credits and exceptions](CREDITS.md) before redistributing.

![About dialog and license](docs/About.png)
