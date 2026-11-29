//! User-interface language selection and messages for VIctory's own overlay.
//!
//! This never changes the title's locale.  It covers only strings drawn or
//! printed by this project: the F1 settings menu, F2 performance advisor, F3
//! statistics panel and start notices.
//!
//! English is the source language and the fallback.  A built-in Simplified
//! Chinese catalog lives beside this file.  Additional catalogs are TOML
//! files named after their BCP-47 language tag in
//! `%LOCALAPPDATA%\victory\ui-locales`, or in `VICTORY_HOME\ui-locales`.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{OnceLock, RwLock};

use serde::Deserialize;

use crate::config::home_override;

const BUILTIN_ZH_CN: &str = include_str!("../locales/zh-CN.toml");

/// The source language and fallback.
pub const ENGLISH: &str = "en";
/// The built-in translated language.
pub const SIMPLIFIED_CHINESE: &str = "zh-CN";

#[derive(Debug, Deserialize)]
struct CatalogFile {
    name: String,
    #[serde(default)]
    messages: BTreeMap<String, String>,
}

#[derive(Debug)]
struct Catalog {
    name: String,
    messages: BTreeMap<String, String>,
}

#[derive(Debug, Default)]
struct Cache {
    code: String,
    catalog: Option<Catalog>,
}

fn cache() -> &'static RwLock<Cache> {
    static CACHE: OnceLock<RwLock<Cache>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(Cache::default()))
}

thread_local! {
    /// A language used only by this thread, for deterministic tests and
    /// previews.  Normal UI work leaves it empty and reads the setting.
    static LANGUAGE_OVERRIDE: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Runs `f` with a fixed UI language on this thread.  This does not alter the
/// user's setting or affect other threads.  Nested calls restore the previous
/// language when they return.
pub fn with_language<T>(code: &str, f: impl FnOnce() -> T) -> T {
    LANGUAGE_OVERRIDE.with(|languages| languages.borrow_mut().push(normalize(code)));
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            LANGUAGE_OVERRIDE.with(|languages| {
                languages.borrow_mut().pop();
            });
        }
    }
    let _restore = Restore;
    f()
}

/// The language selected in this process.  An unset value keeps English for
/// existing installations; `VICTORY_UI_LANGUAGE=auto` follows Windows' user
/// locale.  An empty or unknown value falls back to English so a malformed
/// setting cannot make the overlay unusable.
pub fn language() -> String {
    if let Some(code) = LANGUAGE_OVERRIDE.with(|languages| languages.borrow().last().cloned()) {
        return code;
    }
    // An unset setting keeps the historical English UI.  AUTO is an explicit
    // choice and follows Windows; this avoids surprising existing users.
    let requested = requested_language();
    if requested == "auto" { system_language() } else { requested }
}

/// The language requested without following the system locale.  Used by the
/// F1 selector, which displays AUTO separately.
pub fn requested_language() -> String {
    requested_value(std::env::var("VICTORY_UI_LANGUAGE").ok().as_deref())
}

fn requested_value(value: Option<&str>) -> String {
    match value.map(str::trim) {
        None | Some("") => ENGLISH.to_owned(),
        Some(code) if code.eq_ignore_ascii_case("auto") => "auto".to_owned(),
        Some(code) => normalize(code),
    }
}

/// Translates an English source string.  Unknown strings and the English
/// language return the source unchanged; this is why adding a new message
/// does not require every catalog to be complete at once.
pub fn tr(source: &str) -> Cow<'_, str> {
    let code = language();
    if code == ENGLISH {
        return Cow::Borrowed(source);
    }
    with_catalog(&code, |catalog| {
        catalog
            .and_then(|c| c.messages.get(source))
            .map_or(Cow::Borrowed(source), |s| Cow::Owned(s.clone()))
    })
}

/// A translation when one exists, or `None` when the current language and
/// source are the same.  UI code uses this for optional, multi-line help
/// texts that are wrapped after translation instead of kept as English line
/// breaks.
pub fn translated(source: &str) -> Option<String> {
    let code = language();
    if code == ENGLISH {
        return None;
    }
    with_catalog(&code, |catalog| {
        catalog.and_then(|c| c.messages.get(source)).cloned()
    })
}

