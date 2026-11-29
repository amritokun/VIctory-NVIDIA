//! The settings file (`victory-settings.txt`, `game_settings::menu_file`) as X3D OPTION and VRAM
//! PRESETS read and write it: `VAR=value` lines, which both launchers apply over their own settings
//! at every start (`scripts\play-foxhound.ps1`, `apps\victory\src\play.rs`: a value sets the
//! switch, an empty value unsets it).
//!
//! These pages set switches the launchers may set themselves (`VICTORY_POOL_SMALL`,
//! `VICTORY_LEVELS_ON_DEMAND`, `VICTORY_TEXTURE_STAGE_MS`, ...). Their STANDARD is "what the
//! launcher and the build do", which an empty value is not (it would unset the launcher's own), so
//! STANDARD takes the line out of the file instead ([`put`]). The file's other lines stay, in their
//! order, as `Menu::save` keeps them.

use std::path::Path;

/// The header `Menu::save` writes too.
const HEADER: &str = "# Saved by the F1 menu; applied over the play settings at every start (an empty value: unset).\r\n";

/// The file's `VICTORY_` lines as (name, value), in their order.
pub(super) fn read(path: &Path) -> Vec<(String, String)> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('=').map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned())))
        .filter(|(k, _)| k.starts_with("VICTORY_"))
        .collect()
}

/// The value the file holds for `var`, if it has a line for it.
pub(super) fn value(lines: &[(String, String)], var: &str) -> Option<String> {
    lines.iter().rev().find(|(k, _)| k == var).map(|(_, v)| v.clone())
}

/// Each change into the file: `Some(value)` replaces the line (at the end), `None` takes it out.
pub(super) fn put(path: &Path, changes: &[(&str, Option<&str>)]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut kept = read(path);
    for (var, value) in changes {
        kept.retain(|(k, _)| k != var);
        if let Some(v) = value {
            kept.push(((*var).to_owned(), (*v).to_owned()));
        }
    }
    let mut text = String::from(HEADER);
    for (k, v) in &kept {
        text.push_str(&format!("{k}={v}\r\n"));
    }
    std::fs::write(path, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_replaces_its_line_and_standard_takes_it_out() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("victory-settings.txt");
        std::fs::write(&file, "# old\r\nVICTORY_MENU_FPS=60\r\nVICTORY_POOL_SMALL=0\r\nnot a line\r\n").unwrap();
        put(&file, &[("VICTORY_POOL_SMALL", Some("1")), ("VICTORY_X3D", Some("auto"))]).unwrap();
        let lines = read(&file);
        assert_eq!(value(&lines, "VICTORY_POOL_SMALL").as_deref(), Some("1"));
        assert_eq!(value(&lines, "VICTORY_MENU_FPS").as_deref(), Some("60"));
        put(&file, &[("VICTORY_POOL_SMALL", None)]).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(text, format!("{HEADER}VICTORY_MENU_FPS=60\r\nVICTORY_X3D=auto\r\n"));
        // A folder that is not there yet is made.
        put(&dir.path().join("new").join("s.txt"), &[("VICTORY_X3D", None)]).unwrap();
    }
}
