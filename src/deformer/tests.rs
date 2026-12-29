use super::*;
use std::{fs, path::PathBuf, time::Instant};
fn target() -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| PathBuf::from("target"), PathBuf::from)
}
fn sample(name: &str) -> Vec<f32> {
    let path = target()
        .join("separator/reference")
        .join(format!("{name}.bin"));
    let bytes = fs::read(path).expect("run scripts/reference.py");
    bytemuck::cast_slice::<u8, f32>(&bytes).to_vec()
}
fn weights() -> Weights {
    Weights::open(fs::File::open(target().join("deformer/checkpoints/deformer_m.pt")).unwrap())
        .unwrap()
}
fn compare(name: &str, x: &[f32], y: &[f32], threshold: f64) {
    assert_eq!(x.len(), y.len());
    let mut r = 0.;
    let mut e = 0.;
    let mut peak = 0f32;
    for (&v, &w) in x.iter().zip(y) {
        r += f64::from(w).powi(2);
        e += f64::from(v - w).powi(2);
        peak = peak.max((v - w).abs());
    }
    let relative = (e / r.max(1e-14)).sqrt();
    eprintln!("{name:>16}  rel {relative:.6e}  peak {peak:.6e}");
    assert!(relative < threshold, "{name} {relative}");
}
fn verify(name: &str, x: &[f32], width: usize) {
    let slice = x
        .chunks_exact(width * T)
        .step_by(11)
        .flatten()
        .copied()
        .collect::<Vec<_>>();
    compare(name, &slice, &sample(name), 0.0001);
}
#[test]
fn spectral_roundtrip() {
    let x = (0..WINDOW)
        .map(|i| [(i as f32 * 0.023).sin(), (i as f32 * 0.093).cos()])
        .collect::<Vec<_>>();
    let y = istft(&stft(&x));
    compare(
        "roundtrip",
        bytemuck::cast_slice(&y),
        bytemuck::cast_slice(&x),
        1e-6,
    );
}
#[test]
#[ignore = "Requires local DeFormer-M and developer reference tensors"]
fn native_layers() {
    let w = weights();
    let input = sample("input");
    let spec = stft(bytemuck::cast_slice(&input));
    compare("spec", &spec, &sample("spec"), 0.000001);
    let (x, skip0) = conv::down(&w, &spec, 0);
    verify("skip0", &skip0, 256);
    verify("down0", &x, 256);
    let (code, skip1) = conv::down(&w, &x, 1);
    verify("skip1", &skip1, C);
    verify("down1", &code, C);
    let mut h = expand(&w, &code[..T * C]);
    let mut ws = Work::default();
    let attn = Attention::new(&w, "bottleneck.blocks.0.time_attn", K, T);
    let clock = Instant::now();
    attn.run(&mut h[..K * T * C], &mut ws);
    eprintln!("attention {:?}", clock.elapsed());
    compare("attention", &h[..K * T * C], &sample("attention"), 1e-4);
    Mlp::new(&w, "bottleneck.blocks.0.mlp").run(&mut h[..K * T * C], &mut ws);
    compare("mlp", &h[..K * T * C], &sample("mlp"), 1e-4);
    drop(h);
    let z = fuse(&w, &code, &skip1, 0, 3).unwrap();
    verify("fused0", &z, C);
    let a = conv::up(&w, &z, 0, 0);
    verify("up0", &a, 256);
    let b = fuse(&w, &a, &skip0, 1, 3).unwrap();
    verify("fused1", &b, 256);
    let c = conv::up(&w, &b, 1, 0);
    verify("up1", &c, 4);
}
#[test]
#[ignore = "Full native inference against the original MPS results"]
fn native_full() {
    let w = weights();
    let input = sample("input");
    let timer = Instant::now();
    let mut last = 0;
    let out = separate(&w, bytemuck::cast_slice(&input), |progress| {
        let n = (progress * 100.) as usize;
        if n > last {
            last = n;
            eprintln!("{n}% after {:.2}s", timer.elapsed().as_secs_f32());
        }
    })
    .unwrap();
    eprintln!("Window time {:.3}s", timer.elapsed().as_secs_f64());
    let backend = std::env::var("MUSICUS_DEFORMER").unwrap_or_default();
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    if backend == "metal" {
        assert!(attention::METAL_USED.load(std::sync::atomic::Ordering::Relaxed));
        assert!(!attention::FAILED.load(std::sync::atomic::Ordering::Relaxed));
    }
    let file_name = match backend.as_str() {
        "cpu" => "cpu4.bin",
        "metal" => "metal.bin",
        _ => "native.bin",
    };
    let mut file = fs::File::create(target().join("separator/reference").join(file_name)).unwrap();
    let mut flat = Vec::new();
    for row in &out {
        let a = bytemuck::cast_slice::<Frame, f32>(row);
        std::io::Write::write_all(&mut file, bytemuck::cast_slice(a)).unwrap();
        flat.extend_from_slice(a);
    }
    if backend == "metal" && target().join("separator/reference/cpu4.bin").exists() {
        let cpu = sample("cpu4");
        compare("GPU vs CPU", &flat, &cpu, 0.002);
        for ((actual, expected), name) in flat
            .chunks(WINDOW * 2)
            .zip(cpu.chunks(WINDOW * 2))
            .zip(crate::FINE)
        {
            compare(name, actual, expected, 0.035);
        }
    }
    let reference = sample("reference");
    compare("overall", &flat, &reference, 0.002);
    for ((actual, expected), name) in flat
        .chunks(WINDOW * 2)
        .zip(reference.chunks(WINDOW * 2))
        .zip(crate::FINE)
    {
        compare(name, actual, expected, 0.035);
    }
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
#[ignore = "Requires Metal and the DeFormer reference fixture"]
fn metal_layers() {
    compare_layers(true);
}

#[test]
#[ignore = "Requires DeFormer fixture and ONNX runtime"]
fn graph_layers() {
    compare_layers(false);
}

fn compare_layers(metal: bool) {
    let mut graphs = directml::Graphs::default();
    if !metal {
        ort::init_from(std::env::var_os("ORT_DYLIB_PATH").unwrap())
            .unwrap()
            .commit();
    }
    let w = weights();
    for (prefix, k, n, d) in [
        ("bottleneck.blocks.0.time_attn", K, T, C),
        ("bottleneck.blocks.0.freq_attn", K, F, C),
        ("fusions.0.attn", 2, T, C),
        ("fusions.1.attn", 2, T, 256),
    ] {
        let a = Attention::new(&w, prefix, k, n);
        let m = (!prefix.ends_with("time_attn"))
            .then(|| Mlp::new(&w, &format!("{}.mlp", prefix.rsplit_once('.').unwrap().0)));
        let mut x = sample("attention");
        x.resize(k * n * d, 0.1);
        let mut expected = x.clone();
        let mut work = Work::default();
        a.run(&mut expected, &mut work);
        if let Some(m) = &m {
            m.run(&mut expected, &mut work)
        }
        if metal {
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            {
                attention::METAL_USED.store(false, std::sync::atomic::Ordering::Relaxed);
                sequences(&mut x, 4, &a, m.as_ref()).unwrap();
                assert!(attention::METAL_USED.load(std::sync::atomic::Ordering::Relaxed));
            }
        } else {
            graphs.run(&mut x, &a, m.as_ref(), false).unwrap();
        }
        compare(prefix, &x, &expected, 1e-4);
    }
}

#[test]
fn row_partitions_cover_tails_exactly() {
    for n in [0, 1, 9, 75, 257] {
        for threads in 1..=4 {
            let mut data = vec![-1.; n];
            parallel_rows(&mut data, 8, threads, |start, chunk| {
                for (i, x) in chunk.iter_mut().enumerate() {
                    *x = (start * 8 + i) as f32;
                }
            });
            assert!(data.iter().enumerate().all(|(i, &x)| x == i as f32));
        }
    }
}