/// The display name of a language tag (`zh-CN`, `ja-JP`, ...), for the F1
/// language selector.  Unknown installed catalogs show their tag.
pub fn language_name(code: &str) -> String {
    if code == ENGLISH || code.eq_ignore_ascii_case("en-US") {
        return "ENGLISH".to_owned();
    }
    let normalized = normalize(code);
    with_catalog(&normalized, |catalog| {
        catalog.map_or_else(|| normalized.clone(), |c| c.name.clone())
    })
}

/// Languages available from the built-in catalog and the user's catalog
/// directory.  The first entry is AUTO, followed by English, then TOML files
/// in lexical order.  Names are returned as display strings and persisted
/// codes.
pub fn languages() -> Vec<(String, String)> {
    let mut out = vec![
        ("auto".to_owned(), tr("AUTO").into_owned()),
        (ENGLISH.to_owned(), language_name(ENGLISH)),
    ];
    for (code, name) in installed_languages() {
        if code == ENGLISH {
            continue;
        }
        out.push((code, name));
    }
    out
}

/// Replaces named `{placeholders}` in a translated message.  Keeping the
/// placeholders explicit lets languages reorder them naturally.
pub fn format(source: &str, values: &[(&str, &str)]) -> String {
    let mut out = tr(source).into_owned();
    for (name, value) in values {
        out = out.replace(&format!("{{{name}}}"), value);
    }
    out
}

/// Width in the overlay's single-character cells.  CJK, full-width forms and
/// emoji occupy two cells; combining marks and zero-width characters occupy
/// none.  The same function drives line wrapping and the menu column layout.
pub fn display_width(text: &str) -> usize {
    text.chars().map(char_width).sum()
}

/// Number of cells used by one character.
pub fn char_width(c: char) -> usize {
    use unicode_width::UnicodeWidthChar;
    c.width().unwrap_or(0)
}

/// Pads `text` on the right to `columns` display cells.  Text that is already
/// too wide is not truncated here; callers keep the destructive truncation
/// close to the widget that owns the limit.
pub fn pad_to_width(text: &str, columns: usize) -> String {
    let width = display_width(text);
    let mut out = text.to_owned();
    out.extend(std::iter::repeat_n(' ', columns.saturating_sub(width)));
    out
}

/// Truncates to at most `columns` display cells, never splitting a character
/// and marking the cut with an ASCII ellipsis when room permits.
pub fn truncate_to_width(text: &str, columns: usize) -> String {
    if display_width(text) <= columns {
        return text.to_owned();
    }
    if columns == 0 {
        return String::new();
    }
    let mut out = String::new();
    let mut width = 0;
    for c in text.chars() {
        let w = char_width(c);
        if width + w > columns {
            break;
        }
        out.push(c);
        width += w;
    }
    if columns >= 3 {
        while display_width(&out) + 3 > columns {
            out.pop();
        }
        out.push_str("...");
    }
    out
}

/// Wraps translated prose to `columns` display cells.  ASCII words stay
/// whole when possible; CJK text may break between characters.  More than
/// `lines` rows are joined into the last row with a space rather than hidden.
pub fn wrap_to_width(text: &str, columns: usize, lines: usize) -> Vec<String> {
    if text.is_empty() || columns == 0 || lines == 0 {
        return vec![String::new()];
    }
    let mut out: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut width = 0;
    for word in text.split_whitespace() {
        let word_width = display_width(word);
        let needed = if current.is_empty() {
            word_width
        } else {
            width + 1 + word_width
        };
        if !current.is_empty() && needed > columns {
            out.push(std::mem::take(&mut current));
            width = 0;
        }
        if word_width > columns {
            for c in word.chars() {
                let cw = char_width(c);
                if width + cw > columns && !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                    width = 0;
                }
                current.push(c);
                width += cw;
            }
        } else {
            if !current.is_empty() {
                current.push(' ');
                width += 1;
            }
            current.push_str(word);
            width += word_width;
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    if out.len() > lines {
        let tail = out.split_off(lines - 1).join(" ");
        out.push(truncate_to_width(&tail, columns));
    }
    out.resize(lines, String::new());
    out
}

/// An installed language's `(code, name)`, built-ins first.  Duplicate tags
/// prefer the user's file, which allows translation fixes without a rebuild.
pub fn installed_languages() -> Vec<(String, String)> {
    installed_languages_from(&catalog_dirs())
}

fn installed_languages_from(dirs: &[PathBuf]) -> Vec<(String, String)> {
    let mut by_code = BTreeMap::new();
    by_code.insert(
        SIMPLIFIED_CHINESE.to_owned(),
        parse_catalog(BUILTIN_ZH_CN).map_or_else(|_| SIMPLIFIED_CHINESE.to_owned(), |c| c.name),
    );
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path
                .extension()
                .and_then(|e| e.to_str())
                .is_none_or(|e| !e.eq_ignore_ascii_case("toml"))
            {
                continue;
            }
            let Some(code) = path.file_stem().and_then(|s| s.to_str()).map(normalize) else {
                continue;
            };
            if let Ok(text) = std::fs::read_to_string(&path)
                && let Ok(catalog) = parse_catalog(&text)
                && catalog.is_valid()
            {
                by_code.insert(code, catalog.name);
            }
        }
    }
    by_code.into_iter().collect()
}

