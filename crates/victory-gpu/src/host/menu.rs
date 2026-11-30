//! The F1 settings menu. F1 shows and hides it while our window has the
//! focus; Up/Down pick a setting, Left/Right change it, Enter runs the line
//! picked (save, save and restart, preload shaders, clear the shader cache,
//! reset, close), Esc closes. Preloading saves, ends this run and has the
//! launcher make every shader before the title starts again
//! (`VICTORY_PRELOAD=1`, `victory preload`); clearing does the same but has it
//! delete the shaders and pipelines made so far instead
//! (`VICTORY_CLEAR_SHADERS=1`, `victory clear-shaders`). Both ask for a second
//! Enter first. While it is
//! shown the title sees no keyboard (`crate::SETTINGS_MENU_OPEN`, read by the
//! input module). By default a pad still works. With `VICTORY_MENU_PAD=1`,
//! press both stick buttons on the physical pad in slot 0 to toggle F1. Use the D-pad to
//! navigate, A to select, and B to go back.
//!
//! The settings are read once at start, so a change is saved at once (as well as by the save
//! lines) to the file
//! `VICTORY_MENU_FILE` names (`scripts\play-foxhound.ps1` sets it to
//! `victory-settings.txt` in the repository's folder and applies it at every
//! start) and takes effect at the next start; "SAVE AND RESTART" starts the
//! launcher again (`VICTORY_MENU_PLAY`, with `VICTORY_MENU_ARGS`) and ends
//! this run. The `VICTORY_MENU_...` settings are the launcher's own choices
//! (DLSS mode, frame generation, frame rate, console, picture size), which it
//! turns into the layer's switches; the others are the switches themselves.
//!
//! In every build, as the stats panel is. Drawn as
//! that panel is: white text on a black box, copied onto the swap chain's
//! buffer, in the middle of the picture.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_DOWN, VK_ESCAPE, VK_F1, VK_LEFT, VK_RETURN, VK_RIGHT, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use victory_i18n::{LANGUAGE_SETTING, tr};

use super::overlay::{Buffers, Geometry};
use super::{Host, HostList};

/// Lines of the box: a title, a help line, a blank, the settings shown, a
/// blank, what the line picked does (`ABOUT`, else blank), a note and the
/// repository's link.
const ROWS: usize = 20;
const LINES: u32 = ROWS as u32 + 9;
/// The action that preloads shaders, and what is said of it while it is picked.
const PRELOAD: usize = 0;
const ABOUT_PRELOAD: [&str; 3] = [
    "hud-menu-about-preload-1",
    "hud-menu-about-preload-2",
    "hud-menu-about-preload-3",
];
/// The action that deletes the shaders and pipelines made so far (`VICTORY_CLEAR_SHADERS=1` at
/// the start it asks for, `victory clear-shaders`), and what is said of it while it is picked.
const CLEAR: usize = 1;
// The first start after a clear may draw without parts of the picture (a head, in a
// test of the same clear on an RTX 4070: pipelines not made yet, as on a fresh
// install); the next start, or a preload, has them (#629).
const ABOUT_CLEAR: [&str; 3] = [
    "hud-menu-about-clear-1",
    "hud-menu-about-clear-2",
    "hud-menu-about-clear-3",
];
/// The note after the first Enter on it: the second one does it.
const CONFIRM_CLEAR: &str = "hud-menu-confirm-clear";
/// The line that sets every setting back to the play defaults.
const RESET: usize = 2;
/// The actions that export and import the game's save (`crate::save_share`), and what is said
/// of them while they are picked.
const EXPORT: usize = 3;
const IMPORT: usize = 4;
const ABOUT_EXPORT: [&str; 3] = [
    "hud-menu-about-export-1",
    "hud-menu-about-export-2",
    "hud-menu-about-export-3",
];
const ABOUT_IMPORT: [&str; 3] = [
    "hud-menu-about-import-1",
    "hud-menu-about-import-2",
    "hud-menu-about-import-3",
];
/// The list IMPORT SAVE opens: the saves in `Saves`, then a line back to the settings.
const PICK_TITLE: &str = "hud-menu-pick-title";
const PICK_HELP: &str = "hud-menu-pick-help";
const PICK_NONE: &str = "hud-menu-pick-none";
const PICK_BACK: &str = "hud-menu-pick-back";
const ABOUT_PICK: [&str; 3] = [
    "hud-menu-about-pick-1",
    "hud-menu-about-pick-2",
    "hud-menu-about-pick-3",
];
/// The note after the first Enter on a save in the list: the second one imports it.
const CONFIRM_IMPORT: &str = "hud-menu-confirm-import";
/// The setting that turns MFG Unlocker on, and what is said of it while it is picked.
const MFG: &str = "VICTORY_MFG_UNLOCKER";
/// The setting that forces 3x DLSS frame generation on an RTX 40 card through MFG Unlocker, and
/// what is said of it while it is picked.
const FORCE_MFG: &str = "VICTORY_FORCE_MFG_RTX40";
const ABOUT_FORCE_MFG: [&str; 3] = [
    "hud-menu-about-force-mfg-1",
    "hud-menu-about-force-mfg-2",
    "hud-menu-about-force-mfg-3",
];
const ABOUT_MFG: [&str; 3] = [
    "hud-menu-about-mfg-1",
    "hud-menu-about-mfg-2",
    "hud-menu-about-mfg-3",
];
/// The DLSS setting, and what is said while it is picked on in a start without NVIDIA's files.
const DLSS: &str = "VICTORY_MENU_DLSS";
const ABOUT_NO_DLSS: [&str; 3] = [
    "hud-menu-about-no-dlss-1",
    "hud-menu-about-no-dlss-2",
    "hud-menu-about-no-dlss-3",
];
/// Frame generation that this run did not start with: it is made ready only at a start with it
/// on (a start with it ready but off held some PCs at 14 fps, #515, #574), so turning it on takes
/// a restart; a run started with it on changes it, or turns it off, live.
const ABOUT_FRAMEGEN_RESTART: [&str; 3] = [
    "hud-menu-about-framegen-restart-1",
    "hud-menu-about-framegen-restart-2",
    "hud-menu-about-framegen-restart-3",
];
const FRAMEGEN: &str = "VICTORY_MENU_FRAMEGEN";
/// The console, and the picture row of each: only the one of the console picked is shown.
const CONSOLE: &str = "VICTORY_MENU_CONSOLE";
const X_RES: &str = "VICTORY_MENU_RES";
const S_RES: &str = "VICTORY_MENU_S_RES";
/// The Series S scene sizes and the DLSS mode of each (the picture is 1920x1080). Only DLSS
/// changes it: the title's own FidelityFX path from 540 stopped it at the start (0xc0000094,
/// a division by zero in the title, 2026-11-28), so with DLSS off the scene stays at 720.
/// No 1080 and no DLAA: with its scene at 1920x1080 the Series S title stops during the boot
/// screens (`streamline::Mode::on_console`, #707, #710).
const S_MODES: [(&str, &str); 4] = [("720", "quality"), ("626", "balanced"), ("540", "performance"), ("360", "ultraperformance")];
const ABOUT_S_RES: [&str; 3] = [
    "hud-menu-about-s-res-1",
    "hud-menu-about-s-res-2",
    "hud-menu-about-s-res-3",
];
/// The note after the first Enter on it: the second one does it.
const CONFIRM_PRELOAD: &str = "hud-menu-confirm-preload";
/// The last line of the box: where this build comes from.
const REPO: &str = "GITHUB.COM/TRUSTNO1-CODER/VICTORY-NVIDIA";

/// A setting: the variable, its name in the menu, the values it takes
/// (`""`: not set, the build's own default), and whether a change applies at once.
struct Item {
    var: &'static str,
    label: &'static str,
    values: &'static [(&'static str, &'static str)],
    live: bool,
}

impl Item {
    /// Its values: [`ADAPTER`]'s are the PC's cards, found at the first look.
    fn values(&self) -> &'static [(&'static str, &'static str)] {
        match self.var {
            ADAPTER => adapters(),
            LANGUAGE_SETTING => {
                static LANGUAGES: OnceLock<Vec<(&str, &str)>> = OnceLock::new();
                LANGUAGES.get_or_init(|| std::iter::once(("auto", "locale-auto"))
                    .chain(victory_i18n::available().iter().map(|locale| (locale.tag(), locale.name())))
                    .collect())
            }
            _ => self.values,
        }
    }
}

/// The card the game runs on (`VICTORY_ADAPTER`, a part of its name; empty: the one the monitor
/// is plugged into, else the one with the most memory). Read at the start: a change restarts.
const ADAPTER: &str = "VICTORY_ADAPTER";

/// AUTO, then each card of the PC's with 2 GB of its own memory or more (no virtual displays,
/// no integrated GPUs), by its full name.
fn adapters() -> &'static [(&'static str, &'static str)] {
    static ALL: std::sync::OnceLock<&'static [(&'static str, &'static str)]> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        let mut all: Vec<(&'static str, &'static str)> = vec![("", "hud-menu-auto")];
        #[cfg(windows)]
        // SAFETY: a factory of our own, adapters only described.
        unsafe {
            use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1};
            if let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() {
                for i in 0.. {
                    let Ok(adapter) = factory.EnumAdapters1(i) else { break };
                    let Ok(desc) = adapter.GetDesc1() else { continue };
                    if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 || (desc.DedicatedVideoMemory as u64) < (2 << 30) {
                        continue;
                    }
                    let len = desc.Description.iter().position(|&c| c == 0).unwrap_or(desc.Description.len());
                    let name = String::from_utf16_lossy(&desc.Description[..len]).trim().to_owned();
                    if all.iter().any(|(v, _)| *v == name) {
                        continue;
                    }
                    let gb = (desc.DedicatedVideoMemory as u64 + (512 << 20)) >> 30;
                    let shown = format!("{name} {gb} GB");
                    all.push((Box::leak(name.into_boxed_str()), Box::leak(shown.into_boxed_str())));
                }
            }
        }
        Box::leak(all.into_boxed_slice())
    })
}

const ON_UNSET: &[(&str, &str)] = &[("1", "hud-menu-on"), ("", "hud-menu-off")];
const UNSET_ON: &[(&str, &str)] = &[("", "hud-menu-off"), ("1", "hud-menu-on")];
const STAGES: &[(&str, &str)] = &[("2", "hud-menu-value-2"), ("1", "hud-menu-value-1"), ("0", "hud-menu-value-0-off")];
const ABOUT_SHADOW_LIFT: [&str; 3] = [
    "hud-menu-about-shadow-lift-1",
    "hud-menu-about-shadow-lift-2",
    "hud-menu-about-shadow-lift-3",
];

