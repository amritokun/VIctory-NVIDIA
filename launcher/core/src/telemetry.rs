//! Incremental reader of `telemetry.jsonl` (and its rotated `telemetry.N.jsonl`).
//! `telemetry.jsonl` is the source of truth; this only reads it.
//!
//! Handles: partial last lines (kept until complete), rotation, a repeated
//! SESSION_HEADER, an unknown schema, a truncated file, a session that never
//! finished, and a header whose hashes differ from the run manifest.

use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const KNOWN_SCHEMA: &str = "victory.diag.v2";

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Header {
        session_id: String,
        build_hash: String,
        config_hash: String,
        visual_config_hash: String,
    },
    Frame(Value),
    UnknownSchema(String),
    Malformed {
        file: String,
        line: u64,
        reason: String,
    },
    Truncated {
        file: String,
    },
    MismatchHeader {
        field: &'static str,
        expected: String,
        found: String,
    },
}

/// Parses one complete line. `file` and `line` are for the diagnostic only.
pub fn parse_line(text: &str, file: &str, line: u64) -> Event {
    let v: Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(e) => {
            return Event::Malformed {
                file: file.into(),
                line,
                reason: e.to_string(),
            };
        }
    };
    let schema = v
        .get("schema")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if schema != KNOWN_SCHEMA {
        return Event::UnknownSchema(if schema.is_empty() {
            "<missing>".into()
        } else {
            schema
        });
    }
    match v.get("event").and_then(Value::as_str) {
        Some("SESSION_HEADER") => {
            let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
            Event::Header {
                session_id: s("session_id"),
                build_hash: s("build_hash"),
                config_hash: s("config_hash"),
                visual_config_hash: s("visual_config_hash"),
            }
        }
        Some("FRAME") => Event::Frame(v),
        _ => Event::Malformed {
            file: file.into(),
            line,
            reason: "missing or unknown event".into(),
        },
    }
}

/// Expected identity from the run manifest; any difference is a mismatch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expected {
    pub build_hash: String,
    pub config_hash: String,
    pub visual_config_hash: String,
}

/// Checks one header against the manifest. Empty means it agrees.
pub fn check_header(e: &Expected, h: &Event) -> Vec<Event> {
    let Event::Header {
        build_hash,
        config_hash,
        visual_config_hash,
        ..
    } = h
    else {
        return vec![];
    };
    let mut out = Vec::new();
    for (field, expected, found) in [
        ("build_hash", &e.build_hash, build_hash),
        ("config_hash", &e.config_hash, config_hash),
        (
            "visual_config_hash",
            &e.visual_config_hash,
            visual_config_hash,
        ),
    ] {
        if expected != found {
            out.push(Event::MismatchHeader {
                field,
                expected: expected.clone(),
                found: found.clone(),
            });
        }
    }
    out
}

/// Tails the telemetry files of one session folder.
pub struct Tail {
    dir: PathBuf,
    offsets: BTreeMap<String, u64>,
    partial: BTreeMap<String, Vec<u8>>,
    line_no: BTreeMap<String, u64>,
}

impl Tail {
    pub fn new(dir: &Path) -> Tail {
        Tail {
            dir: dir.to_path_buf(),
            offsets: BTreeMap::new(),
            partial: BTreeMap::new(),
            line_no: BTreeMap::new(),
        }
    }

    /// Telemetry files in order: `telemetry.jsonl`, `telemetry.1.jsonl`, ...
    fn files(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut n = 0u32;
        loop {
            let name = if n == 0 {
                "telemetry.jsonl".to_string()
            } else {
                format!("telemetry.{n}.jsonl")
            };
            if !self.dir.join(&name).exists() {
                break;
            }
            out.push(name);
            n += 1;
        }
        out
    }

