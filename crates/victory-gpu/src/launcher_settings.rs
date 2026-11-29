//! The launcher's own settings, `victory-settings.txt`: the choices applied
//! over the play settings at every start (`victory play` reads the file;
//! `scripts\play-foxhound.ps1` applies it). The F1 menu saves it
//! (`crate::host::menu`), and so do the game's Settings > DISPLAY rows that
//! are the launcher's own — DLSS Frame Generation, Frame Generation Type,
//! DLSS Model, Console, Series X Picture, Series S Render Resolution,
//! Upscaler and DLSS Quality (`crate::pc_rows`): both menus change the same
//! values, which this module keeps for the process ([`value`], [`set`]), so
//! they always agree, whatever menu changed one last.

/// Frame generation: `0` off, `2` to `6` the frames shown for each one
/// rendered.
pub(crate) const FRAMEGEN: &str = "VICTORY_MENU_FRAMEGEN";
/// Which frame generation runs: `auto`, `dlss`, `fsr` or `fsr4` (experimental,
/// taken at the next start).
pub(crate) const FG_TYPE: &str = "VICTORY_MENU_FG_TYPE";
/// The DLSS model: `` (default), `auto` (one per DLSS mode), `k`, `j`, `m` or
/// `l`.
pub(crate) const DLSS_PRESET: &str = "VICTORY_DLSS_PRESET";

/// The settings the two menus share: [`FRAMEGEN`], [`FG_TYPE`] and
/// [`DLSS_PRESET`], and the typed choices of [`crate::graphics_choices`] the
/// game's rows are (the console, the two pictures, the upscaler and the DLSS
/// mode, by their keys).
pub(crate) const SHARED: [&str; 8] = [
    FRAMEGEN,
    FG_TYPE,
    DLSS_PRESET,
    crate::graphics_choices::CONSOLE,
    crate::graphics_choices::X_RES,
    crate::graphics_choices::S_RES,
    crate::graphics_choices::UPSCALER,
    crate::graphics_choices::DLSS,
];

/// Tests that change the shared values ([`set`]) hold this: the values are
/// the process's, and tests run side by side.
#[cfg(test)]
pub(crate) static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Where the settings file is: the one `VICTORY_MENU_FILE` names
/// (`victory play` sets it); else, however the game was started (a script,
/// another launcher), the one `victory play` reads at every start,
/// `victory-settings.txt` in `VICTORY_HOME` or `%LOCALAPPDATA%\victory`.
pub(crate) fn settings_file() -> Option<std::path::PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(std::path::PathBuf::from);
    set("VICTORY_MENU_FILE")
        .or_else(|| set("VICTORY_HOME").map(|home| home.join("victory-settings.txt")))
        .or_else(|| set("LOCALAPPDATA").map(|base| base.join("victory").join("victory-settings.txt")))
}

/// The shared settings' values as this process holds them: what the start
/// set them to in the environment, then whatever either menu last chose
/// ([`set`]).
static VALUES: std::sync::LazyLock<std::sync::Mutex<std::collections::BTreeMap<String, String>>> =
    std::sync::LazyLock::new(|| {
        std::sync::Mutex::new(
            SHARED.iter().map(|&var| (var.to_owned(), std::env::var(var).unwrap_or_default())).collect(),
        )
    });

/// The value of the shared setting `var` as this process holds it (the
/// start's, from the environment, until a menu changes it).
pub(crate) fn value(var: &str) -> String {
    VALUES.lock().unwrap_or_else(|e| e.into_inner()).get(var).cloned().unwrap_or_default()
}

/// Whether the shared setting `var` holds `value` now: [`value`] without a
/// copy, for the F1 menu's look at every frame.
pub(crate) fn holds(var: &str, value: &str) -> bool {
    VALUES.lock().unwrap_or_else(|e| e.into_inner()).get(var).map_or(value.is_empty(), |v| v == value)
}