/// The first value of each is what the launcher starts with.
#[rustfmt::skip]
const ITEMS: &[Item] = &[
    // At the top: what holds the frame rate back, and what helps (panel.rs, `Advisor`; F2).
    Item { var: "VICTORY_ADVISOR", label: "hud-menu-what-limits-fps-f2", values: &[("0", "hud-menu-off"), ("1", "hud-menu-on")], live: true },
    Item { var: LANGUAGE_SETTING, label: "locale-title", values: &[], live: true },
    // The launcher's own choices.
    Item { var: "VICTORY_MENU_DLSS", label: "hud-menu-dlss", values: &[("quality", "hud-menu-quality"), ("balanced", "hud-menu-balanced"), ("performance", "hud-menu-performance"), ("ultraperformance", "hud-menu-ultra-performance"), ("dlaa", "hud-menu-dlaa-native"), ("off", "hud-menu-off")], live: false },
    Item { var: "VICTORY_MENU_FRAMEGEN", label: "hud-menu-frame-generation", values: &[("0", "hud-menu-off"), ("2", "hud-menu-value-2x"), ("3", "hud-menu-value-3x"), ("4", "hud-menu-value-4x"), ("5", "hud-menu-value-5x"), ("6", "hud-menu-value-6x-most")], live: false },
    // DLSS Frame Generation where it runs (RTX 40 and later), else AMD's FSR 3 (2X only).
    Item { var: "VICTORY_MENU_FG_TYPE", label: "hud-menu-frame-gen-type", values: &[("auto", "hud-menu-auto"), ("dlss", "hud-menu-dlss"), ("fsr", "hud-menu-fsr-3-older-cards"), ("fsr4", "hud-menu-fsr-4-experimental")], live: false },
    // Frame generation paused while the title works a Bink movie. In the world it does that
    // about every frame, so ON leaves frame generation off for the whole game (streamline.rs).
    Item { var: "VICTORY_MOVIE_GATE", label: "hud-menu-frame-gen-paused-in-movies", values: UNSET_ON, live: false },
    // Someone else's mod (apps\victory\src\play.rs): downloaded at the next start, then loaded.
    Item { var: MFG, label: "hud-menu-mfg-unlocker-mod-rtx-20-30", values: UNSET_ON, live: false },
    Item { var: FORCE_MFG, label: "hud-menu-force-3x-on-rtx-40-mod", values: UNSET_ON, live: false },
    Item { var: "VICTORY_MENU_FPS", label: "hud-menu-frame-rate-cap", values: &[("1000", "hud-menu-none"), ("120", "hud-menu-value-120"), ("60", "hud-menu-value-60"), ("30", "hud-menu-value-30-the-game")], live: false },
    Item { var: "VICTORY_FPS_LINE", label: "hud-menu-fps-at-the-top", values: &[("1", "hud-menu-on"), ("0", "hud-menu-off")], live: true },
    Item { var: "VICTORY_PANEL", label: "hud-menu-stats-panel-f3", values: &[("0", "hud-menu-off"), ("1", "hud-menu-on")], live: true },
    Item { var: "VICTORY_FULLSCREEN", label: "hud-menu-fullscreen-no-border", values: UNSET_ON, live: false },
    Item { var: "VICTORY_CONTROLS", label: "hud-menu-controls", values: &[("", "hud-menu-auto"), ("keyboard", "hud-menu-keyboard"), ("gamepad", "hud-menu-gamepad"), ("dualsense", "hud-menu-dualsense-native")], live: false },
    Item { var: "VICTORY_MOUSE_CAPTURE", label: "hud-menu-mouse-capture", values: UNSET_ON, live: false },
    // Keys and sensitivity in bindings.ini in %LOCALAPPDATA%\victory (apps\victory\src\play.rs).
    Item { var: "VICTORY_MNK", label: "hud-menu-mouse-and-keyboard", values: UNSET_ON, live: false },
    Item { var: BINDS, label: "hud-menu-key-bindings", values: &[("", "hud-menu-enter-opens")], live: false },
    Item { var: "VICTORY_VEHICLE_AUTO_CENTER", label: "hud-menu-vehicle-auto-center", values: UNSET_ON, live: true },
    Item { var: "VICTORY_IME_ENGLISH", label: "hud-menu-english-keyboard", values: UNSET_ON, live: false },
    // The PC's cards (`adapters`): the list here is only a stand-in.
    Item { var: ADAPTER, label: "hud-menu-gpu", values: &[("", "hud-menu-auto")], live: false },
    Item { var: "VICTORY_MENU_CONSOLE", label: "hud-menu-console", values: &[("series-x", "hud-menu-series-x"), ("series-s", "hud-menu-series-s-faster")], live: false },
    Item { var: X_RES, label: "hud-menu-series-x-picture", values: &[("1440", "hud-menu-value-2560x1440"), ("1080to1440", "hud-menu-value-1080p-to-1440p"), ("4k", "hud-menu-value-3840x2160")], live: false },
    // In place of SERIES X PICTURE when CONSOLE is Series S.
    Item { var: S_RES, label: "hud-menu-series-s-picture", values: &[("720", "hud-menu-value-1280x720-the-game"), ("626", "hud-menu-value-1113x626"), ("540", "hud-menu-value-960x540"), ("360", "hud-menu-value-640x360-fastest")], live: false },
    // The layer's switches.
    // AUTO = what NVIDIA's own override recommends per the mode the picture
    // is actually upscaled at (M for performance, L for ultra performance,
    // K for the rest); DEFAULT is the model the game ships with.
    Item { var: "VICTORY_DLSS_PRESET", label: "hud-menu-dlss-model", values: &[("", "hud-menu-default"), ("auto", "hud-menu-auto-by-mode"), ("k", "hud-menu-k"), ("j", "hud-menu-j"), ("m", "hud-menu-m"), ("l", "hud-menu-l")], live: false },
    Item { var: "VICTORY_AMBIENT", label: "hud-menu-light-estimate", values: &[("0.8", "hud-menu-value-0-8"), ("1", "hud-menu-value-1"), ("0.5", "hud-menu-value-0-5"), ("", "hud-menu-off")], live: false },
    Item { var: "VICTORY_SHADOW_LIFT", label: "hud-menu-gray-shadow-lift", values: &[("0", "hud-menu-value-0-percent-off"), ("0.03", "hud-menu-value-10-percent"), ("0.06", "hud-menu-value-20-percent"), ("0.09", "hud-menu-value-30-percent"), ("0.12", "hud-menu-value-40-percent"), ("0.15", "hud-menu-value-50-percent"), ("0.18", "hud-menu-value-60-percent"), ("0.21", "hud-menu-value-70-percent"), ("0.24", "hud-menu-value-80-percent"), ("0.27", "hud-menu-value-90-percent"), ("0.3", "hud-menu-value-100-percent-max")], live: true },
    Item { var: "VICTORY_PROBE_NEUTRAL", label: "hud-menu-neutral-probe-light", values: &[("0.3", "hud-menu-on"), ("0", "hud-menu-off")], live: false },
    Item { var: "VICTORY_AMBIENT_SPECULAR", label: "hud-menu-reflection-estimate", values: ON_UNSET, live: false },
    Item { var: "VICTORY_AMBIENT_AIR", label: "hud-menu-fog-cap", values: &[("1", "hud-menu-value-1"), ("1.5", "hud-menu-value-1-5"), ("2", "hud-menu-value-2"), ("", "hud-menu-none")], live: false },
    Item { var: "VICTORY_BVH_BUILDER", label: "hud-menu-ray-tracing", values: UNSET_ON, live: false },
    // On unless "0": a file saved by an earlier version holds an empty value (its OFF) or "1",
    // and both start it on, so nobody keeps it off from before by accident (2026-11-27).
    Item { var: "VICTORY_WATER_LIGHT", label: "hud-menu-water-light", values: &[("", "hud-menu-on"), ("0", "hud-menu-off")], live: false },
    Item { var: "VICTORY_LEAVE_OUT", label: "hud-menu-face-relocation-and-heat-haze", values: &[("02384a60fda6f2d0,731a39171b568298", "hud-menu-left-out"), ("", "hud-menu-run-slower-smears")], live: false },
    Item { var: "VICTORY_EARLY_DEPTH", label: "hud-menu-early-depth-test", values: ON_UNSET, live: false },
    Item { var: "VICTORY_WC_NO_BACK", label: "hud-menu-skip-big-copy-backs", values: ON_UNSET, live: false },
    Item { var: "VICTORY_SOFT_VIEWS", label: "hud-menu-soft-views-no-cut-freezes", values: &[("copies", "hud-menu-on"), ("", "hud-menu-off")], live: false },
    Item { var: "VICTORY_TEXTURE_NO_WAIT", label: "hud-menu-texture-no-wait", values: ON_UNSET, live: false },
    Item { var: "VICTORY_PAINTED_EVERY", label: "hud-menu-repainted-textures", values: &[("", "hud-menu-off"), ("1", "hud-menu-every-frame"), ("4", "hud-menu-every-4-frames")], live: false },
    Item { var: "VICTORY_RELAY", label: "hud-menu-relay-speed-triangles", values: STAGES, live: false },
    Item { var: "VICTORY_CARD_STEPS", label: "hud-menu-card-steps", values: STAGES, live: false },
    Item { var: "VICTORY_PLACED_FILLS", label: "hud-menu-constants-after-placed-copies", values: UNSET_ON, live: false },
    Item { var: "VICTORY_NARROW_BARRIERS", label: "hud-menu-narrow-gpu-barriers", values: UNSET_ON, live: false },
    Item { var: "VICTORY_INDIRECT_BATCH", label: "hud-menu-indirect-batch", values: STAGES, live: false },
    Item { var: "VICTORY_CARD_BUFFERS_MIN_KB", label: "hud-menu-card-compares-from-kb", values: &[("64", "hud-menu-value-64"), ("1024", "hud-menu-value-1024")], live: false },
    Item { var: "VICTORY_PORT_CONSTANTS", label: "hud-menu-constants-heap-in-place", values: UNSET_ON, live: false },
    // THIN records the title's list calls on our threads: switches for it and for what goes with it.
    // Faces without skin come from the first start, before the pipelines are made, with THIN on or off
    // (PR 66: RTX 5070, 5070 Ti and 5080); on a Ryzen 5 9600X with an RTX 5080 THIN was the faster
    // (23.6 frames a second against 21.1, warm cache). Frame generation needs the line of submissions:
    // without THIN, ASYNC SUBMIT gives it.
    Item { var: "VICTORY_THIN", label: "hud-menu-thin-lists", values: ON_UNSET, live: false },
    Item { var: "VICTORY_JOIN_PARTS", label: "hud-menu-join-parts", values: &[("8", "hud-menu-value-8"), ("", "hud-menu-value-1-off")], live: false },
    Item { var: "VICTORY_ASYNC_SUBMIT", label: "hud-menu-async-submit-frame-gen-without-thin", values: UNSET_ON, live: false },
];
fn about_text(ids: [&str; 3]) -> [String; 3] {
    ids.map(|id| if id.is_empty() { String::new() } else { tr!(id) })
}