fn with_catalog<T>(code: &str, f: impl FnOnce(Option<&Catalog>) -> T) -> T {
    {
        let cached = cache().read().unwrap_or_else(|e| e.into_inner());
        if cached.code == code {
            return f(cached.catalog.as_ref());
        }
    }
    let catalog = load_catalog(code);
    let mut cached = cache().write().unwrap_or_else(|e| e.into_inner());
    cached.code = code.to_owned();
    cached.catalog = catalog;
    f(cached.catalog.as_ref())
}

fn load_catalog(code: &str) -> Option<Catalog> {
    load_catalog_from(&catalog_dirs(), code)
}

fn load_catalog_from(dirs: &[PathBuf], code: &str) -> Option<Catalog> {
    let code = normalize(code);
    for dir in dirs {
        let Some(path) = catalog_file(dir, &code) else {
            continue;
        };
        if let Ok(text) = std::fs::read_to_string(&path)
            && let Ok(catalog) = parse_catalog(&text)
            && catalog.is_valid()
        {
            return Some(catalog);
        }
    }
    if code == SIMPLIFIED_CHINESE || code == "zh-Hans" || code.starts_with("zh-Hans-") {
        return parse_catalog(BUILTIN_ZH_CN).ok().filter(Catalog::is_valid);
    }
    None
}

/// Finds a catalog by comparing normalized file stems, so `zh-tw.toml` is
/// still found on case-sensitive filesystems after the menu stores `zh-TW`.
fn catalog_file(dir: &std::path::Path, code: &str) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| {
            path.extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("toml"))
                && path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .is_some_and(|stem| normalize(stem) == code)
        })
}

fn parse_catalog(text: &str) -> Result<Catalog, toml::de::Error> {
    let parsed: CatalogFile = toml::from_str(text)?;
    Ok(Catalog {
        name: parsed.name,
        messages: parsed.messages,
    })
}

impl Catalog {
    /// A malformed community catalog falls back to English as a whole, rather
    /// than substituting half a sentence or dropping a numeric placeholder.
    fn is_valid(&self) -> bool {
        !self.name.trim().is_empty()
            && self.messages.iter().all(|(source, translated)| {
                !source.is_empty()
                    && !translated.is_empty()
                    && placeholders(source) == placeholders(translated)
            })
    }
}

fn placeholders(text: &str) -> BTreeMap<&str, usize> {
    let mut out = BTreeMap::new();
    for part in text.split('{').skip(1) {
        if let Some((name, _)) = part.split_once('}') {
            *out.entry(name).or_insert(0) += 1;
        }
    }
    out
}

