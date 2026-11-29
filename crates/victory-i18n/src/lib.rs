//! VIctory's catalogs and language selection, shared by text output and the HUD.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use fluent_bundle::{FluentResource, concurrent::FluentBundle};
use unic_langid::LanguageIdentifier;

pub use fluent_bundle::{FluentArgs as Args, FluentValue as Value};
#[doc(hidden)]
pub use tracing as __tracing;

pub const LANGUAGE_SETTING: &str = "VICTORY_MENU_LANGUAGE";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Locale {
    index: usize,
    tag: &'static str,
    name: &'static str,
    rtl: bool,
}

impl Locale {
    pub fn tag(self) -> &'static str {
        self.tag
    }

    pub fn name(self) -> &'static str {
        self.name
    }

    pub fn rtl(self) -> bool {
        self.rtl
    }
}

include!(concat!(env!("OUT_DIR"), "/catalog.rs"));

pub fn available() -> &'static [Locale] {
    LOCALES
}

pub fn english() -> Locale {
    lookup("en").expect("build includes English")
}

fn lookup(tag: &str) -> Option<Locale> {
    let id: LanguageIdentifier = tag.trim().replace('_', "-").parse().ok()?;
    let normalized = id.to_string();
    let mut candidate = normalized.as_str();
    loop {
        if let Some(locale) = LOCALES.iter().find(|locale| locale.tag == candidate) {
            return Some(*locale);
        }
        let Some((base, _)) = candidate.rsplit_once('-') else { break };
        candidate = base;
    }
    // Windows can identify the Simplified Chinese resource by script or region.
    let simplified = ["zh-SG", "zh-Hans"].contains(&normalized.as_str()) || normalized.starts_with("zh-Hans-");
    LOCALES.iter().copied().find(|locale| simplified && locale.tag == "zh-CN")
}

/// Resolve the OS's preferences in their given order.
pub fn negotiate<'a>(tags: impl IntoIterator<Item = &'a str>) -> Locale {
    tags.into_iter().find_map(lookup).unwrap_or_else(english)
}

static LANGUAGE: AtomicUsize = AtomicUsize::new(usize::MAX);
static CHOICE: AtomicUsize = AtomicUsize::new(usize::MAX);
static GENERATION: AtomicUsize = AtomicUsize::new(0);

fn system() -> Locale {
    static SYSTEM: OnceLock<Locale> = OnceLock::new();
    *SYSTEM.get_or_init(|| {
        let preferences = system_languages();
        negotiate(preferences.iter().map(String::as_str))
    })
}

/// Select a resource language or follow the operating system ("auto").
pub fn select(value: &str) -> Locale {
    let explicit = (!value.trim().eq_ignore_ascii_case("auto") && !value.trim().is_empty())
        .then(|| lookup(value).unwrap_or_else(english));
    let locale = explicit.unwrap_or_else(system);
    let choice = explicit.map_or(usize::MAX, |language| language.index);
    let changed_choice = CHOICE.swap(choice, Ordering::AcqRel) != choice;
    if LANGUAGE.swap(locale.index, Ordering::AcqRel) != locale.index || changed_choice {
        GENERATION.fetch_add(1, Ordering::Release);
    }
    locale
}

/// Resolve launch arguments, the process override, saved choice and OS defaults.
pub fn init(explicit: Option<&str>, saved: Option<&str>) -> Locale {
    let env = std::env::var(LANGUAGE_SETTING).ok();
    select(explicit.filter(|tag| !tag.trim().is_empty())
        .or(env.as_deref().filter(|tag| !tag.trim().is_empty()))
        .or(saved.filter(|tag| !tag.trim().is_empty()))
        .unwrap_or("auto"))
}

pub fn current() -> Locale {
    let index = LANGUAGE.load(Ordering::Acquire);
    LOCALES.get(index).copied().unwrap_or_else(|| init(None, None))
}

pub fn generation() -> u64 {
    GENERATION.load(Ordering::Acquire) as u64
}

pub fn selection() -> &'static str {
    LOCALES.get(CHOICE.load(Ordering::Acquire)).map_or("auto", |locale| locale.tag)
}

#[cfg(windows)]
fn system_languages() -> Vec<String> {
    use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
    let mut count = 0;
    let mut size = 0;
    // SAFETY: the first call asks for the required buffer length. The second
    // is passed that many writable UTF-16 elements.
    unsafe {
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, std::ptr::null_mut(), &mut size) == 0 || size == 0 {
            return Vec::new();
        }
        let mut buffer = vec![0; size as usize];
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, buffer.as_mut_ptr(), &mut size) == 0 {
            return Vec::new();
        }
        buffer.split(|&unit| unit == 0).take(count as usize).map(String::from_utf16_lossy).collect()
    }
}