/// What the highlighted line does, in the three lines under the list (the more particular
/// notes, such as [`ABOUT_NO_DLSS`], go first). Every setting has one
/// (`every_line_says_what_it_does`).
fn about_item(var: &str) -> [&'static str; 3] {
    match var {
        LANGUAGE_SETTING => ["hud-menu-language-help", "", ""],
        "VICTORY_ADVISOR" => [
            "hud-menu-setting-advisor-1",
            "hud-menu-setting-advisor-2",
            "hud-menu-setting-advisor-3",
        ],
        DLSS => [
            "hud-menu-setting-dlss-1",
            "hud-menu-setting-dlss-2",
            "hud-menu-setting-dlss-3",
        ],
        FRAMEGEN => [
            "hud-menu-setting-framegen-1",
            "hud-menu-setting-framegen-2",
            "hud-menu-setting-framegen-3",
        ],
        "VICTORY_MENU_FG_TYPE" => [
            "hud-menu-setting-fg-type-1",
            "hud-menu-setting-fg-type-2",
            "hud-menu-setting-fg-type-3",
        ],
        "VICTORY_MOVIE_GATE" => [
            "hud-menu-setting-movie-gate-1",
            "hud-menu-setting-movie-gate-2",
            "hud-menu-setting-movie-gate-3",
        ],
        "VICTORY_MENU_FPS" => [
            "hud-menu-setting-fps-1",
            "hud-menu-setting-fps-2",
            "hud-menu-setting-fps-3",
        ],
        "VICTORY_FPS_LINE" => [
            "hud-menu-setting-fps-line-1",
            "hud-menu-setting-fps-line-2",
            "",
        ],
        "VICTORY_PANEL" => [
            "hud-menu-setting-panel-1",
            "hud-menu-setting-panel-2",
            "hud-menu-setting-panel-3",
        ],
        "VICTORY_FULLSCREEN" => [
            "hud-menu-setting-fullscreen-1",
            "hud-menu-setting-fullscreen-2",
            "",
        ],
        "VICTORY_CONTROLS" => [
            "hud-menu-setting-controls-1",
            "hud-menu-setting-controls-2",
            "hud-menu-setting-controls-3",
        ],
        "VICTORY_MOUSE_CAPTURE" => [
            "hud-menu-setting-mouse-capture-1",
            "hud-menu-setting-mouse-capture-2",
            "",
        ],
        "VICTORY_MNK" => [
            "hud-menu-setting-mnk-1",
            "hud-menu-setting-mnk-2",
            "hud-menu-setting-mnk-3",
        ],
        BINDS => [
            "hud-menu-setting-binds-1",
            "hud-menu-setting-binds-2",
            "hud-menu-setting-binds-3",
        ],
        "VICTORY_VEHICLE_AUTO_CENTER" => [
            "hud-menu-setting-vehicle-auto-center-1",
            "hud-menu-setting-vehicle-auto-center-2",
            "",
        ],
        "VICTORY_IME_ENGLISH" => [
            "hud-menu-setting-ime-english-1",
            "hud-menu-setting-ime-english-2",
            "",
        ],
        ADAPTER => [
            "hud-menu-setting-adapter-1",
            "hud-menu-setting-adapter-2",
            "",
        ],
        "VICTORY_MENU_CONSOLE" => [
            "hud-menu-setting-console-1",
            "hud-menu-setting-console-2",
            "hud-menu-setting-console-3",
        ],
        X_RES => [
            "hud-menu-setting-x-res-1",
            "hud-menu-setting-x-res-2",
            "",
        ],
        S_RES => ABOUT_S_RES,
        "VICTORY_DLSS_PRESET" => [
            "hud-menu-setting-dlss-preset-1",
            "hud-menu-setting-dlss-preset-2",
            "hud-menu-setting-dlss-preset-3",
        ],
        "VICTORY_AMBIENT" => [
            "hud-menu-setting-ambient-1",
            "hud-menu-setting-ambient-2",
            "hud-menu-setting-ambient-3",
        ],
        "VICTORY_PROBE_NEUTRAL" => [
            "hud-menu-setting-probe-neutral-1",
            "hud-menu-setting-probe-neutral-2",
            "hud-menu-setting-probe-neutral-3",
        ],
        "VICTORY_AMBIENT_SPECULAR" => [
            "hud-menu-setting-ambient-specular-1",
            "hud-menu-setting-ambient-specular-2",
            "hud-menu-setting-ambient-specular-3",
        ],
        "VICTORY_AMBIENT_AIR" => [
            "hud-menu-setting-ambient-air-1",
            "hud-menu-setting-ambient-air-2",
            "",
        ],
        "VICTORY_BVH_BUILDER" => [
            "hud-menu-setting-bvh-builder-1",
            "hud-menu-setting-bvh-builder-2",
            "hud-menu-setting-bvh-builder-3",
        ],
        "VICTORY_WATER_LIGHT" => [
            "hud-menu-setting-water-light-1",
            "hud-menu-setting-water-light-2",
            "",
        ],
        "VICTORY_LEAVE_OUT" => [
            "hud-menu-setting-leave-out-1",
            "hud-menu-setting-leave-out-2",
            "hud-menu-setting-leave-out-3",
        ],
        "VICTORY_EARLY_DEPTH" => [
            "hud-menu-setting-early-depth-1",
            "hud-menu-setting-early-depth-2",
            "hud-menu-setting-early-depth-3",
        ],
        "VICTORY_WC_NO_BACK" => [
            "hud-menu-setting-wc-no-back-1",
            "hud-menu-setting-wc-no-back-2",
            "hud-menu-setting-wc-no-back-3",
        ],
        "VICTORY_SOFT_VIEWS" => [
            "hud-menu-setting-soft-views-1",
            "hud-menu-setting-soft-views-2",
            "",
        ],
        "VICTORY_TEXTURE_NO_WAIT" => [
            "hud-menu-setting-texture-no-wait-1",
            "hud-menu-setting-texture-no-wait-2",
            "hud-menu-setting-texture-no-wait-3",
        ],
        "VICTORY_PAINTED_EVERY" => [
            "hud-menu-setting-painted-every-1",
            "hud-menu-setting-painted-every-2",
            "hud-menu-setting-painted-every-3",
        ],
        "VICTORY_RELAY" => [
            "hud-menu-setting-relay-1",
            "hud-menu-setting-relay-2",
            "hud-menu-setting-relay-3",
        ],
        "VICTORY_CARD_STEPS" => [
            "hud-menu-setting-card-steps-1",
            "hud-menu-setting-card-steps-2",
            "hud-menu-setting-card-steps-3",
        ],
        "VICTORY_PLACED_FILLS" => [
            "hud-menu-setting-placed-fills-1",
            "hud-menu-setting-placed-fills-2",
            "",
        ],
        "VICTORY_NARROW_BARRIERS" => [
            "hud-menu-setting-narrow-barriers-1",
            "hud-menu-setting-narrow-barriers-2",
            "hud-menu-setting-narrow-barriers-3",
        ],
        "VICTORY_INDIRECT_BATCH" => [
            "hud-menu-setting-indirect-batch-1",
            "hud-menu-setting-indirect-batch-2",
            "hud-menu-setting-indirect-batch-3",
        ],
        "VICTORY_CARD_BUFFERS_MIN_KB" => [
            "hud-menu-setting-card-buffers-min-kb-1",
            "hud-menu-setting-card-buffers-min-kb-2",
            "hud-menu-setting-card-buffers-min-kb-3",
        ],
        "VICTORY_PORT_CONSTANTS" => [
            "hud-menu-setting-port-constants-1",
            "hud-menu-setting-port-constants-2",
            "hud-menu-setting-port-constants-3",
        ],
        "VICTORY_THIN" => [
            "hud-menu-setting-thin-1",
            "hud-menu-setting-thin-2",
            "hud-menu-setting-thin-3",
        ],
        "VICTORY_JOIN_PARTS" => [
            "hud-menu-setting-join-parts-1",
            "hud-menu-setting-join-parts-2",
            "",
        ],
        "VICTORY_ASYNC_SUBMIT" => [
            "hud-menu-setting-async-submit-1",
            "hud-menu-setting-async-submit-2",
            "",
        ],
        MFG => ABOUT_MFG,
        FORCE_MFG => ABOUT_FORCE_MFG,
        "VICTORY_SHADOW_LIFT" => ABOUT_SHADOW_LIFT,
        _ => [""; 3],
    }
}

/// What the action lines without a note of their own do.
const ABOUT_SAVE_RESTART: [&str; 3] = [
    "hud-menu-about-save-restart-1",
    "hud-menu-about-save-restart-2",
    "",
];
const ABOUT_SAVE_NEXT: [&str; 3] = [
    "hud-menu-about-save-next-1",
    "hud-menu-about-save-next-2",
    "",
];
const ABOUT_RESET: [&str; 3] = [
    "hud-menu-about-reset-1",
    "hud-menu-about-reset-2",
    "",
];
const ABOUT_CLOSE: [&str; 3] = [
    "hud-menu-about-close-1",
    "",
    "",
];
const ABOUT_SAVE_QUIT: [&str; 3] = [
    "hud-menu-about-save-quit-1",
    "hud-menu-about-save-quit-2",
    "",
];
/// The lines after the settings; the three that save are the last.
const ACTIONS: [&str; 9] = [
    "hud-menu-preload-shaders-restarts-the-game",
    "hud-menu-clear-shader-cache-restarts-the-game",
    "hud-menu-reset-all-to-play-defaults",
    "hud-menu-export-save-to-saves-in-the-game-folder",
    "hud-menu-import-save-pick-from-saves",
    "hud-menu-close",
    "hud-menu-save-and-close-game",
    "hud-menu-save-and-restart-now",
    "hud-menu-save-for-next-start",
];
/// The line that closes the menu, and the lines that save: and close the game, and start it
/// again, and no more.
const CLOSE: usize = 5;
const SAVE_QUIT: usize = 6;
const SAVE_RESTART: usize = 7;
const SAVE_NEXT: usize = 8;
/// The line under MOUSE AND KEYBOARD that opens the list of key bindings ([`binds`]):
/// a setting of one value, never saved.
const BINDS: &str = "VICTORY_MENU_KEY_BINDINGS";
const BINDS_TITLE: &str = "hud-menu-binds-title";
const BINDS_HELP: &str = "hud-menu-binds-help";
const BINDS_BACK: &str = "hud-menu-binds-back";
const BINDS_OFF: &str = "hud-menu-binds-off";
const ABOUT_BINDS: [&str; 3] = [
    "hud-menu-about-binds-1",
    "hud-menu-about-binds-2",
    "hud-menu-about-binds-3",
];

/// What the start a restart asks for does before the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Then {
    /// Nothing: the game at once.
    Play,
    /// Makes every shader first (`VICTORY_PRELOAD=1`, for that start alone).
    Preload,
    /// Deletes the shaders and pipelines made so far first (`VICTORY_CLEAR_SHADERS=1`, for that
    /// start alone).
    ClearShaders,
}

impl Then {
    /// The PowerShell that sets the start's variable, before the launcher's command.
    fn switch(self) -> &'static str {
        match self {
            Then::Play => "",
            Then::Preload => "$env:VICTORY_PRELOAD='1'; ",
            Then::ClearShaders => "$env:VICTORY_CLEAR_SHADERS='1'; ",
        }
    }
}

fn get(var: &str) -> String {
    std::env::var(var).unwrap_or_default()
}

/// Where the menu saves: the file `VICTORY_MENU_FILE` names (`victory play` sets it); else,
/// however the game was started (a script, another launcher), the one `victory play` reads at
/// every start, `victory-settings.txt` in `VICTORY_HOME` or `%LOCALAPPDATA%\victory`.
fn settings_file() -> Option<std::path::PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(std::path::PathBuf::from);
    set("VICTORY_MENU_FILE")
        .or_else(|| set("VICTORY_HOME").map(|home| home.join("victory-settings.txt")))
        .or_else(|| set("LOCALAPPDATA").map(|base| base.join("victory").join("victory-settings.txt")))
}

/// The first start of a new victory.exe: the seconds it plays before it starts
/// again by itself (`VICTORY_WARMUP_RESTART`, set by the launcher while the exe
/// has no mark under `%LOCALAPPDATA%\victory\warmed`). On the RTX 5070, every
/// new build's first run stayed at a flat 14 fps (Present ~40 ms) for as long as
/// it ran, and every later run was normal (27-29 fps), even after a first run of
/// 45 seconds; a copy of an exe already run was fast at once (2026-11-27). Likely
/// the driver's cache of the program; not ours to fix, so it is run through once.
/// Draws in a frame from which the warm-up's time counts: the game's scenes
/// (loading into the world: about 300, in the world: thousands), not its
/// title screen and menus (about 10).
const SCENE_DRAWS: u64 = 100;

pub(crate) fn warmup_seconds() -> Option<u64> {
    get("VICTORY_WARMUP_RESTART").parse().ok().filter(|s| *s > 0)
}

/// Marks this victory.exe as warmed up, whether it went down. Only a
/// written mark can end the warm-up: the launcher arms a new one whenever
/// none exists (`apps/victory/src/play.rs`, `warmup_mark`), so the write's
/// result is what decides whether the restart is safe to do.
fn mark_written(mark: &std::path::Path) -> bool {
    if let Some(dir) = mark.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(mark, "this victory.exe was warmed up (its first start, then a restart)\r\n").is_ok()
}

/// The start's notice lines for the warm-up start ([`warmup_seconds`]).
pub(crate) fn warmup_notice(seconds: u64) -> Vec<String> {
    vec![
        tr!("hud-warmup-first"),
        tr!("hud-warmup-restart", "seconds" => seconds),
        tr!("hud-warmup-load"),
        tr!("hud-warmup-once"),
        tr!("hud-warmup-why"),
        String::new(),
    ]
}

/// Starts `command_line` in a console window of its own, with that console's input and output.
/// (`std::process::Command` always hands its child this process's standard handles: the restarted
/// launcher then wrote into the old launcher's pipe and log, not its own window, and kept the old
/// launcher waiting on that pipe.)
fn new_console(command_line: &str, cwd: Option<&std::ffi::OsStr>) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{CREATE_NEW_CONSOLE, CreateProcessW, PROCESS_INFORMATION, STARTUPINFOW};
    let mut line: Vec<u16> = command_line.encode_utf16().chain(Some(0)).collect();
    let cwd = cwd.map(|p| p.encode_wide().chain(Some(0)).collect::<Vec<_>>());
    // SAFETY: plain structs, zero is their empty value.
    let mut startup: STARTUPINFOW = unsafe { std::mem::zeroed() };
    startup.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
    let mut process: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: `line` is a writable, terminated UTF-16 string; no handles inherited; this
    // process's environment. The optional directory stays alive through the call.
    let made = unsafe {
        CreateProcessW(
            std::ptr::null(),
            line.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            CREATE_NEW_CONSOLE,
            std::ptr::null(),
            cwd.as_ref().map_or(std::ptr::null(), |p| p.as_ptr()),
            &startup,
            &mut process,
        )
    };
    if made == 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: the two handles CreateProcessW gave, closed once.
    unsafe {
        CloseHandle(process.hThread);
        CloseHandle(process.hProcess);
    }
    Ok(())
}

/// Whether a change of `item` shows at once. Frame generation does when this run started with
/// it ready (the launcher asks for that whenever Streamline is there).
fn live(item: &Item) -> bool {
    item.live || (item.var == "VICTORY_MENU_FRAMEGEN" && crate::streamline::framegen_live())
}

/// Whether the frame-rate line is shown at the top while the menu is closed
/// (`VICTORY_FPS_LINE=0`: not; the menu changes it).
fn fps_line_on() -> &'static AtomicBool {
    static ON: OnceLock<AtomicBool> = OnceLock::new();
    ON.get_or_init(|| AtomicBool::new(std::env::var_os("VICTORY_FPS_LINE").is_none_or(|v| v != "0")))
}

type FpsKey = (u64, u32, u32);

/// The rendered FPS in tenths and the displayed frame multiplier.
fn fps_line() -> Option<(u32, u32)> {
    if !fps_line_on().load(Ordering::Relaxed) {
        return None;
    }
    // The stats panel has that corner (F3), and says the same.
    if super::panel::shown().load(Ordering::Relaxed) {
        return None;
    }
    let fps = super::METER_FPS_TENTHS.load(Ordering::Relaxed);
    (fps > 0).then(|| (fps, crate::streamline::shown_per_frame()))
}

