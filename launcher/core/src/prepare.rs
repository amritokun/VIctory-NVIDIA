//! The workflow, without starting anything:
//! profile → effective environment → executable hashes → cache identity → RUN_ID
//! → immutable manifest → command preview.
//! `finalize_run` reads the telemetry the run produced and writes its results.

use crate::cache::{self, CacheIdentity};
use crate::hash;
use crate::manifest::{
    self, BuildIdentity, GameIdentity, Limits, MANIFEST_SCHEMA, RunArea, RunManifest,
};
use crate::profile::{self, Profile};
use crate::report;
use crate::telemetry::{self, Event, Expected, Tail};
use std::path::{Path, PathBuf};

/// Default LONG_FRAME threshold: `max(2 × frame target, 100 ms)`. Overridable; the manifest records it.
pub fn long_frame_ms(frame_target_ms: f64) -> f64 {
    (2.0 * frame_target_ms).max(100.0)
}

pub const DEFAULT_TELEMETRY_MAX_MB: u64 = 256;

/// Everything the caller decides. Nothing here starts a process.
pub struct PrepareRequest<'a> {
    pub profile_text: &'a str,
    pub launcher_defaults: &'a [(String, String)],
    pub runs_root: &'a Path,
    pub timestamp_compact: &'a str,
    pub started_utc: &'a str,
    pub pid: u32,
    pub n: u32,
    pub environment: &'a str,
    /// `COMMIT`, `ARCHIVE_HASH` or `UNKNOWN`, and its value.
    pub source_ref_kind: &'a str,
    pub source_ref_value: &'a str,
    pub frame_target_ms: f64,
    pub telemetry_max_mb: Option<u64>,
}

#[derive(Debug)]
pub struct PreparedRun {
    pub run_id: String,
    pub run_dir: PathBuf,
    pub manifest: RunManifest,
    pub preview: String,
    /// What the cache action was: `USE_EXISTING`, `NEW_CLEAN_CACHE`, or `WARM_PLANNED` (not executed).
    pub cache_action: String,
}

pub fn prepare_run(req: &PrepareRequest) -> Result<PreparedRun, String> {
    let profile = Profile::parse(req.profile_text).map_err(|e| e.to_string())?;

    let area = RunArea::new(req.runs_root);
    let run_id = manifest::run_id(req.timestamp_compact, req.pid, req.n);
    // The folder is created only after the identities check out (below), so a
    // refused preparation leaves nothing behind.
    let run_dir = req.runs_root.join(&run_id);

    // The run's own telemetry folder: the launcher points the renderer at it,
    // so the telemetry lands where this run reads it.
    let mut env = profile::effective_env(req.launcher_defaults, &profile);
    env.retain(|v| v.name != "VICTORY_DIAG_DIR");
    env.push(profile::EffectiveVar {
        name: "VICTORY_DIAG_DIR".into(),
        value: run_dir.join("diag").display().to_string(),
        origin: profile::Origin::Launcher,
    });
    env.sort_by(|a, b| a.name.cmp(&b.name));
    let pairs: Vec<(String, String)> = env
        .iter()
        .map(|v| (v.name.clone(), v.value.clone()))
        .collect();

    let victory_sha = hash::sha256_file(Path::new(&profile.victory_exe))
        .map_err(|e| format!("victory_exe {}: {e}", profile.victory_exe))?;
    let game_sha = hash::sha256_file(Path::new(&profile.game_exe))
        .map_err(|e| format!("game_exe {}: {e}", profile.game_exe))?;
    let run_dir = area.create_run(&run_id).map_err(|e| e.to_string())?;

    let (cache_identity, cache_action) = match profile.cache.mode.as_str() {
        "NEW_CLEAN_CACHE" => {
            cache::new_clean_cache(&run_dir).map_err(|e| format!("clean cache: {e}"))?;
            let id: CacheIdentity = cache::inspect(&run_dir.join("cache"));
            (id, "NEW_CLEAN_CACHE".to_string())
        }
        "WARM" => (
            cache::inspect(Path::new(&profile.cache.dir)),
            "WARM_PLANNED".to_string(),
        ),
        _ => (
            cache::inspect(Path::new(&profile.cache.dir)),
            "USE_EXISTING".to_string(),
        ),
    };

    let manifest = RunManifest {
        schema: MANIFEST_SCHEMA.into(),
        run_id: run_id.clone(),
        started_utc: req.started_utc.into(),
        build: BuildIdentity {
            victory_sha256: victory_sha,
            label: "DIAGNOSTICS".into(),
            source_ref: req.source_ref_kind.into(),
            source_ref_value: req.source_ref_value.into(),
        },
        game: GameIdentity {
            exe_sha256: game_sha,
            game_dir: profile.game_dir.clone(),
            console: profile.console.clone(),
        },
        command_preview: profile::command_preview(&profile, &env),
        env: RunManifest::env_from(&env),
        config_hash: manifest::config_hash(&pairs),
        visual_config_hash: manifest::visual_config_hash(&pairs),
        cache: cache_identity,
        diagnostics_level: profile.diagnostics_level.clone(),
        telemetry_dir: run_dir.join("diag").display().to_string(),
        limits: Limits {
            telemetry_max_mb: req.telemetry_max_mb.unwrap_or(DEFAULT_TELEMETRY_MAX_MB),
            long_frame_ms: long_frame_ms(req.frame_target_ms),
            memory_pressure_mb: None,
        },
        environment: req.environment.into(),
    };
    let text = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
    area.write_new(&run_dir, "run_manifest.json", &text)
        .map_err(|e| e.to_string())?;

    Ok(PreparedRun {
        run_id,
        run_dir: run_dir.clone(),
        preview: manifest.command_preview.clone(),
        manifest,
        cache_action,
    })
}

