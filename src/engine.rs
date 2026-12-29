//! Subprocess boundary between the UI and local inference. Only decoded samples
//! travel over the pipes. No user input becomes code, a model name or a URL.
use crate::{FINE, Frame, RATE, Result, SIX, STANDARD, Session, Sound, Task, Track, models};
use ort::{session::Session as Model, value::TensorRef};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{self, Read, Write},
    ops::Range,
    path::PathBuf,
    process::{ChildStdin, ChildStdout, Command, Stdio},
};

const HT_WINDOW: usize = 343980;
const FAST_MODEL: &str = "htdemucs_fp16weights.onnx";
const SIX_MODEL: &str = "htdemucs_6s_fp16weights.onnx";
const FAST_SHA: &str = "d05c269d0178d2a72ad484b10b11dd370193fc923201c3b27a99f848745db70a";
const SIX_SHA: &str = "7ce55792e2231c93fbf92de95f5fd5b3a5e6c89f7db690dfd693e8f1dce56869";

#[derive(Debug, Copy, Clone, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Fast,
    Six,
    Quality,
}
impl Mode {
    pub fn names(self) -> &'static [&'static str] {
        match self {
            Mode::Fast => &STANDARD,
            Mode::Six => &SIX,
            Mode::Quality => &FINE,
        }
    }
    pub fn model(self) -> &'static str {
        match self {
            Mode::Fast => "HT-Demucs",
            Mode::Six => "HT-Demucs 6s",
            Mode::Quality => "DeFormer-M",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Mode::Fast => "fast",
            Mode::Six => "six",
            Mode::Quality => "quality",
        }
    }
    pub fn parse(key: &str) -> Result<Self> {
        match key {
            "fast" | "4" => Ok(Self::Fast),
            "six" | "6" => Ok(Self::Six),
            "quality" | "12" | "deformer" => Ok(Self::Quality),
            _ => Err("Use fast, six or quality.".into()),
        }
    }
    fn asset(self) -> &'static str {
        match self {
            Self::Fast => FAST_MODEL,
            Self::Six => SIX_MODEL,
            Self::Quality => models::FILE,
        }
    }
    pub fn window(self) -> usize {
        if self == Self::Quality {
            4 * RATE
        } else {
            HT_WINDOW
        }
    }
    pub fn starts(self, len: usize) -> Vec<usize> {
        let n = self.window();
        let step = if self == Self::Quality {
            n / 2
        } else {
            3 * n / 4
        };
        let end = len.saturating_sub(n);
        let mut v: Vec<usize> = (0..=end).step_by(step).collect();
        if v.last() != Some(&end) {
            v.push(end)
        }
        v
    }
}

