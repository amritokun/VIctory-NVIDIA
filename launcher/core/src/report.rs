//! `run_result.json` and `agent_report.json`, built offline from a run's events.
//! Measured values are `Some`; anything not measured is `None` (or a named
//! status). A missing number is never written as zero.

use crate::manifest::RunManifest;
use crate::telemetry::Event;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub const RESULT_SCHEMA: &str = "victory.launcher.run_result.v1";
pub const AGENT_SCHEMA: &str = "victory.launcher.agent_report.v1";

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct RunResult {
    pub schema: String,
    pub run_id: String,
    pub session_closed: bool,
    pub frames: u64,
    pub header_count: u64,
    pub mismatch_count: u64,
    pub truncated_files: u64,
    pub malformed_lines: u64,
    pub unknown_schema_lines: u64,
    pub fps_median: Option<f64>,
    pub frame_ms_median: Option<f64>,
    pub frame_ms_p95: Option<f64>,
    pub cpu_prepare_ms_median: Option<f64>,
    pub gpu_frame_ms: String,
    pub draws_requested: u64,
    pub draws_executed: u64,
    pub dispatches_requested: u64,
    pub dispatches_executed: u64,
    pub indirect_calls: u64,
    pub indirect_commands_max: u64,
    /// Known counts only: calls with a count buffer add nothing here.
    pub indirect_commands_requested: u64,
    pub indirect_commands_executed: u64,
    /// Indirect calls whose executed number is unknown to the CPU (NOT_MEASURED).
    pub indirect_count_unknown: u64,
    /// Frames whose accounting is partial (unknown indirect counts), not a mismatch.
    pub accounting_partial_frames: u64,
    pub drops_unintentional: u64,
    pub skips_intentional: u64,
    pub rt_left_out: u64,
    pub drop_reason_counts: BTreeMap<String, u64>,
    /// Frames whose own line says the accounting did not close. This is per-frame and
    /// includes frame-boundary skew (a command requested in one frame and resolved in
    /// the next), so it is a diagnostic, not a verdict.
    pub accounting_mismatch_frames: u64,
    /// Session-level residual: requested_total minus everything accounted, summed over all frames.
    pub accounting_residual: i64,
    /// Tolerance for in-flight commands at the boundaries (a verdict uses the residual against it).
    pub accounting_tolerance: u64,
    pub render_status: String,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct Claim {
    /// `FACT` (measured here) or `HYPOTHESIS` (a suggestion to check).
    pub kind: String,
    pub text: String,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct AgentReport {
    pub schema: String,
    pub run_id: String,
    pub regression_summary: Value,
    pub top_drop_reasons: Vec<(String, u64)>,
    pub top_render_failures: Vec<(String, u64)>,
    pub intentional_skips: u64,
    pub rt_left_out: u64,
    pub loading_milestones: String,
    pub measured: Value,
    pub unavailable: Vec<String>,
    pub config_summary: Value,
    pub claims: Vec<Claim>,
}

fn median(v: &mut [f64]) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    Some(v[v.len() / 2])
}

fn p95(v: &mut [f64]) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    Some(v[((v.len() as f64 * 0.95).ceil() as usize).clamp(1, v.len()) - 1])
}

fn num(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64)
}

fn int(v: &Value, key: &str) -> u64 {
    v.get(key).and_then(Value::as_u64).unwrap_or(0)
}