/// Makes `value` the shared setting `var`'s from now on: what both menus
/// show for it. The file is written by [`save`], when a menu saves.
pub(crate) fn set(var: &str, value: &str) {
    VALUES.lock().unwrap_or_else(|e| e.into_inner()).insert(var.to_owned(), value.to_owned());
}

/// The file's text with `set` written over `text`: every `VICTORY_` line
/// kept except those whose key is set here, then the sets, under the menus'
/// own header.
fn merge(text: &str, set: &[(&'static str, String)]) -> String {
    let mut kept: Vec<(String, String)> = text
        .lines()
        .filter_map(|l| l.split_once('=').map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned())))
        .filter(|(k, _)| k.starts_with("VICTORY_"))
        .collect();
    for (var, value) in set {
        kept.retain(|(k, _)| k != var);
        kept.push(((*var).to_owned(), value.clone()));
    }
    let mut out = String::from(
        "# Saved by the settings menus (F1 and the game's own); applied over the play settings at every start (an empty value: unset).\r\n",
    );
    for (k, v) in &kept {
        out.push_str(&format!("{k}={v}\r\n"));
    }
    out
}

/// Writes `set` over the settings file ([`merge`]): the file a start reads,
/// the same one the F1 menu writes. The answer is the file written;
/// `Ok(None)`: no folder for it is known in this start.
pub(crate) fn save(set: &[(&'static str, String)]) -> Result<Option<std::path::PathBuf>, std::io::Error> {
    let Some(path) = settings_file() else {
        return Ok(None);
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let was = std::fs::read_to_string(&path).unwrap_or_default();
    std::fs::write(&path, merge(&was, set))?;
    Ok(Some(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The values start as the environment has them and change as `set`
    /// says.
    #[test]
    fn values_start_from_the_environment_and_change() {
        let _shared = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(value(FRAMEGEN), std::env::var(FRAMEGEN).unwrap_or_default());
        let was = value(FG_TYPE);
        set(FG_TYPE, "fsr");
        assert_eq!(value(FG_TYPE), "fsr");
        assert!(holds(FG_TYPE, "fsr") && !holds(FG_TYPE, "dlss"));
        set(FG_TYPE, &was);
        assert_eq!(value(FG_TYPE), was);
        // A setting no menu shares holds nothing.
        assert!(holds("VICTORY_NOT_SHARED", "") && !holds("VICTORY_NOT_SHARED", "1"));
    }

    /// The merged file keeps every other `VICTORY_` line, replaces the sets
    /// (each once) and carries the menus' own header.
    #[test]
    fn the_merge_keeps_the_rest_and_replaces_the_sets() {
        let set = [(FRAMEGEN, "0".to_owned())];
        assert_eq!(
            merge("", &set),
            "# Saved by the settings menus (F1 and the game's own); applied over the play settings at every start (an empty value: unset).\r\nVICTORY_MENU_FRAMEGEN=0\r\n"
        );
        let text = merge(
            "# mine\r\nVICTORY_MENU_FRAMEGEN=2\r\nother = 7\r\nVICTORY_MENU_FG_TYPE=auto\r\nVICTORY_DLSS_PRESET=j\r\n",
            &[(FRAMEGEN, "6".to_owned()), (DLSS_PRESET, "k".to_owned())],
        );
        assert!(text.starts_with('#'), "the menus' header");
        assert!(text.contains("VICTORY_MENU_FRAMEGEN=6\r\n"), "{text}");
        assert_eq!(text.matches("VICTORY_MENU_FRAMEGEN=").count(), 1, "a set twice is replaced");
        assert!(text.contains("VICTORY_DLSS_PRESET=k\r\n"), "{text}");
        assert!(text.contains("VICTORY_MENU_FG_TYPE=auto\r\n"), "an untouched line is kept");
        assert!(!text.contains("other") && !text.contains("# mine"), "only VICTORY_ lines, under the menus' header");
    }
}