fn catalog_dirs() -> Vec<PathBuf> {
    if let Some(home) = home_override() {
        return vec![home.join("ui-locales")];
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_DATA_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")));
    base.map(|base| vec![base.join("victory").join("ui-locales")])
        .unwrap_or_default()
}

fn normalize(code: &str) -> String {
    let source = code.trim().replace('_', "-");
    let parts: Vec<&str> = source.split('-').collect();
    if parts.is_empty()
        || parts.len() > 8
        || parts.iter().any(|part| {
            part.is_empty()
                || part.len() > 8
                || !part.bytes().all(|byte| byte.is_ascii_alphanumeric())
        })
    {
        return ENGLISH.to_owned();
    }

    let language = parts[0].to_ascii_lowercase();
    if language == ENGLISH {
        return ENGLISH.to_owned();
    }
    let mut normalized = language;
    for part in parts.iter().skip(1) {
        let canonical = if part.len() == 4 && part.bytes().all(|byte| byte.is_ascii_alphabetic()) {
            format!(
                "{}{}",
                part.as_bytes()[0].to_ascii_uppercase() as char,
                part[1..].to_ascii_lowercase()
            )
        } else if (part.len() == 2 && part.bytes().all(|byte| byte.is_ascii_alphabetic()))
            || (part.len() == 3 && part.bytes().all(|byte| byte.is_ascii_digit()))
        {
            part.to_ascii_uppercase()
        } else {
            // Variants and extension subtags are conventionally lowercase.
            part.to_ascii_lowercase()
        };
        normalized.push('-');
        normalized.push_str(&canonical);
    }
    if normalized == "zh" {
        SIMPLIFIED_CHINESE.to_owned()
    } else {
        normalized
    }
}

#[cfg(windows)]
fn system_language() -> String {
    use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;

    let mut name = [0u16; 85];
    // SAFETY: a writable buffer of the documented maximum length.
    let len = unsafe { GetUserDefaultLocaleName(name.as_mut_ptr(), name.len() as i32) };
    if len == 0 {
        return ENGLISH.to_owned();
    }
    let end = usize::try_from(len - 1).unwrap_or(0).min(name.len());
    normalize(&String::from_utf16_lossy(&name[..end]))
}

#[cfg(not(windows))]
fn system_language() -> String {
    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(value) = std::env::var(key) {
            let code = value.split('.').next().unwrap_or(&value);
            if !code.is_empty() && code != "C" && code != "POSIX" {
                return normalize(code);
            }
        }
    }
    ENGLISH.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absent_or_empty_preference_keeps_english_not_system_locale() {
        for value in [None, Some(""), Some("  "), Some("en"), Some("en-US")] {
            assert_eq!(requested_value(value), ENGLISH);
        }
        assert_eq!(requested_value(Some("auto")), "auto");
        assert_eq!(requested_value(Some("AUTO")), "auto");
        assert_eq!(requested_value(Some("zh_CN")), SIMPLIFIED_CHINESE);
    }

    #[test]
    fn built_in_catalog_has_the_expected_shape() {
        let catalog = parse_catalog(BUILTIN_ZH_CN).expect("built-in catalog parses");
        assert_eq!(catalog.name, "简体中文");
        assert!(catalog.messages.contains_key("SETTINGS"));
        assert!(catalog.messages.keys().all(|k| !k.is_empty()));
        assert!(catalog.messages.values().all(|v| !v.is_empty()));
        assert!(catalog.is_valid());
    }

    #[test]
    fn width_is_used_by_layout_not_utf8_bytes() {
        assert_eq!(display_width("PERFORMANCE"), 11);
        assert_eq!(display_width("性能"), 4);
        assert_eq!(pad_to_width("性能", 10), "性能      ");
        assert_eq!(truncate_to_width("性能设置", 5), "性...");
    }

    #[test]
    fn placeholders_can_reorder() {
        assert_eq!(format("FPS {fps}", &[("fps", "20.0")]), "FPS 20.0");
    }

    #[test]
    fn tags_and_wrapping_are_stable() {
        assert_eq!(normalize("zh_CN"), SIMPLIFIED_CHINESE);
        assert_eq!(normalize("en-US"), ENGLISH);
        assert_eq!(normalize("ja_jp"), "ja-JP");
        assert_eq!(
            wrap_to_width("性能设置和显示", 6, 3),
            ["性能设", "置和显", "示"]
        );
    }

    #[test]
    fn tags_preserve_scripts_and_reject_paths() {
        assert_eq!(normalize("zh_TW"), "zh-TW");
        assert_eq!(normalize("zh-Hant-hk"), "zh-Hant-HK");
        assert_eq!(normalize("../../outside"), ENGLISH);
        assert_eq!(normalize("C:\\outside"), ENGLISH);
    }

    #[test]
    fn user_catalogs_are_discovered_and_read() {
        let dir = tempfile::tempdir().unwrap();
        let catalog = dir.path().join("fr-FR.toml");
        std::fs::write(
            &catalog,
            "name = \"Français\"\n[messages]\n\"SETTINGS\" = \"PARAMÈTRES\"\n",
        )
        .unwrap();
        let found = installed_languages_from(&[dir.path().to_path_buf()]);
        assert!(
            found
                .iter()
                .any(|(code, name)| code == "fr-FR" && name == "Français"),
            "{found:?}"
        );
        let loaded = load_catalog_from(&[dir.path().to_path_buf()], "fr-FR").expect("user catalog");
        assert_eq!(
            loaded.messages.get("SETTINGS").map(String::as_str),
            Some("PARAMÈTRES")
        );

        std::fs::write(
            &catalog,
            "name = \"Broken\"\n[messages]\n\"FPS {fps}\" = \"IPS\"\n",
        )
        .unwrap();
        assert!(load_catalog_from(&[dir.path().to_path_buf()], "fr-FR").is_none());
    }

    #[test]
    fn traditional_chinese_catalog_is_not_replaced_by_the_built_in_one() {
        let dir = tempfile::tempdir().unwrap();
        let catalog = dir.path().join("zh-tw.toml");
        std::fs::write(
            &catalog,
            "name = \"Traditional Chinese\"\n[messages]\n\"SETTINGS\" = \"TRADITIONAL SETTINGS\"\n",
        )
        .unwrap();
        let found = installed_languages_from(&[dir.path().to_path_buf()]);
        assert!(
            found
                .iter()
                .any(|(code, name)| code == "zh-TW" && name == "Traditional Chinese"),
            "{found:?}"
        );
        let loaded =
            load_catalog_from(&[dir.path().to_path_buf()], "zh_TW").expect("Traditional catalog");
        assert_eq!(
            loaded.messages.get("SETTINGS").map(String::as_str),
            Some("TRADITIONAL SETTINGS")
        );
    }

    #[test]
    fn simplified_script_tags_use_the_built_in_catalog_only() {
        assert!(load_catalog_from(&[], "zh-Hans-CN").is_some());
        assert!(load_catalog_from(&[], "zh-Hant-HK").is_none());
    }

    #[test]
    fn profile_and_paging_messages_are_translated_with_safe_placeholders() {
        with_language("zh-CN", || {
            for key in [
                "SETTINGS PROFILES (SAVE, LOAD, RESTORE)",
                "SETTINGS PROFILES",
                "SAVE NEW SETTINGS PROFILE",
                "TYPE A NAME  BACKSPACE ERASES  ENTER SAVES  ESC CANCELS",
                "UP/DOWN PICK  ENTER SELECTS  ESC GOES BACK",
                "> NAME: {name}_",
                "  {count} / {limit} CHARACTERS",
                "  LETTERS, NUMBERS, SPACES, HYPHENS AND UNDERSCORES",
                "  EXISTING NAMES ARE NEVER OVERWRITTEN",
                "SAVE CURRENT AS A NEW PROFILE",
                "RESTORE SETTINGS FROM BEFORE THE LAST LOAD",
                "LOAD: {name}",
                "SAVED PROFILE: {name}",
                "ENTER AGAIN: LOAD PROFILE; RESTART FOR NON-LIVE SETTINGS",
                "ENTER AGAIN: RESTORE THE SETTINGS FROM BEFORE THE LOAD",
                "COULD NOT OPEN THE SETTINGS PROFILES",
                "NAME EXISTS. CHOOSE ANOTHER NAME",
                "INVALID NAME: USE 1-32 LETTERS, NUMBERS, SPACES, - OR _",
                "COULD NOT SAVE THE PROFILE. CURRENT SETTINGS ARE KEPT",
                "RESTORED. RESTART FOR NON-LIVE SETTINGS",
                "LOADED. RESTART FOR NON-LIVE SETTINGS",
                "NO PREVIOUS SETTINGS TO RESTORE",
                "COULD NOT LOAD SETTINGS. CURRENT SETTINGS ARE KEPT",
                "PAGE {page}/{pages}   PGUP/PGDN PAGE   HOME/END FIRST/LAST",
                "about:PROFILES",
            ] {
                let translated = translated(key).expect("built-in profile/navigation translation");
                assert_ne!(translated, key);
            }
            assert_eq!(format("LOAD: {name}", &[("name", "DAILY")]), "加载：DAILY");
            assert_eq!(format("SAVED PROFILE: {name}", &[("name", "DAILY")]), "已保存方案：DAILY");
            let page = format("PAGE {page}/{pages}   PGUP/PGDN PAGE   HOME/END FIRST/LAST", &[("page", "3"), ("pages", "3")]);
            assert!(page.starts_with("第 3/3 页"));
            assert!(display_width(&page) <= 60);
        });
    }

    #[test]
    fn thread_language_override_drives_translation_without_changing_environment() {
        with_language(SIMPLIFIED_CHINESE, || {
            assert_eq!(tr("SETTINGS").as_ref(), "设置");
            assert_eq!(tr("UNKNOWN MESSAGE").as_ref(), "UNKNOWN MESSAGE");
        });
        assert_ne!(tr("SETTINGS").as_ref(), "设置");
    }
}
