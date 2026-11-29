//! A game session: `victory play`, followed from its output. The launcher shows what it is at
//! (getting the game ready, preloading shaders and how far, running) instead of a hidden
//! process that seems to do nothing.
//!
//! The preload's lines are read the way `scripts\preload-window.ps1` (`Update-PreloadWindow`)
//! reads them: three steps (translating the shaders, making the pipelines, storing the ones the
//! game loads at the start), with how far each one is and about how long is left. Skip stops
//! the preload as the window's Skip does: the `victory.exe` processes `play` started are ended,
//! what they made is kept, and `play` goes on to start the game.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;

use crate::task::no_window;

/// Lines kept for the details view and the report.
const KEEP: usize = 300;

/// The lines `play.rs` prints around a preload.
pub const PRELOAD_BEGINS: [&str; 2] = [
    "Preloading shaders:",
    "First start of this version of victory.exe",
];
pub const PRELOAD_ENDS: [&str; 3] = [
    "Shaders preloaded in",
    "The preload stopped",
    "The preload did not start",
];
/// Printed by `run.rs` once the title is loaded, just before its window opens.
pub const GAME_LOADED: [&str; 2] = ["console        ", "title dll      "];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    /// `play` checks the PC and gets the game ready (the first start of a new version
    /// translates the game's code, which takes minutes).
    Starting,
    Preloading,
    Running,
}

#[derive(Clone, Debug)]
pub struct Preload {
    /// 1: translating shaders, 2: making pipelines, 3: the pipeline library.
    pub step: u8,
    pub done: u64,
    pub total: u64,
    /// Step 1 says how far it is by bytes read, not by count.
    pub fraction: Option<f32>,
    pub failed: u32,
    pub step_began: Instant,
    pub skipped: bool,
}

impl Preload {
    fn new() -> Self {
        let now = Instant::now();
        Preload {
            step: 1,
            done: 0,
            total: 0,
            fraction: None,
            failed: 0,
            step_began: now,
            skipped: false,
        }
    }

    fn step(&mut self, n: u8, total: u64) {
        self.step = n;
        self.done = 0;
        self.total = total;
        self.fraction = None;
        self.step_began = Instant::now();
    }

    /// How far the step is, 0 to 1, where it can be told.
    pub fn progress(&self) -> Option<f32> {
        self.fraction
            .or_else(|| (self.total > 0).then(|| (self.done as f32 / self.total as f32).min(1.0)))
    }

    /// About how long the step has left, from its pace so far.
    pub fn left(&self) -> Option<Duration> {
        let p = self.progress()?;
        let spent = self.step_began.elapsed().as_secs_f32();
        (p > 0.02 && spent > 5.0).then(|| Duration::from_secs_f32(spent * (1.0 - p) / p))
    }
}

#[derive(Clone, Debug)]
pub struct Status {
    pub phase: Phase,
    pub preload: Option<Preload>,
    /// The last line worth showing.
    pub last: String,
    pub lines: Vec<String>,
}

impl Status {
    fn new() -> Self {
        Status {
            phase: Phase::Starting,
            preload: None,
            last: String::new(),
            lines: Vec::new(),
        }
    }

