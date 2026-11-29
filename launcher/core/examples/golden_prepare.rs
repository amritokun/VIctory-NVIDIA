//! Prepares the golden run's folder without starting anything:
//! `run_manifest.json`, `command_preview.txt`, `environment_final.json`, `cache_snapshot.json`.
//! Usage: golden_prepare <profile.json> <play-foxhound.ps1> <runs_root> <timestamp> <pid> <n>

use std::path::Path;
use victory_launcher_core::prepare::{PrepareRequest, prepare_run};

/// The launcher's literal `VICTORY_*` defaults (the same lines the launcher sets),
/// with dynamic `$settings.` assignments left out.
fn launcher_defaults(script: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in script.lines() {
        let t = line.trim_start();
        if t.starts_with('#') || t.starts_with("$settings.") {
            continue;
        }
        let mut rest = line;
        while let Some(at) = rest.find("VICTORY_") {
            let tail = &rest[at..];
            let name_end = tail
                .find(|c: char| !(c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_'))
                .unwrap_or(tail.len());
            let name = &tail[..name_end];
            let after = tail[name_end..].trim_start();
            if let Some(v) = after.strip_prefix('=') {
                let v = v.trim_start();
                if let Some(q) = v.strip_prefix('\'') {
                    if let Some(end) = q.find('\'') {
                        let value = &q[..end];
                        out.retain(|(k, _)| k != name);
                        out.push((name.to_string(), value.to_string()));
                    }
                }
            }
            rest = &tail[name_end.max(1)..];
        }
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 7 {
        eprintln!(
            "usage: golden_prepare <profile.json> <play-foxhound.ps1> <runs_root> <timestamp> <pid> <n>"
        );
        std::process::exit(2);
    }
    let profile = std::fs::read_to_string(&args[1]).expect("profile");
    let script = std::fs::read_to_string(&args[2]).expect("launcher script");
    let defaults = launcher_defaults(&script);
    let runs = Path::new(&args[3]);
    let req = PrepareRequest {
        profile_text: &profile,
        launcher_defaults: &defaults,
        runs_root: runs,
        timestamp_compact: &args[4],
        started_utc: "2026-11-28T20:00:00Z",
        pid: args[5].parse().expect("pid"),
        n: args[6].parse().expect("n"),
        environment: "golden: BASIC diagnostics release, cache WARM existing, scene prison, LEAVE_OUT empty",
        source_ref_kind: "UNKNOWN",
        source_ref_value: "",
        frame_target_ms: 33.3,
        telemetry_max_mb: None,
    };
    let p = match prepare_run(&req) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("refused: {e}");
            std::process::exit(1);
        }
    };
    let dir = &p.run_dir;
    let area = victory_launcher_core::manifest::RunArea::new(runs);
    std::fs::write(dir.join("command_preview.txt"), &p.preview).expect("preview");
    let env_final = serde_json::json!({
        "schema": "victory.launcher.environment_final.v1",
        "run_id": p.run_id,
        "count": p.manifest.env.len(),
        "env": p.manifest.env,
        "victory_sha256": p.manifest.build.victory_sha256,
        "game_exe_sha256": p.manifest.game.exe_sha256,
        "config_hash": p.manifest.config_hash,
        "visual_config_hash": p.manifest.visual_config_hash,
    });
    area.write_new(
        dir,
        "environment_final.json",
        &serde_json::to_string_pretty(&env_final).unwrap(),
    )
    .expect("env");
    area.write_new(
        dir,
        "cache_snapshot.json",
        &serde_json::to_string_pretty(&p.manifest.cache).unwrap(),
    )
    .expect("cache");
    println!("run_id={}", p.run_id);
    println!("run_dir={}", dir.display());
    println!("cache_action={}", p.cache_action);
    println!("cache_state={}", p.manifest.cache.state);
    println!("env_count={}", p.manifest.env.len());
}
