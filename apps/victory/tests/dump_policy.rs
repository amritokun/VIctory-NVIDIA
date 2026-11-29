//! Shaders the offline tools save are game-derived: never into a source tree
//! (`victory_core::ensure_outside_repo`, docs/asset-policy.md). The shader
//! here is made up, and the source tree is a temporary folder with the marker.

use std::path::Path;
use std::process::{Command, Output};

/// A DXBC container with one `DXIL` part that holds no program.
fn container() -> Vec<u8> {
    let mut c = b"DXBC".to_vec();
    c.extend([0; 16]);
    // Version, size, parts, the part's offset, then its name, size and data.
    for word in [1u32, 48, 1, 36] {
        c.extend(word.to_le_bytes());
    }
    c.extend(b"DXIL");
    c.extend(4u32.to_le_bytes());
    c.extend([0; 4]);
    c
}

/// `victory <command> <input>` with one switch that saves shaders into `out`.
fn victory(command: &str, input: &Path, switch: &str, value: String) -> Output {
    let hash = blake3::hash(&container()).to_hex()[..16].to_owned();
    let mut victory = Command::new(env!("CARGO_BIN_EXE_victory"));
    for other in ["VICTORY_SHADER_SAVE", "VICTORY_DUMP_MATCH", "VICTORY_FAIL_DUMP", "VICTORY_EMIT_DUMP", "VICTORY_TRANSLATE_ONLY"] {
        victory.env_remove(other);
    }
    victory.arg(command).arg(input).env("VICTORY_SHADER_ONLY", hash).env(switch, value).output().unwrap()
}

#[test]
fn shaders_are_saved_outside_a_source_tree_only() {
    let tmp = tempfile::tempdir().unwrap();
    let input = tmp.path().join("made-up");
    std::fs::write(&input, container()).unwrap();
    let tree = tmp.path().join("tree");
    std::fs::create_dir(&tree).unwrap();
    std::fs::write(tree.join(".victory-root"), "").unwrap();

    for (command, switch, after, saves) in [
        ("shader-info", "VICTORY_SHADER_SAVE", "", true),
        ("translate", "VICTORY_DUMP_MATCH", ";#", true),
        // (It saves what fails to translate later on, which this does not reach.)
        ("translate", "VICTORY_FAIL_DUMP", "", false),
    ] {
        let into = |folder: &Path| victory(command, &input, switch, format!("{}{after}", folder.display()));

        let inside = tree.join(switch);
        let refused = into(&inside);
        let stderr = String::from_utf8_lossy(&refused.stderr);
        assert!(!inside.exists(), "{switch} saved into a source tree");
        assert!(!refused.status.success() && stderr.contains("inside the VIctory source tree"), "{switch}: {stderr}");

        let outside = tmp.path().join(switch);
        let allowed = into(&outside);
        assert!(allowed.status.success(), "{switch}: {}", String::from_utf8_lossy(&allowed.stderr));
        assert_eq!(outside.exists(), saves, "{switch}");
    }
}
