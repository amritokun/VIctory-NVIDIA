//! Identity reconciliation: the run's EFFECTIVE environment (written by the process
//! itself, `effective_env.json`) against the manifest the launcher wrote before the run.
//! No default is copied here: anything the manifest does not name is reported as
//! a runtime addition, with its origin, and the hashes are recomputed from the
//! effective environment.

use crate::manifest::{self, RunManifest};
use crate::telemetry::Event;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

pub const IDENTITY_SCHEMA: &str = "victory.launcher.identity.v1";

/// Variables the process generates for itself (not defaults).
const RUNTIME_GENERATED: &[&str] = &["VICTORY_LOG_FILE"];

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct RuntimeAddition {
    pub name: String,
    pub value: String,
    pub origin: String,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Identity {
    pub schema: String,
    pub run_id: String,
    /// `PASS` only when build, config, visual and every explicit variable agree.
    pub status: String,
    pub build_matches: Option<bool>,
    pub config_matches: Option<bool>,
    pub visual_matches: Option<bool>,
    pub explicit_missing: Vec<String>,
    pub explicit_changed: Vec<String>,
    pub runtime_additions: Vec<RuntimeAddition>,
    pub effective_config_hash: String,
    pub effective_visual_config_hash: String,
    /// The header hashes found in telemetry, when a header was present.
    pub header_build_hash: Option<String>,
    pub header_config_hash: Option<String>,
    pub header_visual_config_hash: Option<String>,
}

/// Reconciles. `effective_env_json` is the text of `effective_env.json`; `events`
/// are the run's telemetry events (headers are read from them).
pub fn reconcile(
    m: &RunManifest,
    effective_env_json: &str,
    events: &[Event],
) -> Result<Identity, String> {
    let v: Value =
        serde_json::from_str(effective_env_json).map_err(|e| format!("effective_env.json: {e}"))?;
    let vars = v
        .get("vars")
        .and_then(Value::as_array)
        .ok_or("effective_env.json has no vars")?;
    let mut effective: BTreeMap<String, String> = BTreeMap::new();
    for item in vars {
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .ok_or("var without name")?;
        let value = item
            .get("value")
            .and_then(Value::as_str)
            .ok_or("var without value")?;
        effective.insert(name.to_string(), value.to_string());
    }
    let expected: BTreeMap<String, String> = m
        .env
        .iter()
        .map(|e| (e.name.clone(), e.value.clone()))
        .collect();

    let mut explicit_missing = Vec::new();
    let mut explicit_changed = Vec::new();
    for (name, value) in &expected {
        match effective.get(name) {
            // Windows does not keep an empty environment variable: "" set by the
            // launcher reads as absent, and means the same (off / unset).
            None if value.is_empty() => {}
            None => explicit_missing.push(name.clone()),
            Some(got) if got != value => explicit_changed.push(name.clone()),
            _ => {}
        }
    }
    let mut runtime_additions = Vec::new();
    for (name, value) in &effective {
        if !expected.contains_key(name) {
            let origin = if RUNTIME_GENERATED.contains(&name.as_str()) {
                "runtime_generated"
            } else {
                "runtime_default"
            };
            runtime_additions.push(RuntimeAddition {
                name: name.clone(),
                value: value.clone(),
                origin: origin.into(),
            });
        }
    }

    let pairs: Vec<(String, String)> = effective
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let eff_config = manifest::config_hash(&pairs);
    let eff_visual = manifest::visual_config_hash(&pairs);

    let header = events.iter().find_map(|e| match e {
        Event::Header {
            build_hash,
            config_hash,
            visual_config_hash,
            ..
        } => Some((
            build_hash.clone(),
            config_hash.clone(),
            visual_config_hash.clone(),
        )),
        _ => None,
    });
    let (hb, hc, hv) = match &header {
        Some((b, c, v)) => (Some(b.clone()), Some(c.clone()), Some(v.clone())),
        None => (None, None, None),
    };
    let build_matches = hb.as_ref().map(|b| *b == m.build.victory_sha256);
    let config_matches = hc.as_ref().map(|c| *c == eff_config);
    let visual_matches = hv.as_ref().map(|x| *x == eff_visual);

    let clean = explicit_missing.is_empty()
        && explicit_changed.is_empty()
        && build_matches == Some(true)
        && config_matches == Some(true)
        && visual_matches == Some(true);
    Ok(Identity {
        schema: IDENTITY_SCHEMA.into(),
        run_id: m.run_id.clone(),
        status: if clean { "PASS" } else { "FAIL" }.into(),
        build_matches,
        config_matches,
        visual_matches,
        explicit_missing,
        explicit_changed,
        runtime_additions,
        effective_config_hash: eff_config,
        effective_visual_config_hash: eff_visual,
        header_build_hash: hb,
        header_config_hash: hc,
        header_visual_config_hash: hv,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::CacheIdentity;
    use crate::manifest::{BuildIdentity, EnvEntry, GameIdentity, Limits, MANIFEST_SCHEMA};

    const BUILD: &str = "aa11";

    fn manifest(env: &[(&str, &str)]) -> RunManifest {
        let pairs: Vec<(String, String)> = env
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        RunManifest {
            schema: MANIFEST_SCHEMA.into(),
            run_id: "r".into(),
            started_utc: "t".into(),
            build: BuildIdentity {
                victory_sha256: BUILD.into(),
                label: "DIAGNOSTICS".into(),
                source_ref: "UNKNOWN".into(),
                source_ref_value: String::new(),
            },
            game: GameIdentity {
                exe_sha256: "g".into(),
                game_dir: "d".into(),
                console: "series-x".into(),
            },
            command_preview: String::new(),
            env: pairs
                .iter()
                .map(|(k, v)| EnvEntry {
                    name: k.clone(),
                    value: v.clone(),
                    origin: "launcher".into(),
                })
                .collect(),
            config_hash: manifest::config_hash(&pairs),
            visual_config_hash: manifest::visual_config_hash(&pairs),
            cache: CacheIdentity {
                dir: "c".into(),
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
            environment: String::new(),
        }
    }

    fn effective(vars: &[(&str, &str)]) -> String {
        let items: Vec<String> = vars
            .iter()
            .map(|(k, v)| format!("{{\"name\":\"{k}\",\"value\":\"{v}\"}}"))
            .collect();
        format!(
            "{{\"schema\":\"victory.diag.env.v1\",\"session_id\":\"s\",\"vars\":[{}]}}",
            items.join(",")
        )
    }

    fn header_for(build: &str, pairs: &[(&str, &str)]) -> Event {
        let p: Vec<(String, String)> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        Event::Header {
            session_id: "s".into(),
            build_hash: build.into(),
            config_hash: manifest::config_hash(&p),
            visual_config_hash: manifest::visual_config_hash(&p),
        }
    }

    #[test]
    fn identical_environment_and_build_pass() {
        let env = [("VICTORY_DLSS", "1"), ("VICTORY_DIAG_DIR", "x")];
        let m = manifest(&env);
        let r = reconcile(&m, &effective(&env), &[header_for(BUILD, &env)]).unwrap();
        assert_eq!(r.status, "PASS");
        assert!(r.runtime_additions.is_empty());
    }

    #[test]
    fn runtime_defaults_are_reported_with_origin_and_still_pass_when_hashes_match_the_effective_env()
     {
        let explicit = [("VICTORY_DIAG_DIR", "x")];
        let eff = [
            ("VICTORY_DIAG_DIR", "x"),
            ("VICTORY_DLSS", "1"),
            ("VICTORY_LOG_FILE", "f"),
        ];
        let m = manifest(&explicit);
        let r = reconcile(&m, &effective(&eff), &[header_for(BUILD, &eff)]).unwrap();
        assert_eq!(r.build_matches, Some(true));
        assert_eq!(r.config_matches, Some(true));
        assert!(
            r.runtime_additions
                .iter()
                .any(|a| a.name == "VICTORY_DLSS" && a.origin == "runtime_default")
        );
        assert!(
            r.runtime_additions
                .iter()
                .any(|a| a.name == "VICTORY_LOG_FILE" && a.origin == "runtime_generated")
        );
        // Additions are not explicit misses: the status depends on explicit names and hashes.
        assert_eq!(r.status, "PASS");
    }

    #[test]
    fn explicit_variable_changed_or_missing_fails() {
        let m = manifest(&[
            ("VICTORY_LEAVE_OUT", "02384a"),
            ("VICTORY_PIPELINE_BOOK", "1"),
        ]);
        let eff = [("VICTORY_LEAVE_OUT", "zzz"), ("VICTORY_PIPELINE_BOOK", "0")];
        let r = reconcile(&m, &effective(&eff), &[header_for(BUILD, &eff)]).unwrap();
        assert_eq!(r.status, "FAIL");
        assert!(
            r.explicit_changed
                .contains(&"VICTORY_LEAVE_OUT".to_string())
        );
        let eff2 = [("VICTORY_PIPELINE_BOOK", "1")];
        let r2 = reconcile(&m, &effective(&eff2), &[header_for(BUILD, &eff2)]).unwrap();
        assert!(
            r2.explicit_missing
                .contains(&"VICTORY_LEAVE_OUT".to_string())
        );
        assert_eq!(r2.status, "FAIL");
    }

    #[test]
    fn an_empty_explicit_value_absent_from_the_process_is_not_a_miss() {
        let env = [("VICTORY_LEAVE_OUT", ""), ("VICTORY_DLSS", "1")];
        let m = manifest(&env);
        let eff = [("VICTORY_DLSS", "1")];
        let r = reconcile(&m, &effective(&eff), &[header_for(BUILD, &eff)]).unwrap();
        assert!(r.explicit_missing.is_empty());
        assert_eq!(r.status, "PASS");
    }

    #[test]
    fn build_hash_mismatch_fails() {
        let env = [("VICTORY_DLSS", "1")];
        let m = manifest(&env);
        let r = reconcile(&m, &effective(&env), &[header_for("bb22", &env)]).unwrap();
        assert_eq!(r.build_matches, Some(false));
        assert_eq!(r.status, "FAIL");
    }

    #[test]
    fn header_config_disagreeing_with_effective_env_fails() {
        let env = [("VICTORY_DLSS", "1")];
        let m = manifest(&env);
        let other = [("VICTORY_DLSS", "0")];
        let r = reconcile(&m, &effective(&env), &[header_for(BUILD, &other)]).unwrap();
        assert_eq!(r.config_matches, Some(false));
        assert_eq!(r.status, "FAIL");
    }

    #[test]
    fn missing_header_is_unknown_not_pass() {
        let env = [("VICTORY_DLSS", "1")];
        let r = reconcile(&manifest(&env), &effective(&env), &[]).unwrap();
        assert_eq!(r.build_matches, None);
        assert_eq!(r.status, "FAIL");
    }
}
