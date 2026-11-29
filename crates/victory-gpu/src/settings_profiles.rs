//! Named snapshots of F1 settings, separate from game saves and shader caches.
//! Only keys supplied by the menu are accepted. Profiles cannot set launcher
//! commands or paths. Files are staged beside their destination before replacement;
//! a failed write must not truncate the active settings or an existing profile.

use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

const HEADER: &str = "# VIctory F1 settings profile v1";
const LIMIT: u64 = 64 * 1024;
pub(crate) const NAME_LIMIT: usize = 32;

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn name_key(name: &str) -> io::Result<String> {
    if name.is_empty() || name.len() > NAME_LIMIT || name.trim() != name
        || !name.bytes().all(|c| c.is_ascii_alphanumeric() || b" _-".contains(&c))
    {
        return Err(invalid("use 1-32 letters, numbers, spaces, hyphens or underscores"));
    }
    let name = name.to_ascii_uppercase();
    if matches!(name.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (name.len() == 4 && (name.starts_with("COM") || name.starts_with("LPT"))
            && matches!(name.as_bytes()[3], b'1'..=b'9'))
    {
        return Err(invalid("this name is reserved by Windows"));
    }
    Ok(name)
}

fn read_text(path: &Path) -> io::Result<String> {
    if !std::fs::symlink_metadata(path)?.file_type().is_file() {
        return Err(invalid("not a regular settings file"));
    }
    let mut text = String::new();
    std::fs::File::open(path)?.take(LIMIT + 1).read_to_string(&mut text)?;
    if text.len() as u64 > LIMIT {
        return Err(invalid("settings file exceeds 64 KiB"));
    }
    Ok(text)
}

fn staged(path: &Path, text: &str) -> io::Result<tempfile::NamedTempFile> {
    let parent = path.parent().ok_or_else(|| invalid("settings file has no parent"))?;
    std::fs::create_dir_all(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(text.as_bytes())?;
    file.as_file().sync_all()?;
    Ok(file)
}

fn replace(path: &Path, text: &str) -> io::Result<()> {
    staged(path, text)?.persist(path).map_err(|e| e.error)?;
    Ok(())
}

fn snapshot(values: &[(String, String)]) -> io::Result<String> {
    let mut out = format!("{HEADER}\n");
    for (key, value) in values {
        if !key.starts_with("VICTORY_") || key.bytes().any(|c| !c.is_ascii_uppercase() && !c.is_ascii_digit() && c != b'_')
            || value.chars().any(char::is_control)
        {
            return Err(invalid("invalid setting"));
        }
        out.push_str(&format!("{key}={value}\n"));
    }
    if out.len() as u64 > LIMIT {
        return Err(invalid("profile exceeds 64 KiB"));
    }
    Ok(out)
}

fn parse(text: &str, current: &[(String, String)]) -> io::Result<Vec<(String, String)>> {
    let mut lines = text.lines();
    if lines.next() != Some(HEADER) {
        return Err(invalid("not a VIctory settings profile"));
    }
    let mut changes = BTreeMap::new();
    for line in lines {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = line.split_once('=').ok_or_else(|| invalid("malformed profile setting"))?;
        if !current.iter().any(|(k, _)| k == key) || value.chars().any(char::is_control)
            || changes.insert(key, value).is_some()
        {
            return Err(invalid("unknown, repeated or invalid profile setting"));
        }
    }
    if changes.is_empty() {
        return Err(invalid("profile has no settings"));
    }
    Ok(current.iter().map(|(key, value)| {
        (key.clone(), changes.get(key.as_str()).copied().unwrap_or(value).to_owned())
    }).collect())
}

/// Keep non-menu settings and comments (normalising line endings). Replace all menu
/// keys (including duplicate lines), so an old value cannot override the profile.
fn merge(text: &str, values: &[(String, String)]) -> String {
    let mut out = String::new();
    for line in text.lines() {
        if line.split_once('=').is_some_and(|(key, _)| values.iter().any(|(k, _)| k == key.trim())) {
            continue;
        }
        out.push_str(line);
        out.push_str("\r\n");
    }
    for (key, value) in values {
        out.push_str(&format!("{key}={value}\r\n"));
    }
    out
}

pub(crate) struct Store {
    settings: PathBuf,
    directory: PathBuf,
}

impl Store {
    pub(crate) fn new(settings: PathBuf) -> io::Result<Self> {
        let mut directory = settings.file_name().ok_or_else(|| invalid("settings file has no name"))?.to_os_string();
        directory.push(".profiles");
        let directory = settings.with_file_name(directory);
        Ok(Self { settings, directory })
    }

    pub(crate) fn names(&self) -> io::Result<Vec<String>> {
        let entries = match std::fs::read_dir(&self.directory) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let mut names = Vec::new();
        for entry in entries {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("txt") {
                continue;
            }
            if let Some(name) = path.file_stem().and_then(|s| s.to_str())
                && let Ok(key) = name_key(name)
                && key == name
            {
                names.push(key);
            }
        }
        names.sort();
        Ok(names)
    }

    pub(crate) fn save_new(&self, name: &str, values: &[(String, String)]) -> io::Result<()> {
        let path = self.directory.join(format!("{}.txt", name_key(name)?));
        let text = snapshot(values)?;
        staged(&path, &text)?.persist_noclobber(path).map_err(|e| e.error)?;
        Ok(())
    }

    pub(crate) fn load(&self, name: &str, current: &[(String, String)]) -> io::Result<Vec<(String, String)>> {
        let path = self.directory.join(format!("{}.txt", name_key(name)?));
        let next = parse(&read_text(&path)?, current)?;
        self.apply(&next, Some(current))?;
        Ok(next)
    }

    pub(crate) fn restore(&self, current: &[(String, String)]) -> io::Result<Vec<(String, String)>> {
        let next = parse(&read_text(&self.directory.join(".previous"))?, current)?;
        self.apply(&next, None)?;
        Ok(next)
    }

    fn apply(&self, next: &[(String, String)], previous: Option<&[(String, String)]>) -> io::Result<()> {
        let existing = match read_text(&self.settings) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e),
        };
        // Stage the active file before touching the recovery snapshot. If its
        // final replacement fails, the active file stays intact and .previous
        // still records the values that were active before this attempt.
        let merged = merge(&existing, next);
        if merged.len() as u64 > LIMIT {
            return Err(invalid("merged settings exceed 64 KiB"));
        }
        let pending = staged(&self.settings, &merged)?;
        if let Some(previous) = previous {
            replace(&self.directory.join(".previous"), &snapshot(previous)?)?;
        }
        pending.persist(&self.settings).map_err(|e| e.error)?;
        Ok(())
    }
}

