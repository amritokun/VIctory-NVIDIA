//! A/B comparison of two runs. It reads manifests and results only; it never
//! runs anything. Status is `COMPARABLE`, `PARTIALLY_COMPARABLE` or
//! `NOT_COMPARABLE`, always with the reasons written out.

use crate::manifest::RunManifest;
use crate::report::RunResult;
use serde::Serialize;
use std::collections::BTreeMap;

pub const COMPARISON_SCHEMA: &str = "victory.launcher.comparison_report.v1";

#[derive(Debug, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Status {
    Comparable,
    PartiallyComparable,
    NotComparable,
}

#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
pub struct ConfigDelta {
    pub name: String,
    pub a: Option<String>,
    pub a_origin: Option<String>,
    pub b: Option<String>,
    pub b_origin: Option<String>,
    pub visual: bool,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Comparison {
    pub schema: String,
    pub run_a: String,
    pub run_b: String,
    pub status: Status,
    pub blockers: Vec<String>,
    pub limitations: Vec<String>,
    pub config_diff: Vec<ConfigDelta>,
    pub render_a: String,
    pub render_b: String,
    pub fps_median_a: Option<f64>,
    pub fps_median_b: Option<f64>,
    pub frame_ms_median_a: Option<f64>,
    pub frame_ms_median_b: Option<f64>,
    /// `FASTER_A`, `FASTER_B`, `NO_DIFFERENCE_MEASURED`, or `NOT_DECLARED` (with the reason in `limitations`).
    pub verdict: String,
}

pub fn compare(ma: &RunManifest, ra: &RunResult, mb: &RunManifest, rb: &RunResult) -> Comparison {
    let mut blockers = Vec::new();
    let mut limitations = Vec::new();

    if ma.game.exe_sha256 != mb.game.exe_sha256 {
        blockers.push("different game executable (SHA-256)".into());
    }
    if ma.game.console != mb.game.console {
        blockers.push(format!(
            "different console: {} vs {}",
            ma.game.console, mb.game.console
        ));
    }
    for (label, m) in [("A", ma), ("B", mb)] {
        if m.build.victory_sha256.is_empty() {
            blockers.push(format!("run {label}: build not identified (no SHA-256)"));
        }
    }
    if ma.cache.state != mb.cache.state {
        blockers.push(format!(
            "cache state differs: {} vs {}",
            ma.cache.state, mb.cache.state
        ));
    }
    if ma.schema != mb.schema || ra.schema != rb.schema {
        blockers.push("schema differs".into());
    }

    if ma.build.source_ref == "UNKNOWN" || mb.build.source_ref == "UNKNOWN" {
        limitations.push(
            "source reference unknown for at least one build (SHA-256 still identifies it)".into(),
        );
    }
    if ma.cache.state == "UNKNOWN" || mb.cache.state == "UNKNOWN" {
        limitations.push("cache state UNKNOWN for at least one run".into());
    }
    limitations.push("scene window not declared in the manifest: compare only runs made on the same declared scene".into());

    let visual_equal = ma.visual_config_hash == mb.visual_config_hash;
    if !visual_equal {
        limitations.push("visual configuration differs: the picture may differ, no faster verdict without a declared visual difference".into());
    }

    let config_diff = config_delta(ma, mb);

    let status = if !blockers.is_empty() {
        Status::NotComparable
    } else if !limitations.is_empty() || !visual_equal {
        Status::PartiallyComparable
    } else {
        Status::Comparable
    };

    let both_complete = ra.render_status == "COMPLETE" && rb.render_status == "COMPLETE";
    let verdict = if status == Status::NotComparable {
        "NOT_DECLARED".into()
    } else if !both_complete {
        limitations.push(format!(
            "render not complete on both sides ({} vs {}): no faster verdict",
            ra.render_status, rb.render_status
        ));
        "NOT_DECLARED".into()
    } else if !visual_equal {
        "NOT_DECLARED".into()
    } else {
        match (ra.frame_ms_median, rb.frame_ms_median) {
            (Some(a), Some(b)) if (a - b).abs() < 1e-9 => "NO_DIFFERENCE_MEASURED".into(),
            (Some(a), Some(b)) if a < b => "FASTER_A".into(),
            (Some(_), Some(_)) => "FASTER_B".into(),
            _ => {
                limitations.push("frame time not measured on both sides".into());
                "NOT_DECLARED".into()
            }
        }
    };

    Comparison {
        schema: COMPARISON_SCHEMA.into(),
        run_a: ma.run_id.clone(),
        run_b: mb.run_id.clone(),
        status,
        blockers,
        limitations,
        config_diff,
        render_a: ra.render_status.clone(),
        render_b: rb.render_status.clone(),
        fps_median_a: ra.fps_median,
        fps_median_b: rb.fps_median,
        frame_ms_median_a: ra.frame_ms_median,
        frame_ms_median_b: rb.frame_ms_median,
        verdict,
    }
}

/// Writes `comparison_report.json` once, into `dir` (created exclusively by the
/// caller, typically under `runs/`). Read-only after writing; never overwrites.
pub fn write_comparison(
    dir: &std::path::Path,
    c: &Comparison,
) -> Result<std::path::PathBuf, String> {
    use std::io::Write;
    let path = dir.join("comparison_report.json");
    let text = serde_json::to_string_pretty(c).map_err(|e| e.to_string())?;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    f.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    drop(f);
    let mut perms = std::fs::metadata(&path)
        .map_err(|e| e.to_string())?
        .permissions();
    perms.set_readonly(true);
    std::fs::set_permissions(&path, perms).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Every variable that differs, with its value and origin on each side.
fn config_delta(ma: &RunManifest, mb: &RunManifest) -> Vec<ConfigDelta> {
    let index = |m: &RunManifest| -> BTreeMap<String, (String, String)> {
        m.env
            .iter()
            .map(|e| (e.name.clone(), (e.value.clone(), e.origin.clone())))
            .collect()
    };
    let (ia, ib) = (index(ma), index(mb));
    let mut names: Vec<&String> = ia.keys().chain(ib.keys()).collect();
    names.sort();
    names.dedup();
    let mut out = Vec::new();
    for name in names {
        let a = ia.get(name);
        let b = ib.get(name);
        if a.map(|x| &x.0) != b.map(|x| &x.0) {
            out.push(ConfigDelta {
                name: name.clone(),
                a: a.map(|x| x.0.clone()),
                a_origin: a.map(|x| x.1.clone()),
                b: b.map(|x| x.0.clone()),
                b_origin: b.map(|x| x.1.clone()),
                visual: crate::manifest::is_visual(name),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::CacheIdentity;
    use crate::manifest::{BuildIdentity, EnvEntry, GameIdentity, Limits};

    fn manifest(id: &str) -> RunManifest {
        RunManifest {
            schema: crate::manifest::MANIFEST_SCHEMA.into(),
            run_id: id.into(),
            started_utc: "t".into(),
            build: BuildIdentity {
                victory_sha256: "b".into(),
                label: "DIAGNOSTICS".into(),
                source_ref: "COMMIT".into(),
                source_ref_value: "abc".into(),
            },
            game: GameIdentity {
                exe_sha256: "g".into(),
                game_dir: "d".into(),
                console: "series-x".into(),
            },
            command_preview: "".into(),
            env: vec![EnvEntry {
                name: "VICTORY_LEAVE_OUT".into(),
                value: "".into(),
                origin: "profile".into(),
            }],
            config_hash: "c".into(),
            visual_config_hash: "v".into(),
            cache: CacheIdentity {
                dir: "x".into(),
                state: "WARM".into(),
                known_shaders_bytes: 0,
                known_shaders_records: 1,
                known_pipelines_bytes: 0,
                known_pipelines_records: 1,
                early_lines: 0,
                slow_lines: 0,
                truncated: false,
                known_pipelines_modified_unix: None,
            },
            diagnostics_level: "BASIC".into(),
            telemetry_dir: "t".into(),
            limits: Limits {
                telemetry_max_mb: 256,
                long_frame_ms: 100.0,
                memory_pressure_mb: None,
            },
            environment: "".into(),
        }
    }

    fn result(id: &str, render: &str, ms: Option<f64>) -> RunResult {
        RunResult {
            schema: crate::report::RESULT_SCHEMA.into(),
            run_id: id.into(),
            session_closed: true,
            frames: 10,
            header_count: 1,
            mismatch_count: 0,
            truncated_files: 0,
            malformed_lines: 0,
            unknown_schema_lines: 0,
            fps_median: ms.map(|m| 1e3 / m),
            frame_ms_median: ms,
            frame_ms_p95: ms,
            cpu_prepare_ms_median: None,
            gpu_frame_ms: "GPU_TIMING_UNAVAILABLE".into(),
            draws_requested: 1,
            draws_executed: 1,
            dispatches_requested: 0,
            dispatches_executed: 0,
            indirect_calls: 0,
            indirect_commands_max: 0,
            indirect_commands_requested: 0,
            indirect_commands_executed: 0,
            indirect_count_unknown: 0,
            accounting_partial_frames: 0,
            drops_unintentional: 0,
            skips_intentional: 0,
            rt_left_out: 0,
            drop_reason_counts: BTreeMap::new(),
            accounting_mismatch_frames: 0,
            accounting_residual: 0,
            accounting_tolerance: 64,
            render_status: render.into(),
        }
    }

    #[test]
    fn different_game_or_console_is_not_comparable() {
        let a = manifest("a");
        let mut b = manifest("b");
        b.game.console = "series-s".into();
        let c = compare(
            &a,
            &result("a", "COMPLETE", Some(30.0)),
            &b,
            &result("b", "COMPLETE", Some(20.0)),
        );
        assert_eq!(c.status, Status::NotComparable);
        assert_eq!(c.verdict, "NOT_DECLARED");
    }

    #[test]
    fn cold_versus_warm_cache_is_blocked() {
        let a = manifest("a");
        let mut b = manifest("b");
        b.cache.state = "COLD".into();
        let c = compare(
            &a,
            &result("a", "COMPLETE", Some(30.0)),
            &b,
            &result("b", "COMPLETE", Some(20.0)),
        );
        assert_eq!(c.status, Status::NotComparable);
        assert!(c.blockers.iter().any(|x| x.contains("cache state")));
    }

    #[test]
    fn unidentified_build_is_blocked() {
        let a = manifest("a");
        let mut b = manifest("b");
        b.build.victory_sha256 = String::new();
        let c = compare(
            &a,
            &result("a", "COMPLETE", Some(30.0)),
            &b,
            &result("b", "COMPLETE", Some(20.0)),
        );
        assert_eq!(c.status, Status::NotComparable);
    }

    #[test]
    fn visual_difference_is_partial_and_forbids_a_faster_verdict() {
        let a = manifest("a");
        let mut b = manifest("b");
        b.visual_config_hash = "other".into();
        let c = compare(
            &a,
            &result("a", "COMPLETE", Some(30.0)),
            &b,
            &result("b", "COMPLETE", Some(20.0)),
        );
        assert_eq!(c.status, Status::PartiallyComparable);
        assert_eq!(c.verdict, "NOT_DECLARED");
    }

    #[test]
    fn incomplete_render_never_wins_on_frame_time() {
        let a = manifest("a");
        let b = manifest("b");
        let c = compare(
            &a,
            &result("a", "INCOMPLETE", Some(10.0)),
            &b,
            &result("b", "COMPLETE", Some(20.0)),
        );
        assert_ne!(c.verdict, "FASTER_A");
        assert_eq!(c.verdict, "NOT_DECLARED");
    }

    #[test]
    fn two_complete_runs_with_same_visuals_can_be_compared_for_speed() {
        let a = manifest("a");
        let b = manifest("b");
        let c = compare(
            &a,
            &result("a", "COMPLETE", Some(20.0)),
            &b,
            &result("b", "COMPLETE", Some(30.0)),
        );
        assert_eq!(c.verdict, "FASTER_A");
    }

    #[test]
    fn comparison_is_written_once_and_read_only() {
        let dir = tempfile::tempdir().unwrap();
        let a = manifest("a");
        let c = compare(
            &a,
            &result("a", "COMPLETE", Some(20.0)),
            &a,
            &result("b", "COMPLETE", Some(20.0)),
        );
        let p = write_comparison(dir.path(), &c).unwrap();
        assert!(std::fs::metadata(&p).unwrap().permissions().readonly());
        assert!(
            write_comparison(dir.path(), &c).is_err(),
            "never overwritten"
        );
    }

    #[test]
    fn config_delta_shows_both_sides_and_origin() {
        let a = manifest("a");
        let mut b = manifest("b");
        b.env[0].value = "02384a".into();
        b.env[0].origin = "launcher".into();
        let c = compare(
            &a,
            &result("a", "COMPLETE", Some(30.0)),
            &b,
            &result("b", "COMPLETE", Some(20.0)),
        );
        let d = c
            .config_diff
            .iter()
            .find(|x| x.name == "VICTORY_LEAVE_OUT")
            .unwrap();
        assert_eq!(d.a.as_deref(), Some(""));
        assert_eq!(d.b_origin.as_deref(), Some("launcher"));
        assert!(d.visual);
    }
}
