//! Exercise the process-wide MFG Unlocker flag in a fresh test process.
#![cfg(windows)]

use std::path::Path;
use victory_gpu::streamline::{load_mfg_unlocker, load_mod, mfg_loaded};

#[test]
fn only_a_successful_unlocker_load_sets_the_mfg_flag() {
    // Use an already loaded Windows DLL for both slots. No third-party mod is needed.
    let dll = Path::new("kernel32.dll");
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing.dll");

    load_mod("test mod", dll).unwrap();
    assert!(!mfg_loaded(), "an ordinary DLL was reported as MFG Unlocker");
    assert!(load_mfg_unlocker(&missing).is_err());
    assert!(!mfg_loaded(), "a failed unlocker load set the flag");

    load_mfg_unlocker(dll).unwrap();
    assert!(mfg_loaded());
    load_mod("test mod", dll).unwrap();
    assert!(mfg_loaded(), "loading a later mod cleared the unlocker flag");
}
