//! End-to-end on fixtures (no game, no victory.exe): telemetry files → reader →
//! run result → agent report → A/B comparator. Each scenario states what must
//! not happen: a missing number becomes no number, and a broken render never
//! reads as a valid, faster result.

use std::fs;
use victory_launcher_core::cache::CacheIdentity;
use victory_launcher_core::compare::{Status, compare};
use victory_launcher_core::manifest::{
    BuildIdentity, GameIdentity, Limits, MANIFEST_SCHEMA, RunManifest,
};
use victory_launcher_core::report::{RunResult, agent_report, run_result};
use victory_launcher_core::telemetry::{Event, Expected, Tail, check_header, parse_line};

const BUILD: &str = "45f72203fcdb95bc01cef0ab308eefb1e17a3be17318aac37ffb3d1705026f2d6";
const CFG: &str = "cfg-a";
const VIS: &str = "vis-a";

fn cache(state: &str) -> CacheIdentity {
    CacheIdentity {
        dir: "c".into(),
        state: state.into(),
        known_shaders_bytes: 1,
        known_shaders_records: 19106,
        known_pipelines_bytes: 1,
        known_pipelines_records: 83564,
        early_lines: 2647,
        slow_lines: 411,
        truncated: false,
        known_pipelines_modified_unix: None,
    }
}

fn manifest(id: &str, cache_state: &str) -> RunManifest {
    RunManifest {
        schema: MANIFEST_SCHEMA.into(),
        run_id: id.into(),
        started_utc: "2026-11-28T19:30:00Z".into(),
        build: BuildIdentity {
            victory_sha256: BUILD.into(),
            label: "DIAGNOSTICS".into(),
            source_ref: "UNKNOWN".into(),
            source_ref_value: String::new(),
        },
        game: GameIdentity {
            exe_sha256: "e950".into(),
            game_dir: "g".into(),
            console: "series-x".into(),
        },
        command_preview: "run".into(),
        env: vec![],
        config_hash: CFG.into(),
        visual_config_hash: VIS.into(),
        cache: cache(cache_state),
        diagnostics_level: "BASIC".into(),
        telemetry_dir: "t".into(),
        limits: Limits {
            telemetry_max_mb: 256,
            long_frame_ms: 100.0,
            memory_pressure_mb: None,
        },
        environment: "fixture".into(),
    }
}

fn header(build: &str, cfg: &str, vis: &str) -> String {
    format!(
        "{{\"schema\":\"victory.diag.v2\",\"event\":\"SESSION_HEADER\",\"session_id\":\"s-1\",\"build_hash\":\"{build}\",\"config_hash\":\"{cfg}\",\"visual_config_hash\":\"{vis}\"}}"
    )
}

/// One FRAME line. `extra` is spliced in as JSON members (may be empty).
fn frame(draws_req: u64, draws_exec: u64, extra: &str) -> String {
    let sep = if extra.is_empty() { "" } else { "," };
    format!(
        "{{\"schema\":\"victory.diag.v2\",\"event\":\"FRAME\",\"frame_ms\":33.3,\"gpu_frame_ms\":\"GPU_TIMING_UNAVAILABLE\",\"draws_requested\":{draws_req},\"draws_executed\":{draws_exec},\"dispatches_requested\":0,\"dispatches_executed\":0,\"drops_unintentional\":0,\"skips_intentional\":0,\"rt_left_out\":0,\"drop_reason_counts\":{{}}{sep}{extra}}}"
    )
}

/// Runs the whole chain on a telemetry text written to a temp session folder.
fn chain(text: &str, closed: bool, m: &RunManifest) -> (Vec<Event>, RunResult) {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("telemetry.jsonl"), text).unwrap();
    if !closed {
        fs::write(dir.path().join("session.open"), "s-1").unwrap();
    }
    let mut tail = Tail::new(dir.path());
    let mut events = tail.poll();
    let exp = Expected {
        build_hash: m.build.victory_sha256.clone(),
        config_hash: m.config_hash.clone(),
        visual_config_hash: m.visual_config_hash.clone(),
    };
    let headers: Vec<Event> = events
        .iter()
        .filter(|e| matches!(e, Event::Header { .. }))
        .cloned()
        .collect();
    for h in &headers {
        events.extend(check_header(&exp, h));
    }
    let closed_now = closed && !tail.session_open();
    let r = run_result(m, &events, closed_now);
    (events, r)
}

#[test]
fn perfect_run_is_complete_and_unmeasured_values_stay_absent() {
    let text = format!(
        "{}\n{}\n{}\n",
        header(BUILD, CFG, VIS),
        frame(10, 10, ""),
        frame(10, 10, "")
    );
    let (_, r) = chain(&text, true, &manifest("a", "WARM"));
    assert_eq!(r.render_status, "COMPLETE");
    assert!(r.fps_median.is_some());
    assert_eq!(
        r.cpu_prepare_ms_median, None,
        "not in the fixture: absent, not zero"
    );
    assert_eq!(r.gpu_frame_ms, "GPU_TIMING_UNAVAILABLE");
    assert!(r.session_closed);
}