#[cfg(not(feature = "portable"))]
fn dev_target() -> PathBuf {
    option_env!("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target"))
}
#[cfg(not(all(windows, feature = "portable")))]
fn model_path(name: &str) -> Result<PathBuf> {
    let folder = std::env::current_exe()?
        .parent()
        .ok_or("App directory missing")?
        .to_path_buf();
    for root in [folder.join("../Resources/Models"), folder.join("Models")] {
        let path = root.join(name);
        if path.is_file() {
            return Ok(path);
        }
    }
    #[cfg(not(feature = "portable"))]
    {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let target = dev_target();
        for base in [
            root.join("assets/Dettato"),
            root.join("models"),
            target.join("separator/models"),
            target.join("separator/six"),
            target.join("deformer/checkpoints"),
        ] {
            let path = base.join(name);
            if path.is_file() {
                return Ok(path);
            }
        }
    }
    Err(format!("Missing bundled model {}", name).into())
}
fn read_model<T>(name: &str, read: impl FnOnce(&mut dyn Read) -> Result<T>) -> Result<T> {
    #[cfg(all(windows, feature = "portable"))]
    {
        let mut zip = zip::ZipArchive::new(File::open(std::env::current_exe()?)?)?;
        let mut model = zip.by_name(&format!("Models/{}", name))?;
        read(&mut model)
    }
    #[cfg(not(all(windows, feature = "portable")))]
    read(&mut File::open(model_path(name)?)?)
}
pub(crate) struct Runtime {
    path: PathBuf,
}
impl Runtime {
    pub(crate) fn init() -> Result<Self> {
        let rt = Self::locate()?;
        let path = rt.path.to_str().ok_or("Invalid runtime path")?;
        ort::init_from(path)?
            .with_name("Musicus")
            .with_telemetry(false)
            .commit();
        Ok(rt)
    }
    fn locate() -> Result<Self> {
        #[cfg(all(windows, feature = "portable"))]
        {
            let mut zip = zip::ZipArchive::new(File::open(std::env::current_exe()?)?)?;
            let temp = PathBuf::from(
                std::env::var_os("MUSICUS_AUDIO_TEMP")
                    .ok_or("Run the separator to load the audio engine.")?,
            );
            for (file, hash) in [
                (
                    "onnxruntime.dll",
                    "7f66f939a881baf4f46a2216496798edf4a1429878b646d12674aa62f27d8a25",
                ),
                (
                    "onnxruntime_providers_shared.dll",
                    "551d0e1fe4c227d8542314ba718d52f4379e0c7bfe729a37c59833a884e27b4d",
                ),
            ] {
                let mut data = vec![];
                zip.by_name(file)?
                    .take(64 * 1024 * 1024)
                    .read_to_end(&mut data)?;
                if format!("{:x}", Sha256::digest(&data)) != hash {
                    return Err("Audio runtime failed its file check.".into());
                }
                let mut f = File::create_new(temp.join(file))?;
                f.write_all(&data)?;
            }
            Ok(Self {
                path: temp.join("onnxruntime.dll"),
            })
        }
        #[cfg(not(all(windows, feature = "portable")))]
        {
            let dir = std::env::current_exe()?
                .parent()
                .ok_or("App directory missing")?
                .to_path_buf();
            let file = if cfg!(windows) {
                "onnxruntime.dll"
            } else {
                "libonnxruntime.dylib"
            };
            for root in [dir.join("../Frameworks"), dir.clone()] {
                let path = root.join(file);
                if path.is_file() {
                    return Ok(Self { path });
                }
            }
            #[cfg(not(feature = "portable"))]
            {
                let dev = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
                let cache = dev_target().join("separator/verified");
                let verified = if cfg!(windows) {
                    cache.join("onnxruntime-win-x64-MT-Release-1.28.2/lib/onnxruntime.dll")
                } else {
                    cache.join("onnxruntime-osx-arm64-1.22.0/lib/libonnxruntime.1.22.0.dylib")
                };
                for path in [dev.join("runtime").join(file), verified] {
                    if path.is_file() {
                        return Ok(Self { path });
                    }
                }
            }
            Err(format!("Missing bundled {file}").into())
        }
    }
}
/// Only the child process reads this setting. The parent sets it for each job.
pub fn worker_threads() -> usize {
    std::env::var("MUSICUS_WORKER_THREADS")
        .ok()
        .and_then(|x| x.parse::<usize>().ok())
        .unwrap_or(1)
        .clamp(1, 4)
}

pub fn gpu_trial() -> bool {
    std::env::var("MUSICUS_GPU_TRIAL").as_deref() == Ok("1")
}

#[cfg(windows)]
pub fn trial_runtime() -> Result<()> {
    let dir = std::env::current_exe()?.parent().unwrap().join("DirectML");
    for (file, hash) in [
        (
            "DirectML.dll",
            "9c9e6d822561c6c41b90e6994b3e8857cf1d66dbfb1e0c4c799c7c89b4e92da1",
        ),
        (
            "onnxruntime.dll",
            "95366724919f4e95ecc60010912ed538ad9804b6683fbd0aad389749102834b9",
        ),
        (
            "onnxruntime_providers_shared.dll",
            "dea79756b1ef0deb317115aa5da45eca8946eafcf1be2dbd9fa3b309551faae5",
        ),
    ] {
        let bytes = std::fs::read(dir.join(file))?;
        if format!("{:x}", Sha256::digest(bytes)) != hash {
            return Err(format!("Unexpected {file}").into());
        }
    }
    // Load the checked DirectML dependency before ORT resolves its imports.
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryExW(name: *const u16, h: usize, flags: u32) -> usize;
    }
    let path: Vec<_> = dir
        .join("DirectML.dll")
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect();
    // SAFETY: absolute NUL-terminated path, DLL directory and System32 only.
    // The short-lived worker owns this module until exit.
    if unsafe { LoadLibraryExW(path.as_ptr(), 0, 0x900) } == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    ort::init_from(dir.join("onnxruntime.dll"))?
        .with_telemetry(false)
        .commit();
    Ok(())
}