    /// Reads what was appended since the last call. A last line without its
    /// newline is kept for the next call. A file shorter than its offset is
    /// reported as truncated and read again from the start.
    pub fn poll(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        for name in self.files() {
            let path = self.dir.join(&name);
            let Ok(bytes) = fs::read(&path) else { continue };
            let len = bytes.len() as u64;
            let mut at = *self.offsets.get(&name).unwrap_or(&0);
            if len < at {
                events.push(Event::Truncated { file: name.clone() });
                at = 0;
                self.partial.remove(&name);
                self.line_no.insert(name.clone(), 0);
            }
            let mut buf = self.partial.remove(&name).unwrap_or_default();
            buf.extend_from_slice(&bytes[at as usize..]);
            let mut consumed = 0usize;
            while let Some(nl) = buf[consumed..].iter().position(|&b| b == b'\n') {
                let line_bytes = &buf[consumed..consumed + nl];
                consumed += nl + 1;
                let no = self.line_no.entry(name.clone()).or_insert(0);
                *no += 1;
                let text = String::from_utf8_lossy(line_bytes);
                let t = text.trim();
                if t.is_empty() {
                    continue;
                }
                events.push(parse_line(t, &name, *no));
            }
            self.partial.insert(name.clone(), buf[consumed..].to_vec());
            self.offsets.insert(name, len);
        }
        events
    }

    /// True when the folder still has the `session.open` marker (the session did not finish).
    pub fn session_open(&self) -> bool {
        self.dir.join("session.open").exists()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = r#"{"schema":"victory.diag.v2","event":"SESSION_HEADER","session_id":"s-1","build_hash":"b","config_hash":"c","visual_config_hash":"v","pid":1,"started_unix":0}"#;
    const FRAME: &str = r#"{"schema":"victory.diag.v2","event":"FRAME","frame_ms":16.6,"draws_requested":3,"draws_executed":3}"#;

    #[test]
    fn parses_header_frame_unknown_and_malformed() {
        assert!(matches!(parse_line(HEADER, "f", 1), Event::Header { .. }));
        assert!(matches!(parse_line(FRAME, "f", 2), Event::Frame(_)));
        assert!(matches!(
            parse_line(&FRAME.replace("v2", "v9"), "f", 3),
            Event::UnknownSchema(_)
        ));
        assert!(matches!(
            parse_line("{broken", "f", 4),
            Event::Malformed { line: 4, .. }
        ));
    }

    #[test]
    fn mismatch_is_reported_per_field() {
        let exp = Expected {
            build_hash: "b".into(),
            config_hash: "X".into(),
            visual_config_hash: "v".into(),
        };
        let h = parse_line(HEADER, "f", 1);
        let m = check_header(&exp, &h);
        assert_eq!(m.len(), 1);
        assert!(matches!(
            &m[0],
            Event::MismatchHeader {
                field: "config_hash",
                ..
            }
        ));
    }

    #[test]
    fn partial_line_waits_for_its_newline() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("telemetry.jsonl");
        fs::write(&p, format!("{HEADER}\n{}", &FRAME[..20])).unwrap();
        let mut t = Tail::new(dir.path());
        let first = t.poll();
        assert_eq!(first.len(), 1, "only the complete header");
        fs::write(&p, format!("{HEADER}\n{FRAME}\n")).unwrap();
        let second = t.poll();
        assert_eq!(second.len(), 1);
        assert!(matches!(second[0], Event::Frame(_)));
    }

    #[test]
    fn rotation_is_followed_in_order() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("telemetry.jsonl"), format!("{HEADER}\n")).unwrap();
        fs::write(
            dir.path().join("telemetry.1.jsonl"),
            format!("{HEADER}\n{FRAME}\n"),
        )
        .unwrap();
        let mut t = Tail::new(dir.path());
        let ev = t.poll();
        assert_eq!(
            ev.iter()
                .filter(|e| matches!(e, Event::Header { .. }))
                .count(),
            2,
            "repeated header per file"
        );
        assert!(ev.iter().any(|e| matches!(e, Event::Frame(_))));
    }

    #[test]
    fn truncated_file_is_reported_and_reread() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("telemetry.jsonl");
        fs::write(&p, format!("{HEADER}\n{FRAME}\n")).unwrap();
        let mut t = Tail::new(dir.path());
        let _ = t.poll();
        fs::write(&p, format!("{HEADER}\n")).unwrap();
        let ev = t.poll();
        assert!(ev.iter().any(|e| matches!(e, Event::Truncated { .. })));
        assert!(ev.iter().any(|e| matches!(e, Event::Header { .. })));
    }

    #[test]
    fn unfinished_session_keeps_its_marker() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("session.open"), "s-1").unwrap();
        assert!(Tail::new(dir.path()).session_open());
        fs::remove_file(dir.path().join("session.open")).unwrap();
        assert!(!Tail::new(dir.path()).session_open());
    }
}
