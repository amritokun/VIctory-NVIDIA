//! The game's settings: the profiles, the expert mode's options, and how they reach the game.
//!
//! They are written to `victory-settings.txt`, the file the in-game F1 menu saves and
//! `victory play` reads (`apps\victory\src\play.rs`, `settings`): the same `VICTORY_MENU_*`
//! names and values, so the launcher and F1 always agree. Lines the launcher does not own are
//! kept as they are.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::victory_home;
use crate::i18n::T;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum Profile {
    Performance,
    Balanced,
    Quality,
    Custom,
}

impl Profile {
    pub const PRESETS: [Profile; 3] = [Profile::Performance, Profile::Balanced, Profile::Quality];

    pub fn name(self, t: &T) -> &'static str {
        match self {
            Profile::Performance => t.performance,
            Profile::Balanced => t.balanced,
            Profile::Quality => t.quality,
            Profile::Custom => t.custom,
        }
    }

    /// What each preset plays with. Frame generation stays off in all three: it needs files
    /// the card may not have, and the expert mode turns it on.
    pub fn game(self) -> Game {
        let (series_s, res, dlss) = match self {
            Profile::Performance => (true, "1440", "performance"),
            Profile::Balanced | Profile::Custom => (false, "1080to1440", "performance"),
            Profile::Quality => (false, "1440", "quality"),
        };
        Game {
            series_s,
            res: res.to_owned(),
            dlss: dlss.to_owned(),
            framegen: 0,
            fg_type: "auto".to_owned(),
            fps: 1000,
        }
    }
}

/// The values `victory play` takes (`play.rs`: `RESOLUTIONS`, `DLSS_MODES`, `FG_TYPES`).
pub const RESOLUTIONS: [&str; 3] = ["1440", "1080to1440", "4k"];
pub const DLSS_MODES: [&str; 6] = [
    "off",
    "dlaa",
    "quality",
    "balanced",
    "performance",
    "ultraperformance",
];
pub const FG_TYPES: [&str; 4] = ["auto", "dlss", "fsr", "fsr4"];
pub const FPS_CAPS: [u32; 5] = [30, 60, 120, 144, 1000];

pub fn res_label(res: &str) -> &str {
    match res {
        "1440" => "1440p",
        "1080to1440" => "1080p → 1440p",
        "4k" => "4K",
        r => r,
    }
}

pub fn dlss_label<'a>(mode: &'a str, t: &T) -> &'a str {
    match mode {
        "off" => t.off,
        "dlaa" => "DLAA",
        "quality" => "Quality",
        "balanced" => "Balanced",
        "performance" => "Performance",
        "ultraperformance" => "Ultra Performance",
        m => m,
    }
}