    /// Reads one line of `victory play`'s output.
    pub fn feed(&mut self, raw: &str) {
        let line = without_log_prefix(raw.trim());
        if line.is_empty() {
            return;
        }
        self.lines.push(line.to_owned());
        if self.lines.len() > KEEP {
            let extra = self.lines.len() - KEEP;
            self.lines.drain(..extra);
        }
        self.last = line.to_owned();

        if PRELOAD_BEGINS.iter().any(|p| line.starts_with(p)) {
            if self.preload.is_none() {
                self.preload = Some(Preload::new());
            }
            self.phase = Phase::Preloading;
            return;
        }
        if PRELOAD_ENDS.iter().any(|p| line.starts_with(p)) {
            self.phase = Phase::Starting;
            return;
        }
        if self.phase != Phase::Running && GAME_LOADED.iter().any(|p| line.starts_with(p)) {
            self.phase = Phase::Running;
            return;
        }
        let Some(p) = self
            .preload
            .as_mut()
            .filter(|_| self.phase == Phase::Preloading)
        else {
            return;
        };
        let n = numbers(line);
        if line.contains(" shaders in the cache, file ")
            && line.contains("% of bytes")
            && n.len() >= 5
        {
            // "25000 shaders in the cache, file 812 of 2410 (33 %, 41 % of bytes), 173 s"
            p.done = n[0];
            p.fraction = Some(n[4] as f32 / 100.0);
        } else if line.contains(" shaders in the cache, ")
            && line.contains(" do not translate")
            && !n.is_empty()
        {
            p.done = n[0];
            p.total = n[0];
            p.fraction = Some(1.0);
        } else if line.contains(" pipelines known, ") && line.contains(" to make") {
            // "40000 pipelines known, 39000 made before (...), 2 bad; 1000 to make, 8 processes"
            let to_make = line
                .rsplit_once("; ")
                .map(|(_, r)| numbers(r))
                .and_then(|r| r.first().copied());
            p.step(2, to_make.unwrap_or(0));
        } else if line.starts_with("into the pipeline library: ") && !n.is_empty() {
            p.step(3, n[0]);
        } else if line.contains(" in the library, ") && n.len() >= 2 {
            p.done = n[0];
            p.total = n[1];
        } else if p.step == 2 && line.contains(" of ") && line.ends_with(" s") && n.len() == 3 {
            // "1200 of 5000, 30 s"
            p.done = n[0];
            p.total = n[1];
        } else if p.step == 2 && line.contains(" made in ") {
            p.done = p.total;
        } else if line.starts_with("pipeline ") && line.contains(": ") {
            p.failed += 1;
        }
    }
}

/// A line of the layer's log keeps its time and level in front: they are left out, as the
/// window leaves them out.
fn without_log_prefix(line: &str) -> &str {
    let mut parts = line.splitn(3, char::is_whitespace);
    match (parts.next(), parts.next(), parts.next()) {
        (Some(time), Some(level), Some(rest))
            if time.ends_with('Z')
                && time.starts_with(|c: char| c.is_ascii_digit())
                && ["TRACE", "DEBUG", "INFO", "WARN", "ERROR"].contains(&level) =>
        {
            rest.trim_start()
        }
        _ => line,
    }
}

/// The whole numbers in a line, in order ("12.5" gives 12 and 5).
fn numbers(line: &str) -> Vec<u64> {
    line.split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse().ok())
        .collect()
}

/// A running `victory play`.
pub struct Session {
    pub child: Child,
    pub started: Instant,
    pub started_epoch: u64,
    pub log: PathBuf,
    pub status: Arc<Mutex<Status>>,
    stop: Arc<AtomicBool>,
}

impl Session {
    /// Follows `child`, whose output goes to `log`.
    pub fn follow(child: Child, log: PathBuf, started_epoch: u64, ctx: &egui::Context) -> Self {
        let status = Arc::new(Mutex::new(Status::new()));
        let stop = Arc::new(AtomicBool::new(false));
        {
            let (status, stop, log, ctx) = (status.clone(), stop.clone(), log.clone(), ctx.clone());
            std::thread::spawn(move || tail(&log, &status, &stop, &ctx));
        }
        {
            // A hidden window draws nothing and so checks nothing: this wakes it once a second
            // to see whether the game has ended.
            let (stop, ctx) = (stop.clone(), ctx.clone());
            std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_secs(1));
                    ctx.request_repaint();
                }
            });
        }
        Session {
            child,
            started: Instant::now(),
            started_epoch,
            log,
            status,
            stop,
        }
    }

    pub fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }

    /// Ends the preload, keeping what it made; `play` then starts the game.
    pub fn skip_preload(&self) {
        if let Some(p) = self.status.lock().unwrap().preload.as_mut() {
            p.skipped = true;
        }
        for pid in children(self.child.id(), "victory.exe") {
            kill_tree(pid);
        }
    }

    /// Ends the game and everything it started (a preload's processes too).
    pub fn stop(&mut self) {
        kill_tree(self.child.id());
        let _ = self.child.kill();
    }

    /// The session is over.
    pub fn finish(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// The log as it grows, into `status`.
fn tail(log: &Path, status: &Mutex<Status>, stop: &AtomicBool, ctx: &egui::Context) {
    let Ok(file) = std::fs::File::open(log) else {
        return;
    };
    let mut reader = BufReader::new(file);
    let mut line = String::new();
    loop {
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => {
                // Read what is left after the end, then stop.
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(200));
                continue;
            }
            // A line not yet ended stays in `line` until its end arrives.
            Ok(_) if !line.ends_with('\n') => continue,
            Ok(_) => {}
        }
        status.lock().unwrap().feed(&line);
        line.clear();
        ctx.request_repaint();
    }
}