/// Reads the telemetry of a finished (or interrupted) run and writes
/// `run_result.json` and `agent_report.json` into the run folder. Both are
/// immutable; a second call fails rather than overwriting.
pub fn finalize_run(run_dir: &Path, manifest: &RunManifest) -> Result<(), String> {
    let session_dir = find_session_dir(&run_dir.join("diag"));
    let mut events: Vec<Event> = Vec::new();
    let mut closed = false;
    if let Some(dir) = &session_dir {
        let mut tail = Tail::new(dir);
        events = tail.poll();
        // The header must agree with the EFFECTIVE environment the process wrote, not
        // with the launcher's manifest alone (runtime defaults are part of the effective one).
        let effective = std::fs::read_to_string(dir.join("effective_env.json"))
            .ok()
            .and_then(|t| crate::reconcile::reconcile(manifest, &t, &events).ok());
        let expected = Expected {
            build_hash: manifest.build.victory_sha256.clone(),
            config_hash: effective
                .as_ref()
                .map_or(manifest.config_hash.clone(), |i| {
                    i.effective_config_hash.clone()
                }),
            visual_config_hash: effective
                .as_ref()
                .map_or(manifest.visual_config_hash.clone(), |i| {
                    i.effective_visual_config_hash.clone()
                }),
        };
        let header_events: Vec<Event> = events
            .iter()
            .filter(|e| matches!(e, Event::Header { .. }))
            .cloned()
            .collect();
        for h in &header_events {
            events.extend(telemetry::check_header(&expected, h));
        }
        closed = !tail.session_open()
            && dir.join("session_summary.json").exists()
            && summary_closed(&dir.join("session_summary.json"));
    }
    let result = report::run_result(manifest, &events, closed);
    let area = RunArea::new(run_dir.parent().unwrap_or(run_dir));
    let result_text = serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?;
    area.write_new(run_dir, "run_result.json", &result_text)
        .map_err(|e| e.to_string())?;
    // Identity: the process's own effective environment against the manifest.
    if let Some(dir) = &session_dir {
        if let Ok(text) = std::fs::read_to_string(dir.join("effective_env.json")) {
            let identity = crate::reconcile::reconcile(manifest, &text, &events)?;
            let id_text = serde_json::to_string_pretty(&identity).map_err(|e| e.to_string())?;
            area.write_new(run_dir, "identity.json", &id_text)
                .map_err(|e| e.to_string())?;
        }
    }
    let agent = report::agent_report(manifest, &result);
    let agent_text = serde_json::to_string_pretty(&agent).map_err(|e| e.to_string())?;
    area.write_new(run_dir, "agent_report.json", &agent_text)
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn find_session_dir(diag: &Path) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(diag)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    dirs.pop()
}

