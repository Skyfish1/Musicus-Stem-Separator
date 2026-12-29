// Optional noncommercial helper. See CREDITS.md and assets/LICENSE-DeFormer.txt.
#[path = "../deformer/mod.rs"]
mod deformer;
#[cfg(test)]
use musicus_stems::FINE;
use musicus_stems::{Frame, Result, engine, models};
fn run() -> Result<()> {
    let path = models::checkpoint()?;
    if !models::installed() {
        return Err("Install DeFormer-M from the Musicus logo before using Best quality.".into());
    }
    #[cfg(windows)]
    if engine::gpu_trial() {
        engine::trial_runtime()?;
    }
    let weights = deformer::Weights::open(std::fs::File::open(path)?)?;
    let result = engine::process_windows(engine::Mode::Quality, |pcm, tick| {
        deformer::separate(&weights, pcm, tick)
    });
    #[cfg(windows)]
    if engine::gpu_trial() {
        deformer::release_graphs();
    }
    result
}
fn main() {
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    if std::env::args_os().nth(1).as_deref() == Some("--metal-available".as_ref()) {
        unsafe extern "C" {
            fn musicus_metal_available() -> bool;
        }
        // The linked Metal helper checks the OS and creates a temporary command queue.
        if unsafe { musicus_metal_available() } {
            println!("metal");
        }
        return;
    }
    if std::env::args_os().nth(1).as_deref() == Some("--musicus-worker".as_ref())
        && let Err(e) = run()
    {
        engine::worker_error(&e.to_string())
    }
}
