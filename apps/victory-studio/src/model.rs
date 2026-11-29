//! What Studio keeps on disk: the games, their profiles, and where a run's files go.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// A way to start a game: a launcher's arguments and the layer's variables.
#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Profile {
    pub name: String,
    pub note: String,
    /// Passed to the launcher script, if the game has one.
    pub args: String,
    /// `VICTORY_...` variables set for the run.
    pub env: BTreeMap<String, String>,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Game {
    pub name: String,
    /// The title's executable.
    pub exe: String,
    /// `series-x` or `series-s`.
    pub console: String,
    /// A script that starts it (it gets the profile's arguments); empty: `victory run`.
    pub launcher: String,
    /// The layer's own executable, for games without a launcher script.
    pub runner: String,
    pub profiles: Vec<Profile>,
    pub selected: usize,
    /// What the shaders were last preloaded for: the layer's build and the graphics driver
    /// ([`prepared_for`]). Another build or driver needs a new preload.
    #[serde(default)]
    pub prepared: String,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Config {
    pub games: Vec<Game>,
    pub game: usize,
}

/// `%LOCALAPPDATA%\VIctory\studio`.
pub fn dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("VIctory").join("studio");
    let _ = std::fs::create_dir_all(dir.join("sessions"));
    dir
}

pub fn live_file() -> PathBuf {
    dir().join("live.txt")
}
pub fn trace_file() -> PathBuf {
    dir().join("trace.csv")
}
pub fn log_file() -> PathBuf {
    dir().join("layer.log")
}

fn profile(name: &str, note: &str, args: &str, env: &[(&str, &str)]) -> Profile {
    Profile {
        name: name.into(),
        note: note.into(),
        args: args.into(),
        env: env.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect(),
    }
}

impl Config {
    pub fn load() -> Config {
        let path = dir().join("studio.json");
        std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| {
            let mut config = Config::default();
            // A title beside the program (where `victory play` looks for one) is the first game.
            let beside = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|d| d.join("game_scarlett_master.exe"))).filter(|exe| exe.is_file());
            if let Some(exe) = beside {
                let exe = exe.display().to_string();
                let name = package(&exe).name;
                config.games.push(Game {
                    name: if name.is_empty() { "Game".into() } else { name },
                    exe,
                    console: "series-x".into(),
                    launcher: String::new(),
                    runner: String::new(),
                    profiles: vec![
                        profile("Default", "The layer's own settings.", "", &[]),
                        profile("DLSS Quality", "The scene at two thirds of the output's size, upscaled by DLSS.", "", &[("VICTORY_DLSS", "1"), ("VICTORY_DLSS_MODE", "quality")]),
                    ],
                    selected: 0,
                    prepared: String::new(),
                });
            }
            config
        })
    }

    pub fn save(&self) {
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(dir().join("studio.json"), text);
        }
    }
}