fn fps_text((tenths, per): (u32, u32)) -> String {
    let fps = f64::from(tenths) / 10.0;
    if per == 1 {
        tr!("hud-fps", "fps" => format!("{fps:.1}"))
    } else {
        tr!("hud-fps-generated", "fps" => format!("{fps:.1}"), "shown" => format!("{:.1}", fps * f64::from(per)))
    }
}

/// The index of `value` among the item's values (an unknown value: shown as
/// itself, at the end).
fn index_of(item: &Item, value: &str) -> Option<usize> {
    if item.var == "VICTORY_SHADOW_LIFT" && value.is_empty() {
        return Some(0);
    }
    item.values().iter().position(|(v, _)| *v == value)
}

/// What the menu shows for `value`: its label, an unknown value as itself,
/// and a value the launcher did not set (a start without play.ps1) as
/// "NOT SET" rather than a blank.
fn shown_value(item: &Item, value: &str) -> String {
    match index_of(item, value) {
        Some(i) if i > 0 && matches!(item.var, ADAPTER | LANGUAGE_SETTING) => item.values()[i].1.to_owned(),
        Some(i) => tr!(item.values()[i].1),
        None if value.is_empty() => tr!("hud-menu-not-set"),
        None => value.to_owned(),
    }
}

#[derive(Clone, Copy)]
enum MenuKey {
    Keyboard(u16),
    Pad(u16),
}

static MENU_KEYS: Mutex<Vec<MenuKey>> = Mutex::new(Vec::new());

// A toggle stays pending until the frame has applied it or focus loss cancels it.
// The input sampler can run many times before a single presented frame.
static PAD_TOGGLES: AtomicUsize = AtomicUsize::new(0);
// Invalidate pad events even if a frame has already taken them out of the queue.
static PAD_GENERATION: AtomicUsize = AtomicUsize::new(0);

/// Whether F1 is open, and whether a controller toggle is queued or being processed.
pub fn settings_pad_capture() -> (bool, bool) {
    let pending = PAD_TOGGLES.load(Ordering::Acquire) != 0;
    (crate::SETTINGS_MENU_OPEN.load(Ordering::Relaxed), pending)
}

/// Queue a controller action from GameInput's pad sampler. When the pad loses
/// focus or disconnects, cancel its unconsumed actions. Keyboard events retain
/// their original order in both cases.
pub fn settings_pad_key(key: Option<u16>) {
    let mut keys = MENU_KEYS.lock().unwrap_or_else(|e| e.into_inner());
    match key {
        Some(vk) => {
            if vk == VK_F1 {
                PAD_TOGGLES.fetch_add(1, Ordering::Relaxed);
            }
            keys.push(MenuKey::Pad(vk));
        }
        None => {
            PAD_GENERATION.fetch_add(1, Ordering::Release);
            keys.retain(|key| {
                if matches!(key, MenuKey::Pad(VK_F1)) {
                    PAD_TOGGLES.fetch_sub(1, Ordering::Release);
                }
                matches!(key, MenuKey::Keyboard(_))
            });
        }
    }
}

fn focused() -> bool {
    let mut process = 0;
    // SAFETY: plain queries; room for the answer.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
    process == std::process::id()
}

/// Keys pressed, gathered on a thread of their own every 10 ms: a frame
/// lasts 50 ms and more, and a short press would fall between two frames.
fn watch_keys() {
    static WATCH: std::sync::Once = std::sync::Once::new();
    WATCH.call_once(|| {
        let _ = std::thread::Builder::new().name("settings menu keys".into()).spawn(|| {
            const WATCHED: [u16; 7] = [VK_F1, VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_RETURN, VK_ESCAPE];
            let mut was = [false; WATCHED.len()];
            loop {
                std::thread::sleep(Duration::from_millis(10));
                let ours = focused();
                for (i, &vk) in WATCHED.iter().enumerate() {
                    // SAFETY: a plain query.
                    let down = ours && unsafe { GetAsyncKeyState(i32::from(vk)) } < 0;
                    if down && !was[i] {
                        MENU_KEYS.lock().unwrap_or_else(|e| e.into_inner()).push(MenuKey::Keyboard(vk));
                    }
                    was[i] = down;
                }
            }
        });
    });
}

/// The menu of a presenter.
pub(super) struct Menu {
    /// The values chosen, by item (as at start until changed).
    values: Vec<String>,
    /// The values at start.
    started: Vec<String>,
    /// The line picked: an item, or an action after them.
    at: usize,
    note: String,
    changed: bool,
    /// The last FPS sample rendered, with its measured bounds.
    painted: Option<(FpsKey, (u32, u32))>,
    fps_buffers: Option<Buffers>,
    buffers: Option<Buffers>,
    failed: bool,
    /// The saves in `Saves` that can be imported (read when the menu opens), and the line
    /// picked in their list (`imports.len()`: the line back), shown while `picking`.
    imports: Vec<String>,
    import_at: usize,
    picking: bool,
    /// The key bindings list, while it is shown.
    binds: Option<binds::Binds>,
}

impl Menu {
    pub(super) fn new() -> Menu {
        // Start the key thread now: F1 must be seen while the menu is closed.
        watch_keys();
        // `VICTORY_MENU_OPEN=1`: shown from the start (to look at it in a run nobody presses keys in).
        if std::env::var_os("VICTORY_MENU_OPEN").is_some_and(|v| v == "1") {
            crate::SETTINGS_MENU_OPEN.store(true, Ordering::Relaxed);
        }
        let values: Vec<String> = ITEMS
            .iter()
            .map(|i| {
                let v = get(i.var);
                if i.var == LANGUAGE_SETTING {
                    victory_i18n::selection().to_owned()
                } else if i.var == "VICTORY_VEHICLE_AUTO_CENTER" && v != "1" {
                    String::new()
                } else {
                    v
                }
            })
            .collect();
        Menu { started: values.clone(), values, at: 0, note: String::new(), changed: true, painted: None, fps_buffers: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: None }
    }

    fn open() -> bool {
        crate::SETTINGS_MENU_OPEN.load(Ordering::Relaxed)
    }

    /// The value of the setting `var` as the menu holds it now.
    fn value(&self, var: &str) -> &str {
        ITEMS.iter().position(|i| i.var == var).map_or("", |i| self.values[i].as_str())
    }

    /// Row `row` is left out: the picture row of the console not picked.
    fn hidden(&self, row: usize) -> bool {
        let series_s = self.value(CONSOLE) == "series-s";
        ITEMS.get(row).is_some_and(|i| if series_s { i.var == X_RES } else { i.var == S_RES })
    }

    /// The rows shown, settings then actions.
    fn rows(&self) -> Vec<usize> {
        (0..ITEMS.len() + ACTIONS.len()).filter(|r| !self.hidden(*r)).collect()
    }

    /// The row shown `step` (+1 / -1) from the one picked, round the ends.
    fn step(&self, step: isize) -> usize {
        let rows = self.rows();
        let n = rows.len() as isize;
        match rows.iter().position(|r| *r == self.at) {
            Some(p) => rows[(p as isize + step).rem_euclid(n) as usize],
            None => rows.iter().copied().find(|r| *r > self.at).unwrap_or(rows[0]),
        }
    }

    fn lines(&self) -> Vec<String> {
        self.lines_with_streamline(std::env::var_os("VICTORY_STREAMLINE_DIR").is_some())
    }

    fn lines_with_streamline(&self, streamline_configured: bool) -> Vec<String> {
        if self.picking {
            return self.pick_lines();
        }
        if let Some(b) = &self.binds {
            return self.bind_lines(b);
        }
        let rows = self.rows();
        let total = rows.len();
        let at = rows.iter().position(|r| *r == self.at).unwrap_or(0);
        let first = at.saturating_sub(ROWS / 2).min(total.saturating_sub(ROWS));
        let pad_help = "hud-menu-pad-help";
        let (title, help) = match crate::settings_pad_mode() {
            crate::SettingsPadMode::StickShortcut => ("hud-menu-title-pad-shortcut", pad_help),
            crate::SettingsPadMode::MenuOnly => ("hud-menu-title-pad", pad_help),
            crate::SettingsPadMode::Off => ("hud-menu-title", "hud-menu-keyboard-help"),
        };
        let mut out = vec![tr!(title), tr!(help), String::new()];
        for &row in &rows[first..(first + ROWS).min(total)] {
            let cursor = if row == self.at { '>' } else { ' ' };
            let line = if let Some(item) = ITEMS.get(row) {
                let value = &self.values[row];
                let shown = shown_value(item, value);
                let mark = match (*value != self.started[row], live(item)) {
                    (true, true) => tr!("hud-menu-changed-live"),
                    (true, false) => "*".to_owned(),
                    (false, true) => tr!("hud-menu-live"),
                    (false, false) => String::new(),
                };
                tr!("hud-menu-row", "cursor" => cursor.to_string(), "label" => tr!(item.label), "value" => shown, "mark" => mark)
            } else {
                format!("{cursor} {}", tr!(ACTIONS[row - ITEMS.len()]))
            };
            out.push(line);
        }
        while out.len() < 3 + ROWS {
            out.push(String::new());
        }
        out.push(String::new());
        let about = if self.at == ITEMS.len() + PRELOAD {
            ABOUT_PRELOAD
        } else if self.at == ITEMS.len() + CLEAR {
            ABOUT_CLEAR
        } else if self.at == ITEMS.len() + EXPORT {
            ABOUT_EXPORT
        } else if self.at == ITEMS.len() + IMPORT {
            ABOUT_IMPORT
        } else if ITEMS.get(self.at).is_some_and(|i| i.var == MFG) {
            ABOUT_MFG
        } else if ITEMS.get(self.at).is_some_and(|i| i.var == S_RES) {
            ABOUT_S_RES
        } else if ITEMS.get(self.at).is_some_and(|i| i.var == FORCE_MFG) {
            ABOUT_FORCE_MFG
        } else if ITEMS.get(self.at).is_some_and(|i| i.var == "VICTORY_SHADOW_LIFT") {
            ABOUT_SHADOW_LIFT
        } else if ITEMS.get(self.at).is_some_and(|i| i.var == DLSS)
            && !matches!(self.values[self.at].as_str(), "" | "off")
            && !streamline_configured
        {
            ABOUT_NO_DLSS
        } else if ITEMS.get(self.at).is_some_and(|i| i.var == FRAMEGEN && !live(i))
            && !matches!(self.values[self.at].as_str(), "" | "0")
        {
            ABOUT_FRAMEGEN_RESTART
        } else if self.at == ITEMS.len() + SAVE_RESTART {
            ABOUT_SAVE_RESTART
        } else if self.at == ITEMS.len() + SAVE_NEXT {
            ABOUT_SAVE_NEXT
        } else if self.at == ITEMS.len() + SAVE_QUIT {
            ABOUT_SAVE_QUIT
        } else if self.at == ITEMS.len() + RESET {
            ABOUT_RESET
        } else if self.at == ITEMS.len() + CLOSE {
            ABOUT_CLOSE
        } else {
            ITEMS.get(self.at).map_or([""; 3], |i| about_item(i.var))
        };
        out.extend(about_text(about));
        out.push(if self.note.is_empty() { tr!("hud-menu-change-notice") } else { self.note.clone() });
        out.push(REPO.to_owned());
        out
    }

    /// The list KEY BINDINGS opens, in the box's lines.
    fn bind_lines(&self, b: &binds::Binds) -> Vec<String> {
        let mut out = vec![tr!(BINDS_TITLE), tr!(BINDS_HELP), String::new()];
        let total = binds::ROWS.len() + 1;
        let first = b.at.saturating_sub(ROWS / 2).min(total.saturating_sub(ROWS));
        for row in first..(first + ROWS).min(total) {
            let cursor = if row == b.at { '>' } else { ' ' };
            let line = match binds::ROWS.get(row) {
                Some((name, label)) => {
                    let value = b.value(name);
                    format!("{cursor} {}  {}", tr!(label), if value.is_empty() { tr!("hud-menu-none") } else { value })
                }
                None => format!("{cursor} {}", tr!(BINDS_BACK)),
            };
            out.push(line);
        }
        while out.len() < 3 + ROWS {
            out.push(String::new());
        }
        out.push(String::new());
        out.extend(about_text(ABOUT_BINDS));
        out.push(if self.note.is_empty() { tr!("hud-menu-change-notice") } else { self.note.clone() });
        out.push(REPO.to_owned());
        out
    }

