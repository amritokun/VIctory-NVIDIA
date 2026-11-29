//! What the launcher remembers (`%LOCALAPPDATA%\victory\launcher\launcher.json`) and where
//! things go. The game's own settings are not here: they live in `victory-settings.txt`, the file
//! the in-game F1 menu saves (see `game.rs`).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::game::{Game, Profile};
use crate::i18n::Lang;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, Debug)]
pub enum Channel {
    /// The newest GitHub release's `victory.exe`.
    #[default]
    Stable,
    /// Built on this PC from the newest `main`.
    Main,
}

impl Channel {
    pub fn dir_name(self) -> &'static str {
        match self {
            Channel::Stable => "stable",
            Channel::Main => "main",
        }
    }
}

/// What the launcher does once the game's window is up.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, Debug)]
pub enum WhenPlaying {
    /// Stays as it is.
    #[default]
    Keep,
    /// Goes out of sight (and off the taskbar), and comes back when the game closes.
    Hide,
    /// Closes; the game goes on by itself.
    Close,
}

#[derive(Clone, Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct LastRun {
    /// Seconds since the epoch at the start.
    pub started: u64,
    pub seconds: u64,
    pub code: Option<i32>,
    pub log: PathBuf,
    /// The game came up (its window opened), not only `victory play`.
    pub reached: bool,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Config {
    pub lang: Lang,
    pub game_exe: Option<PathBuf>,
    pub channel: Channel,
    pub profile: Profile,
    /// The expert mode's choices (also what `Profile::Custom` plays with).
    pub custom: Game,
    pub expert: bool,
    pub preload_always: bool,
    pub extra_switches: String,
    pub last_run: Option<LastRun>,
    /// The first start's three steps were done.
    pub set_up: bool,
    pub when_playing: WhenPlaying,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            lang: Lang::En,
            game_exe: None,
            channel: Channel::Stable,
            profile: Profile::Balanced,
            custom: Profile::Balanced.game(),
            expert: false,
            preload_always: false,
            extra_switches: String::new(),
            last_run: None,
            set_up: false,
            when_playing: WhenPlaying::Keep,
        }
    }
}

impl Config {
    pub fn load() -> Self {
        std::fs::read_to_string(file())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let _ = std::fs::create_dir_all(launcher_dir());
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(file(), text);
        }
    }

    /// What a start plays with: the profile's settings, or the expert mode's.
    pub fn game(&self) -> Game {
        match self.profile {
            Profile::Custom => self.custom.clone(),
            p => p.game(),
        }
    }
}

fn file() -> PathBuf {
    launcher_dir().join("launcher.json")
}

/// `%LOCALAPPDATA%\victory` (or `VICTORY_HOME`), where victory.exe keeps its settings, logs,
/// caches and NVIDIA's and AMD's files.
pub fn victory_home() -> PathBuf {
    if let Some(home) = std::env::var_os("VICTORY_HOME").filter(|h| !h.is_empty()) {
        return PathBuf::from(home);
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("victory")
}

/// The launcher's own folder: its settings, the installed `victory.exe` of each channel, and
/// main's source and build.
pub fn launcher_dir() -> PathBuf {
    victory_home().join("launcher")
}

pub fn logs_dir() -> PathBuf {
    victory_home().join("logs")
}

/// `launcher\<channel>`: `victory.exe` and `version.txt`, and the previous ones
/// (`victory.prev.exe`, `version.prev.txt`).
pub fn channel_dir(channel: Channel) -> PathBuf {
    launcher_dir().join(channel.dir_name())
}

pub fn victory_exe(channel: Channel) -> PathBuf {
    channel_dir(channel).join("victory.exe")
}

pub fn installed_version(channel: Channel) -> Option<String> {
    read_trimmed(&channel_dir(channel).join("version.txt"))
}

pub fn previous_version(channel: Channel) -> Option<String> {
    let dir = channel_dir(channel);
    dir.join("victory.prev.exe")
        .is_file()
        .then(|| read_trimmed(&dir.join("version.prev.txt")))
        .flatten()
}

fn read_trimmed(path: &Path) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}
