//! Finalizes one run folder: reads its telemetry and writes `run_result.json` and
//! `agent_report.json` (immutable). Usage: finalize_run <run_dir>

use std::path::Path;
use victory_launcher_core::manifest::RunManifest;
use victory_launcher_core::prepare::finalize_run;

fn main() {
    let dir = std::env::args()
        .nth(1)
        .expect("usage: finalize_run <run_dir>");
    let dir = Path::new(&dir);
    let text = std::fs::read_to_string(dir.join("run_manifest.json")).expect("run_manifest.json");
    let manifest: RunManifest = serde_json::from_str(&text).expect("manifest parses");
    match finalize_run(dir, &manifest) {
        Ok(()) => println!("finalized {}", dir.display()),
        Err(e) => {
            eprintln!("refused: {e}");
            std::process::exit(1);
        }
    }
}
