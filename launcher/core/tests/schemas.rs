//! Contract tests: the JSON the core writes must carry every field its schema requires,
//! and the fixtures under `launcher/schemas/fixtures` must agree with the schemas.

use serde_json::Value;
use std::path::PathBuf;

fn schemas_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../schemas")
}

fn load(rel: &str) -> Value {
    let text =
        std::fs::read_to_string(schemas_dir().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{rel} is not JSON: {e}"))
}

/// Minimal checker: every `required` key present, and every constrained
/// property's value among its `enum`. Returns the list of violations.
fn violations(schema: &Value, doc: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for key in schema["required"].as_array().unwrap() {
        let k = key.as_str().unwrap();
        if doc.get(k).is_none() {
            out.push(format!("missing required {k}"));
        }
    }
    if let Some(props) = schema["properties"].as_object() {
        for (k, spec) in props {
            if let (Some(allowed), Some(v)) =
                (spec.get("enum").and_then(Value::as_array), doc.get(k))
            {
                if !allowed.contains(v) {
                    out.push(format!("{k}={v} not in enum"));
                }
            }
        }
    }
    out
}

#[test]
fn every_schema_is_valid_json_with_an_id_and_required_fields() {
    for name in [
        "profile.v1",
        "run_manifest.v1",
        "run_result.v1",
        "agent_report.v1",
        "comparison_report.v1",
    ] {
        let s = load(&format!("{name}.schema.json"));
        assert_eq!(s["$id"], format!("victory.launcher.{name}"));
        assert!(
            s["required"].as_array().is_some_and(|r| !r.is_empty()),
            "{name} has no required fields"
        );
    }
}

#[test]
fn valid_fixtures_pass_and_invalid_fixtures_fail() {
    for name in [
        "profile.v1",
        "run_manifest.v1",
        "run_result.v1",
        "agent_report.v1",
        "comparison_report.v1",
    ] {
        let s = load(&format!("{name}.schema.json"));
        let good = load(&format!("fixtures/valid_{name}.json"));
        assert!(
            violations(&s, &good).is_empty(),
            "{name} valid fixture: {:?}",
            violations(&s, &good)
        );
        let bad = load(&format!("fixtures/invalid_{name}.json"));
        assert!(
            !violations(&s, &bad).is_empty(),
            "{name} invalid fixture should fail"
        );
    }
}

#[test]
fn what_the_core_writes_carries_the_required_fields() {
    use victory_launcher_core::cache::CacheIdentity;
    use victory_launcher_core::compare::compare;
    use victory_launcher_core::manifest::{
        BuildIdentity, GameIdentity, Limits, MANIFEST_SCHEMA, RunManifest,
    };
    use victory_launcher_core::report::{agent_report, run_result};

    let manifest = RunManifest {
        schema: MANIFEST_SCHEMA.into(),
        run_id: "r-test".into(),
        started_utc: "2026-11-28T00:00:00Z".into(),
        build: BuildIdentity {
            victory_sha256: "a".into(),
            label: "DIAGNOSTICS".into(),
            source_ref: "UNKNOWN".into(),
            source_ref_value: String::new(),
        },
        game: GameIdentity {
            exe_sha256: "g".into(),
            game_dir: "d".into(),
            console: "series-x".into(),
        },
        command_preview: "run".into(),
        env: vec![],
        config_hash: "c".into(),
        visual_config_hash: "v".into(),
        cache: CacheIdentity {
            dir: "x".into(),
            state: "COLD".into(),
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
        environment: "e".into(),
    };
    let m_json = serde_json::to_value(&manifest).unwrap();
    assert!(
        violations(&load("run_manifest.v1.schema.json"), &m_json).is_empty(),
        "{:?}",
        violations(&load("run_manifest.v1.schema.json"), &m_json)
    );

    let r = run_result(&manifest, &[], false);
    let r_json = serde_json::to_value(&r).unwrap();
    assert!(
        violations(&load("run_result.v1.schema.json"), &r_json).is_empty(),
        "{:?}",
        violations(&load("run_result.v1.schema.json"), &r_json)
    );

    let a = agent_report(&manifest, &r);
    let a_json = serde_json::to_value(&a).unwrap();
    assert!(violations(&load("agent_report.v1.schema.json"), &a_json).is_empty());

    let c = compare(&manifest, &r, &manifest, &r);
    let c_json = serde_json::to_value(&c).unwrap();
    assert!(
        violations(&load("comparison_report.v1.schema.json"), &c_json).is_empty(),
        "{:?}",
        violations(&load("comparison_report.v1.schema.json"), &c_json)
    );
}
