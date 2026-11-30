//! Version 1 status records for launchers, independent of the displayed language.

use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::Path;
use std::sync::Mutex;

use serde_json::{Value, json};

pub(crate) fn send(event: &str, fields: impl FnOnce() -> Value) {
    static WRITER: Mutex<()> = Mutex::new(());
    let Some(path) = std::env::var_os("VICTORY_STATUS_FILE").filter(|p| !p.is_empty()) else { return };
    let mut record = fields();
    record["version"] = json!(1);
    record["event"] = json!(event);
    record["pid"] = json!(std::process::id());
    let line = format!("{record}\n");
    let _guard = WRITER.lock().unwrap_or_else(|e| e.into_inner());
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(line.as_bytes());
    }
}

pub(crate) fn log_path(path: &Path) {
    send("log_path", || json!({ "path": path.to_string_lossy() }));
}