#[test]
fn three_hundred_eighty_four_drops_are_named_and_never_green() {
    let f = frame(
        1000,
        616,
        "\"drops_unintentional\":384,\"drop_reason_counts\":{\"PIPELINE_PENDING\":384}",
    );
    let text = format!("{}\n{}\n", header(BUILD, CFG, VIS), f);
    let m = manifest("b", "WARM");
    let (_, r) = chain(&text, true, &m);
    assert_eq!(r.render_status, "INCOMPLETE");
    assert_eq!(r.drop_reason_counts.get("PIPELINE_PENDING"), Some(&384));
    let a = agent_report(&m, &r);
    assert_eq!(
        a.top_drop_reasons.first().map(|x| x.0.as_str()),
        Some("PIPELINE_PENDING")
    );
    assert!(
        a.claims
            .iter()
            .any(|c| c.text.contains("not be read as a valid result"))
    );
}

#[test]
fn wave64_failure_shows_up_as_a_render_failure_not_a_hidden_drop() {
    let f = frame(
        100,
        90,
        "\"drops_unintentional\":10,\"drop_reason_counts\":{\"WAVE64_NO_LOWERING\":10}",
    );
    let text = format!("{}\n{}\n", header(BUILD, CFG, VIS), f);
    let m = manifest("c", "WARM");
    let (_, r) = chain(&text, true, &m);
    let a = agent_report(&m, &r);
    assert!(
        a.top_render_failures
            .iter()
            .any(|x| x.0 == "WAVE64_NO_LOWERING" && x.1 == 10)
    );
    assert_eq!(r.render_status, "INCOMPLETE");
}

#[test]
fn rt_omitted_is_a_fidelity_loss_and_is_listed() {
    let f = frame(1000, 960, "\"rt_left_out\":40,\"skips_intentional\":0");
    let text = format!("{}\n{}\n", header(BUILD, CFG, VIS), f);
    let m = manifest("d", "WARM");
    let (_, r) = chain(&text, true, &m);
    assert_eq!(r.rt_left_out, 40);
    assert_eq!(r.render_status, "INCOMPLETE");
    let a = agent_report(&m, &r);
    assert_eq!(a.rt_left_out, 40);
}

#[test]
fn partial_last_line_is_ignored_until_it_is_complete() {
    let full = format!("{}\n{}\n", header(BUILD, CFG, VIS), frame(10, 10, ""));
    let partial = &frame(10, 10, "")[..30];
    let text = format!("{full}{partial}");
    let m = manifest("e", "WARM");
    let (_, r) = chain(&text, false, &m);
    assert_eq!(r.frames, 1, "the half-written frame is not counted");
    assert!(!r.session_closed);
}

#[test]
fn crash_without_finish_keeps_the_session_open() {
    let text = format!("{}\n{}\n", header(BUILD, CFG, VIS), frame(10, 10, ""));
    let m = manifest("f", "WARM");
    let (_, r) = chain(&text, false, &m);
    assert!(!r.session_closed);
    assert_eq!(r.frames, 1);
}

#[test]
fn cold_versus_warm_is_blocked_in_the_comparator() {
    let warm = manifest("g1", "WARM");
    let cold = manifest("g2", "COLD");
    let text = format!("{}\n{}\n", header(BUILD, CFG, VIS), frame(10, 10, ""));
    let (_, rw) = chain(&text, true, &warm);
    let (_, rc) = chain(&text, true, &cold);
    let c = compare(&warm, &rw, &cold, &rc);
    assert_eq!(c.status, Status::NotComparable);
    assert_eq!(c.verdict, "NOT_DECLARED");
}

#[test]
fn config_and_visual_mismatch_are_counted_and_block_a_faster_verdict() {
    let text = format!(
        "{}\n{}\n",
        header(BUILD, "other-cfg", "other-vis"),
        frame(10, 10, "")
    );
    let m = manifest("h", "WARM");
    let (events, r) = chain(&text, true, &m);
    assert_eq!(r.mismatch_count, 2, "config and visual both differ");
    assert!(events.iter().any(|e| matches!(
        e,
        Event::MismatchHeader {
            field: "config_hash",
            ..
        }
    )));
    assert_eq!(r.render_status, "INCOMPLETE");
}

#[test]
fn gpu_timing_unavailable_is_a_string_never_a_zero() {
    let text = format!("{}\n{}\n", header(BUILD, CFG, VIS), frame(10, 10, ""));
    let (_, r) = chain(&text, true, &manifest("i", "WARM"));
    assert_eq!(r.gpu_frame_ms, "GPU_TIMING_UNAVAILABLE");
    let a = agent_report(&manifest("i", "WARM"), &r);
    assert!(
        a.unavailable
            .iter()
            .any(|x| x.contains("GPU_TIMING_UNAVAILABLE"))
    );
}