pub fn fg_label(kind: &str) -> &str {
    match kind {
        "auto" => "Auto",
        "dlss" => "DLSS FG",
        "fsr" => "FSR 3",
        "fsr4" => "FSR 4 (exp.)",
        k => k,
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub struct Game {
    pub series_s: bool,
    pub res: String,
    pub dlss: String,
    /// 0: off; 2 to 6: frames shown for each one rendered.
    pub framegen: u32,
    pub fg_type: String,
    pub fps: u32,
}

impl Game {
    /// The `VICTORY_MENU_*` lines this writes (`play.rs`, `settings`).
    fn menu_lines(&self) -> Vec<(&'static str, String)> {
        vec![
            (
                "VICTORY_MENU_CONSOLE",
                if self.series_s {
                    "series-s"
                } else {
                    "series-x"
                }
                .to_owned(),
            ),
            ("VICTORY_MENU_RES", self.res.clone()),
            ("VICTORY_MENU_DLSS", self.dlss.clone()),
            ("VICTORY_MENU_FRAMEGEN", self.framegen.to_string()),
            ("VICTORY_MENU_FG_TYPE", self.fg_type.clone()),
            ("VICTORY_MENU_FPS", self.fps.to_string()),
        ]
    }

    /// One line for the home screen: "Series X · DLSS Performance · 1080p → 1440p".
    pub fn summary(&self, t: &T) -> String {
        let console = if self.series_s {
            "Series S"
        } else {
            "Series X"
        };
        let mut s = format!(
            "{console} · DLSS {} · {}",
            dlss_label(&self.dlss, t),
            res_label(&self.res)
        );
        if self.framegen >= 2 {
            s += &format!(" · FG {}x", self.framegen);
        }
        s
    }
}

pub fn settings_file() -> PathBuf {
    victory_home().join("victory-settings.txt")
}

/// Writes `game` into `victory-settings.txt`, keeping every other line (the pads, mouse and
/// keyboard, MFG Unlocker, …) as F1 left it.
pub fn write_settings(game: &Game) -> std::io::Result<()> {
    let file = settings_file();
    let old = std::fs::read_to_string(&file).unwrap_or_default();
    let ours = game.menu_lines();
    let mut out: Vec<String> = old
        .lines()
        .filter(|l| {
            let key = l.split_once('=').map(|(k, _)| k.trim()).unwrap_or("");
            !ours.iter().any(|(k, _)| *k == key)
        })
        .map(str::to_owned)
        .collect();
    out.extend(ours.iter().map(|(k, v)| format!("{k}={v}")));
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&file, out.join("\r\n") + "\r\n")
}

/// The game settings F1 saved last, if any: shown as the Custom profile when they differ
/// from the launcher's.
pub fn read_settings() -> Option<Game> {
    let text = std::fs::read_to_string(settings_file()).ok()?;
    let get = |k: &str| {
        text.lines()
            .rev()
            .filter_map(|l| l.split_once('='))
            .find(|(n, _)| n.trim() == k)
            .map(|(_, v)| v.trim().to_owned())
    };
    let base = Profile::Balanced.game();
    Some(Game {
        series_s: get("VICTORY_MENU_CONSOLE")? == "series-s",
        res: get("VICTORY_MENU_RES")
            .filter(|r| RESOLUTIONS.contains(&r.as_str()))
            .unwrap_or(base.res),
        dlss: get("VICTORY_MENU_DLSS")
            .filter(|d| DLSS_MODES.contains(&d.as_str()))
            .unwrap_or(base.dlss),
        framegen: get("VICTORY_MENU_FRAMEGEN")
            .and_then(|f| f.parse().ok())
            .filter(|f| *f <= 6)
            .unwrap_or(0),
        fg_type: get("VICTORY_MENU_FG_TYPE")
            .filter(|f| FG_TYPES.contains(&f.as_str()))
            .unwrap_or(base.fg_type),
        fps: get("VICTORY_MENU_FPS")
            .and_then(|f| f.parse().ok())
            .filter(|f| (1..=1000).contains(f))
            .unwrap_or(1000),
    })
}

/// The extra switches box, `VICTORY_X=1 VICTORY_Y=2`, as `--set` arguments. Anything that is
/// not `VICTORY_NAME=value` is left out.
pub fn extra_sets(text: &str) -> Vec<String> {
    text.split_whitespace()
        .filter(|s| {
            s.split_once('=').is_some_and(|(k, _)| {
                k.starts_with("VICTORY_")
                    && k.bytes()
                        .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
            })
        })
        .map(str::to_owned)
        .collect()
}

/// `victory.exe play <game> [--preload] [--set …]`: the arguments of a start.
pub fn play_args(game_exe: &Path, preload: bool, extra: &str) -> Vec<String> {
    let mut args = vec!["play".to_owned(), game_exe.to_string_lossy().into_owned()];
    if preload {
        args.push("--preload".to_owned());
    }
    for s in extra_sets(extra) {
        args.push("--set".to_owned());
        args.push(s);
    }
    args
}

/// The command line a start runs, to show and copy.
pub fn command_line(exe: &Path, args: &[String]) -> String {
    let quote = |s: &str| {
        if s.contains(' ') {
            format!("\"{s}\"")
        } else {
            s.to_owned()
        }
    };
    std::iter::once(quote(&exe.to_string_lossy()))
        .chain(args.iter().map(|a| quote(a)))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extra_sets_keeps_only_switches() {
        assert_eq!(
            extra_sets("VICTORY_A=1  junk VICTORY_b=2 VICTORY_C_2=x=y"),
            ["VICTORY_A=1", "VICTORY_C_2=x=y"]
        );
    }

    #[test]
    fn menu_lines_match_play_rs() {
        let g = Profile::Performance.game();
        let lines = g.menu_lines();
        assert!(lines.contains(&("VICTORY_MENU_CONSOLE", "series-s".to_owned())));
        assert!(lines.contains(&("VICTORY_MENU_FRAMEGEN", "0".to_owned())));
    }
}
