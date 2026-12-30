# Building Musicus Stem Separator

[Installation](../README.md) · [Validation](QA.md)

## Build from source

The source archive is independent of Musicus Studio. Extract it into a writable folder and work in the directory containing `Cargo.toml`. Use Rust 1.90 or newer with Cargo, Python 3.11 or newer for the packaging scripts, CMake and a C/C++ toolchain for the bundled Opus decoder. Python is only used during packaging and optional reference tests. Keep `Cargo.lock` and the local Matroska patch in `vendor`.

**macOS 13.3 or newer on Apple Silicon** requires the Apple command-line developer tools. Build the arm64 app on a Mac with the macOS 15 SDK or newer. The Metal backend requires macOS 15 at runtime. Earlier supported systems use the CPU.

```sh
python3 scripts/bundle.py mac
```

**Windows x64** uses the MSVC toolchain by default when running on Windows. Use an x64 developer terminal with Visual Studio C++ Build Tools and the Windows SDK. Make sure Python, Rust and CMake are on PATH.

```powershell
py -3.11 -m pip install onnx==1.19.1
py -3.11 scripts/gpu_trial.py --out dist
```

This builds the GPU package including the six checked HT-Demucs partitions and DirectML runtime. The script retains the development filename Musicus-Windows-GPU-Trial.zip. The simpler `scripts/bundle.py win` command creates a CPU package without those sidecars. The 1.4.2 Windows application and helper were cross-compiled on macOS with the x86_64-pc-windows-gnu target and MinGW. The DirectML runtime and six model partitions are unchanged from 1.4.1. The macOS build script signs the executable and framework locally. The Windows executable embeds its models and unpacks the checked runtime DLLs into a per-job temporary directory. Retain the accompanying licenses.

The build script downloads two pinned HT-Demucs models and the selected platform runtime on the first build and checks SHA-256. The three Dettato graphs and the sample bank are supplied with the source. Cargo fetches its locked dependencies. The default output is `dist/` inside the source directory. Pass `--out PATH` to choose another folder. To reuse verified files, rerun with `--offline` after a successful build. `CARGO_TARGET_DIR` determines the cache location. DeFormer-M is never fetched by the build. The optional helper is built alongside the app. Run `cargo build --release --bins --locked` before development use if you want the helper. To compile just the application without the noncommercial helper, use `cargo build --release --locked --bin musicus-stems`.

For development and checks, after preparing the model and runtime cache above, run the commands below. They use one Cargo job. Slow reference comparisons are opt-in.

```sh
cargo test --release --locked -j 1 -- --test-threads=1
cargo clippy --release --all-targets --locked -j 1 -- -D warnings
cargo run --release --locked -j 1
python3 scripts/bundle.py source
```