/// Builds the run result from a run's events. `session_closed` comes from the
/// `session.open` marker and the summary; a crash leaves it false.
pub fn run_result(manifest: &RunManifest, events: &[Event], session_closed: bool) -> RunResult {
    let mut frame_ms = Vec::new();
    let mut prep = Vec::new();
    let mut r = RunResult {
        schema: RESULT_SCHEMA.into(),
        run_id: manifest.run_id.clone(),
        session_closed,
        frames: 0,
        header_count: 0,
        mismatch_count: 0,
        truncated_files: 0,
        malformed_lines: 0,
        unknown_schema_lines: 0,
        fps_median: None,
        frame_ms_median: None,
        frame_ms_p95: None,
        cpu_prepare_ms_median: None,
        gpu_frame_ms: "GPU_TIMING_UNAVAILABLE".into(),
        draws_requested: 0,
        draws_executed: 0,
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
        accounting_tolerance: 0,
        render_status: String::new(),
    };
    let (mut sum_requested, mut sum_executed, mut sum_unintentional, mut sum_skips, mut sum_rt) =
        (0u64, 0u64, 0u64, 0u64, 0u64);
    for e in events {
        match e {
            Event::Header { .. } => r.header_count += 1,
            Event::MismatchHeader { .. } => r.mismatch_count += 1,
            Event::Truncated { .. } => r.truncated_files += 1,
            Event::Malformed { .. } => r.malformed_lines += 1,
            Event::UnknownSchema(_) => r.unknown_schema_lines += 1,
            Event::Frame(v) => {
                r.frames += 1;
                if let Some(ms) = num(v, "frame_ms") {
                    frame_ms.push(ms);
                }
                if let Some(ms) = num(v, "cpu_prepare_ms") {
                    prep.push(ms);
                }
                r.draws_requested += int(v, "draws_requested");
                r.draws_executed += int(v, "draws_executed");
                r.dispatches_requested += int(v, "dispatches_requested");
                r.dispatches_executed += int(v, "dispatches_executed");
                r.indirect_calls += int(v, "indirect_calls");
                r.indirect_commands_max += int(v, "indirect_commands_max");
                r.indirect_commands_requested += int(v, "indirect_commands_requested");
                r.indirect_commands_executed += int(v, "indirect_commands_executed");
                r.indirect_count_unknown += int(v, "indirect_count_unknown");
                if v.get("accounting_status").and_then(Value::as_str) == Some("PARTIAL") {
                    r.accounting_partial_frames += 1;
                }
                r.drops_unintentional += int(v, "drops_unintentional");
                r.skips_intentional += int(v, "skips_intentional");
                r.rt_left_out += int(v, "rt_left_out");
                if v.get("error").is_some() {
                    r.accounting_mismatch_frames += 1;
                }
                sum_requested += int(v, "requested_total");
                sum_executed += int(v, "executed_total");
                sum_unintentional += int(v, "drops_unintentional");
                sum_skips += int(v, "skips_intentional");
                sum_rt += int(v, "rt_left_out");
                if let Some(m) = v.get("drop_reason_counts").and_then(Value::as_object) {
                    for (k, n) in m {
                        *r.drop_reason_counts.entry(k.clone()).or_insert(0) +=
                            n.as_u64().unwrap_or(0);
                    }
                }
                if let Some(s) = v.get("gpu_frame_ms").and_then(Value::as_str) {
                    if s != "GPU_TIMING_UNAVAILABLE" {
                        r.gpu_frame_ms = "MEASURED".into();
                    }
                }
            }
        }
    }
    // Session-level accounting: the sum closes except for commands in flight at a
    // frame boundary. The tolerance is explicit and recorded; it is not hidden.
    let accounted = sum_executed + sum_unintentional + sum_skips + sum_rt;
    r.accounting_residual = sum_requested as i64 - accounted as i64;
    r.accounting_tolerance = (sum_requested / 1000).max(64);
    r.fps_median = median(
        &mut frame_ms
            .iter()
            .map(|ms| 1e3 / ms.max(1e-9))
            .collect::<Vec<_>>(),
    );
    r.frame_ms_p95 = p95(&mut frame_ms.clone());
    r.frame_ms_median = median(&mut frame_ms);
    r.cpu_prepare_ms_median = median(&mut prep);
    r.render_status = render_status(&r);
    r
}

/// `COMPLETE`, `INCOMPLETE` or `NO_DATA`. Incomplete when anything was lost or
/// left out: an unintentional drop, a left-out ray-tracing pass or intentional
/// skip (a fidelity loss, even on purpose), an accounting mismatch, or a header
/// that disagrees with the manifest. A fast frame rate never upgrades these.
pub fn render_status(r: &RunResult) -> String {
    if r.frames == 0 {
        "NO_DATA".into()
    } else if r.drops_unintentional > 0
        || r.skips_intentional > 0
        || r.rt_left_out > 0
        || r.accounting_residual.unsigned_abs() > r.accounting_tolerance
        || r.mismatch_count > 0
    {
        "INCOMPLETE".into()
    } else if r.accounting_partial_frames > 0 || r.indirect_count_unknown > 0 {
        // Some indirect counts are unknown to the CPU: not a loss, and not a complete proof either.
        "PARTIAL_ACCOUNTING".into()
    } else {
        "COMPLETE".into()
    }
}