/// The processes named `name` that `parent` started.
fn children(parent: u32, name: &str) -> Vec<u32> {
    let Ok(mut sys) = sysinfo::System::new() else {
        return Vec::new();
    };
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    let parent = sysinfo::Pid::from_u32(parent);
    sys.processes()
        .iter()
        .filter(|(_, p)| p.parent() == Some(parent) && p.name().eq_ignore_ascii_case(name))
        .map(|(pid, _)| pid.as_u32())
        .collect()
}

/// Ends `pid` and every process under it (a preload starts pipeline processes of its own).
fn kill_tree(pid: u32) {
    if cfg!(windows) {
        let mut cmd = Command::new("taskkill");
        cmd.args(["/T", "/F", "/PID", &pid.to_string()]);
        no_window(&mut cmd);
        let _ = cmd.output();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fed(lines: &[&str]) -> Status {
        let mut s = Status::new();
        for l in lines {
            s.feed(l);
        }
        s
    }

    #[test]
    fn a_preload_goes_through_its_three_steps() {
        let s = fed(&[
            "Preloading shaders: every shader of the title is translated, then",
            "25000 shaders in the cache, file 812 of 2410 (33 %, 41 % of bytes), 173 s",
        ]);
        assert_eq!(s.phase, Phase::Preloading);
        let p = s.preload.clone().unwrap();
        assert_eq!((p.step, p.done), (1, 25000));
        assert_eq!(p.progress(), Some(0.41));

        let s = fed(&[
            "Preloading shaders: x",
            "61000 shaders in the cache, 12 do not translate, 600 s",
            "40000 pipelines known, 39000 made before (abc, on RTX 3060), 2 bad; 1000 to make, 8 processes",
            "250 of 1000, 30 s",
        ]);
        let p = s.preload.clone().unwrap();
        assert_eq!((p.step, p.done, p.total), (2, 250, 1000));

        let s = fed(&[
            "Preloading shaders: x",
            "into the pipeline library: 900 pipelines (loading and slow ones), 8 threads",
            "300 of 900 in the library, 12 s",
        ]);
        let p = s.preload.clone().unwrap();
        assert_eq!((p.step, p.done, p.total), (3, 300, 900));
    }

    #[test]
    fn the_game_follows_the_preload() {
        let s = fed(&[
            "Preloading shaders: x",
            "Shaders preloaded in 4.2 min. Starting the game.",
            "2026-11-29T18:00:00.123Z INFO console        Xbox Series X",
        ]);
        assert_eq!(s.phase, Phase::Running);
        assert_eq!(s.last, "console        Xbox Series X");
    }

    #[test]
    fn the_lines_are_play_rs_and_run_rs() {
        let src = [
            include_str!("../../apps/victory/src/play.rs"),
            include_str!("../../apps/victory/src/run.rs"),
            include_str!("../../apps/victory/src/main.rs"),
        ]
        .concat();
        for l in PRELOAD_BEGINS.iter().chain(&PRELOAD_ENDS) {
            assert!(src.contains(l), "{l}");
        }
        for l in GAME_LOADED {
            assert!(src.contains(&format!("\"{l}")), "{l}");
        }
        let warm = [
            include_str!("../../apps/victory/src/warm.rs"),
            include_str!("../../apps/victory/src/translate.rs"),
        ]
        .concat();
        for l in [
            "shaders in the cache, file ",
            "do not translate",
            "pipelines known, ",
            "into the pipeline library: ",
            " in the library, ",
            "made in ",
        ] {
            assert!(warm.contains(l), "{l}");
        }
    }
}
