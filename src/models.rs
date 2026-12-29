use crate::Result;
use std::path::PathBuf;
pub const FILE: &str = "deformer_m.pt";
pub const SHA: &str = "71e7349625f591af13ecfb2a6dee3411f80609be7066bb278826ef0952d6f7ae";
pub const BYTES: usize = 610_106_807;

pub fn helper() -> Result<PathBuf> {
    Ok(std::env::current_exe()?
        .with_file_name(format!("musicus-deformer{}", std::env::consts::EXE_SUFFIX)))
}
pub fn checkpoint() -> Result<PathBuf> {
    #[cfg(windows)]
    let base = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Missing LOCALAPPDATA")?);
    #[cfg(not(windows))]
    let base = PathBuf::from(std::env::var_os("HOME").ok_or("Missing HOME")?)
        .join("Library/Application Support");
    Ok(base.join("Musicus Stem Separator/Models").join(FILE))
}
pub fn installed() -> bool {
    checkpoint().is_ok_and(|p| {
        p.metadata()
            .is_ok_and(|m| m.is_file() && m.len() == BYTES as u64)
    })
}

use sha2::{Digest, Sha256};
use std::{
    io,
    process::{Command, Stdio},
    sync::mpsc::{Receiver, channel},
    time::Duration,
};

const URL: &str = "https://huggingface.co/facebook/DeFormer/resolve/5e8783ca563f997dc697bc10c0241a1e42d63ee7/deformer_m.pt";

pub fn available() -> bool {
    helper().is_ok_and(|p| p.is_file())
}
pub fn prompt() -> bool {
    available() && !installed() && checkpoint().is_ok_and(|p| !p.with_extension("skip").exists())
}
pub fn skip() -> Result<()> {
    let path = checkpoint()?.with_extension("skip");
    std::fs::create_dir_all(path.parent().unwrap())?;
    std::fs::write(path, b"")?;
    Ok(())
}

fn install(
    tmp: tempfile::NamedTempFile,
    dest: &std::path::Path,
    size: u64,
    digest: &str,
) -> Result<()> {
    if tmp.as_file().metadata()?.len() != size {
        return Err("Incomplete download".into());
    }
    let mut hash = Sha256::new();
    io::copy(&mut tmp.reopen()?, &mut hash)?;
    if format!("{:x}", hash.finalize()) != digest {
        return Err("SHA-256 mismatch".into());
    }
    tmp.persist(dest)?;
    Ok(())
}

pub enum Update {
    Bytes(u64),
    Done(Result<()>),
}
pub fn download() -> Receiver<Update> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let result = fetch(|bytes| tx.send(Update::Bytes(bytes)).is_ok());
        let _ = tx.send(Update::Done(result));
    });
    rx
}
fn fetch(progress: impl Fn(u64) -> bool) -> Result<()> {
    let dest = checkpoint()?;
    let dir = dest.parent().unwrap();
    std::fs::create_dir_all(dir)?;
    let file = tempfile::NamedTempFile::new_in(dir)?;
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new(
            PathBuf::from(
                std::env::var_os("SystemRoot").ok_or("Missing Windows system directory")?,
            )
            .join("System32/curl.exe"),
        );
        cmd.creation_flags(0x08000000);
        cmd
    };
    #[cfg(not(windows))]
    let mut cmd = Command::new("/usr/bin/curl");
    let mut child = cmd
        .args([
            "-q",
            "--fail",
            "--location",
            "--silent",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "20",
            "--max-time",
            "3600",
            "--speed-limit",
            "1024",
            "--speed-time",
            "60",
            "--max-filesize",
            &BYTES.to_string(),
            URL,
        ])
        .stdin(Stdio::null())
        .stdout(file.reopen()?)
        .stderr(Stdio::null())
        .spawn()?;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(status)) => return Err(format!("Hugging Face · curl {status}").into()),
            Ok(None)
                if file
                    .as_file()
                    .metadata()
                    .is_ok_and(|m| m.len() <= BYTES as u64 && progress(m.len())) =>
            {
                std::thread::sleep(Duration::from_millis(150))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Download stopped".into());
            }
        }
    }
    if !progress(BYTES as u64) {
        return Ok(());
    }
    install(file, &dest, BYTES as u64, SHA)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_publish_verified_files() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join(FILE);
        std::fs::write(&dest, b"old").unwrap();
        for (data, ok) in [("x", false), ("bad", false), ("new", true)] {
            let tmp = tempfile::NamedTempFile::new_in(dir.path()).unwrap();
            std::fs::write(tmp.path(), data).unwrap();
            assert_eq!(
                install(tmp, &dest, 3, &format!("{:x}", Sha256::digest(b"new"))).is_ok(),
                ok
            );
            assert_eq!(
                std::fs::read_to_string(&dest).unwrap(),
                if ok { "new" } else { "old" }
            );
            assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        }
    }
}
