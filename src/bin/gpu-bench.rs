// Compare isolated workers on exactly the same PCM. No audio is written.
use musicus_stems::{Frame, Result, Task, audio, engine::Mode};
use std::{
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
    time::Instant,
};

fn run(mode: Mode, x: &[Frame], gpu: bool) -> Result<(Vec<f32>, f64)> {
    let name = if mode == Mode::Quality {
        "musicus-deformer"
    } else if cfg!(windows) {
        "Musicus Stem Separator"
    } else {
        "musicus-stems"
    };
    let exe =
        std::env::current_exe()?.with_file_name(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    let temp = tempfile::tempdir()?;
    let start = Instant::now();
    let mut child = Command::new(exe)
        .args(["--musicus-worker", mode.key()])
        .env("MUSICUS_AUDIO_TEMP", temp.path())
        .env("MUSICUS_WORKER_THREADS", "4")
        .env("VECLIB_MAXIMUM_THREADS", "1")
        .env("OMP_NUM_THREADS", "1")
        .env("OPENBLAS_NUM_THREADS", "1")
        .env("MUSICUS_DEFORMER", if gpu { "metal" } else { "cpu" })
        .env("MUSICUS_GPU_TRIAL", if gpu { "1" } else { "0" })
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let x = x.to_vec();
    let mut tx = child.stdin.take().unwrap();
    let mut rx = child.stdout.take().unwrap();
    // Keep ownership of the child here. A blocked provider must not block the next trial.
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let result = (|| -> Result<_> {
            let event = |tx: &mut std::process::ChildStdin,
                         rx: &mut std::process::ChildStdout,
                         want: &[u8; 4]|
             -> Result<()> {
                loop {
                    let mut tag = [0; 4];
                    rx.read_exact(&mut tag)?;
                    if &tag == want {
                        return Ok(());
                    }
                    let mut val = [0; 4];
                    rx.read_exact(&mut val)?;
                    if &tag == b"STEP" {
                        tx.write_all(b"+")?;
                        continue;
                    }
                    if &tag == b"FAIL" {
                        let mut msg = vec![0; (u32::from_le_bytes(val) as usize).min(2048)];
                        rx.read_exact(&mut msg)?;
                        return Err(String::from_utf8_lossy(&msg).into_owned().into());
                    }
                    return Err("Bad worker response".into());
                }
            };
            event(&mut tx, &mut rx, b"OPEN")?;
            let mut out = vec![0f32; mode.names().len() * x.len() * 2];
            let mut elapsed = 0.;
            println!(
                "{} load {:.3}s",
                if gpu { "GPU trial" } else { "CPU" },
                start.elapsed().as_secs_f64()
            );
            for i in 0..if mode == Mode::Quality { 1 } else { 3 } {
                let t = Instant::now();
                tx.write_all(&[1])?;
                tx.write_all(bytemuck::cast_slice(&x))?;
                event(&mut tx, &mut rx, b"DONE")?;
                rx.read_exact(bytemuck::cast_slice_mut(&mut out))?;
                let dt = t.elapsed().as_secs_f64();
                println!("  window {} {dt:.3}s", i + 1);
                if i > 0 || mode == Mode::Quality {
                    elapsed += dt
                }
            }
            Ok((out, elapsed))
        })();
        let _ = send.send(result);
    });
    let seconds = if mode == Mode::Quality { 7200 } else { 180 };
    let result = receive
        .recv_timeout(std::time::Duration::from_secs(seconds))
        .unwrap_or_else(
            |_| Err(format!("Worker exceeded {seconds}s or stopped responding").into()),
        );
    if result.is_err() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    let data = result?;
    if !status.success() {
        return Err(format!("Worker failed ({status})").into());
    }
    Ok(data)
}

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let file = PathBuf::from(args.next().ok_or("Pass a song and fast, six or quality")?);
    let mode = Mode::parse(
        args.next()
            .as_deref()
            .and_then(|v| v.to_str())
            .unwrap_or("fast"),
    )?;
    let song = audio::load(&[file], &Task::default())?;
    let pcm = &song.original.pcm;
    let n = mode.window();
    let start = pcm.len().saturating_sub(n) / 2;
    let mut x = pcm[start..(start + n).min(pcm.len())].to_vec();
    x.resize(n, [0.; 2]);
    if !x.iter().flatten().any(|v| v.abs() > 1e-4) {
        return Err("Choose a non-silent excerpt".into());
    }
    println!("{} | {} samples | four CPU workers", mode.model(), n);
    println!("Starting CPU reference");
    let (cpu, c) = run(mode, &x, false)?;
    println!("Starting GPU trial");
    let (gpu, g) = run(mode, &x, true)?;
    let mut ok = true;
    for ((a, b), name) in cpu
        .chunks_exact(n * 2)
        .zip(gpu.chunks_exact(n * 2))
        .zip(mode.names())
    {
        let mut energy = 0.;
        let mut error = 0.;
        let mut peak = 0f64;
        for (&u, &v) in a.iter().zip(b) {
            let diff = f64::from(u) - f64::from(v);
            energy += f64::from(u).powi(2);
            error += diff * diff;
            peak = peak.max(diff.abs());
        }
        let rel = (error / energy.max(1e-20)).sqrt();
        println!("{name:>18}  relative RMS {rel:.6e} peak {peak:.6e}");
        ok &= rel < 0.0002 && peak < 0.0001;
    }
    println!("Speed ratio {:.3}x (excludes loading and HT warmup)", c / g);
    if !ok {
        return Err("Output comparison failed. Keep CPU.".into());
    }
    println!("Numerical comparison passed for this window.");
    Ok(())
}
