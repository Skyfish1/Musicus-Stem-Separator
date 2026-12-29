use super::Mode;
use std::{os::windows::process::CommandExt, process::Command};

pub(super) struct Choice {
    pub enabled: bool,
    pub available: bool,
    allowed: Option<String>,
}

// All three profiles cleared 1x and the quality thresholds on this adapter.
// Reserve headroom above the 3.27 GiB observed in the DeFormer trial.
fn tested_adapter(info: &str) -> bool {
    let mut rows = info.lines();
    let Some((name, free)) = rows.next().and_then(|s| s.split_once(',')) else {
        return false;
    };
    rows.next().is_none()
        && name.trim() == "NVIDIA GeForce RTX 5070 Ti"
        && free.trim().parse::<u32>().is_ok_and(|mib| mib >= 5120)
}

fn automatic() -> bool {
    let Some(system) = std::env::var_os("SystemRoot") else {
        return false;
    };
    Command::new(std::path::PathBuf::from(system).join("System32/nvidia-smi.exe"))
        .args([
            "--query-gpu=name,memory.free",
            "--format=csv,noheader,nounits",
        ])
        .creation_flags(0x08000000)
        .output()
        .is_ok_and(|r| r.status.success() && tested_adapter(&String::from_utf8_lossy(&r.stdout)))
}

impl Choice {
    pub fn detect() -> Self {
        let available = std::env::current_exe().ok().is_some_and(|exe| {
            [
                "DirectML/onnxruntime.dll",
                "DirectML/DirectML.dll",
                "DirectML/onnxruntime_providers_shared.dll",
                "fast-bothin.onnx",
                "fast-bothout.onnx",
                "fast-post.onnx",
                "six-freqin.onnx",
                "six-freqout.onnx",
                "six-post.onnx",
            ]
            .iter()
            .all(|name| exe.with_file_name(name).is_file())
        });
        let allowed = std::env::var("MUSICUS_DML_MODES").ok();
        let enabled = available
            && allowed
                .as_ref()
                .map_or_else(automatic, |s| !s.trim().is_empty());
        Self {
            enabled,
            available,
            allowed,
        }
    }

    pub fn permits(&self, mode: Mode) -> bool {
        self.available
            && self
                .allowed
                .as_ref()
                .is_none_or(|s| s.split_whitespace().any(|k| k == mode.key()))
    }

    pub fn selected(&self, mode: Mode) -> bool {
        self.enabled && self.permits(mode)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn device_profile_and_mode_gates() {
        assert!(tested_adapter("NVIDIA GeForce RTX 5070 Ti, 5120\r\n"));
        for row in [
            "",
            "NVIDIA GeForce RTX 5070 Ti, 5119",
            "Other, 16000",
            "NVIDIA GeForce RTX 5070 Ti, N/A",
            "NVIDIA GeForce RTX 5070 Ti, 12000\nOther, 6000",
        ] {
            assert!(!tested_adapter(row));
        }
        let mut choice = Choice {
            enabled: true,
            available: true,
            allowed: Some(" fast six".into()),
        };
        assert!(choice.selected(Mode::Six));
        assert!(!choice.selected(Mode::Quality));
        choice.enabled = false;
        assert!(!choice.selected(Mode::Fast));
    }
}
