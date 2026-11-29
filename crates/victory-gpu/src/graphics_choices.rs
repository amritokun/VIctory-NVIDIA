//! The graphics menus' typed choices: the launcher preferences the F1 menu
//! and the game's own Settings rows both change, each an enum of its choices
//! in menu order — the launcher preference it is stored under, its name,
//! how each choice is stored and its label — and the rules between them.
//!
//! Ported from the typed settings AwkGrep256 wrote for #1382
//! (`restart_choices!`, [`GraphicsChoice`], [`Requirement`]) without their
//! persistence and UI: nothing here reads or writes a setting. The choices
//! are metadata, and the rules are pure functions over the stored strings,
//! for whichever menu adapts them ([`crate::pc_rows`], the F1 menu).
//!
//! The first choice of each is what the launcher starts with. Frame
//! generation, its type and the DLSS model are stored under
//! `launcher_settings::FRAMEGEN`, `FG_TYPE` and `DLSS_PRESET`; the rest
//! under the keys below.

use crate::launcher_settings::{DLSS_PRESET, FG_TYPE, FRAMEGEN};
use victory_core::settings::{Choice, Opt, Text};

/// The console the title is shown as ([`ConsoleProfile`]).
pub const CONSOLE: &str = "VICTORY_MENU_CONSOLE";
/// The Series X scene size ([`SeriesXResolution`]).
pub const X_RES: &str = "VICTORY_MENU_RES";
/// The Series S scene size ([`SeriesSResolution`]).
pub const S_RES: &str = "VICTORY_MENU_S_RES";
/// Which upscaler runs ([`GraphicsUpscaler`]).
pub const UPSCALER: &str = "VICTORY_MENU_UPSCALER";
/// The DLSS mode ([`DlssQuality`]).
pub const DLSS: &str = "VICTORY_MENU_DLSS";

/// Declares a startup preference: an enum (`doc` documents it) whose
/// variants are its choices in menu order, the first the default, as a
/// [`Choice`] with the launcher preference it is stored under (`key`) and
/// its name (`name`: the text key, VIctory's own, and the English), and as a
/// [`GraphicsChoice`] with what it depends on (`depends_on`; nothing
/// without it).
macro_rules! restart_choices {
    ($(
        $(#[depends_on($($requires:expr),+ $(,)? )])?
        $name:ident {
            doc: $doc:literal,
            key: $key:ident, name: ($text_key:literal, $text:literal),
            #[default] $default:ident => ($default_value:literal, $default_label:literal),
            $($variant:ident => ($value:literal, $label:literal)),+ $(,)?
        }
    )+) => {$(
        #[doc = $doc]
        #[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
        pub enum $name {
            #[default]
            $default,
            $($variant),+
        }

        impl Choice for $name {
            const KEY: &'static str = $key;
            const NAME: Text = Text::own($text_key, $text);
            const OPTIONS: &'static [Opt<Self>] = &[
                Opt { value: Self::$default, stored: $default_value, label: $default_label },
                $(Opt { value: Self::$variant, stored: $value, label: $label }),+
            ];
        }

        impl GraphicsChoice for $name {
            const DEPENDS_ON: &'static [Requirement] = &[$($($requires),+)?];
        }
    )+};
}

