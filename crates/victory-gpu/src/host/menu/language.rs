use std::path::Path;
use std::sync::OnceLock;

use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};

use super::locales::CATALOG;

pub(super) const SETTING: &str = "VICTORY_UI_LANGUAGE";
pub(super) const VALUES: &[(&str, &str)] = &[
    ("auto", "WINDOWS (AUTO)"),
    ("en", "ENGLISH"),
    ("zh-CN", "SIMPLIFIED CHINESE"),
    ("es", "SPANISH"),
    ("de", "GERMAN"),
    ("ru", "RUSSIAN"),
    ("hi", "HINDI"),
    ("fr", "FRENCH"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Language {
    English,
    Chinese,
    Spanish,
    German,
    Russian,
    Hindi,
    French,
}

impl Language {
    fn from_tag(tag: &str) -> Option<Self> {
        let mut subtags = tag.trim().split(['-', '_']);
        let primary = subtags.next()?;
        Some(match primary.to_ascii_lowercase().as_str() {
            "en" => Self::English,
            // Windows also uses scriptless tags such as zh-HK and zh-TW for Traditional Chinese.
            "zh" => match subtags.next().map(str::to_ascii_lowercase).as_deref() {
                None | Some("hans" | "cn" | "sg" | "chs") => Self::Chinese,
                _ => return None,
            },
            "es" => Self::Spanish,
            "de" => Self::German,
            "ru" => Self::Russian,
            "hi" => Self::Hindi,
            "fr" => Self::French,
            _ => return None,
        })
    }

    fn tag(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Chinese => "zh-CN",
            Self::Spanish => "es",
            Self::German => "de",
            Self::Russian => "ru",
            Self::Hindi => "hi",
            Self::French => "fr",
        }
    }

    pub(super) fn from_choice(choice: &str) -> Self {
        static WINDOWS: OnceLock<Language> = OnceLock::new();
        Self::from_tag(choice).unwrap_or_else(|| *WINDOWS.get_or_init(windows_language))
    }

    pub(super) fn text(self, english: &str) -> &str {
        let index = match self {
            Self::English => return english,
            Self::Chinese => 0,
            Self::Spanish => 1,
            Self::German => 2,
            Self::Russian => 3,
            Self::Hindi => 4,
            Self::French => 5,
        };
        CATALOG
            .iter()
            .find(|(source, _)| *source == english)
            .map_or(english, |(_, translations)| translations[index])
    }

    pub(super) fn font(self) -> windows_sys::core::PCWSTR {
        match self {
            Self::Chinese => windows_sys::w!("Microsoft YaHei UI"),
            Self::Hindi => windows_sys::w!("Nirmala UI"),
            _ => windows_sys::w!("Segoe UI"),
        }
    }
}

/// The menu reads its choice directly from the same file it writes, including
/// for launchers that do not export menu settings to the environment.
pub(super) fn saved_choice(path: Option<&Path>) -> &'static str {
    let text = path
        .and_then(|path| std::fs::read_to_string(path).ok())
        .unwrap_or_default();
    choice_in(&text)
}

fn choice_in(text: &str) -> &'static str {
    let choice = text
        .trim_start_matches('\u{feff}')
        .lines()
        .rev()
        .find_map(|line| {
            let (key, value) = line.split('#').next()?.split_once('=')?;
            (key.trim() == SETTING).then_some(value)
        });
    choice
        .and_then(Language::from_tag)
        .map_or("auto", Language::tag)
}

fn preferred_language(names: &[u16]) -> Language {
    names
        .split(|&unit| unit == 0)
        .take_while(|name| !name.is_empty())
        .find_map(|name| {
            String::from_utf16(name)
                .ok()
                .and_then(|tag| Language::from_tag(&tag))
        })
        .unwrap_or(Language::English)
}

fn windows_language() -> Language {
    let (mut languages, mut units) = (0, 0);
    // SAFETY: the first call asks for the buffer size and the second fills that buffer.
    unsafe {
        if GetUserPreferredUILanguages(
            MUI_LANGUAGE_NAME,
            &mut languages,
            std::ptr::null_mut(),
            &mut units,
        ) != 0
        {
            let mut names = vec![0; units as usize];
            if GetUserPreferredUILanguages(
                MUI_LANGUAGE_NAME,
                &mut languages,
                names.as_mut_ptr(),
                &mut units,
            ) != 0
            {
                return preferred_language(&names);
            }
        }
    }
    Language::English
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_override_takes_precedence_and_old_settings_follow_windows() {
        assert_eq!(choice_in("VICTORY_MENU_DLSS=quality\r\n"), "auto");
        assert_eq!(choice_in("\u{feff}VICTORY_UI_LANGUAGE=hi\r\n"), "hi");
        assert_eq!(
            choice_in("VICTORY_UI_LANGUAGE=es\nVICTORY_UI_LANGUAGE=ru-RU # UI\n"),
            "ru"
        );
        assert_eq!(
            choice_in("VICTORY_UI_LANGUAGE=de\nVICTORY_UI_LANGUAGE=auto\n"),
            "auto"
        );
        assert_eq!(choice_in("VICTORY_UI_LANGUAGE=invalid\n"), "auto");
        assert_eq!(choice_in("VICTORY_UI_LANGUAGE=zh-CN\n"), "zh-CN");
        assert_eq!(Language::from_choice("fr-CA"), Language::French);
    }

    #[test]
    fn windows_languages_are_matched_in_order_by_primary_tag() {
        let names: Vec<u16> = "ja-JP\0es-MX\0en-US\0\0".encode_utf16().collect();
        assert_eq!(preferred_language(&names), Language::Spanish);
        let names: Vec<u16> = "ja-JP\0\0".encode_utf16().collect();
        assert_eq!(preferred_language(&names), Language::English);
        assert_eq!(Language::from_tag("hi-IN"), Some(Language::Hindi));
        assert_eq!(Language::from_tag("de-AT"), Some(Language::German));
    }

    #[test]
    fn auto_uses_simplified_chinese_and_skips_traditional_chinese() {
        for tag in [
            "zh-Hant-HK",
            "zh-Hant-CN",
            "zh-TW",
            "zh-HK",
            "zh-MO",
            "ZH_hAnT",
        ] {
            let names: Vec<u16> = format!("{tag}\0fr-CA\0\0").encode_utf16().collect();
            assert_eq!(preferred_language(&names), Language::French, "{tag}");
        }
        for tag in ["zh", "zh-Hans-CN", "zh-Hans-HK", "zh-CN", "zh-SG"] {
            let names: Vec<u16> = format!("{tag}\0fr-CA\0\0").encode_utf16().collect();
            assert_eq!(preferred_language(&names), Language::Chinese, "{tag}");
        }
        let names: Vec<u16> = "zh-Hant\0\0".encode_utf16().collect();
        assert_eq!(preferred_language(&names), Language::English);
    }

    #[test]
    fn the_catalog_has_unique_messages_and_keeps_dynamic_values() {
        let mut keys = std::collections::HashSet::new();
        for &(key, translations) in CATALOG {
            assert!(keys.insert(key), "duplicate message: {key}");
            for translation in translations {
                assert!(!translation.trim().is_empty(), "empty translation: {key}");
                for placeholder in ["{value}", "{label}", "{key}"] {
                    assert_eq!(
                        key.matches(placeholder).count(),
                        translation.matches(placeholder).count(),
                        "{key}: {translation}"
                    );
                }
            }
        }
    }
}