#[cfg(any(windows, target_os = "macos"))]
pub fn gpu_session(data: &[u8]) -> ort::Result<Model> {
    gpu_session_options(data, false)
}

#[cfg(any(windows, target_os = "macos"))]
fn gpu_session_options(data: &[u8], _decoder: bool) -> ort::Result<Model> {
    use ort::ep;
    #[cfg(target_os = "macos")]
    let ep = ep::CoreML::default()
        .with_compute_units(ep::coreml::ComputeUnits::CPUAndGPU)
        .with_low_precision_accumulation_on_gpu(false)
        .with_model_format(ep::coreml::ModelFormat::NeuralNetwork)
        .build();
    #[cfg(windows)]
    let ep = ep::DirectML::default()
        .with_performance_preference(ep::directml::PerformancePreference::HighPerformance)
        .build();
    let builder = Model::builder()?
        .with_intra_threads(worker_threads())?
        .with_inter_threads(1)?
        .with_parallel_execution(false)?
        .with_memory_pattern(false)?;
    #[cfg(windows)]
    let builder = if _decoder {
        builder.with_config_entry("ep.dml.disable_graph_fusion", "1")?
    } else {
        builder
    };
    #[cfg(windows)]
    let builder = if let Some(path) = std::env::var_os("MUSICUS_DML_PROFILE") {
        builder.with_profiling(PathBuf::from(path))?
    } else {
        builder
    };
    builder
        .with_execution_providers([ep.error_on_failure()])?
        .commit_from_memory(data)
}
#[cfg(not(any(windows, target_os = "macos")))]
pub fn gpu_session(_: &[u8]) -> ort::Result<Model> {
    Err(ort::Error::new("No GPU trial on this platform"))
}