restart_choices! {
    ConsoleProfile {
        doc: "The console the title is shown as.",
        key: CONSOLE, name: ("victory_console_profile", "Console profile"),
        #[default] SeriesX => ("series-x", "SERIES X"),
        SeriesS => ("series-s", "SERIES S (FASTER)"),
    }
    #[depends_on(Requirement::IsNot(CONSOLE, "series-s"))]
    SeriesXResolution {
        doc: "The Series X scene size.",
        key: X_RES, name: ("victory_series_x_picture", "Series X picture"),
        #[default] Native1440 => ("1440", "2560X1440"),
        Upscaled1440 => ("1080to1440", "1080P TO 1440P"),
        Native4k => ("4k", "3840X2160"),
    }
    #[depends_on(Requirement::Is(CONSOLE, "series-s"), Requirement::IsNot(UPSCALER, "title"))]
    SeriesSResolution {
        doc: "The Series S scene size (the picture stays 1920x1080).",
        key: S_RES, name: ("victory_series_s_resolution", "Series S render resolution"),
        #[default] Render720 => ("720", "1280X720 (THE GAME)"),
        Render626 => ("626", "1113X626"),
        Render540 => ("540", "960X540"),
        Render360 => ("360", "640X360 (FASTEST)"),
    }
    GraphicsUpscaler {
        doc: "Which upscaler runs.",
        key: UPSCALER, name: ("victory_upscaler", "Upscaler"),
        #[default] Auto => ("auto", "AUTO"),
        Title => ("title", "TITLE"),
        Dlss => ("dlss", "DLSS"),
    }
    #[depends_on(Requirement::DlssUpscaler)]
    DlssQuality {
        doc: "The DLSS mode.",
        key: DLSS, name: ("victory_dlss_quality", "DLSS quality"),
        #[default] Quality => ("quality", "QUALITY"),
        Balanced => ("balanced", "BALANCED"),
        Performance => ("performance", "PERFORMANCE"),
        UltraPerformance => ("ultraperformance", "ULTRA PERFORMANCE"),
        Dlaa => ("dlaa", "DLAA (NATIVE)"),
        Off => ("off", "OFF"),
    }
    FrameGenProvider {
        doc: "Which frame generation runs.",
        key: FG_TYPE, name: ("victory_fg_provider", "Frame generation provider"),
        #[default] Auto => ("auto", "Auto"),
        Dlss => ("dlss", "DLSS"),
        Fsr => ("fsr", "FSR 3"),
        Fsr4 => ("fsr4", "FSR 4 (Experimental)"),
    }
    FrameGeneration {
        doc: "How many frames are shown for each one rendered.",
        key: FRAMEGEN, name: ("victory_fg", "Frame generation"),
        #[default] Off => ("0", "Off"),
        X2 => ("2", "2X"),
        X3 => ("3", "3X"),
        X4 => ("4", "4X"),
        X5 => ("5", "5X"),
        X6 => ("6", "6X"),
    }
    DlssModel {
        doc: "Which DLSS model runs: the game's own, one per DLSS mode, or a named one.",
        key: DLSS_PRESET, name: ("victory_dlss_model", "DLSS model"),
        #[default] GameDefault => ("", "Default"),
        Auto => ("auto", "Auto"),
        K => ("k", "K"),
        J => ("j", "J"),
        M => ("m", "M"),
        L => ("l", "L"),
    }
}

/// A [`Choice`] among the launcher preferences the graphics menus change at a
/// start, with the conditions under which it is offered.
pub trait GraphicsChoice: Choice {
    /// What must hold for the choice to be offered ([`requirements_met`]);
    /// nothing by default.
    const DEPENDS_ON: &'static [Requirement] = &[];
}

/// A condition for changing a startup preference in the graphics menus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Requirement {
    /// The launcher preference is stored as this value.
    Is(&'static str, &'static str),
    /// The launcher preference is not stored as this value.
    IsNot(&'static str, &'static str),
    /// DLSS is the upscaler in use ([`dlss_selected`]).
    DlssUpscaler,
}

impl Requirement {
    /// Whether it holds where the launcher preference `key` is stored as
    /// `stored(key)` (an empty string: unset).
    pub fn met<'a>(&self, stored: impl Fn(&'static str) -> &'a str) -> bool {
        match *self {
            Self::Is(key, value) => stored(key) == value,
            Self::IsNot(key, value) => stored(key) != value,
            Self::DlssUpscaler => dlss_selected(stored(UPSCALER), stored(DLSS)),
        }
    }
}

/// Whether `C` is offered where the launcher preferences are stored as
/// `stored` gives them (as [`Requirement::met`] takes it): all its
/// [`DEPENDS_ON`](GraphicsChoice::DEPENDS_ON) hold.
pub fn requirements_met<'a, C: GraphicsChoice>(stored: impl Fn(&'static str) -> &'a str) -> bool {
    C::DEPENDS_ON.iter().all(|condition| condition.met(&stored))
}

/// `C`'s choices in menu order: how each is stored, and its label.
pub fn values<C: Choice>() -> impl Iterator<Item = (&'static str, &'static str)> {
    C::OPTIONS
        .iter()
        .map(|option| (option.stored, option.label))
}