fn summary_closed(path: &Path) -> bool {
    std::fs::read_to_string(path).is_ok_and(|t| t.contains("\"closed\":true"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const PROFILE: &str = r#"{
      "schema": "victory.launcher.profile.v1",
      "name": "FIDELITY",
      "victory_exe": "VEXE",
      "game_exe": "GEXE",
      "game_dir": "GDIR",
      "console": "series-x",
      "env": { "VICTORY_LEAVE_OUT": "", "VICTORY_PIPELINE_BOOK": "1" },
      "diagnostics_level": "BASIC",
      "cache": { "mode": "MODE", "dir": "CDIR" }
    }"#;

    fn setup(mode: &str) -> (tempfile::TempDir, String, PathBuf, PathBuf) {
        let t = tempfile::tempdir().unwrap();
        let victory = t.path().join("victory.exe");
        let game = t.path().join("game.exe");
        fs::write(&victory, b"victory bytes").unwrap();
        fs::write(&game, b"game bytes").unwrap();
        let cache_dir = t.path().join("cache-existing");
        fs::create_dir_all(cache_dir.join("pipelines")).unwrap();
        let text = PROFILE
            .replace("VEXE", &victory.display().to_string().replace('\\', "\\\\"))
            .replace("GEXE", &game.display().to_string().replace('\\', "\\\\"))
            .replace(
                "GDIR",
                &t.path().display().to_string().replace('\\', "\\\\"),
            )
            .replace(
                "CDIR",
                &cache_dir.display().to_string().replace('\\', "\\\\"),
            )
            .replace("MODE", mode);
        let runs = t.path().join("runs");
        (t, text, cache_dir, runs)
    }

    fn req<'a>(text: &'a str, runs: &'a Path, n: u32) -> PrepareRequest<'a> {
        PrepareRequest {
            profile_text: text,
            launcher_defaults: &[],
            runs_root: runs,
            timestamp_compact: "20261128-193000",
            started_utc: "2026-11-28T19:30:00Z",
            pid: 4242,
            n,
            environment: "test",
            source_ref_kind: "UNKNOWN",
            source_ref_value: "",
            frame_target_ms: 33.3,
            telemetry_max_mb: None,
        }
    }

    #[test]
    fn long_frame_default_is_max_of_double_target_and_100() {
        assert_eq!(long_frame_ms(33.3), 100.0);
        assert_eq!(long_frame_ms(80.0), 160.0);
    }

    #[test]
    fn prepare_writes_one_immutable_manifest_and_leaves_the_cache_untouched() {
        let (_t, text, cache_dir, runs) = setup("USE_EXISTING");
        let before = fs::read_dir(&cache_dir).unwrap().count();
        let p = prepare_run(&req(&text, &runs, 1)).unwrap();
        assert_eq!(p.cache_action, "USE_EXISTING");
        assert_eq!(p.manifest.build.victory_sha256.len(), 64);
        assert!(p.preview.contains("set VICTORY_PIPELINE_BOOK=1"));
        let mpath = p.run_dir.join("run_manifest.json");
        assert!(fs::metadata(&mpath).unwrap().permissions().readonly());
        assert_eq!(
            fs::read_dir(&cache_dir).unwrap().count(),
            before,
            "existing cache not touched"
        );
        assert!(
            prepare_run(&req(&text, &runs, 1)).is_err(),
            "same RUN_ID never reuses a folder"
        );
    }

    #[test]
    fn new_clean_cache_is_created_inside_the_run() {
        let (_t, text, _cache, runs) = setup("NEW_CLEAN_CACHE");
        let p = prepare_run(&req(&text, &runs, 2)).unwrap();
        assert_eq!(p.cache_action, "NEW_CLEAN_CACHE");
        assert!(p.run_dir.join("cache").is_dir());
        assert_eq!(p.manifest.cache.state, "COLD");
    }

    #[test]
    fn warm_is_planned_and_never_executed() {
        let (_t, text, _cache, runs) = setup("WARM");
        let p = prepare_run(&req(&text, &runs, 3)).unwrap();
        assert_eq!(p.cache_action, "WARM_PLANNED");
    }

    #[test]
    fn finalize_writes_results_once_from_a_session_with_its_header() {
        let (_t, text, _cache, runs) = setup("USE_EXISTING");
        let p = prepare_run(&req(&text, &runs, 4)).unwrap();
        let session = p.run_dir.join("diag").join("s-1");
        fs::create_dir_all(&session).unwrap();
        let header = format!(
            "{{\"schema\":\"victory.diag.v2\",\"event\":\"SESSION_HEADER\",\"session_id\":\"s-1\",\"build_hash\":\"{}\",\"config_hash\":\"{}\",\"visual_config_hash\":\"{}\"}}",
            p.manifest.build.victory_sha256, p.manifest.config_hash, p.manifest.visual_config_hash
        );
        let frame = "{\"schema\":\"victory.diag.v2\",\"event\":\"FRAME\",\"frame_ms\":20.0,\"draws_requested\":3,\"draws_executed\":3}";
        fs::write(
            session.join("telemetry.jsonl"),
            format!("{header}\n{frame}\n"),
        )
        .unwrap();
        fs::write(
            session.join("session_summary.json"),
            "{\"schema\":\"victory.diag.v2\",\"closed\":true}",
        )
        .unwrap();
        finalize_run(&p.run_dir, &p.manifest).unwrap();
        let result = fs::read_to_string(p.run_dir.join("run_result.json")).unwrap();
        assert!(result.contains("\"render_status\": \"COMPLETE\""));
        assert!(result.contains("\"session_closed\": true"));
        assert!(
            finalize_run(&p.run_dir, &p.manifest).is_err(),
            "results are not overwritten"
        );
    }

    #[test]
    fn header_hash_mismatch_is_counted_not_hidden() {
        let (_t, text, _cache, runs) = setup("USE_EXISTING");
        let p = prepare_run(&req(&text, &runs, 5)).unwrap();
        let session = p.run_dir.join("diag").join("s-2");
        fs::create_dir_all(&session).unwrap();
        fs::write(
            session.join("telemetry.jsonl"),
            "{\"schema\":\"victory.diag.v2\",\"event\":\"SESSION_HEADER\",\"session_id\":\"s-2\",\"build_hash\":\"other\",\"config_hash\":\"x\",\"visual_config_hash\":\"y\"}\n",
        )
        .unwrap();
        finalize_run(&p.run_dir, &p.manifest).unwrap();
        let result = fs::read_to_string(p.run_dir.join("run_result.json")).unwrap();
        assert!(result.contains("\"mismatch_count\": 3"));
        assert!(
            result.contains("\"render_status\": \"INCOMPLETE\"")
                || result.contains("\"render_status\": \"NO_DATA\"")
        );
    }
}
