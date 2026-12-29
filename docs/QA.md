# Validation and limits

[Back to Musicus](../README.md) · [Model sources and licenses](../CREDITS.md)

The app runs the separation and transcription models on the CPU. Each job uses a local worker process. Inputs stay on the computer. The UI has no recorder. The macOS build targets arm64. The Windows package targets x86-64. Tests below describe a development Mac with Apple Silicon. Windows execution, Bitwig playback and interactive opening of the generic GarageBand export are still unverified. Preserve individual WAVs for projects you intend to edit.

The numerical results below are historical measurements from version 1.1. Version 1.2 moves DeFormer into a separate executable and downloads its checkpoint only on request.

## Universal Studio Bundle checks

Run `python3 scripts/check_bundle.py "/path/to/Song - Universal Studio Bundle"` on an export. This checks that embedded audio clips and WAVs start together, that 24-bit WAVs match the embedded files, and that individual MIDI parts match the multitrack file in timing, channels and notes. Test with and without prior transcription. The Rust suite also covers partial transcription, escaped names and 32-bit WAV samples. These checks do not establish playback in individual DAWs.

## Which measurements answer which questions?

**Separation.** For one four-second stereo window, the native DeFormer-M implementation was compared sample by sample against twelve outputs from the original PyTorch implementation. Combined relative RMS error was 0.00000458 (about −106.8 dB). This tests native numerical agreement on one window. It says nothing about how well either implementation can recover unavailable isolated studio recordings.

The packaged four- and six-source modes processed a 25-second stereo excerpt, including a selection inside an Opus file. A native 12-source build processed a four-second excerpt. One four-thread run of that window took roughly 272 seconds. The one-thread Eco mode prioritises lower load and can take substantially longer. Processing an entire song in twelve-source mode may take hours. Test a short passage first. Window scheduling and the final overlap are checked separately. Timings depend heavily on the machine and the other work running.

**Transcription.** On one 25-second four-stem example, the Rust implementation and upstream Dettato 2.0.1 were fed the same stem audio. The comparison below is before the optional bass simplification. It checks pitch and onset agreement against the reference program. Pitched matches use the same MIDI pitch within 30 ms after folding double detections less than 12 ms apart. Drum hits use the exact pitch and analysis frame. The reference labels came from software. This measures agreement between implementations.

| Stem | Reference events with a match | Total Musicus events |
| --- | ---: | ---: |
| Drums | 248 / 249 | 249 |
| Bass | 62 / 62 | 62 |
| Vocals | 270 / 271 | 271 |
| Other | 486 / 486 | 488 |

Musicus retains one MIDI part per selected input stem. An automatic instrument grouper is unnecessary for this workflow. Evidence can reject or add pitches and adjust timing. The bass pass then chooses from existing note candidates between MIDI 21 and 60. It preserves the chosen onsets. It can lose intentional chords, high notes and quick attacks. On one four-bar Neo-Soul example with written MIDI, 16 of 17 filtered bass events matched the written pitch within 50 ms of the onset. One C was an octave low. Compare **Bass** and **Notes** whenever octaves or ghost notes matter.

**Tempo and key.** Two sets of 42 short Musicus renders with known tempo were used. The first set helped tune the estimator. The second used another seed. Tempo was correct on 37 and 35 renders respectively. All remaining estimates were half the written value. Of the 29 major/minor pieces per set, the top key matched 26 and 23. One of the first two candidates matched 29 and 27. The other 13 pieces used modes beyond the estimator's major/minor vocabulary. These figures describe synthesized Musicus examples. They do not predict commercial recording accuracy. An isolated chorus can suggest a different key from the full mix.

The estimator measures periodicity of spectral changes and the distribution of pitch classes in the full mix and low range. A single sustained tone and silence do not establish a key. The estimate never changes pitches. A MIDI tempo event stores integer microseconds per quarter. Musicus converts absolute sample offsets to ticks at that exact encoded tempo, avoiding cumulative timing drift. The grid starts at the selected audio origin. There is no automatic downbeat alignment, tempo map or beat quantisation.

## Tests without a DAW or an audio device

Run inside the source folder. The default suite covers audio alignment, cancellation and resume, cached routes, sample playback, UI input, MIDI timing, and export safety.  Additional opt-in tests require models, local fixture files or a destination for screenshots. UI captures render the actual egui layout offscreen using the Musicus demo song. Commands in this document never open GarageBand.

```sh
cargo fmt --check
cargo test --release --locked -j 1 -- --test-threads=1
cargo clippy --release --locked -j 1 --all-targets -- -D warnings
python3 scripts/check_worker.py "/path/to/MusicusStemSeparator" --all
python3 scripts/check_projects.py "/path/to/Song - Stems"
python3 scripts/check_midi.py "/path/to/Song - Stems/Song.mid" --bpm 85.25 --tracks 4 --seconds 4
```

Use the last two commands on an export with all audio formats, 24-bit WAVs and a matching MIDI. Change the expected numbers to fit the example. The worker test exercises the pause acknowledgement with synthetic clicks. After installing DeFormer-M through the logo, the optional `--all` also loads each separation model, checks its digest and exits without separating audio.

The project checker parses project data, region offsets, names, tempo and timing. It compares the PCM in each GarageBand region and DAWproject clip against the corresponding WAV. It optionally validates both XML documents using local DAWproject schemas. The MIDI checker independently reads every track and note, pairs releases, checks the common end tick, instrument channels, tempo, meter and key metadata. The macOS AudioToolbox MIDI reader also read the private four-track and twelve-track examples. A DAW can hide an empty track or choose different sounds.

### Optional reference checks

End users need neither Python nor PyTorch. Only Best quality needs an optional model download. The following development steps are for checking model changes. Keep the source, weights and authorized test audio in a separate working folder. The pinned upstream revisions are in [CREDITS.md](../CREDITS.md).

1. Use an isolated Python 3.11 environment. The comparison used torch and torchaudio 2.8.0, NumPy 1.26.4, SciPy, soundfile, soxr 1.0.0, safetensors 0.6.2, ONNX 1.19.1 and ONNX Runtime 1.22.0. Install the upstream projects' remaining dependencies there. Add Dettato's `src` folder to `PYTHONPATH`. Set `DETTATO_WEIGHTS` to a folder containing `dettato`, `dettato-drums` and `dettato-evidence`, each with its own pinned config.json and model.safetensors.
2. Build the package once for the local runtime. `python3 scripts/reference_dettato.py /path/to/WAV` expects four aligned WAVs ending in Drums.wav, Bass.wav, Other.wav and Vocals.wav, at least eight seconds each. Compare using `cargo test --release --lib upstream_match -- --ignored --test-threads=1 --nocapture`. Use `DETTATO_FIXTURES` when a custom output directory is selected.
3. The optional `scripts/export_dettato.py` converts the pinned original weights to ONNX. Run it only in a development copy. It replaces the supplied graphs there. It compares neural outputs before packaging. Toolchain differences may alter the file bytes. Establish parity before changing any pinned hashes.
4. For DeFormer, place the upstream source in `target/deformer/DeFormer` and the original checkpoint in `target/deformer/checkpoints/deformer_m.pt`. This developer fixture is separate from the app’s per-user model folder. `python3 scripts/reference.py input.wav --start 8` requires four full seconds of stereo audio after the offset. `cargo test --release --bin musicus-deformer native_layers -- --ignored --test-threads=1` checks selected layers. The separate `native_full` comparison is very slow. Set `CARGO_TARGET_DIR` consistently in the shell if using a custom cache location.

Test recordings, private transcriptions and local Python environments are excluded from the distribution.
