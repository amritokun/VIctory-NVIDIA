//! The PC, read once at the start: graphics card, its memory, RAM, Windows build. Used for the
//! "Your PC" card, the recommended profile, the setup's suggestions and the report.

use std::path::Path;
use std::process::Command;

use crate::game::Profile;
use crate::task::{no_window, output_line};

#[derive(Clone, Default, Debug)]
pub struct Pc {
    pub gpu: Option<String>,
    /// MB.
    pub vram: Option<u64>,
    /// MB.
    pub ram: u64,
    pub windows: Option<String>,
}

impl Pc {
    pub fn detect() -> Self {
        let ram = sysinfo::System::new()
            .map(|mut sys| {
                sys.refresh_memory();
                sys.total_memory() / (1024 * 1024)
            })
            .unwrap_or(0);
        let (mut gpu, mut vram) = (None, None);
        // NVIDIA's own tool, where there is one: name and memory exactly.
        if let Some(line) = output_line(
            Path::new("nvidia-smi"),
            &[
                "--query-gpu=name,memory.total",
                "--format=csv,noheader,nounits",
            ],
        ) && let Some((name, mb)) = line.split_once(',')
        {
            gpu = Some(name.trim().to_owned());
            vram = mb.trim().parse().ok();
        }
        if gpu.is_none() {
            gpu =
                powershell("(Get-CimInstance Win32_VideoController | Select-Object -First 1).Name");
        }
        let windows = sysinfo::System::long_os_version().ok();
        Pc {
            gpu,
            vram,
            ram,
            windows,
        }
    }

    pub fn nvidia_rtx(&self) -> bool {
        self.gpu.as_deref().is_some_and(|g| g.contains("RTX"))
    }

    /// RTX 40 and later have DLSS frame generation; the others use FSR 3 for it.
    pub fn dlss_framegen(&self) -> bool {
        self.gpu.as_deref().is_some_and(|g| {
            g.split_whitespace().any(|w| {
                w.len() == 4 && w.starts_with(['4', '5']) && w.chars().all(|c| c.is_ascii_digit())
            }) && g.contains("RTX")
        })
    }

    /// The profile suggested for this PC.
    pub fn recommended(&self) -> Profile {
        let vram = self.vram.unwrap_or(8 * 1024);
        if vram < 8 * 1024 || self.ram < 16 * 1024 {
            Profile::Performance
        } else if vram >= 16 * 1024 && self.ram >= 32 * 1024 - 512 {
            Profile::Quality
        } else {
            Profile::Balanced
        }
    }

    pub fn gpu_line(&self) -> String {
        match (&self.gpu, self.vram) {
            (Some(g), Some(v)) => format!("{} · {} GB", short_gpu(g), (v + 512) / 1024),
            (Some(g), None) => short_gpu(g).to_owned(),
            _ => "?".to_owned(),
        }
    }
}

fn short_gpu(name: &str) -> &str {
    name.trim_start_matches("NVIDIA ")
        .trim_start_matches("GeForce ")
}

fn powershell(script: &str) -> Option<String> {
    if !cfg!(windows) {
        return None;
    }
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", script]);
    no_window(&mut cmd);
    let out = cmd.output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (!text.is_empty()).then_some(text)
}

/// Windows' build number (19045: Windows 10 22H2; 22000 and up: Windows 11).
pub fn windows_build() -> Option<u32> {
    if !cfg!(windows) {
        return None;
    }
    sysinfo::System::kernel_version()
        .ok()?
        .split('.')
        .next_back()?
        .parse()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn framegen_cards() {
        let pc = |g: &str| Pc {
            gpu: Some(g.to_owned()),
            ..Pc::default()
        };
        assert!(pc("NVIDIA GeForce RTX 4080").dlss_framegen());
        assert!(pc("NVIDIA GeForce RTX 5070 Ti").dlss_framegen());
        assert!(!pc("NVIDIA GeForce RTX 3060").dlss_framegen());
        assert!(!pc("AMD Radeon RX 7900 XTX").dlss_framegen());
    }
}
