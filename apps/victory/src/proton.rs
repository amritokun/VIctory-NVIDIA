//! Under Wine, keep the process started by the game launcher alive through F1
//! and warm-up restarts. Its children inherit the original arguments, directory
//! and terminal. A normal exit or a crash ends the session with that exit code.

use std::process::Command;

use anyhow::{Context, Result};
use victory_hle::menu_restart::{self, NextStart};

const CHILD: &str = "VICTORY_PROTON_PLAY_CHILD";

/// Called before reserving the title's address space. Only the process that
/// runs the game needs that reservation. Returns whether this is a restart.
pub(crate) fn enter() -> Result<bool> {
    if std::env::args_os().nth(1).is_some_and(|arg| arg != "play") || !crate::on_wine() {
        return Ok(false);
    }
    // The diagnostics recorder starts this executable with no arguments too.
    #[cfg(feature = "diagnostics")]
    if std::env::var_os("VICTORY_AUDIO_CAPTURE_OF").is_some() && std::env::var_os("VICTORY_AUDIO_CAPTURE").is_some() {
        return Ok(false);
    }
    if let Some(stage) = std::env::var_os(CHILD).filter(|s| s == "first" || s == "restart") {
        // SAFETY: entry to main, before starting any threads. A launcher
        // started later by the game must establish its own parent.
        unsafe { std::env::remove_var(CHILD) };
        let restarted = stage == "restart";
        menu_restart::attach_to_launcher(restarted);
        return Ok(restarted);
    }
    let mut child = Command::new(std::env::current_exe().context("finding the play executable")?);
    child.args(std::env::args_os().skip(1));
    std::process::exit(supervise(child).context("starting the game process under Wine")?);
}

fn supervise(mut child: Command) -> std::io::Result<i32> {
    child.env(CHILD, "first");
    loop {
        let code = child.status()?.code().unwrap_or(1);
        let Some(action) = NextStart::from_exit_code(code) else {
            return Ok(code);
        };
        child.env(CHILD, "restart")
            .env_remove("VICTORY_PRELOAD")
            .env_remove("VICTORY_CLEAR_SHADERS");
        match action {
            NextStart::Play => {}
            NextStart::Preload => {
                child.env("VICTORY_PRELOAD", "1");
            }
            NextStart::ClearShaders => {
                child.env("VICTORY_CLEAR_SHADERS", "1");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_launcher_waits_for_each_game_and_preserves_its_final_status() {
        const FINAL: &str = "VICTORY_TEST_FINAL_STATUS";
        if let Ok(last) = std::env::var(FINAL) {
            // The file is relative to the original launch directory in every process.
            let step: usize = std::fs::read_to_string("step").unwrap().parse().unwrap();
            let (stage, preload, clear, code) = [
                ("first", true, true, NextStart::ClearShaders as i32),
                ("restart", false, true, NextStart::Preload as i32),
                ("restart", true, false, NextStart::Play as i32),
                ("restart", false, false, last.parse().unwrap()),
            ][step];
            assert_eq!(std::env::var(CHILD).unwrap(), stage);
            assert_eq!(std::env::var("VICTORY_PRELOAD").ok().as_deref(), preload.then_some("1"));
            assert_eq!(std::env::var("VICTORY_CLEAR_SHADERS").ok().as_deref(), clear.then_some("1"));
            std::fs::write("step", (step + 1).to_string()).unwrap();
            std::process::exit(code);
        }

        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Player’s files 雪");
        std::fs::create_dir(&dir).unwrap();
        // A success, a normal error and an NT exception passed through as an exit status.
        for last in [0, 37, 0xc000_0005_u32 as i32] {
            std::fs::write(dir.join("step"), "0").unwrap();
            let mut child = Command::new(std::env::current_exe().unwrap());
            child.args(["--exact", std::thread::current().name().unwrap()])
                .current_dir(&dir)
                .env("PATH", &dir)
                .env("VICTORY_PRELOAD", "1")
                .env("VICTORY_CLEAR_SHADERS", "1")
                .env(FINAL, last.to_string());
            assert_eq!(supervise(child).unwrap(), last);
            assert_eq!(std::fs::read_to_string(dir.join("step")).unwrap(), "4");
        }
    }
}