/// How a live switch is shown and written.
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// On unless set to 0 (`default`), or off unless set to 1.
    Toggle { default: bool },
    /// One of these values; the first is the default.
    Choice(&'static [(&'static str, &'static str)]),
    /// A number with its default, lowest, highest and step.
    Number { default: i64, min: i64, max: i64, step: i64, unit: &'static str },
}

pub struct Switch {
    pub group: &'static str,
    pub var: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub kind: Kind,
}

const fn on(group: &'static str, var: &'static str, label: &'static str, help: &'static str) -> Switch {
    Switch { group, var, label, help, kind: Kind::Toggle { default: true } }
}
const fn off(group: &'static str, var: &'static str, label: &'static str, help: &'static str) -> Switch {
    Switch { group, var, label, help, kind: Kind::Toggle { default: false } }
}

/// The switches the layer follows while a game runs (its `VICTORY_HOT_AB` file).
pub const SWITCHES: &[Switch] = &[
    Switch {
        group: "Frame pacing",
        var: "VICTORY_PACE",
        label: "Pace",
        help: "Shows every frame for the same number of display refreshes (with VICTORY_PRESENT_QUEUE=1). Off: each frame as soon as it is ready. Auto: the fastest even rate the frames keep up with.",
        kind: Kind::Choice(&[("0", "Off"), ("auto", "Auto"), ("4", "4 refreshes"), ("5", "5 refreshes"), ("6", "6 refreshes"), ("7", "7 refreshes"), ("8", "8 refreshes")]),
    },
    Switch {
        group: "Shader pipelines",
        var: "VICTORY_PIPELINE_WAIT_MS",
        label: "Wait for a pipeline",
        help: "How long a frame may wait for a shader pipeline that is still being made. Long: a whole picture, and freezes. Short: no freeze, and draws missing for a few frames.",
        kind: Kind::Number { default: 500, min: 0, max: 2000, step: 10, unit: "ms" },
    },
    on("Shader pipelines", "VICTORY_READY_ONCE", "Pipeline readiness asked once", ""),
    on("Memory tracking", "VICTORY_FAULT_UNLOCKED", "Write faults without the guards' lock", "A write fault opens its block without the lock the refreshes use."),
    off("Memory tracking", "VICTORY_FAULT_ASK", "Write faults ask Windows", "A fault that waits for another's opening asks Windows whether the memory is writable, as before the bit that says so."),
    off("Memory tracking", "VICTORY_KEEP_GUARD_LOCK", "Refresh keeps the guards' lock", "A refresh keeps the lock from its first look through its runs."),
    on("Memory tracking", "VICTORY_GUARD_REST", "Refreshed blocks rest", "A block just refreshed is not protected again for a few milliseconds."),
    on("Memory tracking", "VICTORY_OPEN_ONE_VIEW", "A fault opens one view", "Only the view written through is opened; the page's other views are told as written."),
    off("Memory tracking", "VICTORY_COPY_BESIDE", "Copies beside the guards", ""),
    off("Memory tracking", "VICTORY_STORE_BESIDE", "Stores beside the guards", ""),
    off("Submitting", "VICTORY_SUBMIT_SPLIT", "The next submission prepared while the last is sent", ""),
    off("Submitting", "VICTORY_OFF_LINE", "Sending off the submitting thread's line", ""),
    on("Submitting", "VICTORY_UNDER_WIDE", "Work under flights on several threads", ""),
    on("Submitting", "VICTORY_TAKE_PARTS", "Card copies taken in parts", ""),
    on("Submitting", "VICTORY_QUICK_FIND", "Quick lookup of host copies", ""),
    on("Submitting", "VICTORY_LAND_ECHO", "Landing skips its own writes", ""),
    on("Submitting", "VICTORY_SCRATCH_SHARED", "Scratch buffers shared between lists", ""),
    on("Submitting", "VICTORY_HELPER_PRIORITY", "Helper threads below the title's", ""),
    on("Descriptors and lists", "VICTORY_SAME_RECORDS", "Unchanged descriptor records skipped", ""),
    on("Descriptors and lists", "VICTORY_LIST_VIEWS", "Views kept per list", ""),
    on("Descriptors and lists", "VICTORY_ROOT_CACHE", "Root bindings cached per list", ""),
    off("The card", "VICTORY_CARD_AWAKE", "Card's clocks kept up between submissions", "A light pass keeps the card busy while it waits for the next submission."),
    Switch {
        group: "The card",
        var: "VICTORY_CARD_WINDOWS_MB",
        label: "Windows of title memory in the card's memory",
        help: "Read at each placement; windows already placed stay where they are.",
        kind: Kind::Number { default: 0, min: 0, max: 4096, step: 64, unit: "MB" },
    },
    on("The card", "VICTORY_ROOM_REAL", "Room counted against the card's real margin", ""),
    off("The card", "VICTORY_LARGE_TEXTURE_FIRST", "The largest texture refresh first", ""),
];

/// The live file's text for what differs from the defaults in `set`.
pub fn live_text(set: &BTreeMap<String, String>) -> String {
    let mut text = String::from("# written by VIctory Studio\r\n");
    for (name, value) in set {
        text.push_str(&format!("{name}={value}\r\n"));
    }
    text
}

/// What a recorded run came to.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Summary {
    pub game: String,
    pub profile: String,
    pub when: String,
    pub minutes: f64,
    pub frames: u64,
    pub fps: f64,
    pub low1: f64,
    pub median_ms: f64,
    pub p95_ms: f64,
    pub over_50: u64,
    pub over_100: u64,
    pub over_300: u64,
}