pub(crate) fn network(name: &str, hash: &str) -> Result<Model> {
    read_model(name, |src| {
        let mut data = Vec::new();
        src.take(180_000_000).read_to_end(&mut data)?;
        if format!("{:x}", Sha256::digest(&data)) != hash {
            return Err(format!("{name} failed its file check.").into());
        }
        if matches!(name, FAST_MODEL | SIX_MODEL) && gpu_trial() {
            return Ok(gpu_session(&data)?);
        }
        let load = || -> ort::Result<Model> {
            Model::builder()?
                .with_intra_threads(worker_threads())?
                .with_inter_threads(1)?
                .with_intra_op_spinning(false)?
                .with_inter_op_spinning(false)?
                .commit_from_memory(&data)
        };
        Ok(load()?)
    })
}
#[cfg(windows)]
fn split_ht(mode: Mode) -> Result<[Model; 3]> {
    // Evaluate the original transforms and transformer on CPU. The six-stem
    // time decoder also stays on CPU to preserve quiet piano estimates.
    let (variant, hashes) = match mode {
        Mode::Fast => (
            "both",
            [
                "49d3e525060f095cfd5dc5e945c969f76896cc2eeab10f9c3b66df305b776f39",
                "cfb5dee845ced26ba906fdc1dbbad22c0cd22503e3b00b7ed9c31fa14f9170aa",
                "005bb8025d0ebe3134907ae7dea7b071aa1f16cc5695aaa84c724d95124d37e8",
            ],
        ),
        Mode::Six => (
            "freq",
            [
                "34ea3498c42e753b30eaec60ee965ab4334eec32b7b54e6e563c1d3c132ecad0",
                "b75bc570873bd2af2e32002aad0d62157727401c7448fb844cc233159e6bae7b",
                "d26541d66566ab886481b5fff22a862deb342b0b42ca7ac4f23e185b7f269242",
            ],
        ),
        _ => return Err("Expected HT mode".into()),
    };
    let load = |i: usize, part: &str| -> Result<Model> {
        let name = format!("{}-{part}.onnx", mode.key());
        let data = std::fs::read(std::env::current_exe()?.with_file_name(name))?;
        if format!("{:x}", Sha256::digest(&data)) != hashes[i] {
            return Err("Unexpected split graph".into());
        }
        if i == 1 && gpu_trial() {
            return Ok(gpu_session_options(&data, true)?);
        }
        Ok(Model::builder()?
            .with_intra_threads(worker_threads())
            .map_err(|e| e.to_string())?
            .with_intra_op_spinning(false)
            .map_err(|e| e.to_string())?
            .commit_from_memory(&data)?)
    };
    Ok([
        load(0, &format!("{variant}in"))?,
        load(1, &format!("{variant}out"))?,
        load(2, "post")?,
    ])
}
fn run_ht(models: &mut [Model], mode: Mode, x: &[Frame]) -> Result<Vec<Vec<Frame>>> {
    let n = mode.window();
    let mut input = vec![0f32; 2 * n];
    for (i, &[l, r]) in x.iter().enumerate() {
        input[i] = l;
        input[n + i] = r
    }
    let tensor = TensorRef::from_array_view(([1usize, 2, n], input.as_slice()))?;
    let outputs = match models {
        [model] => model.run(ort::inputs!["mix"=>tensor])?,
        [pre, core, post] => {
            let front = pre.run(ort::inputs![tensor])?;
            let y = core.run(front.into_iter().collect::<Vec<_>>())?;
            post.run(y.into_iter().collect::<Vec<_>>())?
        }
        _ => return Err("Invalid HT pipeline".into()),
    };
    let (shape, data) = outputs["stems"].try_extract_tensor::<f32>()?;
    if **shape != [1, mode.names().len() as i64, 2, n as i64] {
        return Err("Unexpected HT-Demucs output layout.".into());
    }
    Ok([0, 1, 3, 2, 4, 5][..mode.names().len()]
        .iter()
        .map(|&slot| {
            let start = 2 * n * slot;
            (0..n)
                .map(|i| [data[start + i], data[start + n + i]])
                .collect()
        })
        .collect())
}

/// Wait for the parent at progress boundaries. This prevents a paused worker
/// from computing ahead in the pipe, and stops an orphan if its owner exits.
pub fn worker_step(input: &mut impl Read, output: &mut impl Write, p: f32) {
    let mut ack = [0];
    let result = output
        .write_all(b"STEP")
        .and_then(|_| output.write_all(&p.to_le_bytes()))
        .and_then(|_| output.flush())
        .and_then(|_| input.read_exact(&mut ack));
    if result.is_err() || ack != [b'+'] {
        std::process::exit(0)
    }
}

/// Fixed-size binary protocol. A process owns one model for all windows of one job.
pub fn worker(mode: Mode) -> Result<()> {
    if mode == Mode::Quality {
        return Err("Use the separate musicus-deformer worker for this mode.".into());
    }
    #[cfg(windows)]
    // Diagnostic control: load the same ORT DLL on CPU without registering DML.
    if gpu_trial() || std::env::var("MUSICUS_HT_CPU_ORT122").as_deref() == Ok("1") {
        trial_runtime()?;
    } else {
        Runtime::init()?;
    }
    #[cfg(not(windows))]
    let _rt = Runtime::init()?;
    #[cfg(windows)]
    if gpu_trial() || (!gpu_trial() && std::env::var("MUSICUS_HT_CPU_SPLIT").as_deref() == Ok("1"))
    {
        let mut stages = split_ht(mode)?;
        return process_windows(mode, |pcm, _| run_ht(&mut stages, mode, pcm));
    }
    let mut ht = network(
        mode.asset(),
        if mode == Mode::Fast {
            FAST_SHA
        } else {
            SIX_SHA
        },
    )?;
    process_windows(mode, |pcm, _| {
        run_ht(std::slice::from_mut(&mut ht), mode, pcm)
    })
}