    /// While a binding waits for its key: the key or button pressed is written.
    fn hear_binding(&mut self) {
        let Some(b) = self.binds.as_mut() else { return };
        let Some(vk) = b.heard() else { return };
        let (name, label) = binds::ROWS[b.at];
        let key = binds::name(vk);
        self.note = if b.set(name, &key) { tr!("hud-menu-binding-set", "label" => tr!(label), "value" => key.to_ascii_uppercase()) } else { tr!("hud-menu-binding-save-error") };
        self.changed = true;
    }

    /// The list IMPORT SAVE opens, in the box's lines.
    fn pick_lines(&self) -> Vec<String> {
        let (title, help) = if crate::settings_pad_mode() != crate::SettingsPadMode::Off {
            ("hud-menu-pick-title-pad", "hud-menu-pick-help-pad")
        } else {
            (PICK_TITLE, PICK_HELP)
        };
        let mut out = vec![tr!(title), tr!(help), String::new()];
        if self.imports.is_empty() {
            out.push(tr!(PICK_NONE));
        }
        let rows = ROWS - (out.len() - 3);
        let total = self.imports.len() + 1;
        let first = self.import_at.saturating_sub(rows / 2).min(total.saturating_sub(rows));
        for row in first..(first + rows).min(total) {
            let cursor = if row == self.import_at { '>' } else { ' ' };
            let name = self.imports.get(row).cloned().unwrap_or_else(|| tr!(PICK_BACK));
            out.push(format!("{cursor} {name}"));
        }
        while out.len() < 3 + ROWS {
            out.push(String::new());
        }
        out.push(String::new());
        out.extend(about_text(ABOUT_PICK));
        out.push(if self.note.is_empty() { tr!("hud-menu-save-count", "count" => self.imports.len()) } else { self.note.clone() });
        out.push(REPO.to_owned());
        out
    }

    /// Changes item `i` by `step` (+1 / -1) through its values.
    fn change(&mut self, i: usize, step: isize) {
        let item = &ITEMS[i];
        let n = item.values().len() as isize;
        let now = index_of(item, &self.values[i]).map_or(-1, |x| x as isize);
        let mut next = if now < 0 { if step > 0 { 0 } else { n - 1 } } else { (now + step).rem_euclid(n) };
        // No DLAA on Series S (`S_MODES`): the DLSS line goes past it.
        if item.var == DLSS && item.values()[next as usize].0 == "dlaa" && self.value(CONSOLE) == "series-s" {
            next = (next + step.signum()).rem_euclid(n);
        }
        self.values[i] = item.values()[next as usize].0.to_owned();
        if live(item) {
            self.apply_live(i);
        }
        self.note.clear();
        if item.var == FRAMEGEN && !live(item) && !matches!(self.values[i].as_str(), "" | "0") {
            self.note = tr!("hud-menu-fg-needs-restart");
        }
        self.match_series_s(item.var);
    }

    /// On Series S the scene's size and DLSS's mode are one choice: a change of either
    /// (`changed`) sets the other. DLSS off is the game's 720, and 720 picked leaves it off.
    fn match_series_s(&mut self, changed: &str) {
        let (Some(dlss), Some(res)) = (ITEMS.iter().position(|i| i.var == DLSS), ITEMS.iter().position(|i| i.var == S_RES)) else {
            return;
        };
        if self.value(CONSOLE) != "series-s" {
            return;
        }
        // DLAA, picked on Series X before the console changed: the game's 720 at quality.
        if self.values[dlss] == "dlaa" {
            "quality".clone_into(&mut self.values[dlss]);
            "720".clone_into(&mut self.values[res]);
            return;
        }
        let off = matches!(self.values[dlss].as_str(), "" | "off");
        if changed == DLSS {
            let size = S_MODES.iter().find(|(_, m)| *m == self.values[dlss]).map_or("720", |(s, _)| *s);
            size.clone_into(&mut self.values[res]);
        } else if changed == S_RES
            && !(off && self.values[res] == "720")
            && let Some((_, mode)) = S_MODES.iter().find(|(s, _)| *s == self.values[res])
        {
            (*mode).clone_into(&mut self.values[dlss]);
        }
    }

    /// A setting the build reads at each use: changed in this run's environment at once.
    fn apply_live(&self, i: usize) {
        let (var, value) = (ITEMS[i].var, &self.values[i]);
        if var == LANGUAGE_SETTING {
            victory_i18n::select(value);
            return;
        }
        // SAFETY: the variables changed here are read by this build with
        // std::env::var at each use; Windows' environment block is locked by
        // the process heap's routines, and std holds its own lock.
        unsafe {
            if value.is_empty() {
                std::env::remove_var(var);
            } else {
                std::env::set_var(var, value);
            }
        }
        match var {
            // Off (0) or the frames shown for each one rendered, from the next present on.
            "VICTORY_MENU_FRAMEGEN" => crate::streamline::set_framegen(value.parse().unwrap_or(0)),
            "VICTORY_FPS_LINE" => fps_line_on().store(value != "0", Ordering::Relaxed),
            "VICTORY_PANEL" => super::panel::shown().store(value == "1", Ordering::Relaxed),
            "VICTORY_ADVISOR" => super::panel::advisor_shown().store(value == "1", Ordering::Relaxed),
            _ => {}
        }
    }