#[test]
fn accounting_mismatch_frame_is_incomplete_even_with_a_fast_rate() {
    let f = format!(
        "{{\"schema\":\"victory.diag.v2\",\"event\":\"FRAME\",\"frame_ms\":10.0,\"requested_total\":1000,\"executed_total\":500,\"error\":\"DROP_ACCOUNTING_MISMATCH\",\"difference\":500}}"
    );
    let text = format!("{}\n{}\n", header(BUILD, CFG, VIS), f);
    let (_, r) = chain(&text, true, &manifest("j", "WARM"));
    assert_eq!(r.accounting_mismatch_frames, 1);
    assert_eq!(r.render_status, "INCOMPLETE");
}

#[test]
fn indirect_count_unknown_is_partial_accounting_not_complete_and_not_a_mismatch() {
    let f = format!(
        "{{\"schema\":\"victory.diag.v2\",\"event\":\"FRAME\",\"frame_ms\":20.0,\"draws_requested\":10,\"draws_executed\":10,\"indirect_calls\":1,\"indirect_commands_max\":64,\"indirect_commands_requested\":0,\"indirect_commands_executed\":0,\"indirect_count_unknown\":1,\"accounting_status\":\"PARTIAL\",\"drop_reason_counts\":{{}}}}"
    );
    let text = format!("{}\n{}\n", header(BUILD, CFG, VIS), f);
    let m = manifest("l", "WARM");
    let (_, r) = chain(&text, true, &m);
    assert_eq!(r.accounting_mismatch_frames, 0, "unknown is not a mismatch");
    assert_eq!(r.accounting_partial_frames, 1);
    assert_eq!(r.indirect_count_unknown, 1);
    assert_eq!(r.render_status, "PARTIAL_ACCOUNTING");
}

#[test]
fn indirect_rt_omitted_counts_as_rt_and_incomplete() {
    let f = format!(
        "{{\"schema\":\"victory.diag.v2\",\"event\":\"FRAME\",\"frame_ms\":20.0,\"draws_requested\":0,\"draws_executed\":0,\"indirect_calls\":1,\"indirect_commands_max\":8,\"indirect_commands_requested\":8,\"indirect_commands_executed\":0,\"indirect_count_unknown\":0,\"accounting_status\":\"COMPLETE\",\"rt_left_out\":8,\"drop_reason_counts\":{{\"RT_UNAVAILABLE\":8}}}}"
    );
    let text = format!("{}\n{}\n", header(BUILD, CFG, VIS), f);
    let m = manifest("m", "WARM");
    let (_, r) = chain(&text, true, &m);
    assert_eq!(r.rt_left_out, 8);
    assert_eq!(
        r.render_status, "INCOMPLETE",
        "omitted RT is a fidelity loss, never green"
    );
}

#[test]
fn frame_boundary_skew_that_closes_over_the_session_is_not_a_mismatch() {
    // Frame A requests 8 more than it accounts for; frame B accounts for them.
    let a = format!(
        "{{\"schema\":\"victory.diag.v2\",\"event\":\"FRAME\",\"frame_ms\":20.0,\"requested_total\":100,\"executed_total\":92,\"error\":\"DROP_ACCOUNTING_MISMATCH\",\"difference\":8}}"
    );
    let b = format!(
        "{{\"schema\":\"victory.diag.v2\",\"event\":\"FRAME\",\"frame_ms\":20.0,\"requested_total\":100,\"executed_total\":108,\"error\":\"DROP_ACCOUNTING_MISMATCH\",\"difference\":-8}}"
    );
    let text = format!("{}\n{}\n{}\n", header(BUILD, CFG, VIS), a, b);
    let (_, r) = chain(&text, true, &manifest("n", "WARM"));
    assert_eq!(
        r.accounting_residual, 0,
        "the two frames close over the session"
    );
    assert_eq!(
        r.accounting_mismatch_frames, 2,
        "still reported per frame as skew"
    );
    assert_eq!(r.render_status, "COMPLETE");
}

#[test]
fn two_complete_warm_runs_can_be_declared_faster() {
    let ma = manifest("k1", "WARM");
    let mb = manifest("k2", "WARM");
    let fast = format!(
        "{}\n{}\n",
        header(BUILD, CFG, VIS),
        frame(10, 10, "").replace("33.3", "20.0")
    );
    let slow = format!("{}\n{}\n", header(BUILD, CFG, VIS), frame(10, 10, ""));
    let (_, ra) = chain(&fast, true, &ma);
    let (_, rb) = chain(&slow, true, &mb);
    let c = compare(&ma, &ra, &mb, &rb);
    assert_eq!(c.verdict, "FASTER_A");
}