/// ASCII names keep file naming predictable on Windows in every UI language.
/// Held keys are sampled
/// on entry, so the Enter which opened the editor cannot also submit it.
pub(crate) struct NameEntry {
    pub(crate) text: String,
    held: [bool; 256],
}

impl NameEntry {
    pub(crate) fn new(held: [bool; 256]) -> Self {
        Self { text: String::new(), held }
    }

    pub(crate) fn capture(&mut self, now: [bool; 256]) -> bool {
        let before = self.text.clone();
        for vk in 0..now.len() {
            if !now[vk] || self.held[vk] {
                continue;
            }
            if vk == 8 {
                self.text.pop();
                continue;
            }
            let c = match vk {
                0x30..=0x39 | 0x41..=0x5a => Some(vk as u8 as char),
                0x20 => Some(' '),
                0xbd => Some(if now[0x10] { '_' } else { '-' }),
                _ => None,
            };
            if let Some(c) = c && self.text.len() < NAME_LIMIT {
                self.text.push(c);
            }
        }
        self.held = now;
        self.text != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(value: &str) -> Vec<(String, String)> {
        vec![("VICTORY_MENU_DLSS".into(), value.into()), ("VICTORY_MENU_FRAMEGEN".into(), "2".into())]
    }

    #[test]
    fn saves_named_profiles_without_overwriting_existing_ones() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().join("settings.txt")).unwrap();
        store.save_new("daily", &values("quality")).unwrap();
        assert_eq!(store.names().unwrap(), ["DAILY"]);
        assert_eq!(store.save_new("DAILY", &values("off")).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert!(!store.settings.exists());
        let saved = read_text(&store.directory.join("DAILY.txt")).unwrap();
        assert!(saved.contains("VICTORY_MENU_DLSS=quality"));
    }