/// How many choices `C` has.
pub const fn option_count<C: Choice>() -> usize {
    C::OPTIONS.len()
}

impl FrameGeneration {
    /// The frames shown for each one rendered: 0 when off.
    pub fn multiplier(self) -> u32 {
        self.stored()
            .and_then(|stored| stored.parse::<u32>().ok())
            .unwrap_or(0)
    }

    /// The choice showing `times` frames for each one rendered;
    /// [`Self::Off`] for any other count.
    pub fn from_multiplier(times: u32) -> Self {
        Self::OPTIONS
            .iter()
            .map(|option| option.value)
            .find(|choice| choice.multiplier() == times)
            .unwrap_or(Self::Off)
    }
}

impl FrameGenProvider {
    /// Whether the frame generation a run prepared is the one `self` asks
    /// for: `active` names it as #1382's presenter does, "DLSS", "FSR 3" or
    /// "FSR 4" (`None`: none); Auto takes any.
    pub fn matches_presenter(self, active: Option<&str>) -> bool {
        match self {
            Self::Auto => active.is_some(),
            Self::Dlss => active == Some("DLSS"),
            Self::Fsr => active == Some("FSR 3"),
            Self::Fsr4 => active == Some("FSR 4"),
        }
    }

    /// How many of the frame generation choices, from
    /// [`FrameGeneration::Off`] on, the menus offer with `self` picked,
    /// where the run prepared `active` (named as [`Self::matches_presenter`]
    /// takes it) and the DLSS driver gives no more than `dlss_limit` frames
    /// for each one rendered. FSR 3 and FSR 4 show one intermediate frame:
    /// Off and 2X. A presenter that cannot take this request does not stop
    /// the explicit DLSS preference being saved for a launch it fits.
    pub fn option_count(self, active: Option<&str>, dlss_limit: usize) -> usize {
        match (self, active) {
            (Self::Fsr | Self::Fsr4, _) | (Self::Auto, Some("FSR 3" | "FSR 4")) => 2,
            (Self::Dlss, None | Some("FSR 3" | "FSR 4")) => FrameGeneration::OPTIONS.len(),
            _ => dlss_limit.clamp(2, FrameGeneration::OPTIONS.len()),
        }
    }
}

/// The Series S scene sizes and the DLSS mode of each (the picture is
/// 1920x1080). Only DLSS changes it: the title's own FidelityFX path from
/// 540 stopped it at the start (0xc0000094, a division by zero in the title,
/// 2026-11-28), so with DLSS off the scene stays at 720. No 1080 and no
/// DLAA: with its scene at 1920x1080 the Series S title stops during the
/// boot screens (`streamline::Mode::on_console`, #707, #710).
const S_MODES: [(&str, &str); 4] = [
    ("720", "quality"),
    ("626", "balanced"),
    ("540", "performance"),
    ("360", "ultraperformance"),
];

/// The Series S scene size of the DLSS mode stored as `mode`: the game's 720
/// when it is none of them (off, or unset).
pub fn series_s_size(mode: &str) -> &'static str {
    S_MODES
        .iter()
        .find(|(_, dlss)| *dlss == mode)
        .map_or("720", |(size, _)| *size)
}

/// The DLSS mode of the Series S scene size stored as `size` while the DLSS
/// mode is stored as `dlss`: `None` at the game's 720 while DLSS is off or
/// unset (nothing to pair it with).
pub fn series_s_mode(size: &str, dlss: &str) -> Option<&'static str> {
    if size == "720" && matches!(dlss, "" | "off") {
        return None;
    }
    S_MODES
        .iter()
        .find(|(res, _)| *res == size)
        .map(|(_, mode)| *mode)
}

/// On Series S, where the DLSS mode is stored as `dlss`, the preference that
/// changes with the value `value` (as it is stored) of the launcher
/// preference `key`: the scene size follows the DLSS mode, and the mode the
/// size. `None` when there is none.
pub fn series_s_companion(
    key: &str,
    value: &str,
    dlss: &str,
) -> Option<(&'static str, &'static str)> {
    match key {
        DLSS => Some((S_RES, series_s_size(value))),
        S_RES => series_s_mode(value, dlss).map(|mode| (DLSS, mode)),
        _ => None,
    }
}