/// Builds the agent report: facts first, hypotheses separately, unmeasured listed.
pub fn agent_report(manifest: &RunManifest, result: &RunResult) -> AgentReport {
    let mut top_drops: Vec<(String, u64)> = result
        .drop_reason_counts
        .iter()
        .map(|(k, v)| (k.clone(), *v))
        .collect();
    top_drops.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let failures: Vec<(String, u64)> = top_drops
        .iter()
        .filter(|(k, _)| {
            k.contains("TRANSLATION")
                || k.contains("WAVE64")
                || k.contains("OPCODE")
                || k.contains("REFUSED")
                || k.contains("PENDING")
                || k.contains("MISSING")
        })
        .cloned()
        .collect();
    let mut claims = vec![Claim {
        kind: "FACT".into(),
        text: format!(
            "render_status={} frames={} drops_unintentional={} rt_left_out={}",
            result.render_status, result.frames, result.drops_unintentional, result.rt_left_out
        ),
    }];
    if result.render_status == "INCOMPLETE" {
        claims.push(Claim {
            kind: "FACT".into(),
            text: "frame rate must not be read as a valid result: the render is incomplete".into(),
        });
    }
    if let Some((k, n)) = top_drops.first() {
        claims.push(Claim {
            kind: "FACT".into(),
            text: format!("largest drop reason in this run: {k} ({n})"),
        });
        claims.push(Claim {
            kind: "HYPOTHESIS".into(),
            text: format!("check the code path behind {k} before changing anything"),
        });
    }
    let mut unavailable = Vec::new();
    if result.fps_median.is_none() {
        unavailable.push("fps_median".into());
    }
    if result.cpu_prepare_ms_median.is_none() {
        unavailable.push("cpu_prepare_ms".into());
    }
    if result.gpu_frame_ms != "MEASURED" {
        unavailable.push("gpu_frame_ms (GPU_TIMING_UNAVAILABLE)".into());
    }
    unavailable.push("loading milestones (not emitted by BASIC)".into());
    AgentReport {
        schema: AGENT_SCHEMA.into(),
        run_id: manifest.run_id.clone(),
        regression_summary: serde_json::json!({
            "render_status": result.render_status,
            "session_closed": result.session_closed,
            "frames": result.frames,
            "fps_median": result.fps_median,
        }),
        top_drop_reasons: top_drops.into_iter().take(10).collect(),
        top_render_failures: failures,
        intentional_skips: result.skips_intentional,
        rt_left_out: result.rt_left_out,
        loading_milestones: "NOT_MEASURED".into(),
        measured: serde_json::json!({
            "frame_ms_median": result.frame_ms_median,
            "frame_ms_p95": result.frame_ms_p95,
            "cpu_prepare_ms_median": result.cpu_prepare_ms_median,
            "draws_requested": result.draws_requested,
            "draws_executed": result.draws_executed,
        }),
        unavailable,
        config_summary: serde_json::json!({
            "config_hash": manifest.config_hash,
            "visual_config_hash": manifest.visual_config_hash,
            "cache_state": manifest.cache.state,
        }),
        claims,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::CacheIdentity;
    use crate::manifest::{BuildIdentity, GameIdentity, Limits, RunManifest};

    fn manifest() -> RunManifest {
        RunManifest {
            schema: crate::manifest::MANIFEST_SCHEMA.into(),
            run_id: "r-t".into(),
            started_utc: "2026-11-28T00:00:00Z".into(),
            build: BuildIdentity {
                victory_sha256: "a".into(),
                label: "DIAGNOSTICS".into(),
                source_ref: "UNKNOWN".into(),
                source_ref_value: "".into(),
            },
            game: GameIdentity {
                exe_sha256: "g".into(),
                game_dir: "d".into(),
                console: "series-x".into(),
            },
            command_preview: "".into(),
            env: vec![],
            config_hash: "c".into(),
            visual_config_hash: "v".into(),
            cache: CacheIdentity {
                dir: "x".into(),
                state: "WARM".into(),
                known_shaders_bytes: 0,
                known_shaders_records: 0,
                known_pipelines_bytes: 0,
                known_pipelines_records: 0,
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

    fn frame(v: Value) -> Event {
        Event::Frame(v)
    }

    #[test]
    fn unmeasured_values_stay_none_not_zero() {
        let r = run_result(
            &manifest(),
            &[frame(
                serde_json::json!({"frame_ms": 40.0, "draws_requested": 5, "draws_executed": 5}),
            )],
            true,
        );
        assert_eq!(r.cpu_prepare_ms_median, None);
        assert_eq!(r.gpu_frame_ms, "GPU_TIMING_UNAVAILABLE");
        assert!(r.fps_median.is_some());
    }

    #[test]
    fn a_fast_frame_rate_does_not_make_an_incomplete_render_green() {
        let f = frame(serde_json::json!({
            "frame_ms": 16.0, "draws_requested": 10, "draws_executed": 4,
            "drops_unintentional": 6, "drop_reason_counts": {"PIPELINE_PENDING": 6}
        }));
        let r = run_result(&manifest(), &[f], true);
        assert_eq!(r.render_status, "INCOMPLETE");
        let a = agent_report(&manifest(), &r);
        assert!(
            a.claims
                .iter()
                .any(|c| c.text.contains("not be read as a valid result"))
        );
    }

    #[test]
    fn complete_render_is_marked_complete_and_hypotheses_are_labelled() {
        let f =
            frame(serde_json::json!({"frame_ms": 20.0, "draws_requested": 3, "draws_executed": 3}));
        let r = run_result(&manifest(), &[f], true);
        assert_eq!(r.render_status, "COMPLETE");
        let a = agent_report(&manifest(), &r);
        assert!(
            a.claims
                .iter()
                .all(|c| c.kind == "FACT" || c.kind == "HYPOTHESIS")
        );
    }

    #[test]
    fn mismatch_and_accounting_error_make_the_render_incomplete() {
        let f = frame(
            serde_json::json!({"frame_ms": 20.0, "requested_total": 1000, "executed_total": 500, "error": "DROP_ACCOUNTING_MISMATCH"}),
        );
        let r = run_result(&manifest(), &[f], false);
        assert_eq!(r.render_status, "INCOMPLETE");
        assert_eq!(r.accounting_residual, 500);
        assert!(!r.session_closed);
    }

    #[test]
    fn no_frames_is_no_data() {
        let r = run_result(&manifest(), &[], false);
        assert_eq!(r.render_status, "NO_DATA");
        assert_eq!(r.fps_median, None);
    }
}