    /// Writes the changed values over those in the settings file.
    fn save(&mut self) -> bool {
        let Some(path) = settings_file() else {
            self.note = tr!("hud-menu-no-settings-folder");
            return false;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let mut kept: Vec<(String, String)> = std::fs::read_to_string(&path)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| l.split_once('=').map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned())))
            .filter(|(k, _)| k.starts_with("VICTORY_"))
            .collect();
        for (i, item) in ITEMS.iter().enumerate() {
            if self.values[i] == self.started[i] {
                continue;
            }
            kept.retain(|(k, _)| k != item.var);
            kept.push((item.var.to_owned(), self.values[i].clone()));
        }
        let mut text = String::from("# Saved by the F1 menu; applied over the play settings at every start (an empty value: unset).\r\n");
        for (k, v) in &kept {
            text.push_str(&format!("{k}={v}\r\n"));
        }
        match std::fs::write(&path, text) {
            Ok(()) => {
                victory_i18n::log!(tracing::Level::INFO, "log-gpu-menu-settings-menu-saved", {}, path = %path.display(),);
                self.started = self.values.clone();
                self.note = if std::env::var_os("VICTORY_MENU_FILE").is_some() {
                    tr!("hud-menu-saved-next-run")
                } else {
                    // Started some other way (a script, another launcher): the file `victory play`
                    // reads at every start, which this start did not.
                    tr!("hud-menu-saved-when-launched")
                };
                true
            }
            Err(e) => {
                victory_i18n::log!(tracing::Level::WARN, "log-gpu-menu-settings-menu-not-saved", {}, error = %e,);
                self.note = tr!("hud-menu-settings-save-error");
                false
            }
        }
    }

    /// Starts the launcher again in a new console, a few seconds on, and ends this run.
    /// `then` says what that start does before the game ([`Then::switch`]).
    fn restart(&mut self, then: Then) {
        self.restart_as(then, false);
    }

    /// [`Menu::restart`]; `own_command`: without the launcher's line (a start of victory.exe by
    /// hand), with the command this process was started with (a save import, which must not
    /// leave the game running; the settings' restarts keep asking for the launcher).
    fn restart_as(&mut self, then: Then, own_command: bool) {
        let quoted = |s: &std::ffi::OsStr| format!("'{}'", s.to_string_lossy().replace('\'', "''"));
        let (play, args) = match std::env::var_os("VICTORY_MENU_PLAY") {
            // By its variable, not its text: PowerShell also reads typographic quotes as quotes,
            // and a launcher's path with one broke the quoted command (#563).
            Some(_) => ("$env:VICTORY_MENU_PLAY".to_owned(), get("VICTORY_MENU_ARGS")),
            None => {
                let Some(exe) = std::env::current_exe().ok().filter(|_| own_command) else {
                    self.note = tr!("hud-menu-saved-manual-restart");
                    return;
                };
                let args: Vec<String> = std::env::args_os().skip(1).map(|a| quoted(&a)).collect();
                (quoted(exe.as_os_str()), args.join(" "))
            }
        };
        let cwd = std::env::var_os("VICTORY_MENU_CWD").filter(|p| !p.is_empty());
        // What that start does first is asked by a variable both launchers read (victory.exe's
        // preload is `--preload`, the script's `-Preload`: the script's flag given to victory.exe
        // was refused, and the window closed before it could be read, 2026-11-27). A launcher that
        // fails keeps its window until Enter.
        // Pass the translated prompt as UTF-16 units so punctuation cannot
        // be interpreted as PowerShell syntax by the new console.
        let prompt = tr!("hud-menu-restart-console-error").encode_utf16()
            .map(|unit| unit.to_string()).collect::<Vec<_>>().join(",");
        let command = format!(
            "Start-Sleep 3; {}& {play} {args}; if ($LASTEXITCODE) {{ Read-Host (-join [char[]] @({prompt})) }}",
            then.switch()
        );
        let shell = format!(
            "powershell.exe -NoProfile -ExecutionPolicy Bypass -Command \"{}\"",
            command.replace('"', "\\\"")
        );
        match new_console(&shell, cwd.as_deref()) {
            Ok(()) => {
                victory_i18n::log!(tracing::Level::INFO, "log-gpu-menu-settings-menu-restarting", {}, command, ?then,);
                // Ended at once: std::process::exit runs the DLLs' unloading, which with
                // Streamline loaded did not come back (a windowless leftover process).
                // SAFETY: this process, with nothing of its own left to save.
                unsafe {
                    use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
                    TerminateProcess(GetCurrentProcess(), 0);
                }
                std::process::exit(0);
            }
            Err(e) => {
                victory_i18n::log!(tracing::Level::WARN, "log-gpu-menu-settings-menu-restart-failed", {}, error = %e,);
                self.note = tr!("hud-menu-saved-restart-error");
            }
        }
    }

    /// The warm-up start ([`warmup_seconds`]): once the game has drawn whole
    /// scenes for that long, this exe is marked as warmed up
    /// (`VICTORY_WARMUP_MARK`) and the game starts again. The time counts
    /// from the first frame of [`SCENE_DRAWS`] draws or more, not from the
    /// start: a player who waited on the title screen ("press A", about ten
    /// draws a frame) was restarted after 20 seconds and still had the 14 fps
    /// first run after it (2026-11-27).
    fn warmup(&mut self) {
        static BEGAN: OnceLock<std::time::Instant> = OnceLock::new();
        static DONE: AtomicBool = AtomicBool::new(false);
        static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let Some(seconds) = warmup_seconds() else { return };
        if DONE.load(Ordering::Relaxed) {
            return;
        }
        let ever = crate::list::draws_ever();
        let this_frame = ever.saturating_sub(LAST.swap(ever, Ordering::Relaxed));
        if BEGAN.get().is_none() && this_frame < SCENE_DRAWS {
            return;
        }
        if BEGAN.get_or_init(std::time::Instant::now).elapsed() < Duration::from_secs(seconds) {
            return;
        }
        DONE.store(true, Ordering::Relaxed);
        let mark = std::path::PathBuf::from(get("VICTORY_WARMUP_MARK"));
        let marked = mark.as_os_str().is_empty() || mark_written(&mark);
        if marked {
            victory_i18n::log!(tracing::Level::INFO, "log-gpu-menu-first-start-of-this-victory-exe-warmed", {}, seconds, mark = %mark.display(),);
            self.restart(Then::Play);
        } else {
            // The launcher arms a warm-up whenever no mark exists: one the
            // host could not write would have the game come back here for
            // ever, so this start goes on at its slow pace instead.
            victory_i18n::log!(tracing::Level::WARN, "log-gpu-menu-first-start-the-warmed-mark-could-not", {}, mark = %mark.display(),);
            self.note = tr!("hud-menu-warmup-mark-error");
        }
    }

    /// Reads which saves `Saves` holds, keeping the one picked if it is still there.
    fn read_imports(&mut self) {
        let picked = self.imports.get(self.import_at).cloned();
        self.imports = crate::save_share::share().map(|s| crate::save_share::exports(&s)).unwrap_or_default();
        self.import_at = picked.and_then(|p| self.imports.iter().position(|n| *n == p)).unwrap_or(0);
    }

    /// Writes the game's save into a new zip in `Saves`.
    fn export_save(&mut self) {
        let (Some(data), Some(share)) = (crate::save_share::data(), crate::save_share::share()) else {
            self.note = tr!("hud-menu-unknown-save-folder");
            return;
        };
        let name = format!("save {}", crate::save_share::stamp());
        match crate::save_share::export(&data, &share, &name) {
            Ok(to) => {
                victory_i18n::log!(tracing::Level::INFO, "log-gpu-menu-settings-menu-save-exported", {}, to = %to.display(),);
                self.note = tr!("hud-menu-exported", "name" => name);
                self.read_imports();
            }
            Err(e) => {
                victory_i18n::log!(tracing::Level::WARN, "log-gpu-menu-settings-menu-save-not-exported", {}, error = %e, share = %share.display(),);
                self.note = if e.kind() == std::io::ErrorKind::NotFound {
                    tr!("hud-menu-nothing-to-export")
                } else {
                    tr!("hud-menu-export-error")
                };
            }
        }
    }

    /// Stages the save picked to be put in place at the next start, and starts the game again.
    fn import_save(&mut self) {
        let (Some(data), Some(share)) = (crate::save_share::data(), crate::save_share::share()) else {
            self.note = tr!("hud-menu-unknown-save-folder");
            return;
        };
        let Some(name) = self.imports.get(self.import_at).cloned() else {
            self.note = tr!("hud-menu-no-save-to-import");
            return;
        };
        if let Err(e) = crate::save_share::stage(&data, &share, &name) {
            victory_i18n::log!(tracing::Level::WARN, "log-gpu-menu-settings-menu-save-import-not-staged", {}, error = %e, name,);
            self.note = if e.kind() == std::io::ErrorKind::NotFound {
                tr!("hud-menu-zip-no-save")
            } else {
                tr!("hud-menu-zip-damaged")
            };
            return;
        }
        victory_i18n::log!(tracing::Level::INFO, "log-gpu-menu-settings-menu-save-import-staged-put-in", {}, name,);
        // At once, before an autosave of this run (the staged save replaces the live one at
        // the start, so the import itself is safe either way). Back here only if it failed.
        self.note.clear();
        self.restart_as(Then::Play, true);
        if !self.note.is_empty() {
            self.note = tr!("hud-menu-imported-restart-error");
        }
    }

    /// Removes the settings file: the launcher's own settings at the next start.
    fn reset(&mut self) {
        if let Some(path) = settings_file() {
            let _ = std::fs::remove_file(path);
        }
        self.note = tr!("hud-menu-reset");
    }

    /// Changes a setting and saves it at once: many players changed settings and closed the
    /// menu without the save lines, and lost them. The save lines stay (and restart, preload).
    fn change_and_save(&mut self, i: usize, step: isize) {
        self.change(i, step);
        if self.save() && live(&ITEMS[i]) {
            self.note = tr!("hud-menu-saved-live");
        }
    }

    /// A frame was presented: the keys pressed since the last one.
    pub(super) fn frame(&mut self) {
        self.warmup();
        let (pressed, generation) = {
            let mut keys = MENU_KEYS.lock().unwrap_or_else(|e| e.into_inner());
            (std::mem::take(&mut *keys), PAD_GENERATION.load(Ordering::Relaxed))
        };
        if pressed.is_empty() {
            self.hear_binding();
            return;
        }
        let toggles = pressed.iter().filter(|key| matches!(key, MenuKey::Pad(VK_F1))).count();
        for event in pressed {
            let vk = match event {
                MenuKey::Keyboard(vk) => vk,
                MenuKey::Pad(vk) if focused() && generation == PAD_GENERATION.load(Ordering::Acquire) => vk,
                MenuKey::Pad(_) => continue,
            };
            let open = Self::open();
            // Esc in the key bindings: a wait for a key ends, else back to the settings.
            if open && vk == VK_ESCAPE && let Some(b) = self.binds.as_mut() {
                if b.waiting.take().is_none() {
                    self.binds = None;
                }
                self.note.clear();
                self.changed = true;
                continue;
            }
            // Esc in the list of saves goes back to the settings.
            if open && self.picking && vk == VK_ESCAPE {
                self.picking = false;
                self.note.clear();
                self.changed = true;
                continue;
            }
            if vk == VK_F1 || (open && vk == VK_ESCAPE) {
                crate::SETTINGS_MENU_OPEN.store(!open && vk == VK_F1, Ordering::Relaxed);
                self.note.clear();
                self.picking = false;
                self.binds = None;
                if !open {
                    self.read_imports();
                    if let Some(i) = ITEMS.iter().position(|item| item.var == "VICTORY_VEHICLE_AUTO_CENTER") {
                        self.values[i] = if get(ITEMS[i].var) == "1" { "1" } else { "" }.to_owned();
                    }
                }
                self.changed = true;
                continue;
            }
            if !open {
                continue;
            }
            // Only an Enter right after the first one starts a preload, a clearing or an import
            // (any other key clears the note, so the line picked is the one the note is about).
            let confirmed = [CONFIRM_PRELOAD, CONFIRM_CLEAR, CONFIRM_IMPORT].into_iter().any(|id| self.note == tr!(id));
            if confirmed {
                self.note.clear();
            }
            if self.picking {
                let (n, back) = (self.imports.len() + 1, self.import_at >= self.imports.len());
                match vk {
                    VK_UP => self.import_at = (self.import_at + n - 1) % n,
                    VK_DOWN => self.import_at = (self.import_at + 1) % n,
                    VK_RETURN if back => self.picking = false,
                    VK_RETURN if !confirmed => self.note = tr!(CONFIRM_IMPORT),
                    VK_RETURN => self.import_save(),
                    _ => {}
                }
                self.changed = true;
                continue;
            }
            if let Some(b) = self.binds.as_mut() {
                let n = binds::ROWS.len() + 1;
                let sensitivity = binds::ROWS.get(b.at).is_some_and(|(name, _)| *name == binds::SENSITIVITY);
                if b.waiting.is_none() {
                    match vk {
                        VK_UP => b.at = (b.at + n - 1) % n,
                        VK_DOWN => b.at = (b.at + 1) % n,
                        VK_RETURN if b.at == binds::ROWS.len() => self.binds = None,
                        VK_LEFT | VK_RIGHT if sensitivity => {
                            self.note = match b.sensitivity(if vk == VK_LEFT { -1 } else { 1 }) {
                                Some(v) => tr!("hud-menu-mouse-sensitivity-value", "value" => v),
                                None => tr!("hud-menu-binding-save-error"),
                            };
                        }
                        VK_RETURN if !sensitivity => {
                            let label = binds::ROWS[b.at].1;
                            b.listen();
                            self.note = tr!("hud-menu-binding-press", "label" => tr!(label));
                        }
                        _ => {}
                    }
                }
                self.changed = true;
                continue;
            }
            match vk {
                VK_UP => self.at = self.step(-1),
                VK_DOWN => self.at = self.step(1),
                VK_LEFT if self.at < ITEMS.len() => self.change_and_save(self.at, -1),
                VK_RIGHT if self.at < ITEMS.len() => self.change_and_save(self.at, 1),
                VK_RETURN if ITEMS.get(self.at).is_some_and(|i| i.var == BINDS) => match binds::Binds::open() {
                    Some(b) => {
                        self.binds = Some(b);
                        self.note.clear();
                    }
                    None => self.note = tr!(BINDS_OFF),
                },
                VK_RETURN if self.at < ITEMS.len() => self.change_and_save(self.at, 1),
                VK_RETURN => match self.at - ITEMS.len() {
                    SAVE_RESTART => {
                        if self.save() {
                            self.restart(Then::Play);
                        }
                    }
                    SAVE_NEXT => {
                        self.save();
                    }
                    SAVE_QUIT => {
                        if self.save() {
                            victory_i18n::log!(tracing::Level::INFO, "log-gpu-menu-settings-menu-saved-closing-game", {});
                            // Ended at once, as a restart ends it (`restart_as` says why).
                            // SAFETY: this process, with nothing of its own left to save.
                            #[cfg(windows)]
                            unsafe {
                                use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
                                TerminateProcess(GetCurrentProcess(), 0);
                            }
                            std::process::exit(0);
                        }
                    }
                    PRELOAD if !confirmed => self.note = tr!(CONFIRM_PRELOAD),
                    PRELOAD => {
                        if self.save() {
                            self.restart(Then::Preload);
                        }
                    }
                    CLEAR if !confirmed => self.note = tr!(CONFIRM_CLEAR),
                    CLEAR => {
                        if self.save() {
                            self.restart(Then::ClearShaders);
                        }
                    }
                    RESET => self.reset(),
                    EXPORT => self.export_save(),
                    IMPORT => {
                        self.read_imports();
                        self.import_at = 0;
                        self.picking = true;
                    }
                    _ => crate::SETTINGS_MENU_OPEN.store(false, Ordering::Relaxed),
                },
                _ => {}
            }
            self.changed = true;
        }
        if toggles != 0 {
            PAD_TOGGLES.fetch_sub(toggles, Ordering::Release);
        }
        self.hear_binding();
    }

    /// Records the copy of the settings menu or the compact FPS line onto the back buffer.
    pub(super) fn draw(&mut self, host: &Host, list: &HostList, back: &ID3D12Resource, size: (u32, u32), format: DXGI_FORMAT) {
        let (width, height) = size;
        if self.failed {
            return;
        }
        let open = Self::open();
        let line = if open { None } else { fps_line() };
        if !open && line.is_none() {
            return;
        }
        #[cfg(feature = "diagnostics")]
        let _ours = crate::replay::record::unrecorded();
        if let Some(line) = line {
            let geometry = Geometry::new(size, 1, 23, 55, 0);
            if self.fps_buffers.as_ref().is_none_or(|b| !b.matches(geometry, format)) {
                self.fps_buffers = Buffers::new(host, geometry, format);
                self.painted = None;
            }
            let Some(buffers) = &mut self.fps_buffers else { return };
            let key = (victory_i18n::generation(), line.0, line.1);
            if self.painted.is_none_or(|(k, _)| k != key) {
                self.painted = Some((key, buffers.write(&[fps_text(line)], false, |_| {})));
            }
            if let Some((_, bounds)) = self.painted {
                buffers.copy(list, back, (0, 0), bounds);
            }
            return;
        }
        let geometry = Geometry::new(size, LINES, 43, 47, 0);
        if self.buffers.as_ref().is_none_or(|b| !b.matches(geometry, format)) {
            self.buffers = Buffers::new(host, geometry, format);
            self.failed = self.buffers.is_none();
            self.changed = true;
        }
        let lines = self.changed.then(|| self.lines());
        let Some(buffers) = &mut self.buffers else { return };
        if let Some(lines) = lines {
            self.changed = false;
            buffers.write(&lines, false, |_| {});
        }
        let at = (width.saturating_sub(geometry.width) / 2, height.saturating_sub(geometry.height) / 2);
        buffers.copy(list, back, at, (geometry.width, geometry.height));
    }
}

/// The mouse and keyboard bindings (`bindings.ini`, F1's MOUSE AND KEYBOARD) as KEY BINDINGS
/// edits them: a line's keys replaced by the one pressed, written at once.
mod binds {
    use std::path::PathBuf;
    use std::sync::atomic::Ordering::Relaxed;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

    pub(super) const SENSITIVITY: &str = "Sensitivity";
    /// The name in the file, and on the line.
    pub(super) const ROWS: [(&str, &str); 21] = [
        ("MoveUp", "hud-menu-move-forward"),
        ("MoveDown", "hud-menu-move-back"),
        ("MoveLeft", "hud-menu-move-left"),
        ("MoveRight", "hud-menu-move-right"),
        ("RT", "hud-menu-rt-shoot-accelerate"),
        ("LT", "hud-menu-lt-aim-brake"),
        ("A", "hud-menu-a-confirm"),
        ("B", "hud-menu-b-back"),
        ("X", "hud-menu-x"),
        ("Y", "hud-menu-y-car-in-or-out"),
        ("LB", "hud-menu-lb"),
        ("RB", "hud-menu-rb"),
        ("LS", "hud-menu-left-stick-click"),
        ("RS", "hud-menu-right-stick-click"),
        ("Menu", "hud-menu-menu"),
        ("View", "hud-menu-view"),
        ("DpadUp", "hud-menu-d-pad-up"),
        ("DpadDown", "hud-menu-d-pad-down"),
        ("DpadLeft", "hud-menu-d-pad-left"),
        ("DpadRight", "hud-menu-d-pad-right"),
        (SENSITIVITY, "hud-menu-mouse-sensitivity"),
    ];

    pub(super) struct Binds {
        file: PathBuf,
        text: String,
        pub(super) at: usize,
        /// Waiting for a key: what was held when the wait began (it must be let go first).
        pub(super) waiting: Option<[bool; 256]>,
    }

    impl Binds {
        /// The file the game was started with (VICTORY_MNK_BINDINGS), if any.
        pub(super) fn open() -> Option<Binds> {
            let file = PathBuf::from(std::env::var_os("VICTORY_MNK_BINDINGS")?);
            let text = std::fs::read_to_string(&file).ok()?;
            Some(Binds { file, text, at: 0, waiting: None })
        }