pub fn process_windows(
    mode: Mode,
    mut run: impl FnMut(&[Frame], &mut dyn FnMut(f32)) -> Result<Vec<Vec<Frame>>>,
) -> Result<()> {
    let mut output = io::stdout().lock();
    let mut input = io::stdin().lock();
    output.write_all(b"OPEN")?;
    output.flush()?;
    let mut pcm = vec![[0.; 2]; mode.window()];
    let mut signal = [0; 1];
    while input.read(&mut signal)? != 0 {
        if signal != [1] {
            return Err("Invalid worker message".into());
        }
        input.read_exact(bytemuck::cast_slice_mut(&mut pcm))?;
        let stems = run(&pcm, &mut |p| worker_step(&mut input, &mut output, p))?;
        output.write_all(b"DONE")?;
        for stem in &stems {
            output.write_all(bytemuck::cast_slice(stem))?;
        }
        output.flush()?;
    }
    Ok(())
}
pub fn worker_error(err: &str) {
    let mut out = io::stdout().lock();
    let msg = err.as_bytes();
    let len = msg.len().min(2048);
    let _ = out
        .write_all(b"FAIL")
        .and_then(|_| out.write_all(&(len as u32).to_le_bytes()))
        .and_then(|_| out.write_all(&msg[..len]))
        .and_then(|_| out.flush());
}
pub(crate) struct Pipe<'a> {
    task: &'a Task,
    pub(crate) send: ChildStdin,
    pub(crate) recv: ChildStdout,
    // Unload the runtime in the worker before the parent removes its DLLs.
    #[cfg(all(windows, feature = "portable"))]
    _temp: Option<tempfile::TempDir>,
}
impl<'a> Pipe<'a> {
    pub(crate) fn start(key: &str, task: &'a Task) -> Result<Self> {
        let executable = if key == "quality" {
            models::helper()?
        } else {
            std::env::current_exe()?
        };
        let mut cmd = Command::new(executable);
        // Explicit GUI device choices override the CLI defaults for this job only.
        #[cfg(target_os = "macos")]
        if key == "quality" && let Some(metal) = task.metal {
            cmd.env("MUSICUS_DEFORMER", if metal { "metal" } else { "cpu" });
        }
        cmd.env_remove("MUSICUS_GPU_TRIAL");
        #[cfg(windows)]
        if task.gpu && matches!(key, "fast" | "six" | "quality") {
            cmd.env("MUSICUS_GPU_TRIAL", "1");
        }
        cmd.arg("--musicus-worker")
            .arg(key)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .env("VECLIB_MAXIMUM_THREADS", "1")
            .env("MUSICUS_WORKER_THREADS", task.threads().to_string())
            .env("OMP_NUM_THREADS", "1")
            .env("OPENBLAS_NUM_THREADS", "1");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        #[cfg(all(windows, feature = "portable"))]
        let temp = if key != "quality" {
            let folder = tempfile::Builder::new()
                .prefix("Musicus-Stems-")
                .tempdir()?;
            cmd.env("MUSICUS_AUDIO_TEMP", folder.path());
            Some(folder)
        } else {
            None
        };
        let mut lock = task.child.lock().unwrap();
        task.check()?;
        if lock.is_some() {
            return Err("Inference worker already active.".into());
        }
        let mut child = cmd.spawn()?;
        let mut pipe = Self {
            task,
            send: child.stdin.take().unwrap(),
            recv: child.stdout.take().unwrap(),
            #[cfg(all(windows, feature = "portable"))]
            _temp: temp,
        };
        *lock = Some(child);
        drop(lock);
        pipe.expect(b"OPEN", |_| {})?;
        Ok(pipe)
    }
    pub(crate) fn expect(&mut self, want: &[u8; 4], mut tick: impl FnMut(f32)) -> Result<()> {
        let mut code = [0; 4];
        loop {
            self.task.check()?;
            self.recv.read_exact(&mut code).map_err(
                |_| "The audio worker stopped. Check the application files and available memory.",
            )?;
            if &code == want {
                return self.task.checkpoint();
            }
            match &code {
                b"STEP" => {
                    self.recv.read_exact(&mut code)?;
                    tick(f32::from_le_bytes(code).clamp(0., 1.));
                    self.task.checkpoint()?;
                    self.send.write_all(b"+")?;
                    self.send.flush()?;
                }
                b"FAIL" => {
                    self.recv.read_exact(&mut code)?;
                    let mut data = vec![0; (u32::from_le_bytes(code) as usize).min(2048)];
                    self.recv.read_exact(&mut data)?;
                    return Err(String::from_utf8_lossy(&data).into_owned().into());
                }
                _ => return Err("Incompatible worker protocol.".into()),
            }
        }
    }
}
impl Drop for Pipe<'_> {
    fn drop(&mut self) {
        if let Some(mut child) = self.task.child.lock().unwrap().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn weights(mode: Mode) -> Vec<f32> {
    let n = mode.window();
    (0..n)
        .map(|i| {
            if mode == Mode::Quality {
                (std::f32::consts::PI * i as f32 / n as f32)
                    .sin()
                    .powi(2)
                    .max(0.01)
            } else {
                ((i.min(n - 1 - i) + 1) as f32 / (n / 4) as f32).min(1.)
            }
        })
        .collect()
}
pub fn separate(song: &Session, range: Range<usize>, mode: Mode, task: &Task) -> Result<Session> {
    let pcm = song
        .original
        .pcm
        .get(range.clone())
        .filter(|p| !p.is_empty())
        .ok_or("Select some music first.")?;
    let n = mode.window();
    let starts = mode.starts(pcm.len());
    let count = mode.names().len();
    if pcm.len() * count > RATE * 60 * 150 {
        return Err("Select a shorter passage. This mode exceeds 150 track-minutes.".into());
    }
    task.check()?;
    let mut den = vec![0f32; pcm.len()];
    let w = weights(mode);
    for &t in &starts {
        for (v, &weight) in den[t..].iter_mut().zip(&w) {
            *v += weight;
        }
    }
    let mut out = vec![vec![[0.; 2]; pcm.len()]; count];
    let mut pipe = Pipe::start(mode.key(), task)?;
    let mut buf = vec![[0f32; 2]; n];
    for (idx, &start) in starts.iter().enumerate() {
        task.checkpoint()?;
        let len = n.min(pcm.len() - start);
        buf[..len].copy_from_slice(&pcm[start..start + len]);
        buf[len..].fill([0.; 2]);
        pipe.send.write_all(&[1])?;
        pipe.send.write_all(bytemuck::cast_slice(&buf))?;
        pipe.send.flush()?;
        let update =
            |part: f32| task.set(0.015 + 0.965 * (idx as f32 + part) / starts.len() as f32);
        update(0.);
        pipe.expect(b"DONE", update)?;
        for stem in &mut out {
            task.check()?;
            pipe.recv.read_exact(bytemuck::cast_slice_mut(&mut buf))?;
            for i in 0..len {
                let f = w[i] / den[start + i];
                let dest = &mut stem[start + i];
                dest[0] += f * buf[i][0];
                dest[1] += f * buf[i][1];
            }
        }
        update(1.);
    }
    drop(pipe);
    task.check()?;
    let mut result = song.clone();
    if pcm.len() != song.frames() {
        result.original = Sound::new(pcm.to_vec())?;
        result.start += range.start;
    }
    result.stems.clear();
    result.engine = mode.model().into();
    for (i, (name, samples)) in mode.names().iter().zip(out).enumerate() {
        result
            .stems
            .push(Track::new(i, name, Sound::new(samples)?).with_input_rate(song.input_rate));
    }
    result.validate()?;
    task.set(1.);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_holes_or_duplicate_last_windows() {
        for mode in [Mode::Fast, Mode::Six, Mode::Quality] {
            let n = mode.window();
            assert!(weights(mode).iter().all(|v| *v > 0.));
            for len in [1, n - 1, n, n + 1, 5 * n + 1, 25 * RATE] {
                let starts = mode.starts(len);
                assert_eq!(starts[0], 0);
                assert_eq!(starts.last().unwrap() + n, len.max(n));
                assert!(starts.windows(2).all(|a| a[0] < a[1] && a[1] - a[0] < n));
            }
        }
        assert_eq!(Mode::Quality.starts(RATE * 25).len(), 12);
    }
}