/// Whether DLSS is the upscaler in use: the upscaler stored as `dlss`, or —
/// with `auto` — the DLSS mode `dlss` is one. `title` leaves the game's own
/// upscaler in control.
pub fn dlss_selected(upscaler: &str, dlss: &str) -> bool {
    match upscaler {
        "dlss" => true,
        "title" => false,
        _ => DlssQuality::from_stored(dlss).is_some_and(|mode| mode != DlssQuality::Off),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launcher_settings;
    use victory_core::settings::{joaat, stock_labels};

    /// What the launcher's rows show (`pc_rows.rs`, through the typed
    /// choices): the tables the rows had before them, as they were.
    const FRAMEGEN_VALUES: [(&str, &str); 6] = [
        ("0", "Off"),
        ("2", "2X"),
        ("3", "3X"),
        ("4", "4X"),
        ("5", "5X"),
        ("6", "6X"),
    ];
    const FG_TYPE_VALUES: [(&str, &str); 4] = [
        ("auto", "Auto"),
        ("dlss", "DLSS"),
        ("fsr", "FSR 3"),
        ("fsr4", "FSR 4 (Experimental)"),
    ];
    const MODEL_VALUES: [(&str, &str); 6] = [
        ("", "Default"),
        ("auto", "Auto"),
        ("k", "K"),
        ("j", "J"),
        ("m", "M"),
        ("l", "L"),
    ];

    /// What the F1 menu saves today (`host/menu.rs`, `ITEMS`), as it is.
    const CONSOLE_VALUES: [(&str, &str); 2] =
        [("series-x", "SERIES X"), ("series-s", "SERIES S (FASTER)")];
    const X_RES_VALUES: [(&str, &str); 3] = [
        ("1440", "2560X1440"),
        ("1080to1440", "1080P TO 1440P"),
        ("4k", "3840X2160"),
    ];
    const S_RES_VALUES: [(&str, &str); 4] = [
        ("720", "1280X720 (THE GAME)"),
        ("626", "1113X626"),
        ("540", "960X540"),
        ("360", "640X360 (FASTEST)"),
    ];
    const DLSS_VALUES: [(&str, &str); 6] = [
        ("quality", "QUALITY"),
        ("balanced", "BALANCED"),
        ("performance", "PERFORMANCE"),
        ("ultraperformance", "ULTRA PERFORMANCE"),
        ("dlaa", "DLAA (NATIVE)"),
        ("off", "OFF"),
    ];

    /// `C`'s (stored, label) pairs, to compare with a table.
    fn pairs<C: Choice>() -> Vec<(&'static str, &'static str)> {
        values::<C>().collect()
    }

    /// Where the launcher preferences in `held` are, one not in it unset.
    fn stored_of<'a>(
        held: &'a [(&'static str, &'static str)],
    ) -> impl Fn(&'static str) -> &'a str + 'a {
        move |key| {
            held.iter()
                .find(|(name, _)| *name == key)
                .map_or("", |(_, value)| *value)
        }
    }

    /// Every choice is found again by what it is stored as and by its place,
    /// and nothing else is; the default is one of them.
    fn round_trips<C: Choice + std::fmt::Debug>() {
        let name = C::NAME.english();
        assert!(!C::OPTIONS.is_empty(), "{name}");
        assert_eq!(option_count::<C>(), C::OPTIONS.len(), "{name}");
        assert!(
            C::OPTIONS.iter().any(|option| option.value == C::default()),
            "{name}: the default is one of the choices"
        );
        assert_eq!(C::from_index(C::OPTIONS.len()), None, "{name}");
        assert_eq!(C::from_stored("no such value"), None, "{name}");
        for (index, option) in C::OPTIONS.iter().enumerate() {
            assert_eq!(
                C::from_stored(option.stored),
                Some(option.value),
                "{name}: {}",
                option.stored
            );
            assert_eq!(
                option.value.stored(),
                Some(option.stored),
                "{name}: {}",
                option.stored
            );
            assert_eq!(C::from_index(index), Some(option.value), "{name}: {index}");
            assert_eq!(
                option.value.index(),
                Some(index),
                "{name}: {}",
                option.stored
            );
            assert!(!option.label.is_empty(), "{name}: {}", option.stored);
            assert!(
                !C::OPTIONS[..index]
                    .iter()
                    .any(|before| before.stored == option.stored),
                "{name}: {} stored twice",
                option.stored
            );
        }
    }

    #[test]
    fn every_choice_round_trips_through_what_it_is_stored_as() {
        round_trips::<ConsoleProfile>();
        round_trips::<SeriesXResolution>();
        round_trips::<SeriesSResolution>();
        round_trips::<GraphicsUpscaler>();
        round_trips::<DlssQuality>();
        round_trips::<FrameGenProvider>();
        round_trips::<FrameGeneration>();
        round_trips::<DlssModel>();
    }

    #[test]
    fn the_launcher_rows_tables_are_the_typed_choices() {
        assert_eq!(pairs::<FrameGeneration>(), FRAMEGEN_VALUES);
        assert_eq!(pairs::<FrameGenProvider>(), FG_TYPE_VALUES);
        assert_eq!(pairs::<DlssModel>(), MODEL_VALUES);
    }

    #[test]
    fn f1_saves_the_same_values() {
        assert_eq!(pairs::<ConsoleProfile>(), CONSOLE_VALUES);
        assert_eq!(pairs::<SeriesXResolution>(), X_RES_VALUES);
        assert_eq!(pairs::<SeriesSResolution>(), S_RES_VALUES);
        assert_eq!(pairs::<DlssQuality>(), DLSS_VALUES);
    }

    #[test]
    fn the_keys_are_the_launcher_preferences() {
        assert_eq!(FrameGeneration::KEY, launcher_settings::FRAMEGEN);
        assert_eq!(FrameGeneration::KEY, "VICTORY_MENU_FRAMEGEN");
        assert_eq!(FrameGenProvider::KEY, launcher_settings::FG_TYPE);
        assert_eq!(FrameGenProvider::KEY, "VICTORY_MENU_FG_TYPE");
        assert_eq!(DlssModel::KEY, launcher_settings::DLSS_PRESET);
        assert_eq!(DlssModel::KEY, "VICTORY_DLSS_PRESET");
        assert_eq!(ConsoleProfile::KEY, "VICTORY_MENU_CONSOLE");
        assert_eq!(SeriesXResolution::KEY, "VICTORY_MENU_RES");
        assert_eq!(SeriesSResolution::KEY, "VICTORY_MENU_S_RES");
        assert_eq!(GraphicsUpscaler::KEY, "VICTORY_MENU_UPSCALER");
        assert_eq!(DlssQuality::KEY, "VICTORY_MENU_DLSS");
        assert_eq!(ConsoleProfile::KEY, CONSOLE);
        assert_eq!(SeriesXResolution::KEY, X_RES);
        assert_eq!(SeriesSResolution::KEY, S_RES);
        assert_eq!(GraphicsUpscaler::KEY, UPSCALER);
        assert_eq!(DlssQuality::KEY, DLSS);
    }

    #[test]
    fn the_defaults_are_what_the_launcher_starts_with() {
        assert_eq!(ConsoleProfile::default(), ConsoleProfile::SeriesX);
        assert_eq!(SeriesXResolution::default(), SeriesXResolution::Native1440);
        assert_eq!(SeriesSResolution::default(), SeriesSResolution::Render720);
        assert_eq!(GraphicsUpscaler::default(), GraphicsUpscaler::Auto);
        assert_eq!(DlssQuality::default(), DlssQuality::Quality);
        assert_eq!(FrameGenProvider::default(), FrameGenProvider::Auto);
        assert_eq!(FrameGeneration::default(), FrameGeneration::Off);
        assert_eq!(DlssModel::default(), DlssModel::GameDefault);
        assert_eq!(DlssModel::GameDefault.stored(), Some(""));
        assert_eq!(DlssModel::from_stored(""), Some(DlssModel::GameDefault));
    }

    #[test]
    fn a_choice_is_offered_under_its_conditions() {
        let series_s = [
            (CONSOLE, "series-s"),
            (UPSCALER, "title"),
            (DLSS, "quality"),
        ];
        let now = stored_of(&series_s);
        assert!(!requirements_met::<DlssQuality>(&now));
        assert!(!requirements_met::<SeriesSResolution>(&now));
        assert!(!requirements_met::<SeriesXResolution>(&now));
        // Without conditions: offered whatever is held.
        assert!(requirements_met::<ConsoleProfile>(&now));
        assert!(requirements_met::<GraphicsUpscaler>(&now));
        assert!(requirements_met::<FrameGenProvider>(&now));
        assert!(requirements_met::<FrameGeneration>(&now));
        assert!(requirements_met::<DlssModel>(&now));

        let explicit = [(CONSOLE, "series-s"), (UPSCALER, "dlss"), (DLSS, "off")];
        let now = stored_of(&explicit);
        assert!(requirements_met::<DlssQuality>(&now));
        assert!(requirements_met::<SeriesSResolution>(&now));

        let series_x = [(CONSOLE, "series-x"), (UPSCALER, "auto"), (DLSS, "dlaa")];
        let now = stored_of(&series_x);
        assert!(requirements_met::<SeriesXResolution>(&now));
        assert!(!requirements_met::<SeriesSResolution>(&now));
        assert!(requirements_met::<DlssQuality>(&now));

        // Nothing held: the preferences are unset, so none of the three.
        const NONE: [(&str, &str); 0] = [];
        let now = stored_of(&NONE);
        assert!(!requirements_met::<DlssQuality>(&now));
        assert!(!requirements_met::<SeriesSResolution>(&now));
        assert!(requirements_met::<SeriesXResolution>(&now));
        assert!(!Requirement::Is(FRAMEGEN, "0").met(&now));
        assert!(Requirement::IsNot(FRAMEGEN, "0").met(&now));
        let off = [(FRAMEGEN, "0")];
        assert!(Requirement::Is(FRAMEGEN, "0").met(&stored_of(&off)));
    }

    #[test]
    fn series_s_picture_and_dlss_mode_are_one_choice() {
        assert_eq!(series_s_size("ultraperformance"), "360");
        assert_eq!(series_s_size("quality"), "720");
        assert_eq!(series_s_size("off"), "720");
        assert_eq!(series_s_size(""), "720");
        assert_eq!(series_s_mode("360", "quality"), Some("ultraperformance"));
        assert_eq!(series_s_mode("626", "off"), Some("balanced"));
        assert_eq!(series_s_mode("720", "quality"), Some("quality"));
        // The game's 720 with DLSS off: nothing to pair.
        assert_eq!(series_s_mode("720", "off"), None);
        assert_eq!(series_s_mode("720", ""), None);
        assert_eq!(series_s_mode("1080", "quality"), None);
        assert_eq!(
            series_s_companion(DLSS, "ultraperformance", "quality"),
            Some((S_RES, "360"))
        );
        assert_eq!(
            series_s_companion(S_RES, "360", "quality"),
            Some((DLSS, "ultraperformance"))
        );
        assert_eq!(
            series_s_companion(DLSS, "off", "quality"),
            Some((S_RES, "720"))
        );
        assert_eq!(series_s_companion(S_RES, "720", "off"), None);
        assert_eq!(series_s_companion(CONSOLE, "series-s", "quality"), None);
        assert_eq!(series_s_companion(X_RES, "1440", "quality"), None);
        // Every size pairs with its mode, and every mode with its size.
        for (size, mode) in S_MODES {
            assert_eq!(
                series_s_companion(S_RES, size, "quality"),
                Some((DLSS, mode))
            );
            assert_eq!(series_s_companion(DLSS, mode, "off"), Some((S_RES, size)));
        }
    }

    #[test]
    fn dlss_is_selected_by_the_upscaler_and_the_saved_mode() {
        assert!(!dlss_selected("auto", "off"));
        assert!(!dlss_selected("auto", ""));
        assert!(dlss_selected("auto", "quality"));
        assert!(dlss_selected("auto", "ultraperformance"));
        assert!(dlss_selected("auto", "dlaa"));
        assert!(!dlss_selected("auto", "no such mode"));
        assert!(dlss_selected("dlss", "off"));
        assert!(!dlss_selected("title", "quality"));
    }

    #[test]
    fn frame_generation_multipliers_are_what_is_stored() {
        for option in FrameGeneration::OPTIONS {
            assert_eq!(option.value.multiplier().to_string(), option.stored);
            assert_eq!(
                FrameGeneration::from_multiplier(option.value.multiplier()),
                option.value
            );
        }
        assert_eq!(FrameGeneration::X4.multiplier(), 4);
        assert_eq!(FrameGeneration::Off.multiplier(), 0);
        assert_eq!(FrameGeneration::from_multiplier(1), FrameGeneration::Off);
        assert_eq!(FrameGeneration::from_multiplier(7), FrameGeneration::Off);
    }

    #[test]
    fn frame_generation_range_respects_provider_and_device_limit() {
        let count = |provider: &str, active: Option<&str>, dlss_limit: usize| {
            FrameGenProvider::from_stored(provider)
                .unwrap_or_default()
                .option_count(active, dlss_limit)
        };
        assert_eq!(count("dlss", Some("FSR 3"), 2), 6);
        assert_eq!(count("auto", Some("FSR 3"), 6), 2);
        assert_eq!(count("fsr", Some("DLSS"), 6), 2);
        assert_eq!(count("dlss", None, 2), 6);
        assert_eq!(count("auto", None, 2), 2);
        assert_eq!(count("dlss", Some("DLSS"), 4), 4);
        assert_eq!(count("dlss", Some("DLSS"), 6), 6);
        assert_eq!(count("fsr4", Some("FSR 4"), 6), 2);
        assert_eq!(count("auto", Some("FSR 4"), 6), 2);
        // Not a provider: Auto.
        assert_eq!(count("no such provider", Some("DLSS"), 4), 4);
        // Under the least, over the most.
        assert_eq!(count("dlss", Some("DLSS"), 0), 2);
        assert_eq!(count("dlss", Some("DLSS"), 9), 6);

        assert!(!FrameGenProvider::Dlss.matches_presenter(Some("FSR 3")));
        assert!(FrameGenProvider::Dlss.matches_presenter(Some("DLSS")));
        assert!(FrameGenProvider::Auto.matches_presenter(Some("FSR 4")));
        assert!(!FrameGenProvider::Auto.matches_presenter(None));
        assert!(!FrameGenProvider::Fsr4.matches_presenter(Some("FSR 3")));
        assert!(FrameGenProvider::Fsr4.matches_presenter(Some("FSR 4")));
        assert!(FrameGenProvider::Fsr.matches_presenter(Some("FSR 3")));
        assert!(!FrameGenProvider::Fsr.matches_presenter(Some("FSR 4")));
    }

    #[test]
    fn the_names_are_our_own_ids() {
        let names = [
            ConsoleProfile::NAME,
            SeriesXResolution::NAME,
            SeriesSResolution::NAME,
            GraphicsUpscaler::NAME,
            DlssQuality::NAME,
            FrameGenProvider::NAME,
            FrameGeneration::NAME,
            DlssModel::NAME,
        ];
        let mut ids: Vec<u32> = names.iter().map(|name| name.id()).collect();
        assert!(
            names.iter().all(|name| !name.english().is_empty()),
            "a name is blank"
        );
        // None of them is a stock row's, nor one of the texts VIctory gives those.
        let stock: Vec<u32> = stock_labels::EN
            .iter()
            .flat_map(|row| row.texts())
            .map(|text| text.id())
            .chain(
                stock_labels::EN_EXTRA_HELP
                    .iter()
                    .map(|extra| extra.help.id()),
            )
            .chain(
                stock_labels::EN_HEADINGS
                    .iter()
                    .map(|group| group.heading.id()),
            )
            .chain(
                stock_labels::EN_UNNAMED
                    .iter()
                    .flat_map(|row| [row.name.id(), row.help.id()]),
            )
            .collect();
        ids.extend(stock);
        let count = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), count, "an ID repeats");
        assert_eq!(ConsoleProfile::NAME.id(), joaat("victory_console_profile"));
    }
}