        #[cfg(test)]
        pub(super) fn of(text: &str) -> Binds {
            Binds { file: PathBuf::new(), text: text.to_owned(), at: 0, waiting: None }
        }

        /// What the file sets `name` to, upper case ("" if nothing).
        pub(super) fn value(&self, name: &str) -> String {
            self.text.lines().find_map(|l| setting(l, name)).map(|v| v.trim().to_ascii_uppercase()).unwrap_or_default()
        }

        /// `name` set to `value` (its first line replaced, others of it dropped), written.
        pub(super) fn set(&mut self, name: &str, value: &str) -> bool {
            self.text = with(&self.text, name, value);
            let written = std::fs::write(&self.file, &self.text).is_ok();
            if written {
                crate::MNK_BINDINGS_CHANGED.fetch_add(1, Relaxed);
            }
            written
        }

        /// The sensitivity a step up or down (0.015 each), written; the new value.
        pub(super) fn sensitivity(&mut self, step: isize) -> Option<String> {
            let now = self.value(SENSITIVITY).parse::<f32>().ok().filter(|v| v.is_finite() && *v > 0.0).unwrap_or(0.135);
            let next = format!("{:.3}", (now + 0.015 * step as f32).clamp(0.015, 1.5));
            self.set(SENSITIVITY, &next).then_some(next)
        }

        pub(super) fn listen(&mut self) {
            self.waiting = Some(held());
        }

        /// While waiting: a key or mouse button pressed since (not Esc, which cancels, nor F1).
        pub(super) fn heard(&mut self) -> Option<u8> {
            let was = self.waiting.as_mut()?;
            let now = held();
            let key = (1..255).find(|&vk| now[vk] && !was[vk] && !matches!(vk, 0x1B | 0x70)).map(|vk| vk as u8);
            *was = now;
            if key.is_some() {
                self.waiting = None;
            }
            key
        }
    }

    fn held() -> [bool; 256] {
        let mut down = [false; 256];
        for (vk, d) in down.iter_mut().enumerate().skip(1).take(254) {
            // SAFETY: a plain query.
            *d = unsafe { GetAsyncKeyState(vk as i32) } < 0;
        }
        down
    }

