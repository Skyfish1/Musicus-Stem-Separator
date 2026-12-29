# Validation and limits

[Back to Musicus](../README.md) · [Model sources and licenses](../CREDITS.md)

Audio stays on the computer. Mac packages target Apple Silicon and Windows packages target x64. The figures below measure inference. Playback in individual DAWs remains a separate check.

## Windows GPU benchmarks

Windows x64, native MSVC build, Ryzen 7 7800X3D, GeForce RTX 5070 Ti 16 GB, NVIDIA driver 621.40, balanced power plan, four CPU workers. The GPU runs used DirectML with Boost. Timings include worker transfers and exclude model loading, import and export.

| Separation mode | Stereo window | CPU | GPU + Boost | Throughput gain |
| --- | ---: | ---: | ---: | ---: |
| Fast | 7.8 s | 1.586 s | 1.133 s | 1.40× |
| Guitar & piano | 7.8 s | 1.569 s | 1.250 s | 1.26× |
| DeFormer-M | 4 s | 578.06 s | 33.46 s | **17.28×** |

The HT-Demucs rows average two warm passes after a first run. The DeFormer row compares the first optimized GPU window, including graph setup, with a previously recorded CPU reference for the same audio. The next overlapping GPU window took 32.22 seconds. Processing both took 65.67 seconds, down from 122.81 seconds on the earlier GPU implementation. Reusing input bindings, overlapping preparation with GPU work and processing independent encoder rows and decoder slots in parallel reduced wall time by 46.5%. Boost can use more memory and power.

Both optimized GPU windows matched the earlier GPU output byte for byte. All twelve stems of the first window passed the CPU comparison. The second had no CPU reference. Each HT-Demucs mode passed on five selected windows. Every tested stem had relative RMS error below 0.0002 and maximum absolute sample difference below 0.0001. Model weights, precision, attention length and overlap remained unchanged. No full song or listening test was performed. Results vary with hardware, drivers and system load.

The Windows app starts with GPU and Boost when the runtime files are present and nvidia-smi reports one NVIDIA device, a GeForce RTX 5070 Ti with at least 5120 MiB free. Other configurations start on CPU. You can still try GPU manually. The startup check does not continuously monitor memory. For a local comparison, drag a recording onto **Test Fast and six.cmd** or **Test DeFormer.cmd**. The latter requires the optional checkpoint. The scripts print the report path and can start the app with the modes that passed.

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

## Apple Silicon benchmark

Apple M4, macOS 27.3.1, release build, one four-second stereo fixture, twelve stems, one run per backend. The background GDNC export stayed paused throughout both runs. Timing starts after checkpoint loading and includes the first Metal graph setup. It excludes file decoding, export and MIDI.

| Backend | Wall time | Combined relative RMS error against upstream |
| --- | ---: | ---: |
| CPU, four workers | 351.19 s | 4.58 × 10⁻⁶ |
| Metal FP32 with CPU encoder and reconstruction | 248.80 s | 1.18 × 10⁻⁶ |

Metal took 29.2% less time (1.41× throughput). All twelve outputs passed the per-stem comparison. Combined relative RMS difference between backends was 5.25 × 10⁻⁶. These timings cover one window on one Mac. They do not measure sustained throughput or separation quality on other recordings.

With the reference fixture and checkpoint described above, run from the source directory with GPU access and the same CARGO_TARGET_DIR for both tests.

```sh
export MUSICUS_WORKER_THREADS=4 VECLIB_MAXIMUM_THREADS=1 OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1
cargo test --release --locked --bin musicus-deformer metal_layers -- --ignored --nocapture
for backend in cpu metal; do
  MUSICUS_DEFORMER=$backend cargo test --release --locked --bin musicus-deformer native_full -- --ignored --nocapture
done
```

For CLI comparisons, use MUSICUS_DEFORMER=cpu to force CPU inference with --boost. In the Mac app, choose CPU or GPU directly before starting a Best quality job. The Metal test requires a supported device and fails if it falls back to CPU.

## Developer graph checks

The four parameter-free ONNX graphs were checked against the corresponding Rust layers using CPU ONNX Runtime on macOS. To repeat with the local fixtures, set ORT_DYLIB_PATH to the absolute runtime library path and use `cargo test --locked --release --bin musicus-deformer graph_layers -- --ignored --nocapture`. This test does not exercise a Windows driver.
