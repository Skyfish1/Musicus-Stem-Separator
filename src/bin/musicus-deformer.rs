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
    let weights = deformer::Weights::open(std::fs::File::open(path)?)?;
    engine::process_windows(engine::Mode::Quality, |pcm, tick| {
        Ok(deformer::separate(&weights, pcm, tick))
    })
}
fn main() {
    if std::env::args_os().nth(1).as_deref() == Some("--musicus-worker".as_ref())
        && let Err(e) = run()
    {
        engine::worker_error(&e.to_string())
    }
}
