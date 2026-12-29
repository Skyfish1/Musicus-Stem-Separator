use super::Mode;
use musicus_stems::models;
use std::process::Command;

pub(super) struct Choice {
    pub enabled: bool,
    pub available: bool,
}

impl Choice {
    pub fn detect() -> Self {
        // Probe the same helper that runs inference, without loading the checkpoint.
        let available = models::helper().is_ok_and(|path| {
            Command::new(path)
                .arg("--metal-available")
                .output()
                .is_ok_and(|r| r.status.success() && r.stdout == b"metal\n")
        });
        Self {
            enabled: false,
            available,
        }
    }

    pub fn permits(&self, mode: Mode) -> bool {
        self.available && mode == Mode::Quality
    }

    pub fn selected(&self, mode: Mode) -> bool {
        self.enabled && self.permits(mode)
    }
}