    /// The value of a `name = value` line (case aside), comments cut.
    fn setting<'a>(line: &'a str, name: &str) -> Option<&'a str> {
        let (k, v) = line.split('#').next()?.split_once('=')?;
        k.trim().eq_ignore_ascii_case(name).then_some(v)
    }

    fn with(text: &str, name: &str, value: &str) -> String {
        let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let mut out: Vec<String> = Vec::new();
        let mut done = false;
        for line in text.lines() {
            if setting(line, name).is_some() {
                if !done {
                    out.push(format!("{name} = {value}"));
                    done = true;
                }
                continue;
            }
            out.push(line.to_owned());
        }
        if !done {
            out.push(format!("{name} = {value}"));
        }
        out.join(end) + end
    }

    /// A key as the bindings file names it (what the input module reads).
    pub(super) fn name(vk: u8) -> String {
        match vk {
            b'A'..=b'Z' | b'0'..=b'9' => (vk as char).to_string(),
            1 => "Mouse1".into(),
            2 => "Mouse2".into(),
            4 => "Mouse3".into(),
            5 => "Mouse4".into(),
            6 => "Mouse5".into(),
            8 => "Backspace".into(),
            9 => "Tab".into(),
            13 => "Enter".into(),
            16 => "Shift".into(),
            17 => "Ctrl".into(),
            18 => "Alt".into(),
            32 => "Space".into(),
            37 => "Left".into(),
            38 => "Up".into(),
            39 => "Right".into(),
            40 => "Down".into(),
            _ => format!("0x{vk:02X}"),
        }
    }

    #[cfg(test)]
    pub(super) fn edited(text: &str, name: &str, value: &str) -> String {
        with(text, name, value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_says_what_it_does() {
        for item in ITEMS {
            let about = about_item(item.var);
            assert!(!about[0].is_empty(), "{} ({}) says nothing", item.label, item.var);
            for (id, translated) in about.into_iter().zip(about_text(about)) {
                if !id.is_empty() {
                    assert!(!translated.is_empty() && translated != format!("[{id}]"), "{id}");
                }
            }
        }
    }

    #[test]
    fn gray_shadow_lift_is_live_and_saved_as_a_percentage() {
        struct Restore(Vec<(&'static str, Option<std::ffi::OsString>)>);
        impl Drop for Restore {
            fn drop(&mut self) {
                for (key, value) in &self.0 {
                    // SAFETY: restore the two variables changed by this Windows-only test.
                    unsafe {
                        match value {
                            Some(value) => std::env::set_var(key, value),
                            None => std::env::remove_var(key),
                        }
                    }
                }
            }
        }
        let _restore = Restore(["VICTORY_MENU_FILE", "VICTORY_SHADOW_LIFT"].map(|key| (key, std::env::var_os(key))).into());
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("victory-settings.txt");
        // SAFETY: the focused test runs serially; Windows serializes environment access.
        unsafe {
            std::env::set_var("VICTORY_MENU_FILE", &file);
            std::env::remove_var("VICTORY_SHADOW_LIFT");
        }
        let row = ITEMS.iter().position(|i| i.var == "VICTORY_SHADOW_LIFT").unwrap();
        let values: Vec<String> = ITEMS.iter().map(|i| get(i.var)).collect();
        let mut menu = Menu { started: values.clone(), values, at: row, note: String::new(), changed: true, painted: None, fps_buffers: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: None };
        assert_eq!(shown_value(&ITEMS[row], ""), tr!("hud-menu-value-0-percent-off"));
        assert!(live(&ITEMS[row]));
        for percent in 1..=10 {
            menu.change_and_save(row, 1);
            // The same value reader feeds every newly recorded composition.
            assert!((crate::compose::shadow_lift() - percent as f32 * 0.03).abs() < 0.000001);
            assert_eq!(menu.note, tr!("hud-menu-saved-live"));
            let saved = std::fs::read_to_string(&file).unwrap();
            assert!(saved.lines().any(|line| line == format!("VICTORY_SHADOW_LIFT={}", menu.values[row])));
        }
        assert!(menu.lines().iter().any(|line| line.contains(&tr!("hud-menu-value-100-percent-max")) && line.contains(&tr!("hud-menu-live"))));
        menu.change_and_save(row, 1);
        assert_eq!(crate::compose::shadow_lift(), 0.0);
        assert!(std::fs::read_to_string(&file).unwrap().contains("VICTORY_SHADOW_LIFT=0\r\n"));
        menu.change_and_save(row, -1);
        assert_eq!(crate::compose::shadow_lift(), 0.3);
    }

    /// A mark that lands ends the warm-up; one that cannot (here, beside a
    /// file of the same name) does not: the launcher arms a new warm-up
    /// whenever no mark exists, and a restart without one would come back
    /// here for ever.
    #[test]
    fn a_mark_that_cannot_be_written_does_not_end_the_warm_up() {
        let dir = tempfile::tempdir().unwrap();
        let blocked = dir.path().join("a file");
        std::fs::write(&blocked, b"not a folder").unwrap();
        assert!(mark_written(&dir.path().join("warmed").join("mark")));
        assert!(!mark_written(&blocked.join("mark")));
    }

    #[test]
    fn preload_restart_preserves_paths_and_working_directory() {
        // A successful menu restart exits its process. Only the child takes that path.
        const RESULT: &str = "VICTORY_TEST_PRELOAD_RESTART_RESULT";
        if std::env::var_os(RESULT).is_some() {
            let mut menu = Menu::new();
            menu.restart(Then::Preload);
            panic!("restart returned: {}", menu.note);
        }

        let tmp = tempfile::tempdir().unwrap();
        let original = tmp.path().join("Launcher 雪");
        let game_dir = tmp.path().join("Game directory");
        std::fs::create_dir(&original).unwrap();
        std::fs::create_dir(&game_dir).unwrap();
        let play = original.join("Player’s launcher.ps1");
        let title = game_dir.join("Player’s game.exe");
        let result = tmp.path().join("result.txt");
        std::fs::write(original.join("launcher.txt"), "").unwrap();
        std::fs::write(
            &play,
            r#"param([string]$Exe)
[IO.File]::WriteAllLines($env:VICTORY_TEST_PRELOAD_RESTART_RESULT, [string[]]@(
    $Exe, $env:VICTORY_PRELOAD, (Test-Path -LiteralPath '.\launcher.txt')
))
"#,
        )
        .unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--exact")
            .arg(std::thread::current().name().unwrap())
            .current_dir(game_dir)
            .env(RESULT, &result)
            .env("VICTORY_MENU_PLAY", play)
            .env("VICTORY_MENU_EXE", &title)
            .env("VICTORY_MENU_ARGS", "-Exe $env:VICTORY_MENU_EXE")
            .env("VICTORY_MENU_CWD", original)
            .env_remove("VICTORY_PRELOAD")
            .status()
            .unwrap();
        assert!(status.success(), "menu process exited with {status}");
        let began = std::time::Instant::now();
        loop {
            if let Ok(text) = std::fs::read_to_string(&result)
                && text.ends_with('\n')
            {
                assert_eq!(
                    text.lines().collect::<Vec<_>>(),
                    [title.to_str().unwrap(), "1", "True"]
                );
                break;
            }
            assert!(
                began.elapsed() < std::time::Duration::from_secs(30),
                "the restarted launcher did not report"
            );
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }

    #[test]
    fn directwrite_shapes_a_mixed_script_menu_row() {
        use super::super::font::{self, Style};
        let row = "▶ Save 雪　العربية • 30 FPS";
        let style = Style::new(18, 400, 35, false);
        let first = font::bitmap(row, style).unwrap();
        let second = font::bitmap(row, style).unwrap();
        assert!(std::rc::Rc::ptr_eq(&first, &second));
        assert!(first.alpha.iter().any(|&pixel| pixel != 0));
        let text = format!("{} {row} \u{10FFFF} {row}", tr!("locale-title"));
        let wrapped = font::bitmap(&text, Style::new(18, 120, 200, true)).unwrap();
        assert!(wrapped.height > first.height);
        assert!(wrapped.alpha.iter().any(|&pixel| pixel != 0));
    }

    #[test]
    fn a_change_is_saved_at_once_however_the_game_was_started() {
        let home = std::env::temp_dir().join(format!("victory-menu-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        // SAFETY: no other test in this crate reads these two.
        unsafe {
            std::env::remove_var("VICTORY_MENU_FILE");
            std::env::set_var("VICTORY_HOME", &home);
        }
        let mut menu = Menu { values: ITEMS.iter().map(|_| String::new()).collect(), started: Vec::new(), at: 0, note: String::new(), changed: false, painted: None, fps_buffers: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: None };
        menu.started = menu.values.clone();
        let dlss = ITEMS.iter().position(|i| i.var == "VICTORY_MENU_DLSS").expect("in the menu");
        menu.change_and_save(dlss, 1);
        let text = std::fs::read_to_string(home.join("victory-settings.txt")).expect("saved without a save line");
        assert!(text.contains("VICTORY_MENU_DLSS=quality"), "{text}");
        assert_eq!(menu.note, tr!("hud-menu-saved-when-launched"));
        // A later start may have no NVIDIA files. An unrelated F1 edit must merge with
        // the settings on disk, even if that launcher showed DLSS as off.
        menu.values[dlss] = "off".to_owned();
        let fps = ITEMS.iter().position(|i| i.var == "VICTORY_MENU_FPS").expect("in the menu");
        menu.values[fps] = "120".to_owned();
        menu.started = menu.values.clone();
        menu.change_and_save(fps, 1);
        let text = std::fs::read_to_string(home.join("victory-settings.txt")).unwrap();
        assert!(text.lines().any(|line| line == "VICTORY_MENU_DLSS=quality"));
        assert!(text.lines().any(|line| line == "VICTORY_MENU_FPS=60"));

        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn the_link_is_always_right_under_the_note() {
        let mut menu = Menu { values: ITEMS.iter().map(|_| String::new()).collect(), started: Vec::new(), at: 0, note: String::new(), changed: false, painted: None, fps_buffers: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: None };
        menu.started = menu.values.clone();
        for note in ["", "SAVED"] {
            menu.note = note.to_owned();
            for at in 0..ITEMS.len() + ACTIONS.len() {
                menu.at = at;
                let lines = menu.lines();
                assert_eq!(lines.len(), LINES as usize);
                let n = lines.len();
                assert!(lines[n - 2] == tr!("hud-menu-change-notice") || lines[n - 2] == note, "{}", lines[n - 2]);
                assert_eq!(lines[n - 1], REPO);
                // What a preload costs, and what MFG Unlocker is, is said while it is picked, and only then.
                let about = &lines[n - 5..n - 2];
                if at == ITEMS.len() + PRELOAD {
                    assert_eq!(about, about_text(ABOUT_PRELOAD));
                } else if at == ITEMS.len() + CLEAR {
                    assert_eq!(about, about_text(ABOUT_CLEAR));
                } else if at == ITEMS.len() + EXPORT {
                    assert_eq!(about, about_text(ABOUT_EXPORT));
                } else if at == ITEMS.len() + IMPORT {
                    assert_eq!(about, about_text(ABOUT_IMPORT));
                } else if at < ITEMS.len() && ITEMS[at].var == MFG {
                    assert_eq!(about, about_text(ABOUT_MFG));
                } else if at < ITEMS.len() && ITEMS[at].var == S_RES {
                    assert_eq!(about, about_text(ABOUT_S_RES));
                } else if at < ITEMS.len() && ITEMS[at].var == FORCE_MFG {
                    assert_eq!(about, about_text(ABOUT_FORCE_MFG));
                } else if at < ITEMS.len() && ITEMS[at].var == "VICTORY_SHADOW_LIFT" {
                    assert_eq!(about, about_text(ABOUT_SHADOW_LIFT));
                } else if at < ITEMS.len() {
                    // DLSS and FRAME GENERATION may show their own notes instead.
                    if !matches!(ITEMS[at].var, DLSS | FRAMEGEN) {
                        assert_eq!(about, about_text(about_item(ITEMS[at].var)));
                    }
                } else if at == ITEMS.len() + SAVE_RESTART {
                    assert_eq!(about, about_text(ABOUT_SAVE_RESTART));
                } else if at == ITEMS.len() + SAVE_NEXT {
                    assert_eq!(about, about_text(ABOUT_SAVE_NEXT));
                } else if at == ITEMS.len() + SAVE_QUIT {
                    assert_eq!(about, about_text(ABOUT_SAVE_QUIT));
                } else if at == ITEMS.len() + RESET {
                    assert_eq!(about, about_text(ABOUT_RESET));
                } else {
                    assert_eq!(about, about_text(ABOUT_CLOSE));
                }
            }
        }
        // DLSS download instructions must not depend on the test process environment.
        let dlss = ITEMS.iter().position(|i| i.var == DLSS).expect("in the menu");
        menu.at = dlss;
        menu.values[dlss] = "quality".to_owned();

        let lines = menu.lines_with_streamline(false);
        assert_eq!(&lines[lines.len() - 5..lines.len() - 2], about_text(ABOUT_NO_DLSS));

        // With the files there, or with DLSS off: what DLSS is.
        let lines = menu.lines_with_streamline(true);
        assert_eq!(&lines[lines.len() - 5..lines.len() - 2], about_text(about_item(DLSS)));

        menu.values[dlss] = "off".to_owned();
        for configured in [false, true] {
            let lines = menu.lines_with_streamline(configured);
            assert_eq!(&lines[lines.len() - 5..lines.len() - 2], about_text(about_item(DLSS)));
        }
        assert_eq!(ITEMS.iter().filter(|i| i.var == MFG).count(), 1);
        // Frame generation turned on in a run started without it (no Streamline in tests): a
        // restart is required, and the menu says so; OFF needs no word.
        let fg = ITEMS.iter().position(|i| i.var == FRAMEGEN).expect("in the menu");
        menu.at = fg;
        menu.values[fg] = "0".to_owned();
        menu.change(fg, 1);
        assert_eq!(menu.values[fg], "2");
        assert_eq!(menu.note, tr!("hud-menu-fg-needs-restart"));
        let lines = menu.lines();
        assert_eq!(&lines[lines.len() - 5..lines.len() - 2], about_text(ABOUT_FRAMEGEN_RESTART));
        menu.change(fg, -1);
        assert!(menu.note.is_empty());
        let lines = menu.lines();
        assert_eq!(&lines[lines.len() - 5..lines.len() - 2], about_text(about_item(FRAMEGEN)));
    }

    #[test]
    fn the_picture_line_is_the_consoles() {
        let mut menu = Menu { values: ITEMS.iter().map(|_| String::new()).collect(), started: Vec::new(), at: 0, note: String::new(), changed: false, painted: None, fps_buffers: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: None };
        menu.started = menu.values.clone();
        let at = |var: &str| ITEMS.iter().position(|i| i.var == var).expect("in the menu");
        let (console, x, s, dlss) = (at(CONSOLE), at(X_RES), at(S_RES), at(DLSS));
        let shown = |menu: &Menu, label: &str| menu.lines().iter().any(|l| l.contains(label));
        menu.at = console;
        "series-x".clone_into(&mut menu.values[console]);
        assert!(shown(&menu, &tr!("hud-menu-series-x-picture")) && !shown(&menu, &tr!("hud-menu-series-s-picture")));
        // down from the console: the Series X line, never the hidden one
        assert_eq!(menu.step(1), x);
        assert!(!menu.rows().contains(&s));
        "series-s".clone_into(&mut menu.values[console]);
        assert!(shown(&menu, &tr!("hud-menu-series-s-picture")) && !shown(&menu, &tr!("hud-menu-series-x-picture")));
        assert_eq!(menu.step(1), s);
        assert_eq!(menu.step(-1), console - 1);
        // the size and DLSS's mode follow each other on Series S
        "quality".clone_into(&mut menu.values[dlss]);
        "720".clone_into(&mut menu.values[s]);
        menu.change(s, 1);
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("626", "balanced"));
        menu.change(s, 1);
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("540", "performance"));
        menu.change(dlss, -2);
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("720", "quality"));
        // DLSS off is 720, and 720 leaves it off; another size turns DLSS on at its mode
        menu.change(dlss, -1);
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("720", "off"));
        menu.change(s, -1);
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("360", "ultraperformance"));
        // no DLAA on Series S: no 1080, and the DLSS line goes past DLAA both ways
        assert!(ITEMS[s].values.iter().all(|(v, _)| *v != "1080"));
        menu.change(dlss, 1);
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("720", "off"));
        menu.change(dlss, -1);
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("360", "ultraperformance"));
        // Series X keeps DLAA; picked there, it is 720 at quality once the console is Series S
        "series-x".clone_into(&mut menu.values[console]);
        menu.change(dlss, 1);
        assert_eq!(menu.values[dlss], "dlaa");
        menu.change(console, 1);
        assert_eq!(menu.values[console], "series-s");
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("720", "quality"));
        "off".clone_into(&mut menu.values[dlss]);
        "626".clone_into(&mut menu.values[s]);
        menu.change(s, -1);
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("720", "off"));
        menu.change(s, 2);
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("540", "performance"));
        menu.at = s;
        assert_eq!(&menu.lines()[menu.lines().len() - 5..menu.lines().len() - 2], about_text(ABOUT_S_RES));
    }

    #[test]
    fn key_bindings_are_shown_and_written() {
        let text = "# keys\r\nSensitivity = 0.135\r\nRT = Mouse1\r\nY = F # car\r\nY = G\r\n";
        let edited = binds::edited(text, "Y", "E");
        assert_eq!(edited, "# keys\r\nSensitivity = 0.135\r\nRT = Mouse1\r\nY = E\r\n");
        assert!(binds::edited("A = Shift\n", "LB", "Tab").ends_with("LB = Tab\n"));
        let b = binds::Binds::of(&edited);
        assert_eq!((b.value("rt").as_str(), b.value("Y").as_str(), b.value("LB").as_str()), ("MOUSE1", "E", ""));
        assert_eq!((binds::name(b'W'), binds::name(1), binds::name(0xA2)), ("W".to_owned(), "Mouse1".to_owned(), "0xA2".to_owned()));
        let mut menu = Menu { values: ITEMS.iter().map(|_| String::new()).collect(), started: Vec::new(), at: 0, note: String::new(), changed: false, painted: None, fps_buffers: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: Some(b) };
        menu.started = menu.values.clone();
        for at in 0..=binds::ROWS.len() {
            menu.binds.as_mut().expect("shown").at = at;
            let lines = menu.lines();
            assert_eq!(lines.len(), 3 + ROWS + 1 + 3 + 2);
            assert_eq!(&lines[lines.len() - 5..lines.len() - 2], about_text(ABOUT_BINDS));
            assert!(lines.iter().any(|l| l.starts_with('>')));
        }
    }

    #[test]
    fn values_cycle_both_ways() {
        let mut menu = Menu { values: ITEMS.iter().map(|i| i.values()[0].0.to_owned()).collect(), started: Vec::new(), at: 0, note: String::new(), changed: false, painted: None, fps_buffers: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: None };
        menu.started = menu.values.clone();
        let n = ITEMS[0].values.len();
        for _ in 0..n {
            menu.change(0, 1);
        }
        assert_eq!(menu.values[0], ITEMS[0].values[0].0);
        menu.change(0, -1);
        assert_eq!(menu.values[0], ITEMS[0].values[n - 1].0);
    }

    #[test]
    fn vehicle_auto_center_zero_is_normalized_to_off() {
        let item = ITEMS.iter().find(|i| i.var == "VICTORY_VEHICLE_AUTO_CENTER").expect("in the menu");
        assert_eq!(shown_value(item, ""), tr!("hud-menu-off"));
        assert_eq!(shown_value(item, "1"), tr!("hud-menu-on"));
        // SAFETY: isolated env var check inside menu unit tests.
        let prev = std::env::var_os("VICTORY_VEHICLE_AUTO_CENTER");
        unsafe { std::env::set_var("VICTORY_VEHICLE_AUTO_CENTER", "0") };
        let menu = Menu::new();
        let idx = ITEMS.iter().position(|i| i.var == "VICTORY_VEHICLE_AUTO_CENTER").unwrap();
        assert_eq!(menu.values[idx], "");
        assert_eq!(menu.started[idx], "");
        assert_eq!(shown_value(item, &menu.values[idx]), tr!("hud-menu-off"));
        unsafe {
            match prev {
                Some(v) => std::env::set_var("VICTORY_VEHICLE_AUTO_CENTER", v),
                None => std::env::remove_var("VICTORY_VEHICLE_AUTO_CENTER"),
            }
        }
    }

    #[test]
    fn a_shared_save_name_preserves_unicode_and_case() {
        let names = vec!["save 2026-11-27 23-45-10.zip".to_owned(), "Jason's boat ~ 100% [\u{e9}] and a very long name that goes on and on.zip".to_owned()];
        let mut menu = Menu { values: ITEMS.iter().map(|_| String::new()).collect(), started: Vec::new(), at: ITEMS.len() + IMPORT, note: String::new(), changed: false, painted: None, fps_buffers: None, buffers: None, failed: false, imports: names, import_at: 0, picking: true, binds: None };
        menu.started = menu.values.clone();
        let check = |menu: &Menu| {
            let lines = menu.lines();
            assert_eq!(lines.len(), LINES as usize);
            assert_eq!(lines[lines.len() - 1], REPO);
            assert_eq!(&lines[lines.len() - 5..lines.len() - 2], about_text(ABOUT_PICK));
            lines
        };
        let lines = check(&menu);
        assert!(lines.iter().any(|l| l == "> save 2026-11-27 23-45-10.zip"), "{lines:?}");
        assert!(lines.iter().any(|l| l == &format!("  {}", tr!(PICK_BACK))), "{lines:?}");
        menu.import_at = 1;
        assert!(check(&menu).iter().any(|l| l == &format!("> {}", menu.imports[1])));
        menu.import_at = 2;
        assert!(check(&menu).iter().any(|l| l == &format!("> {}", tr!(PICK_BACK))));
        // Many saves: the list scrolls and the box keeps its size.
        menu.imports = (0..50).map(|i| format!("save {i}.zip")).collect();
        for at in [0, 25, 49, 50] {
            menu.import_at = at;
            let lines = check(&menu);
            let picked = if at == 50 { format!("> {}", tr!(PICK_BACK)) } else { format!("> save {at}.zip") };
            assert!(lines.contains(&picked), "{at}: {lines:?}");
        }
        menu.imports.clear();
        menu.import_at = 0;
        let lines = check(&menu);
        assert!(lines.iter().any(|l| l == &tr!(PICK_NONE)));
        assert!(lines.iter().any(|l| l == &format!("> {}", tr!(PICK_BACK))));
    }

    #[test]
    fn a_restart_asks_its_start_for_what_it_was_picked_for() {
        assert_eq!(Then::Play.switch(), "");
        assert_eq!(Then::Preload.switch(), "$env:VICTORY_PRELOAD='1'; ");
        assert_eq!(Then::ClearShaders.switch(), "$env:VICTORY_CLEAR_SHADERS='1'; ");
    }
}