#[cfg(not(windows))]
fn system_languages() -> Vec<String> {
    let locale = ["LC_ALL", "LC_MESSAGES", "LANGUAGE", "LANG"].into_iter()
        .find_map(|key| std::env::var(key).ok().filter(|value| !value.is_empty()))
        .unwrap_or_default();
    locale.split(':').map(|tag| tag.split(['.', '@']).next().unwrap_or_default().into()).collect()
}

fn bundles() -> &'static [FluentBundle<FluentResource>] {
    static BUNDLES: OnceLock<Vec<FluentBundle<FluentResource>>> = OnceLock::new();
    BUNDLES.get_or_init(|| LOCALES.iter().zip(RESOURCES).map(|(locale, files)| {
        let mut bundle = FluentBundle::new_concurrent(vec![locale.tag.parse().expect("validated BCP 47 tag")]);
        // Keep English compatibility output byte-friendly; other locales use
        // Fluent's isolation around placeables for mixed direction text.
        bundle.set_use_isolating(locale.tag != "en");
        for file in *files {
            bundle.add_resource(FluentResource::try_new((*file).into()).expect("validated Fluent catalog"))
                .unwrap_or_else(|errors| panic!("duplicate messages in {}: {errors:?}", locale.tag));
        }
        bundle
    }).collect())
}

pub fn format(locale: Locale, id: &str, args: &Args<'_>) -> String {
    try_format(locale, id, args).unwrap_or_else(|| format!("[{id}]"))
}

pub fn try_format(locale: Locale, id: &str, args: &Args<'_>) -> Option<String> {
    let render = |locale: Locale| {
        let bundle = &bundles()[locale.index];
        let pattern = bundle.get_message(id)?.value()?;
        let mut errors = Vec::new();
        let text = bundle.format_pattern(pattern, Some(args), &mut errors);
        errors.is_empty().then(|| text.into_owned())
    };
    render(locale).or_else(|| (locale != english()).then(|| render(english())).flatten())
}

#[macro_export]
macro_rules! in_locale {
    ($locale:expr, $id:expr $(, $key:literal => $value:expr)* $(,)?) => {{
        #[allow(unused_mut)]
        let mut args = $crate::Args::new();
        $(args.set($key, $value);)*
        $crate::format($locale, $id, &args)
    }};
}

#[macro_export]
macro_rules! tr {
    ($id:expr $(, $key:literal => $value:expr)* $(,)?) => {
        $crate::in_locale!($crate::current(), $id $(, $key => $value)*)
    };
}

/// An event has one catalog entry. The file logger uses its English display
/// value and the console can select the localized value without re-evaluating
/// any telemetry expressions.
#[doc(hidden)]
pub struct Diagnostic<'a> {
    pub id: &'a str,
    pub args: Args<'a>,
}

impl std::fmt::Display for Diagnostic<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&format(english(), self.id, &self.args))
    }
}

impl Diagnostic<'_> {
    #[doc(hidden)]
    pub fn localized(&self) -> impl std::fmt::Display + '_ {
        LocalizedDiagnostic(self)
    }
}

struct LocalizedDiagnostic<'a>(&'a Diagnostic<'a>);

impl std::fmt::Display for LocalizedDiagnostic<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&format(current(), self.0.id, &self.0.args))
    }
}

#[macro_export]
macro_rules! log {
    ($level:expr, $id:literal, {$($key:literal => $value:expr),* $(,)?} $(, $($fields:tt)*)?) => {
        $crate::log!(target: module_path!(), $level, $id, {$($key => $value),*} $(, $($fields)*)?)
    };
    (target: $target:expr, $level:expr, $id:literal, {$($key:literal => $value:expr),* $(,)?} $(, $($fields:tt)*)?) => {{
        if $crate::__tracing::enabled!(target: $target, $level) {
            #[allow(unused_mut)]
            let mut args = $crate::Args::new();
            $(args.set($key, $value);)*
            let message = $crate::Diagnostic { id: $id, args };
            $crate::__tracing::event!(target: $target, $level, i18n_display = %message.localized(),
                $($($fields)*)? "{message}");
        }
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_matching_respects_preference_order_and_chinese_script() {
        assert_eq!(negotiate(["zh-Hans-CN", "en-US"]).tag(), "zh-CN");
        assert_eq!(negotiate(["en-GB", "zh-CN"]).tag(), "en");
        assert_eq!(negotiate(["zh-Hant-TW", "zh-CN"]).tag(), "zh-CN");
        assert_eq!(negotiate(["zh-Hant-TW", "sv-SE"]).tag(), "en");
    }

    #[test]
    fn catalogs_can_format_typed_arguments_and_report_unknown_messages() {
        let mut args = Args::new();
        args.set("count", 7);
        assert_eq!(format(english(), "logging-dropped", &args), "[log] 7 lines dropped: the writing thread fell behind");
        assert!(format(negotiate(["zh-CN"]), "logging-dropped", &args).contains("丢弃"));
        assert!(try_format(english(), "ordinary-missing-message", &Args::new()).is_none());
    }
}