/// Frame intervals in milliseconds from a present trace (`VICTORY_PRESENT_TRACE`): the time
/// each present returned, the frames of menus and loading (under 8 ms) left out.
pub fn intervals(path: &std::path::Path) -> Vec<f32> {
    let Ok(text) = std::fs::read_to_string(path) else { return Vec::new() };
    let mut last: Option<u64> = None;
    let mut out = Vec::new();
    for line in text.lines() {
        let Some(returned) = line.split(',').nth(5).and_then(|v| v.parse::<u64>().ok()) else { continue };
        if let Some(before) = last {
            let ms = returned.saturating_sub(before) as f32 / 1000.0;
            if (8.0..5000.0).contains(&ms) {
                out.push(ms);
            }
        }
        last = Some(returned);
    }
    out
}

pub fn summarise(intervals: &[f32]) -> Summary {
    let mut s = Summary::default();
    if intervals.is_empty() {
        return s;
    }
    let mut sorted = intervals.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let total: f64 = intervals.iter().map(|v| f64::from(*v)).sum();
    let at = |p: f64| f64::from(sorted[((sorted.len() - 1) as f64 * p) as usize]);
    s.frames = intervals.len() as u64;
    s.minutes = total / 60_000.0;
    s.fps = 1000.0 * intervals.len() as f64 / total;
    s.low1 = 1000.0 / at(0.99);
    s.median_ms = at(0.5);
    s.p95_ms = at(0.95);
    s.over_50 = intervals.iter().filter(|v| **v > 50.0).count() as u64;
    s.over_100 = intervals.iter().filter(|v| **v > 100.0).count() as u64;
    s.over_300 = intervals.iter().filter(|v| **v > 300.0).count() as u64;
    s
}

/// What a game's package says of itself (`MicrosoftGame.Config` beside its executable): its
/// name, its publisher, and the pictures it ships (the square logo and the splash screen).
#[derive(Clone, Default, PartialEq)]
pub struct Package {
    pub name: String,
    pub publisher: String,
    pub logo: Option<PathBuf>,
    pub splash: Option<PathBuf>,
}

pub fn package(exe: &str) -> Package {
    let mut found = Package::default();
    let Some(folder) = std::path::Path::new(exe.trim()).parent() else { return found };
    let Ok(text) = std::fs::read_to_string(folder.join("MicrosoftGame.Config")) else { return found };
    let value = |name: &str| {
        let at = text.find(&format!("{name}=\""))? + name.len() + 2;
        let end = text[at..].find('"')?;
        Some(text[at..at + end].to_owned())
    };
    let picture = |name: &str| value(name).map(|file| folder.join(file)).filter(|path| path.is_file());
    found.name = value("DefaultDisplayName").unwrap_or_default();
    found.publisher = value("PublisherDisplayName").unwrap_or_default();
    found.logo = picture("Square480x480Logo").or_else(|| picture("Square150x150Logo")).or_else(|| picture("StoreLogo"));
    found.splash = picture("SplashScreenImage");
    found
}

/// What a preload is good for: the layer's executable as it is now (its size and time) and the
/// graphics driver's version. Either changes, and the shaders are made again.
pub fn prepared_for(runner: &str) -> String {
    let file = std::fs::metadata(runner.trim()).ok().map(|m| {
        let time = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        format!("{}-{time}", m.len())
    });
    let mut command = std::process::Command::new("nvidia-smi");
    command.args(["--query-gpu=driver_version", "--format=csv,noheader"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let driver = command.output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned()).unwrap_or_default();
    format!("{}|{driver}", file.unwrap_or_default())
}