    #[test]
    fn loading_preserves_unrelated_settings_and_restores_the_previous_values() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().join("settings.txt")).unwrap();
        let original = "# keep this comment\nVICTORY_OTHER=custom\nVICTORY_MENU_DLSS=quality\nVICTORY_MENU_DLSS=off\n";
        std::fs::write(&store.settings, original).unwrap();
        store.save_new("test", &values("performance")).unwrap();
        let next = store.load("test", &values("quality")).unwrap();
        assert_eq!(next, values("performance"));
        let saved = read_text(&store.settings).unwrap();
        assert!(saved.contains("# keep this comment\r\nVICTORY_OTHER=custom\r\n"));
        assert_eq!(saved.matches("VICTORY_MENU_DLSS=").count(), 1);
        assert_eq!(store.restore(&next).unwrap(), values("quality"));
        assert!(read_text(&store.settings).unwrap().contains("VICTORY_MENU_DLSS=quality"));
        assert_eq!(store.names().unwrap(), ["TEST"]); // .previous is never a named profile.
    }

    #[test]
    fn language_round_trips_and_older_profiles_keep_the_current_language() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().join("settings.txt")).unwrap();
        let mut english = values("quality");
        english.push(("VICTORY_UI_LANGUAGE".to_owned(), "en".to_owned()));
        let mut chinese = english.clone();
        chinese.last_mut().unwrap().1 = "zh-CN".to_owned();
        store.save_new("chinese", &chinese).unwrap();
        assert_eq!(store.load("chinese", &english).unwrap(), chinese);
        assert_eq!(store.restore(&chinese).unwrap(), english);
        store.save_new("legacy", &values("off")).unwrap();
        let next = store.load("legacy", &chinese).unwrap();
        assert_eq!(next[0].1, "off");
        assert_eq!(next.last().unwrap().1, "zh-CN");
        assert_eq!(store.restore(&next).unwrap(), chinese);
    }

    #[test]
    fn partial_profiles_keep_newer_settings_and_empty_values_unset() {
        let current = values("quality");
        let next = parse(&format!("{HEADER}\nVICTORY_MENU_DLSS=\n"), &current).unwrap();
        assert_eq!(next[0].1, "");
        assert_eq!(next[1].1, "2");
    }

    #[test]
    fn malformed_profiles_cannot_change_the_active_settings() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().join("settings.txt")).unwrap();
        std::fs::create_dir(&store.directory).unwrap();
        for text in [
            "not a profile".to_owned(),
            format!("{HEADER}\nVICTORY_MENU_PLAY=bad\n"),
            format!("{HEADER}\nVICTORY_MENU_DLSS=off\nVICTORY_MENU_DLSS=quality\n"),
            format!("{HEADER}\nbroken\n"),
            HEADER.to_owned(),
            "x".repeat(LIMIT as usize + 1),
        ] {
            std::fs::write(store.directory.join("BAD.txt"), text).unwrap();
            std::fs::write(&store.settings, "original").unwrap();
            assert!(store.load("bad", &values("quality")).is_err());
            assert_eq!(read_text(&store.settings).unwrap(), "original");
            assert!(!store.directory.join(".previous").exists());
        }
    }

    #[test]
    fn names_cannot_escape_the_store_or_use_windows_device_names() {
        for name in ["", "..", "../test", r"C:\test", "a/b", "CON", "nul", "LPT1", "COM9", " x", "x "] {
            assert!(name_key(name).is_err(), "{name}");
        }
        assert!(name_key(&"x".repeat(NAME_LIMIT + 1)).is_err());
        assert_eq!(name_key("Test 1-a_b").unwrap(), "TEST 1-A_B");
    }

    #[test]
    fn missing_profile_or_backup_does_not_create_settings() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().join("settings.txt")).unwrap();
        assert!(store.load("missing", &values("quality")).is_err());
        assert!(store.restore(&values("quality")).is_err());
        assert!(!store.settings.exists());
        assert!(store.names().unwrap().is_empty());
    }

    #[test]
    fn failed_backup_or_unreadable_active_file_leaves_active_settings_intact() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().join("settings.txt")).unwrap();
        store.save_new("daily", &values("off")).unwrap();
        std::fs::write(&store.settings, "original").unwrap();
        std::fs::create_dir(store.directory.join(".previous")).unwrap();
        assert!(store.load("daily", &values("quality")).is_err());
        assert_eq!(read_text(&store.settings).unwrap(), "original");
        std::fs::remove_file(&store.settings).unwrap();
        std::fs::create_dir(&store.settings).unwrap();
        assert!(store.load("daily", &values("quality")).is_err());
        assert!(store.settings.is_dir());
    }

    #[test]
    fn an_oversized_merge_preserves_the_active_file_and_recovery_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().join("settings.txt")).unwrap();
        store.save_new("daily", &values("quality")).unwrap();
        let original = format!("#{}", "x".repeat(LIMIT as usize - 1));
        std::fs::write(&store.settings, &original).unwrap();
        assert!(store.load("daily", &values("off")).is_err());
        assert_eq!(read_text(&store.settings).unwrap(), original);
        assert!(!store.directory.join(".previous").exists());
    }

    #[test]
    fn each_settings_file_has_its_own_store() {
        let dir = tempfile::tempdir().unwrap();
        let a = Store::new(dir.path().join("a.txt")).unwrap();
        let b = Store::new(dir.path().join("b.txt")).unwrap();
        a.save_new("daily", &values("quality")).unwrap();
        assert!(b.names().unwrap().is_empty());
    }

    #[test]
    fn name_editor_debounces_limits_and_deletes_ascii_input() {
        let mut held = [false; 256];
        held[0x41] = true;
        let mut entry = NameEntry::new(held);
        assert!(!entry.capture(held));
        entry.capture([false; 256]);
        assert!(entry.capture(held));
        assert_eq!(entry.text, "A");
        assert!(!entry.capture(held));
        held[0x41] = false;
        held[8] = true;
        entry.capture(held);
        assert!(entry.text.is_empty());
        entry.text = "A".repeat(NAME_LIMIT);
        held[8] = false;
        held[0x42] = true;
        assert!(!entry.capture(held));
    }
}
