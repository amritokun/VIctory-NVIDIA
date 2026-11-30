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
//! LANGUAGE / SPRACHE (`VICTORY_MENU_LANG=en|de`, live) shows the whole menu in English or German
//! ([`i18n`]); the settings file keeps its names and values either way. HELP / HILFE
//! (`VICTORY_MENU_HELP=1`, live, saved as any setting) grows the box downwards and fills the
//! description area under the list with a longer note in that language: what the line picked does,
//! what it costs or gives, when to change it, its default and its value now ([`help`]). GAME
//! SETTINGS opens the game's own options from its `settings.xml` ([`game`], `crate::game_settings`).
//!
//! In every build, as the stats panel is. Drawn as
//! that panel is: white text on a black box, copied onto the swap chain's
//! buffer, in the middle of the picture. GAME SETTINGS' SHOW MENU NAMES closes the box for a
//! narrow list at the picture's right edge instead ([`names`]): the title has the keys again,
//! as with the box closed, and F1 puts the box back where it was.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_DOWN, VK_ESCAPE, VK_F1, VK_LEFT, VK_RETURN, VK_RIGHT, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use super::font::{colours, glyph, letter};
use super::{Host, HostList, transition};

mod game;
mod help;
mod i18n;
mod names;
// X3D OPTION and VRAM PRESETS: pages of their own.
mod pages;
mod store;
mod vram;
mod x3d;

use i18n::{Lang, tr};

const GLYPH: (u32, u32) = (5, 7);
const CELL: (u32, u32) = (6, 9);
const SELECTION_MARKER: [u8; GLYPH.1 as usize] = [
    0b10000, 0b11000, 0b11110, 0b11111, 0b11110, 0b11000, 0b10000,
];
const COLUMNS: u32 = 60;
/// Lines of the box: a title, a help line, a blank, the settings shown, a
/// blank, what the line picked does (`ABOUT`, else blank), a note and the
/// repository's link.
const ROWS: usize = 20;
const LINES: u32 = ROWS as u32 + 9;
/// With HELP / HILFE on, the description area under the list has this many lines in place of the
/// three of `ABOUT` ([`help::area`]), and the box grows downwards by the difference ([`TALL`]).
const HELP_LINES: usize = 10;
const TALL: u32 = LINES + HELP_LINES as u32 - 3;
/// The action that preloads shaders, and what is said of it while it is picked.
const PRELOAD: usize = 0;
const ABOUT_PRELOAD: [&str; 3] = [
    "MAKES EVERY SHADER AHEAD, THEN STARTS THE GAME AGAIN.",
    "TAKES A WHILE: MAYBE A LONG TIME, DEPENDING ON HARDWARE.",
    "A LATER UPDATE OF THIS BUILD MAY NEED A NEW PRELOAD.",
];
/// The action that deletes the shaders and pipelines made so far (`VICTORY_CLEAR_SHADERS=1` at
/// the start it asks for, `victory clear-shaders`), and what is said of it while it is picked.
const CLEAR: usize = 1;
// The first start after a clear may draw without parts of the picture (a head, in a
// test of the same clear on an RTX 4070: pipelines not made yet, as on a fresh
// install); the next start, or a preload, has them (#629).
const ABOUT_CLEAR: [&str; 3] = [
    "DELETES THE SHADERS AND PIPELINES MADE SO FAR AND RESTARTS.",
    "THE FIRST START AFTER IT MAY MISS PARTS OF THE PICTURE:",
    "START ONCE MORE, OR PRELOAD SHADERS. SAVES ARE KEPT.",
];
/// The note after the first Enter on it: the second one does it.
const CONFIRM_CLEAR: &str = "ENTER AGAIN: SAVE, CLOSE THE GAME AND CLEAR SHADERS";
/// The line that sets every setting back to the play defaults.
const RESET: usize = 2;
/// The actions that export and import the game's save (`crate::save_share`), and what is said
/// of them while they are picked.
const EXPORT: usize = 3;
const IMPORT: usize = 4;
/// The actions that write every setting the menu shows into profile 1
/// (`victory-profile-1.txt` beside the settings file) and read them back from it.
const SAVE_PROFILE: usize = 5;
const LOAD_PROFILE: usize = 6;
const ABOUT_SAVE_PROFILE: [&str; 3] = [
    "WRITES EVERY SETTING SHOWN HERE INTO PROFILE 1, IN",
    "VICTORY-PROFILE-1.TXT BESIDE THE SETTINGS FILE.",
    "YOUR SAVED SETTINGS AND GAME SAVES ARE KEPT.",
];
const ABOUT_LOAD_PROFILE: [&str; 3] = [
    "SETS EVERY SETTING TO WHAT PROFILE 1 HOLDS AND SAVES IT.",
    "SETTINGS NOT LIVE APPLY AT THE NEXT START.",
    "",
];
/// The launcher's render path (scripts\play-foxhound.ps1: `standard` or `feeder`).
const RENDER_PATH: &str = "VICTORY_MENU_RENDER_PATH";
const ABOUT_EXPORT: [&str; 3] = [
    "MAKES A ZIP OF YOUR SAVE IN SAVES, IN THE FOLDER OF",
    "GAME_SCARLETT_MASTER.EXE. SEND THAT ZIP TO SHARE IT.",
    "YOUR SAVE STAYS AS IT IS. GAME SETTINGS ARE LEFT OUT.",
];
const ABOUT_IMPORT: [&str; 3] = [
    "PUT A SAVE ZIP INTO SAVES, IN THE FOLDER OF",
    "GAME_SCARLETT_MASTER.EXE, THEN PRESS ENTER HERE AND",
    "PICK IT FROM THE LIST. YOUR GAME SETTINGS ARE KEPT.",
];
/// The list IMPORT SAVE opens: the saves in `Saves`, then a line back to the settings.
const PICK_TITLE: &str = "IMPORT SAVE                       ESC GOES BACK";
const PICK_HELP: &str = "UP/DOWN PICK  ENTER TWICE IMPORTS IT";
const PICK_NONE: &str = "  NONE YET: PUT A SAVE ZIP INTO SAVES IN THE GAME FOLDER";
const PICK_BACK: &str = "BACK TO THE SETTINGS";
const ABOUT_PICK: [&str; 3] = [
    "THE SAVE ZIPS IN SAVES, IN THE GAME FOLDER, NEWEST FIRST.",
    "ENTER TWICE: THE GAME RESTARTS WITH THE SAVE PICKED.",
    "YOUR OLD SAVE IS ZIPPED INTO SAVES FIRST, SO IT IS KEPT.",
];
/// The note after the first Enter on a save in the list: the second one imports it.
const CONFIRM_IMPORT: &str = "ENTER AGAIN: IMPORT IT AND RESTART THE GAME";
/// The longest save name shown in the list.
const IMPORT_NAME: usize = 56;

/// A save's file name as the menu's letters can show it.
fn shown_name(name: &str) -> String {
    name.chars()
        .map(|c| c.to_ascii_uppercase())
        .map(|c| if c.is_ascii() && glyph(c as u8) != glyph(b'#') { c } else { '-' })
        .take(IMPORT_NAME)
        .collect()
}

/// The setting that turns MFG Unlocker on, and what is said of it while it is picked.
const MFG: &str = "VICTORY_MFG_UNLOCKER";
/// The setting that forces 3x DLSS frame generation on an RTX 40 card through MFG Unlocker, and
/// what is said of it while it is picked.
const FORCE_MFG: &str = "VICTORY_FORCE_MFG_RTX40";
const ABOUT_FORCE_MFG: [&str; 3] = [
    "RTX 40: 3X DLSS FRAME GEN THROUGH MFG UNLOCKER (A MOD).",
    "NO FLIP METERING ON RTX 40: PACING IS LESS EVEN THAN 2X.",
    "IF THE CARD GIVES FEWER, 2X STAYS. APPLIES AT NEXT START.",
];
const ABOUT_MFG: [&str; 3] = [
    "A MOD, NOT OURS: DLSS FRAME GEN ON RTX 20 AND 30 CARDS.",
    "ON: DOWNLOADED FROM ITS GITHUB, RUN WITH DLSS FRAME GEN.",
    "NVIDIA DOES NOT SUPPORT IT. IF THE GAME FAILS, TURN IT OFF.",
];
/// The DLSS setting, and what is said while it is picked on in a start without NVIDIA's files.
const DLSS: &str = "VICTORY_MENU_DLSS";
const ABOUT_NO_DLSS: [&str; 3] = [
    "NVIDIA DLSS FILES MISSING (ABOUT 70 MB FROM NVIDIA).",
    "IN VICTORY PLAY, SAVE AND RESTART NOW TO DOWNLOAD.",
    "FOR THE SCRIPT LAUNCHER, RUN GET-NVIDIA-DLSS.CMD.",
];
/// Frame generation that this run did not start with: it is made ready only at a start with it
/// on (a start with it ready but off held some PCs at 14 fps, #515, #574), so turning it on takes
/// a restart; a run started with it on changes it, or turns it off, live.
const ABOUT_FRAMEGEN_RESTART: [&str; 3] = [
    "RESTART REQUIRED TO ENABLE FRAME GENERATION: THIS RUN",
    "STARTED WITHOUT IT. SAVE AND RESTART NOW TURNS IT ON.",
    "AFTER THAT IT CHANGES, OR TURNS OFF, LIVE.",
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
    "THE SIZE THE GAME RENDERS AT. THE PICTURE IS 1920X1080.",
    "OTHER THAN 720 NEEDS DLSS: 720 QUALITY, 626 BALANCED, 540",
    "PERFORMANCE, 360 ULTRA PERF. NO DLAA: IT STOPS THE GAME.",
];
/// The note after the first Enter on it: the second one does it.
const CONFIRM_PRELOAD: &str = "ENTER AGAIN: SAVE, CLOSE THE GAME AND PRELOAD";
/// HELP / HILFE: the longer note in the description area ([`help`]). Off unless `1`, live.
const HELP: &str = "VICTORY_MENU_HELP";
/// LANGUAGE / SPRACHE: `de` German, else (unset too) English ([`i18n`]). Live.
const LANG: &str = "VICTORY_MENU_LANG";
/// LOGGING: `0` off at the next start (both launchers), else on.
const LOGGING: &str = "VICTORY_MENU_LOGGING";
/// The feeder's ReShade (and RenoDX) log: `0` off at the next feeder start, else on.
const RESHADE_LOG: &str = "VICTORY_MENU_RESHADE_LOG";
/// The line that opens GAME SETTINGS ([`game`]): a setting of one value, never saved.
const GAME: &str = "VICTORY_MENU_GAME_SETTINGS";

/// Lines that open a page of their own: settings of one value, never saved nor in a profile.
fn opens(var: &str) -> bool {
    var == BINDS || var == GAME || var == x3d::VAR || var == vram::VAR
}

/// The last line of the box: where this build comes from.
const REPO: &str = "GITHUB.COM/TRUSTNO1-CODER/VICTORY-NVIDIA";
const RIM: u32 = 4;
const UPLOADS: usize = 4;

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
        if self.var == ADAPTER { adapters() } else { self.values }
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
        let mut all: Vec<(&'static str, &'static str)> = vec![("", "AUTO")];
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
                    let gb = (desc.DedicatedVideoMemory as u64).div_ceil(1 << 30);
                    let shown = format!("{} {gb} GB", name.trim_start_matches("NVIDIA ").trim_start_matches("GeForce ").to_ascii_uppercase());
                    all.push((Box::leak(name.into_boxed_str()), Box::leak(shown.into_boxed_str())));
                }
            }
        }
        Box::leak(all.into_boxed_slice())
    })
}

const ON_UNSET: &[(&str, &str)] = &[("1", "ON"), ("", "OFF")];
const UNSET_ON: &[(&str, &str)] = &[("", "OFF"), ("1", "ON")];
const STAGES: &[(&str, &str)] = &[("2", "2"), ("1", "1"), ("0", "0 OFF")];
const ABOUT_SHADOW_LIFT: [&str; 3] = [
    "BRIGHTENS DARK SCENE PIXELS BEFORE THE INTERFACE.",
    "0% IS OFF, 100% IS THE MAXIMUM GRAY LIFT.",
    "APPLIES LIVE AND SAVES WITHOUT RESTARTING.",
];

/// The first value of each is what the launcher starts with.
#[rustfmt::skip]
const ITEMS: &[Item] = &[
    // At the top: what holds the frame rate back, and what helps (panel.rs, `Advisor`; F2).
    Item { var: "VICTORY_ADVISOR", label: "WHAT LIMITS FPS (F2)", values: &[("0", "OFF"), ("1", "ON")], live: true },
    // The launcher's own choices.
    Item { var: "VICTORY_MENU_DLSS", label: "DLSS", values: &[("quality", "QUALITY"), ("balanced", "BALANCED"), ("performance", "PERFORMANCE"), ("ultraperformance", "ULTRA PERFORMANCE"), ("dlaa", "DLAA (NATIVE)"), ("off", "OFF")], live: false },
    Item { var: "VICTORY_MENU_FRAMEGEN", label: "FRAME GENERATION", values: &[("0", "OFF"), ("2", "2X"), ("3", "3X"), ("4", "4X"), ("5", "5X"), ("6", "6X (MOST)")], live: false },
    // DLSS Frame Generation where it runs (RTX 40 and later), else AMD's FSR 3 (2X only).
    Item { var: "VICTORY_MENU_FG_TYPE", label: "FRAME GEN TYPE", values: &[("auto", "AUTO"), ("dlss", "DLSS"), ("fsr", "FSR 3 (OLDER CARDS)"), ("fsr4", "FSR 4 (EXPERIMENTAL)")], live: false },
    // Frame generation paused while the title works a Bink movie. In the world it does that
    // about every frame, so ON leaves frame generation off for the whole game (streamline.rs).
    Item { var: "VICTORY_MOVIE_GATE", label: "FRAME GEN PAUSED IN MOVIES", values: UNSET_ON, live: false },
    // Someone else's mod (apps\victory\src\play.rs): downloaded at the next start, then loaded.
    Item { var: MFG, label: "MFG UNLOCKER (MOD, RTX 20/30)", values: UNSET_ON, live: false },
    Item { var: FORCE_MFG, label: "FORCE 3X ON RTX 40 (MOD)", values: UNSET_ON, live: false },
    Item { var: "VICTORY_MENU_FPS", label: "FRAME RATE CAP", values: &[("1000", "NONE"), ("120", "120"), ("60", "60"), ("30", "30 (THE GAME)")], live: false },
    Item { var: "VICTORY_FPS_LINE", label: "FPS AT THE TOP", values: &[("1", "ON"), ("0", "OFF")], live: true },
    Item { var: "VICTORY_PANEL", label: "STATS PANEL (F3)", values: &[("0", "OFF"), ("1", "ON")], live: true },
    Item { var: "VICTORY_FULLSCREEN", label: "FULLSCREEN (NO BORDER)", values: UNSET_ON, live: false },
    Item { var: "VICTORY_CONTROLS", label: "CONTROLS", values: &[("", "AUTO"), ("keyboard", "KEYBOARD"), ("gamepad", "GAMEPAD"), ("dualsense", "DUALSENSE (NATIVE)")], live: false },
    Item { var: "VICTORY_MOUSE_CAPTURE", label: "MOUSE CAPTURE", values: UNSET_ON, live: false },
    // Keys and sensitivity in bindings.ini in %LOCALAPPDATA%\victory (apps\victory\src\play.rs).
    Item { var: "VICTORY_MNK", label: "MOUSE AND KEYBOARD", values: UNSET_ON, live: false },
    Item { var: BINDS, label: "KEY BINDINGS", values: &[("", "ENTER OPENS")], live: false },
    Item { var: "VICTORY_VEHICLE_AUTO_CENTER", label: "VEHICLE AUTO-CENTER", values: UNSET_ON, live: true },
    Item { var: "VICTORY_IME_ENGLISH", label: "ENGLISH KEYBOARD", values: UNSET_ON, live: false },
    // The PC's cards (`adapters`): the list here is only a stand-in.
    Item { var: ADAPTER, label: "GPU", values: &[("", "AUTO")], live: false },
    Item { var: "VICTORY_MENU_CONSOLE", label: "CONSOLE", values: &[("series-x", "SERIES X"), ("series-s", "SERIES S (FASTER)")], live: false },
    Item { var: X_RES, label: "SERIES X PICTURE", values: &[("1440", "2560X1440"), ("1080to1440", "1080P TO 1440P"), ("4k", "3840X2160")], live: false },
    // In place of SERIES X PICTURE when CONSOLE is Series S.
    Item { var: S_RES, label: "SERIES S PICTURE", values: &[("720", "1280X720 (THE GAME)"), ("626", "1113X626"), ("540", "960X540"), ("360", "640X360 (FASTEST)")], live: false },
    // Below the console's picture lines, as every newer line, so the first page stays as it was.
    // The menu's language ([`i18n`]): the first of the newer lines, so it is found in either; its
    // name is in both languages. Unset is English.
    Item { var: LANG, label: "LANGUAGE / SPRACHE", values: &[("en", "ENGLISH"), ("de", "DEUTSCH")], live: true },
    // Longer notes for those new to it, in the language picked ([`help`]); off unless asked for.
    Item { var: HELP, label: "HELP", values: &[("", "OFF"), ("1", "ON")], live: true },
    // The game's own settings.xml ([`game`]).
    Item { var: GAME, label: "GAME SETTINGS", values: &[("", "ENTER OPENS")], live: false },
    // The X3D processors' CCD with V-Cache ([`x3d`], `crate::cpu_affinity`) and the card memory's
    // switches ([`vram`]): pages of their own, saved into the settings file.
    Item { var: x3d::VAR, label: "X3D OPTION", values: &[("", "ENTER OPENS")], live: false },
    Item { var: vram::VAR, label: "VRAM PRESETS", values: &[("", "ENTER OPENS")], live: false },
    // Read by both launchers at the next start: OFF sets VICTORY_LOG=off (victory_core::logging:
    // nothing logged, no file, no crash log) and starts the game with its output to NUL.
    Item { var: LOGGING, label: "LOGGING (RESTART)", values: &[("", "ON"), ("0", "OFF")], live: false },
    // Which way scripts\play-foxhound.ps1 starts the game: DLSS Super Resolution in the layer, or
    // the experimental DLSS 5 feeder (a ReShade host in experiment-feeder\runtime, not part of
    // this repository). Read by the launcher only, at the next start.
    Item { var: RENDER_PATH, label: "RENDER PATH (RESTART)", values: &[("standard", "DLSS SR"), ("feeder", "DLSS5 FEEDER EXPERIMENTAL")], live: false },
    // The feeder's ReShade host's log (ReShade.log), which the RenoDX DLSS5 add-on writes its lines
    // into too: OFF has scripts\play-foxhound.ps1 start the feeder with RESHADE_DISABLE_LOGGING=1,
    // ReShade's own switch (with it, its dxgi.dll 6.8.0 wrote no ReShade.log when loaded,
    // 2026-11-29). The add-ons' own files (RenoDX-DLSS5-crash.log, dlss5-feed.log) stay: no switch
    // for them was found. Nothing in the feeder's folder is changed.
    Item { var: RESHADE_LOG, label: "RESHADE/RENODX LOG (FEEDER)", values: &[("", "ON"), ("0", "OFF")], live: false },
    // How often the controller is read (victory-hle, gameinput.rs `poll_interval`): 2 ms with
    // it, 8 ms without. Read when the game starts; scripts\play-foxhound.ps1 starts with it on.
    Item { var: "VICTORY_FAST_INPUT", label: "FAST INPUT (RESTART)", values: &[("1", "ON (2 MS)"), ("0", "OFF (8 MS)")], live: false },
    // The title's render targets aliased onto shared card pages (alias_rt.rs: on unless exactly
    // "0"). Both launchers start with 0: on, DLSS frame generation flickered and showed blocks
    // (upstream #1917, #2247).
    Item { var: "VICTORY_ALIAS_TARGETS", label: "ALIASED RENDER TARGETS", values: &[("0", "OFF (NO FG ARTIFACTS)"), ("", "ON")], live: false },
    // The swap chain's back buffers and DLSS-G's numBackBuffers (host::buffers): unset is 8,
    // upstream's count since #1233, and neither launcher sets it; fewer are for tests only.
    Item { var: "VICTORY_SWAP_BUFFERS", label: "SWAP CHAIN BUFFERS (RESTART)", values: &[("", "8 (DEFAULT)"), ("2", "2"), ("3", "3"), ("4", "4"), ("6", "6")], live: false },
    // NVIDIA Reflex through Streamline (streamline/reflex.rs), also without frame generation; both
    // launchers start with on. With DLSS frame generation on, OFF is raised to ON (it needs Reflex).
    Item { var: "VICTORY_REFLEX", label: "NVIDIA REFLEX (RESTART)", values: &[("on", "ON"), ("boost", "ON + BOOST"), ("off", "OFF")], live: false },
    // The layer's switches.
    // AUTO = what NVIDIA's own override recommends per the mode the picture
    // is actually upscaled at (M for performance, L for ultra performance,
    // K for the rest); DEFAULT is the model the game ships with.
    Item { var: "VICTORY_DLSS_PRESET", label: "DLSS MODEL", values: &[("", "DEFAULT"), ("auto", "AUTO (BY MODE)"), ("k", "K"), ("j", "J"), ("m", "M"), ("l", "L")], live: false },
    // DLSS Ray Reconstruction in place of SR where the G-buffer is named (streamline/rr.rs).
    Item { var: "VICTORY_RR", label: "RAY RECONSTRUCTION (RESTART)", values: UNSET_ON, live: false },
    Item { var: "VICTORY_AMBIENT", label: "LIGHT ESTIMATE", values: &[("0.8", "0.8"), ("1", "1"), ("0.5", "0.5"), ("", "OFF")], live: false },
    Item { var: "VICTORY_SHADOW_LIFT", label: "GRAY SHADOW LIFT", values: &[("0", "0% (OFF)"), ("0.03", "10%"), ("0.06", "20%"), ("0.09", "30%"), ("0.12", "40%"), ("0.15", "50%"), ("0.18", "60%"), ("0.21", "70%"), ("0.24", "80%"), ("0.27", "90%"), ("0.3", "100% (MAX)")], live: true },
    Item { var: "VICTORY_PROBE_NEUTRAL", label: "NEUTRAL PROBE LIGHT", values: &[("0.3", "ON"), ("0", "OFF")], live: false },
    Item { var: "VICTORY_AMBIENT_SPECULAR", label: "REFLECTION ESTIMATE", values: ON_UNSET, live: false },
    Item { var: "VICTORY_AMBIENT_AIR", label: "FOG CAP", values: &[("1", "1"), ("1.5", "1.5"), ("2", "2"), ("", "NONE")], live: false },
    Item { var: "VICTORY_BVH_BUILDER", label: "RAY TRACING", values: UNSET_ON, live: false },
    // On unless "0": a file saved by an earlier version holds an empty value (its OFF) or "1",
    // and both start it on, so nobody keeps it off from before by accident (2026-11-27).
    Item { var: "VICTORY_WATER_LIGHT", label: "WATER LIGHT", values: &[("", "ON"), ("0", "OFF")], live: false },
    Item { var: "VICTORY_LEAVE_OUT", label: "FACE RELOCATION AND HEAT HAZE", values: &[("02384a60fda6f2d0,731a39171b568298", "LEFT OUT"), ("", "RUN (SLOWER, SMEARS)")], live: false },
    Item { var: "VICTORY_EARLY_DEPTH", label: "EARLY DEPTH TEST", values: ON_UNSET, live: false },
    Item { var: "VICTORY_WC_NO_BACK", label: "SKIP BIG COPY-BACKS", values: ON_UNSET, live: false },
    Item { var: "VICTORY_SOFT_VIEWS", label: "SOFT VIEWS (NO CUT FREEZES)", values: &[("copies", "ON"), ("", "OFF")], live: false },
    Item { var: "VICTORY_TEXTURE_NO_WAIT", label: "TEXTURE NO WAIT", values: ON_UNSET, live: false },
    Item { var: "VICTORY_PAINTED_EVERY", label: "REPAINTED TEXTURES", values: &[("", "OFF"), ("1", "EVERY FRAME"), ("4", "EVERY 4 FRAMES")], live: false },
    Item { var: "VICTORY_RELAY", label: "RELAY (SPEED, TRIANGLES)", values: STAGES, live: false },
    Item { var: "VICTORY_CARD_STEPS", label: "CARD STEPS", values: STAGES, live: false },
    Item { var: "VICTORY_PLACED_FILLS", label: "CONSTANTS AFTER PLACED COPIES", values: UNSET_ON, live: false },
    Item { var: "VICTORY_NARROW_BARRIERS", label: "NARROW GPU BARRIERS", values: UNSET_ON, live: false },
    Item { var: "VICTORY_INDIRECT_BATCH", label: "INDIRECT BATCH", values: STAGES, live: false },
    Item { var: "VICTORY_CARD_BUFFERS_MIN_KB", label: "CARD COMPARES FROM (KB)", values: &[("64", "64"), ("1024", "1024")], live: false },
    Item { var: "VICTORY_GPU_DIRTY", label: "GPU CHANGE DETECTION (RESTART)", values: UNSET_ON, live: false },
    Item { var: "VICTORY_PORT_CONSTANTS", label: "CONSTANTS HEAP IN PLACE", values: UNSET_ON, live: false },
    // THIN records the title's list calls on our threads: switches for it and for what goes with it.
    // Faces without skin come from the first start, before the pipelines are made, with THIN on or off
    // (PR 66: RTX 5070, 5070 Ti and 5080); on a Ryzen 5 9600X with an RTX 5080 THIN was the faster
    // (23.6 frames a second against 21.1, warm cache). Frame generation needs the line of submissions:
    // without THIN, ASYNC SUBMIT gives it.
    Item { var: "VICTORY_THIN", label: "THIN LISTS", values: ON_UNSET, live: false },
    Item { var: "VICTORY_JOIN_PARTS", label: "JOIN PARTS", values: &[("8", "8"), ("", "1 (OFF)")], live: false },
    Item { var: "VICTORY_ASYNC_SUBMIT", label: "ASYNC SUBMIT (FRAME GEN WITHOUT THIN)", values: UNSET_ON, live: false },
];
/// What the highlighted line does, in the three lines under the list (the more particular
/// notes, such as [`ABOUT_NO_DLSS`], go first). Every setting has one
/// (`every_line_says_what_it_does`).
fn about_item(var: &str) -> [&'static str; 3] {
    match var {
        RENDER_PATH => [
            "DLSS SR: THE USUAL START. DLSS5 FEEDER: AN EXPERIMENTAL",
            "START THROUGH A RESHADE HOST (ITS FILES ARE NOT IN THIS",
            "BUILD). APPLIES AT THE NEXT START OF PLAY-FOXHOUND.PS1.",
        ],
        "VICTORY_FAST_INPUT" => [
            "ON: THE CONTROLLER IS READ EVERY 2 MS IN PLACE OF 8 MS:",
            "LESS DELAY ON YOUR INPUT, A LITTLE MORE CPU TIME.",
            "APPLIES AT THE NEXT START.",
        ],
        "VICTORY_SWAP_BUFFERS" => [
            "THE BUFFERS THE PICTURE IS SHOWN FROM, ALSO TOLD TO DLSS",
            "FRAME GEN. 8 IS THE DEFAULT SINCE UPSTREAM 1233. FEWER",
            "ONLY FOR TESTS. APPLIES AT THE NEXT START.",
        ],
        "VICTORY_REFLEX" => [
            "NVIDIA REFLEX: THE GAME WAITS TO START A FRAME UNTIL THE",
            "CARD IS NEARLY READY. BOOST ALSO KEEPS THE CARD CLOCKED UP.",
            "DLSS FRAME GEN KEEPS IT ON. APPLIES AT THE NEXT START.",
        ],
        "VICTORY_ALIAS_TARGETS" => [
            "ON: RENDER TARGETS SHARE CARD MEMORY AS ON THE CONSOLE.",
            "WITH DLSS FRAME GEN IT FLICKERS AND SHOWS BLOCKS (ISSUES",
            "1917, 2247). OFF USES MORE CARD MEMORY. AT NEXT START.",
        ],
        "VICTORY_ADVISOR" => [
            "A LINE AT THE TOP SAYS WHAT HOLDS THE FRAME RATE BACK",
            "(THE CARD, THE CPU, SHADERS STILL BEING MADE) AND WHAT",
            "MAY HELP. F2 TURNS IT ON OR OFF WHILE YOU PLAY.",
        ],
        DLSS => [
            "NVIDIA DLSS: THE GAME DRAWS A SMALLER PICTURE AND DLSS",
            "UPSCALES IT. QUALITY LOOKS BEST, PERFORMANCE IS FASTER.",
            "NEEDS AN RTX CARD. OFF: THE PICTURE AS THE GAME DRAWS IT.",
        ],
        FRAMEGEN => [
            "ADDS FRAMES MADE BETWEEN THE GAME FRAMES: SMOOTHER",
            "MOTION, A LITTLE MORE DELAY ON YOUR INPUT. 2X SHOWS TWICE",
            "THE FRAMES. 3X AND MORE NEED AN RTX 50 CARD (OR A MOD).",
        ],
        "VICTORY_MENU_FG_TYPE" => [
            "WHICH FRAME GENERATION: DLSS ON RTX 40 AND LATER, OR",
            "AMD FSR 3 ON OLDER CARDS (2X ONLY). AUTO PICKS THE ONE",
            "YOUR CARD RUNS.",
        ],
        "VICTORY_MOVIE_GATE" => [
            "ON: FRAME GENERATION PAUSES WHILE THE GAME PLAYS A MOVIE.",
            "IN THE WORLD THE GAME WORKS ON A MOVIE NEARLY EVERY FRAME,",
            "SO ON MAY LEAVE FRAME GENERATION OFF THE WHOLE TIME.",
        ],
        "VICTORY_MENU_FPS" => [
            "THE MOST FRAMES A SECOND SHOWN. 30 IS WHAT THE GAME RUNS",
            "AT ON THE CONSOLE. A CAP KEEPS FRAMES EVEN AND THE CARD",
            "COOLER. NONE: AS MANY AS THE PC MAKES.",
        ],
        "VICTORY_FPS_LINE" => [
            "THE LINE AT THE TOP OF THE SCREEN WITH THE FRAME RATE",
            "AND THE TIME EACH FRAME TAKES.",
            "",
        ],
        "VICTORY_PANEL" => [
            "A PANEL OF NUMBERS: FRAME TIMES, CARD AND MEMORY USE,",
            "WHAT WAS SKIPPED OR IS WAITED FOR. F3 TURNS IT ON OR",
            "OFF WHILE YOU PLAY.",
        ],
        "VICTORY_FULLSCREEN" => [
            "ON: THE GAME FILLS THE SCREEN IN A WINDOW WITH NO BORDER.",
            "OFF: A NORMAL WINDOW YOU CAN MOVE AND RESIZE.",
            "",
        ],
        "VICTORY_CONTROLS" => [
            "AUTO: CONTROLLER PROMPTS, KEYBOARD ONES WHEN MOUSE AND",
            "KEYBOARD IS ON. GAMEPAD, DUALSENSE: CONTROLLERS ONLY.",
            "KEYBOARD: THE GAME ALWAYS SEES THE KEYBOARD AND MOUSE.",
        ],
        "VICTORY_MOUSE_CAPTURE" => [
            "ON: THE MOUSE STAYS IN THE GAME WINDOW AND ITS POINTER",
            "IS HIDDEN WHILE YOU PLAY. OFF: THE POINTER STAYS FREE.",
            "",
        ],
        "VICTORY_MNK" => [
            "ON: PLAY WITH A KEYBOARD AND MOUSE (THE KEYS ARE IN KEY",
            "BINDINGS), AND THE GAME SHOWS KEYBOARD PROMPTS.",
            "OFF: CONTROLLERS ONLY, WITH CONTROLLER PROMPTS.",
        ],
        BINDS => [
            "ENTER OPENS THE LIST OF ACTIONS AND THEIR KEYS, TO PUT",
            "ANOTHER KEY OR MOUSE BUTTON ON ONE. NEEDS MOUSE AND",
            "KEYBOARD ON.",
        ],
        "VICTORY_VEHICLE_AUTO_CENTER" => [
            "ON: THE GAME SWINGS THE CAMERA BACK BEHIND A VEHICLE",
            "YOU DRIVE. OFF: THE CAMERA STAYS WHERE YOU TURNED IT.",
            "",
        ],
        "VICTORY_IME_ENGLISH" => [
            "ON: AN ENGLISH KEYBOARD LAYOUT IS USED IN THE GAME",
            "WINDOW, SO ANOTHER LANGUAGE INPUT DOES NOT TAKE THE KEYS.",
            "",
        ],
        ADAPTER => [
            "WHICH GRAPHICS CARD RUNS THE GAME, ON A PC WITH MORE",
            "THAN ONE. AUTO LETS WINDOWS AND THE GAME PICK.",
            "",
        ],
        "VICTORY_MENU_CONSOLE" => [
            "WHICH CONSOLE THE GAME RUNS AS. SERIES X: MORE DETAIL AT",
            "A BIGGER SIZE. SERIES S: LESS DETAIL, SMALLER, FASTER ON",
            "SMALLER CARDS.",
        ],
        X_RES => [
            "THE SIZE THE GAME DRAWS AT AS A SERIES X. SMALLER IS",
            "FASTER. 1080P TO 1440P: DRAWN AT 1080P, SHOWN AT 1440P.",
            "",
        ],
        S_RES => ABOUT_S_RES,
        "VICTORY_DLSS_PRESET" => [
            "THE DLSS MODEL THAT UPSCALES. DEFAULT: THE ONE THE GAME",
            "SHIPS WITH. AUTO: WHAT NVIDIA ADVISES FOR THE DLSS MODE.",
            "OR PICK ONE YOURSELF.",
        ],
        "VICTORY_AMBIENT" => [
            "LIGHT FOR PLACES THE GAME LIGHTS WITH ITS RAY TRACING,",
            "MADE WITHOUT IT. HIGHER IS BRIGHTER IN SHADE.",
            "OFF: NONE, SO ROOMS AND SHADOWS ARE DARKER.",
        ],
        "VICTORY_PROBE_NEUTRAL" => [
            "ON: PLAIN GRAY LIGHT WHERE THE LIGHT ESTIMATE HAS NONE,",
            "IN PLACE OF A COLOURED CAST. NO EFFECT WITH RAY TRACING",
            "ON OR LIGHT ESTIMATE OFF.",
        ],
        "VICTORY_AMBIENT_SPECULAR" => [
            "ON: REFLECTIONS GET A STAND-IN FOR WHAT THEY WOULD SHOW,",
            "IN PLACE OF THE SKY. IT CAN TAKE ODD COLOURS: OFF IF",
            "REFLECTIONS LOOK WRONG.",
        ],
        "VICTORY_AMBIENT_AIR" => [
            "THE MOST LIGHT THE FOG AND HAZE MAY HAVE. LOWER KEEPS",
            "FOG FROM GLOWING TOO BRIGHT. NONE: AS THE GAME MAKES IT.",
            "",
        ],
        "VICTORY_BVH_BUILDER" => [
            "THE RAY TRACING OF THE GAME: LIGHT, SHADOWS, REFLECTIONS.",
            "LOOKS BEST, BUT SLOWER, AND IT NEEDS MORE CARD MEMORY.",
            "OFF: LIGHT ESTIMATE STANDS IN.",
        ],
        "VICTORY_WATER_LIGHT" => [
            "ON: THE WATER GETS THE LIGHT OF ITS OWN DEPTH. OFF: THE",
            "WATER IS DARKER AND BLUER, A LITTLE FASTER.",
            "",
        ],
        "VICTORY_LEAVE_OUT" => [
            "LEFT OUT: TWO STEPS OF THE GAME ARE SKIPPED, THE FACE",
            "RELOCATION AND THE HEAT HAZE. FASTER, AND THEY BROKE THE",
            "PICTURE ON SOME CARDS. RUN: THE GAME DOES BOTH.",
        ],
        "VICTORY_EARLY_DEPTH" => [
            "ON: PIXELS HIDDEN BEHIND OTHERS ARE DROPPED BEFORE THEY",
            "ARE COLOURED, AS ON THE CONSOLE. FASTER. OFF IS FOR",
            "TESTS.",
        ],
        "VICTORY_WC_NO_BACK" => [
            "ON: WHAT SHADERS WRITE INTO BIG BUFFERS STAYS ON THE",
            "CARD, NOT COPIED BACK TO THE PC EACH FRAME. FASTER.",
            "OFF ONLY TO TEST A MISSING PART OF THE PICTURE.",
        ],
        "VICTORY_SOFT_VIEWS" => [
            "ON: MEMORY THE GAME MAPS TWICE IS KEPT AS COPIES, NOT",
            "AS WINDOWS VIEWS, WHICH FROZE THE GAME AT CUTS.",
            "",
        ],
        "VICTORY_TEXTURE_NO_WAIT" => [
            "ON: A TEXTURE STILL LOADING IS SHOWN WITH WHAT IS THERE,",
            "NOT WAITED FOR. FEWER STALLS, A BLURRY TEXTURE FOR A",
            "MOMENT.",
        ],
        "VICTORY_PAINTED_EVERY" => [
            "TEXTURES THE GAME PAINTS AGAIN WITHOUT SAYING SO ARE",
            "LOOKED AT THIS OFTEN. OFTENER SHOWS CHANGES SOONER,",
            "BUT COSTS TIME. OFF: THE USUAL CHECKS.",
        ],
        "VICTORY_RELAY" => [
            "SENDS THE DRAWING OF THE GAME TO THE CARD FROM A THREAD",
            "OF OURS. HIGHER STAGES ARE FASTER, AND MAY SHOW BROKEN",
            "TRIANGLES ON SOME PCS: LOWER IT IF THEY DO.",
        ],
        "VICTORY_CARD_STEPS" => [
            "STEPS THAT WAITED FOR THE CARD ON THE CPU ARE DONE ON THE",
            "CARD IN ORDER. HIGHER STAGES ARE FASTER: LOWER IT IF",
            "THE PICTURE BREAKS.",
        ],
        "VICTORY_PLACED_FILLS" => [
            "ON: A FILL THAT READS WHAT A COPY JUST WROTE TAKES IT",
            "FROM THE CARD, NOT AFTER A WAIT. FASTER ON SOME PCS.",
            "",
        ],
        "VICTORY_NARROW_BARRIERS" => [
            "ON: THE WAITS BETWEEN GPU WORK COVER ONLY WHAT IS USED,",
            "NOT EVERYTHING. CAN BE FASTER. A TEST: OFF IF THE",
            "PICTURE BREAKS.",
        ],
        "VICTORY_INDIRECT_BATCH" => [
            "DRAWS THE GAME HAS THE CARD WORK OUT ARE SENT IN BATCHES.",
            "HIGHER STAGES BATCH MORE: FASTER. LOWER IT IF PARTS OF",
            "THE PICTURE GO MISSING.",
        ],
        "VICTORY_CARD_BUFFERS_MIN_KB" => [
            "THE SMALLEST GAME BUFFER CHECKED FOR CHANGES ON THE CARD",
            "IN PLACE OF THE CPU. 64 CHECKS MORE OF THEM THERE: LESS",
            "CPU TIME, MORE CARD MEMORY.",
        ],
        "VICTORY_RR" => [
            "ON: DLSS RAY RECONSTRUCTION UPSCALES AND DENOISES WHERE",
            "THE GAME'S G-BUFFER IS NAMED (VICTORY_RR_GBUFFER), ELSE",
            "DLSS SR AS BEFORE; THE LOG SAYS WHY. AT NEXT START.",
        ],
        "VICTORY_GPU_DIRTY" => [
            "ON: THE CARD FINDS WHAT ITS SHADERS CHANGED IN BUFFERS",
            "KEPT IN PC MEMORY. THE CPU COMPARES ONLY THOSE PARTS.",
            "A TEST. TAKES EFFECT AFTER A RESTART.",
        ],
        "VICTORY_PORT_CONSTANTS" => [
            "ON: THE SMALL GRAPHICS HEAP OF THE GAME LIVES IN CARD",
            "MEMORY IN PLACE, NOT AS COPIES. A TEST: OFF IF THE",
            "PICTURE BREAKS.",
        ],
        "VICTORY_THIN" => [
            "ON: THE DRAWING CALLS OF THE GAME ARE RECORDED ON OUR",
            "THREADS. USUALLY FASTER. FRAME GENERATION NEEDS IT, OR",
            "ASYNC SUBMIT.",
        ],
        "VICTORY_JOIN_PARTS" => [
            "HOW MANY PARTS OF THE GAME WORK ARE SENT TO THE CARD AS",
            "ONE. 8 SENDS FEWER, BIGGER PIECES: LESS CPU TIME.",
            "",
        ],
        "VICTORY_ASYNC_SUBMIT" => [
            "ON: WORK FOR THE CARD IS SENT FROM A THREAD OF OURS, IN",
            "ORDER. LETS FRAME GENERATION RUN WITH THIN LISTS OFF.",
            "",
        ],
        HELP => [
            "ON: A LONGER NOTE ON THE LINE PICKED, IN THE LANGUAGE",
            "PICKED: WHAT IT DOES, WHAT IT COSTS OR GIVES, ITS",
            "DEFAULT. THE BOX GROWS DOWNWARDS FOR IT. AT ONCE.",
        ],
        LOGGING => [
            "OFF: NO LOG FILE, NO LINES IN THE WINDOW, NO CRASH LOG,",
            "SO NOTHING IS WRITTEN. THEN NOBODY CAN FIND THE CAUSE OF",
            "A PROBLEM. APPLIES AT THE NEXT START.",
        ],
        RESHADE_LOG => [
            "DLSS5 FEEDER ONLY. OFF: RESHADE WRITES NO RESHADE.LOG,",
            "WHICH HOLDS THE RENODX LINES TOO. THE ADD-ONS KEEP THEIR",
            "OWN CRASH AND FEED LOGS. AT THE NEXT START.",
        ],
        LANG => [
            "THE LANGUAGE OF THIS MENU AND ITS HELP: ENGLISH OR",
            "DEUTSCH. APPLIES AT ONCE. THE SETTINGS FILE KEEPS ITS",
            "NAMES AND VALUES IN ENGLISH EITHER WAY.",
        ],
        GAME => [
            "ENTER OPENS THE GAME'S OWN PICTURE AND SOUND OPTIONS",
            "(SETTINGS.XML IN THIS START'S DATA FOLDER). SAVED THERE,",
            "THEY APPLY AT THE NEXT START OF THE GAME.",
        ],
        MFG => ABOUT_MFG,
        FORCE_MFG => ABOUT_FORCE_MFG,
        x3d::VAR => x3d::ABOUT_ITEM,
        vram::VAR => vram::ABOUT_ITEM,
        "VICTORY_SHADOW_LIFT" => ABOUT_SHADOW_LIFT,
        _ => [""; 3],
    }
}

/// What the action lines without a note of their own do.
const ABOUT_SAVE_RESTART: [&str; 3] = [
    "SAVES THESE SETTINGS AND STARTS THE GAME AGAIN WITH THEM.",
    "PROGRESS SINCE YOUR LAST GAME SAVE IS LOST.",
    "",
];
const ABOUT_SAVE_NEXT: [&str; 3] = [
    "SAVES THESE SETTINGS FOR THE NEXT START. EACH CHANGE IS",
    "SAVED AS YOU MAKE IT TOO: THIS ONLY MAKES SURE.",
    "",
];
const ABOUT_RESET: [&str; 3] = [
    "DELETES YOUR SAVED SETTINGS: THE LAUNCHER DEFAULTS COME",
    "BACK AT THE NEXT START. YOUR GAME SAVES ARE KEPT.",
    "",
];
const ABOUT_CLOSE: [&str; 3] = [
    "CLOSES THIS MENU. CHANGES ARE SAVED AS YOU MAKE THEM.",
    "",
    "",
];
const ABOUT_SAVE_QUIT: [&str; 3] = [
    "SAVES THESE SETTINGS AND CLOSES THE GAME.",
    "PROGRESS SINCE YOUR LAST GAME SAVE IS LOST.",
    "",
];
/// The lines after the settings; the three that save are the last.
const ACTIONS: [&str; 11] = [
    "PRELOAD SHADERS (RESTARTS THE GAME)",
    "CLEAR SHADER CACHE (RESTARTS THE GAME)",
    "RESET ALL TO PLAY DEFAULTS",
    "EXPORT SAVE (TO SAVES IN THE GAME FOLDER)",
    "IMPORT SAVE (PICK FROM SAVES)",
    "SAVE PROFILE 1",
    "LOAD PROFILE 1",
    "CLOSE",
    "SAVE AND CLOSE GAME",
    "SAVE AND RESTART NOW",
    "SAVE FOR NEXT START",
];
/// The line that closes the menu, and the lines that save: and close the game, and start it
/// again, and no more.
const CLOSE: usize = 7;
const SAVE_QUIT: usize = 8;
const SAVE_RESTART: usize = 9;
const SAVE_NEXT: usize = 10;
/// The line under MOUSE AND KEYBOARD that opens the list of key bindings ([`binds`]):
/// a setting of one value, never saved.
const BINDS: &str = "VICTORY_MENU_KEY_BINDINGS";
const BINDS_TITLE: &str = "KEY BINDINGS                      ESC GOES BACK";
const BINDS_HELP: &str = "UP/DOWN PICK  ENTER, THEN A KEY OR MOUSE BUTTON";
const BINDS_BACK: &str = "BACK TO THE SETTINGS";
const BINDS_OFF: &str = "TURN ON MOUSE AND KEYBOARD AND RESTART FIRST";
const ABOUT_BINDS: [&str; 3] = [
    "THE KEY OR MOUSE BUTTON PRESSED REPLACES THE LINE KEYS.",
    "ESC CANCELS. LEFT/RIGHT CHANGES THE SENSITIVITY.",
    "SAVED TO BINDINGS.INI AND USED AT ONCE.",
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
    crate::game_settings::menu_file()
}

/// `var=value` into the settings file, every other line kept (GAME SETTINGS' VIEW lines, which
/// are not the main page's `ITEMS`; [`Menu::save`] keeps them as it keeps any `VICTORY_` line).
#[cfg(not(test))]
fn save_var(var: &str, value: &str) -> bool {
    let Some(path) = settings_file() else { return false };
    save_var_in(&path, var, value)
}

/// In tests nothing is written where a real start would read it ([`save_var_in`] is tested).
#[cfg(test)]
fn save_var(_: &str, _: &str) -> bool {
    true
}

fn save_var_in(path: &std::path::Path, var: &str, value: &str) -> bool {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let mut kept: Vec<(String, String)> = std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('=').map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned())))
        .filter(|(k, _)| k.starts_with("VICTORY_") && k != var)
        .collect();
    kept.push((var.to_owned(), value.to_owned()));
    let mut text = String::from("# Saved by the F1 menu; applied over the play settings at every start (an empty value: unset).\r\n");
    for (k, v) in &kept {
        text.push_str(&format!("{k}={v}\r\n"));
    }
    match std::fs::write(path, text) {
        Ok(()) => {
            tracing::info!(path = %path.display(), var, value, "settings menu: saved");
            true
        }
        Err(e) => {
            tracing::warn!(error = %e, var, "settings menu: not saved");
            false
        }
    }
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
        "FIRST START OF THIS VERSION: A ONE-TIME WARM-UP".to_owned(),
        format!("THE GAME RESTARTS BY ITSELF {seconds} SECONDS AFTER IT"),
        "LOADS INTO THE GAME (PRESS A AT THE TITLE SCREEN)".to_owned(),
        "THIS HAPPENS ONCE PER NEW VERSION, AND IS NEEDED:".to_owned(),
        "WITHOUT IT THE FIRST RUN STAYS AT ABOUT 14 FPS".to_owned(),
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

/// That line: the frames rendered a second and, while frame generation shows more, those shown.
fn fps_line() -> Option<String> {
    if !fps_line_on().load(Ordering::Relaxed) {
        return None;
    }
    // The stats panel has that corner (F3), and says the same.
    if super::panel::shown().load(Ordering::Relaxed) {
        return None;
    }
    let fps = f64::from(super::METER_FPS_TENTHS.load(Ordering::Relaxed)) / 10.0;
    if fps <= 0.0 {
        return None;
    }
    Some(match crate::streamline::shown_per_frame() {
        1 => format!("FPS: {fps:.1}"),
        per => format!("FPS: {fps:.1}  FG: {:.1}", fps * f64::from(per)),
    })
}

/// The index of `value` among the item's values (an unknown value: shown as
/// itself, at the end).
fn index_of(item: &Item, value: &str) -> Option<usize> {
    if matches!(item.var, "VICTORY_SHADOW_LIFT" | LANG) && value.is_empty() {
        return Some(0);
    }
    item.values().iter().position(|(v, _)| *v == value)
}

/// The value `item` has in a start of `scripts\play-foxhound.ps1` with nothing saved (HELP's
/// "DEFAULT"): the first of its values, as `ITEMS` says, but where the launcher sets another or
/// leaves it unset and the build reads unset otherwise (`defaults_are_what_the_launcher_starts_with`).
/// None: a line that opens a page.
fn default_value(item: &Item) -> Option<&'static str> {
    Some(match item.var {
        _ if opens(item.var) => return None,
        // The launcher's 1.5 (`victory play` starts with 1).
        "VICTORY_AMBIENT_AIR" => "1.5",
        // Not set by the launcher: unset is off (ambient.rs, `parse_neutral`).
        "VICTORY_PROBE_NEUTRAL" => "0",
        _ => item.values[0].0,
    })
}

/// What the menu shows for `value`: its label, an unknown value as itself,
/// and a value the launcher did not set (a start without play.ps1) as
/// "NOT SET" rather than a blank.
fn shown_value(item: &Item, value: &str) -> String {
    match index_of(item, value) {
        Some(i) => item.values()[i].1.to_owned(),
        None if value.is_empty() => "NOT SET".to_owned(),
        None => value.to_ascii_uppercase(),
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
            // The menu's keys, and those GAME SETTINGS' input reads (digits, minus, point, comma).
            let watched: Vec<u16> = [VK_F1, VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_RETURN, VK_ESCAPE].into_iter().chain(game::typing_keys()).collect();
            let mut was = vec![false; watched.len()];
            loop {
                std::thread::sleep(Duration::from_millis(10));
                let ours = focused();
                for (i, &vk) in watched.iter().enumerate() {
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

/// `rows` lines of a list: the lines of `text` around the one at `at`; blanks after.
fn window(text: &[String], at: usize, rows: usize) -> Vec<String> {
    let first = at.saturating_sub(rows / 2).min(text.len().saturating_sub(rows));
    let mut out: Vec<String> = text.iter().skip(first).take(rows).map(|line| line.chars().take(COLUMNS as usize).collect()).collect();
    out.resize(rows, String::new());
    out
}

/// The size in pixels of a box of `lines` lines.
const fn size(scale: u32, lines: u32) -> (u32, u32) {
    ((COLUMNS * CELL.0 + 2 * RIM) * scale, (lines * CELL.1 + 2 * RIM) * scale)
}

/// Where a box of `lines` lines goes on a picture of `width` by `height` (`x`, `y`, and its size,
/// cut to the picture): in the middle as at [`LINES`], a taller one (HELP, [`TALL`]) grown
/// downwards from the same top, lifted only as far as the picture's bottom asks.
fn placed((width, height): (u32, u32), scale: u32, lines: u32) -> (u32, u32, u32, u32) {
    let (w, h) = size(scale, lines);
    let (w, h) = (w.min(width), h.min(height));
    let top = (height - size(scale, LINES).1.min(height)) / 2;
    ((width - w) / 2, top.min(height - h), w, h)
}

/// Whether the dot at `x`, `y` of the box is lit: `lines` by character (German letters too,
/// `font::letter`), not by byte.
fn lit(lines: &[Vec<char>], x: u32, y: u32) -> bool {
    let (Some(x), Some(y)) = (x.checked_sub(RIM), y.checked_sub(RIM)) else {
        return false;
    };
    if x % CELL.0 >= GLYPH.0 || y % CELL.1 >= GLYPH.1 || x / CELL.0 >= COLUMNS {
        return false;
    }
    let Some(&c) = lines.get((y / CELL.1) as usize).and_then(|l| l.get((x / CELL.0) as usize)) else {
        return false;
    };
    // Only the leading `>` is a selection marker. The value brackets keep their normal glyphs.
    let bitmap = if x < CELL.0 && c == '>' { SELECTION_MARKER } else { letter(c) };
    (bitmap[(y % CELL.1) as usize] >> (GLYPH.0 - 1 - x % CELL.0)) & 1 != 0
}

/// The whole buffer's picture: room for [`TALL`] lines, those after `lines` black.
fn painted(lines: &[String], scale: u32, colours: [&[u8]; 2], pitch: usize) -> Vec<u8> {
    let (width, height) = size(scale, TALL);
    let lines: Vec<Vec<char>> = lines.iter().map(|l| l.chars().collect()).collect();
    let lines = &lines[..];
    let bytes = colours[0].len();
    let mut out = vec![0; pitch * height as usize];
    for y in 0..height / scale {
        let top = pitch * (y * scale) as usize;
        for x in 0..width / scale {
            let colour = colours[usize::from(lit(lines, x, y))];
            for i in 0..scale {
                let at = top + (x * scale + i) as usize * bytes;
                out[at..at + bytes].copy_from_slice(colour);
            }
        }
        for i in 1..scale as usize {
            out.copy_within(top..top + pitch, top + i * pitch);
        }
    }
    out
}

struct Buffers {
    format: DXGI_FORMAT,
    scale: u32,
    pitch: u32,
    uploads: Vec<(ID3D12Resource, *mut u8)>,
    card: ID3D12Resource,
    turn: usize,
    fresh: bool,
    /// The card's buffer was copied into before (it is in the copy-source state;
    /// at first it is in the common state, promoted by the first copy).
    used: bool,
    /// The lines the picture written last has (the box drawn is that tall; the buffer has room
    /// for [`TALL`]).
    lines: u32,
    /// Each of those lines' length in characters (SHOW MENU NAMES copies each line on its own).
    widths: Vec<usize>,
}

// SAFETY: free-threaded resources, and memory only written under the presenter's lock.
unsafe impl Send for Buffers {}

impl Buffers {
    fn new(host: &Host, format: DXGI_FORMAT, scale: u32) -> Option<Buffers> {
        let (width, height) = size(scale, TALL);
        let pitch = (width * colours(format)?[0].len() as u32).next_multiple_of(256);
        let bytes = u64::from(pitch) * u64::from(height);
        let uploads = (0..UPLOADS).map(|_| host.upload_buffer(bytes)).collect::<Option<Vec<_>>>()?;
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: bytes,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let mut card: Option<ID3D12Resource> = None;
        // SAFETY: plain creation of a buffer.
        unsafe {
            host.device
                .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut card)
                .ok()?;
        }
        Some(Buffers { format, scale, pitch, uploads, card: card?, turn: 0, fresh: false, used: false, lines: LINES, widths: Vec::new() })
    }

    fn write(&mut self, lines: &[String]) {
        let Some(colours) = colours(self.format) else { return };
        self.lines = (lines.len() as u32).min(TALL);
        let picture = painted(lines, self.scale, colours, self.pitch as usize);
        self.turn = (self.turn + 1) % UPLOADS;
        // SAFETY: a mapped upload buffer of the picture's size, which the card read frames ago.
        unsafe { std::ptr::copy_nonoverlapping(picture.as_ptr(), self.uploads[self.turn].1, picture.len()) };
        self.fresh = true;
    }
}

/// How long after SHOW MENU NAMES the box waits before it gives way to the list: longer than a
/// tap of the pad's A, whose release the menu does not see (the keyboard's Enter it does).
const NAMES_AFTER: Duration = Duration::from_millis(300);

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
    /// What the buffer holds: the frame-rate line, or (none) the menu's lines.
    painted: Option<String>,
    buffers: Option<Buffers>,
    failed: bool,
    /// The saves in `Saves` that can be imported (read when the menu opens), and the line
    /// picked in their list (`imports.len()`: the line back), shown while `picking`.
    imports: Vec<String>,
    import_at: usize,
    picking: bool,
    /// The key bindings list, while it is shown.
    binds: Option<binds::Binds>,
    /// GAME SETTINGS, while it is shown.
    game: Option<game::Page>,
    /// X3D OPTION or VRAM PRESETS, while one is shown.
    pages: pages::Pages,
    /// SHOW MENU NAMES: the list of the hidden rows is shown instead of the box (which is closed,
    /// GAME SETTINGS kept for F1).
    names: bool,
    /// SHOW MENU NAMES was asked then: the box closes once Enter is let go ([`NAMES_AFTER`]).
    names_asked: Option<std::time::Instant>,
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
                if i.var == "VICTORY_VEHICLE_AUTO_CENTER" && v != "1" {
                    String::new()
                } else {
                    v
                }
            })
            .collect();
        Menu { started: values.clone(), values, at: 0, note: String::new(), changed: true, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: None, game: None, pages: Default::default(), names: false, names_asked: None }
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
        let lang = self.lang();
        if self.names && !Self::open() {
            return names::lines(lang);
        }
        if self.picking {
            return self.pick_lines(lang);
        }
        if let Some(b) = &self.binds {
            return self.bind_lines(b, lang);
        }
        if let Some(page) = &self.game {
            let mut out = page.lines(lang, self.help_on(), &self.note, ROWS);
            out.push(REPO.to_owned());
            return out;
        }
        if let Some(mut out) = self.pages.lines(lang, &self.note) {
            out.push(REPO.to_owned());
            return out;
        }
        let rows = self.rows();
        let at = rows.iter().position(|r| *r == self.at).unwrap_or(0);
        let pad_help = "D-PAD/ARROWS PICK OR CHANGE   A/CROSS OR ENTER SELECTS";
        let (title, help) = match crate::settings_pad_mode() {
            crate::SettingsPadMode::StickShortcut => ("SETTINGS       F1/ESC OR L3+R3 OR B/CIRCLE CLOSES", pad_help),
            crate::SettingsPadMode::MenuOnly => ("SETTINGS       F1/ESC OR B/CIRCLE CLOSES", pad_help),
            crate::SettingsPadMode::Off => ("SETTINGS                       F1 OR ESC CLOSES", "UP/DOWN PICK  LEFT/RIGHT CHANGE  ENTER DOES IT"),
        };
        let mut out = vec![tr(lang, title), tr(lang, help), String::new()];
        let text: Vec<String> = rows.iter().map(|&row| self.row(lang, row)).collect();
        out.extend(window(&text, at, ROWS));
        out.push(String::new());
        // The more particular notes, said whether HELP is on or not.
        let particular = if ITEMS.get(self.at).is_some_and(|i| i.var == DLSS)
            && !matches!(self.values[self.at].as_str(), "" | "off")
            && !streamline_configured
        {
            Some(ABOUT_NO_DLSS)
        } else if ITEMS.get(self.at).is_some_and(|i| i.var == FRAMEGEN && !live(i))
            && !matches!(self.values[self.at].as_str(), "" | "0")
        {
            Some(ABOUT_FRAMEGEN_RESTART)
        } else {
            None
        };
        if self.help_on() {
            let value = ITEMS.get(self.at).and_then(|item| {
                let default = default_value(item)?;
                let shown = |v: &str| tr(lang, &shown_value(item, v));
                let line = tr(lang, &format!("DEFAULT: {}  NOW: {}", shown(default), shown(&self.values[self.at])));
                Some(line.chars().take(COLUMNS as usize).collect())
            });
            let particular = particular.map(|p| i18n::about(lang, &p));
            out.extend(help::area(lang, value, particular, self.help()));
        } else {
            let about = if self.at == ITEMS.len() + PRELOAD {
                ABOUT_PRELOAD
            } else if self.at == ITEMS.len() + CLEAR {
                ABOUT_CLEAR
            } else if self.at == ITEMS.len() + EXPORT {
                ABOUT_EXPORT
            } else if self.at == ITEMS.len() + IMPORT {
                ABOUT_IMPORT
            } else if self.at == ITEMS.len() + SAVE_PROFILE {
                ABOUT_SAVE_PROFILE
            } else if self.at == ITEMS.len() + LOAD_PROFILE {
                ABOUT_LOAD_PROFILE
            } else if ITEMS.get(self.at).is_some_and(|i| i.var == MFG) {
                ABOUT_MFG
            } else if ITEMS.get(self.at).is_some_and(|i| i.var == S_RES) {
                ABOUT_S_RES
            } else if ITEMS.get(self.at).is_some_and(|i| i.var == FORCE_MFG) {
                ABOUT_FORCE_MFG
            } else if ITEMS.get(self.at).is_some_and(|i| i.var == "VICTORY_SHADOW_LIFT") {
                ABOUT_SHADOW_LIFT
            } else if let Some(particular) = particular {
                particular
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
            out.extend(i18n::about(lang, &about));
        }
        out.push(self.note_line(lang, "* = CHANGED: APPLIES AT THE NEXT START UNLESS LIVE"));
        out.push(REPO.to_owned());
        out
    }

    /// Row `row` of the main page (a setting or an action) in `lang`.
    fn row(&self, lang: Lang, row: usize) -> String {
        let cursor = if row == self.at { '>' } else { ' ' };
        let Some(item) = ITEMS.get(row) else {
            return format!("{cursor} {}", tr(lang, ACTIONS[row - ITEMS.len()]));
        };
        let value = &self.values[row];
        let shown = tr(lang, &shown_value(item, value));
        let mark = if *value != self.started[row] { if live(item) { " *LIVE" } else { " *" } } else if live(item) { " LIVE" } else { "" };
        format!("{cursor} {:<27} < {shown} >{mark}", tr(lang, item.label))
    }

    /// The note line: the note said last in `lang`, else `idle`; cut to the box.
    fn note_line(&self, lang: Lang, idle: &str) -> String {
        tr(lang, if self.note.is_empty() { idle } else { &self.note }).chars().take(COLUMNS as usize).collect()
    }

    /// Whether HELP / HILFE is on.
    fn help_on(&self) -> bool {
        self.value(HELP) == "1"
    }

    /// The language the menu is shown in (LANGUAGE / SPRACHE).
    fn lang(&self) -> Lang {
        Lang::of(self.value(LANG))
    }

    /// The note of the main page's line picked, in German and English ([`help`]).
    fn help(&self) -> [&'static str; 2] {
        match ITEMS.get(self.at) {
            Some(item) => help::item(item.var),
            None => help::action(self.at - ITEMS.len()),
        }
    }

    /// The list KEY BINDINGS opens, in the box's lines.
    fn bind_lines(&self, b: &binds::Binds, lang: Lang) -> Vec<String> {
        let mut out = vec![tr(lang, BINDS_TITLE), tr(lang, BINDS_HELP), String::new()];
        let total = binds::ROWS.len() + 1;
        let first = b.at.saturating_sub(ROWS / 2).min(total.saturating_sub(ROWS));
        for row in first..(first + ROWS).min(total) {
            let cursor = if row == b.at { '>' } else { ' ' };
            let line = match binds::ROWS.get(row) {
                Some((name, label)) => {
                    let value = b.value(name);
                    format!("{cursor} {:<27} {}", tr(lang, label), if value.is_empty() { tr(lang, "NONE") } else { value })
                }
                None => format!("{cursor} {}", tr(lang, BINDS_BACK)),
            };
            out.push(line.chars().take(COLUMNS as usize).collect());
        }
        while out.len() < 3 + ROWS {
            out.push(String::new());
        }
        out.push(String::new());
        out.extend(i18n::about(lang, &ABOUT_BINDS));
        out.push(self.note_line(lang, "* = CHANGED: APPLIES AT THE NEXT START UNLESS LIVE"));
        out.push(REPO.to_owned());
        out
    }

    /// While a binding waits for its key: the key or button pressed is written.
    fn hear_binding(&mut self) {
        let Some(b) = self.binds.as_mut() else { return };
        let Some(vk) = b.heard() else { return };
        let (name, label) = binds::ROWS[b.at];
        let key = binds::name(vk);
        self.note = if b.set(name, &key) { format!("{label}: {}", key.to_ascii_uppercase()) } else { "COULD NOT SAVE BINDINGS.INI".to_owned() };
        self.note = self.note.chars().take(COLUMNS as usize).collect();
        self.changed = true;
    }

    /// The list IMPORT SAVE opens, in the box's lines.
    fn pick_lines(&self, lang: Lang) -> Vec<String> {
        let (title, help) = if crate::settings_pad_mode() != crate::SettingsPadMode::Off {
            ("IMPORT SAVE                 ESC OR B/CIRCLE GOES BACK", "UP/DOWN PICK   ENTER OR A/CROSS TWICE TO IMPORT")
        } else {
            (PICK_TITLE, PICK_HELP)
        };
        let mut out = vec![tr(lang, title), tr(lang, help), String::new()];
        if self.imports.is_empty() {
            out.push(tr(lang, PICK_NONE));
        }
        let rows = ROWS - (out.len() - 3);
        let total = self.imports.len() + 1;
        let first = self.import_at.saturating_sub(rows / 2).min(total.saturating_sub(rows));
        for row in first..(first + rows).min(total) {
            let cursor = if row == self.import_at { '>' } else { ' ' };
            let name = self.imports.get(row).map_or_else(|| tr(lang, PICK_BACK), |n| shown_name(n));
            out.push(format!("{cursor} {name}").chars().take(COLUMNS as usize).collect());
        }
        while out.len() < 3 + ROWS {
            out.push(String::new());
        }
        out.push(String::new());
        out.extend(i18n::about(lang, &ABOUT_PICK));
        out.push(self.note_line(lang, &format!("{} IN SAVES", self.imports.len())));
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
            "RESTART REQUIRED TO ENABLE FRAME GENERATION".clone_into(&mut self.note);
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
            self.note = "NO FOLDER FOR THE SETTINGS FILE".to_owned();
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
                tracing::info!(path = %path.display(), "settings menu: saved");
                self.started = self.values.clone();
                self.note = if std::env::var_os("VICTORY_MENU_FILE").is_some() {
                    "SAVED. APPLIES AT THE NEXT START"
                } else {
                    // Started some other way (a script, another launcher): the file `victory play`
                    // reads at every start, which this start did not.
                    "SAVED. APPLIES WHEN VICTORY.EXE STARTS THE GAME"
                }
                .to_owned();
                true
            }
            Err(e) => {
                tracing::warn!(error = %e, "settings menu: not saved");
                self.note = "COULD NOT SAVE THE SETTINGS FILE".to_owned();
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
                    self.note = "SAVED. START THE LAUNCHER AGAIN YOURSELF".to_owned();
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
        let command = format!(
            "Start-Sleep 3; {}& {play} {args}; if ($LASTEXITCODE) {{ Read-Host 'The start failed (see above). Press Enter to close this window' }}",
            then.switch()
        );
        let shell = format!(
            "powershell.exe -NoProfile -ExecutionPolicy Bypass -Command \"{}\"",
            command.replace('"', "\\\"")
        );
        match new_console(&shell, cwd.as_deref()) {
            Ok(()) => {
                tracing::info!(command, ?then, "settings menu: restarting");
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
                tracing::warn!(error = %e, "settings menu: restart failed");
                self.note = "SAVED, BUT THE RESTART FAILED".to_owned();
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
            tracing::info!(seconds, mark = %mark.display(), "first start of this victory.exe: warmed up; the game starts again");
            self.restart(Then::Play);
        } else {
            // The launcher arms a warm-up whenever no mark exists: one the
            // host could not write would have the game come back here for
            // ever, so this start goes on at its slow pace instead.
            tracing::warn!(mark = %mark.display(), "first start: the warmed mark could not be written; the game goes on, no restart");
            self.note = "WARMED UP, BUT THE MARK WOULD NOT WRITE: THIS RUN GOES ON".to_owned();
        }
    }

    /// Reads which saves `Saves` holds, keeping the one picked if it is still there.
    fn read_imports(&mut self) {
        let picked = self.imports.get(self.import_at).cloned();
        self.imports = crate::save_share::share().map(|s| crate::save_share::exports(&s)).unwrap_or_default();
        self.import_at = picked.and_then(|p| self.imports.iter().position(|n| *n == p)).unwrap_or(0);
    }

    /// The box opens: what may have changed while the title had the keys is read again (the saves
    /// in `Saves`; F8 switches the vehicle camera's auto-centre outside the menu).
    fn read_while_closed(&mut self) {
        self.read_imports();
        if let Some(i) = ITEMS.iter().position(|item| item.var == "VICTORY_VEHICLE_AUTO_CENTER") {
            self.values[i] = if get(ITEMS[i].var) == "1" { "1" } else { "" }.to_owned();
        }
    }

    /// Writes the game's save into a new zip in `Saves`.
    fn export_save(&mut self) {
        let (Some(data), Some(share)) = (crate::save_share::data(), crate::save_share::share()) else {
            self.note = "SAVE FOLDERS NOT KNOWN IN THIS START".to_owned();
            return;
        };
        let name = format!("save {}", crate::save_share::stamp());
        match crate::save_share::export(&data, &share, &name) {
            Ok(to) => {
                tracing::info!(to = %to.display(), "settings menu: save exported");
                self.note = format!("EXPORTED TO SAVES: {}.ZIP", shown_name(&name));
                self.read_imports();
            }
            Err(e) => {
                tracing::warn!(error = %e, share = %share.display(), "settings menu: save not exported");
                self.note = if e.kind() == std::io::ErrorKind::NotFound {
                    "NOTHING TO EXPORT: THE GAME HAS NOT SAVED YET"
                } else {
                    "EXPORT FAILED: THE GAME FOLDER CANNOT BE WRITTEN"
                }
                .to_owned();
            }
        }
    }

    /// Stages the save picked to be put in place at the next start, and starts the game again.
    fn import_save(&mut self) {
        let (Some(data), Some(share)) = (crate::save_share::data(), crate::save_share::share()) else {
            self.note = "SAVE FOLDERS NOT KNOWN IN THIS START".to_owned();
            return;
        };
        let Some(name) = self.imports.get(self.import_at).cloned() else {
            self.note = "NO SAVE TO IMPORT: PUT ONE IN SAVES FIRST".to_owned();
            return;
        };
        if let Err(e) = crate::save_share::stage(&data, &share, &name) {
            tracing::warn!(error = %e, name, "settings menu: save import not staged");
            self.note = if e.kind() == std::io::ErrorKind::NotFound {
                "IMPORT FAILED: NO SAVE IN THAT ZIP"
            } else {
                "IMPORT FAILED: THAT ZIP IS DAMAGED OR NOT A SAVE"
            }
            .to_owned();
            return;
        }
        tracing::info!(name, "settings menu: save import staged; put in place at the next start");
        // At once, before an autosave of this run (the staged save replaces the live one at
        // the start, so the import itself is safe either way). Back here only if it failed.
        self.note.clear();
        self.restart_as(Then::Play, true);
        if !self.note.is_empty() {
            self.note = "IMPORTED, BUT THE RESTART FAILED: CLOSE THE GAME NOW".to_owned();
        }
    }

    /// Removes the settings file: the launcher's own settings at the next start.
    fn reset(&mut self) {
        if let Some(path) = settings_file() {
            let _ = std::fs::remove_file(path);
        }
        self.note = "RESET. PLAY DEFAULTS AT THE NEXT START".to_owned();
    }

    /// SAVE PROFILE 1 (`load` false) writes every setting the menu shows, as it holds it now,
    /// into `victory-profile-1.txt` beside the settings file; LOAD PROFILE 1 sets the menu to
    /// what that file holds ([`Menu::read_profile`]) and saves it as any change is saved
    /// ([`Menu::save`]), so the launcher applies it at the next start.
    fn profile(&mut self, load: bool) {
        let Some(settings) = settings_file() else {
            self.note = "NO FOLDER FOR THE SETTINGS FILE".to_owned();
            return;
        };
        let path = settings.with_file_name("victory-profile-1.txt");
        if load {
            if !self.read_profile(&path) {
                self.note = "PROFILE 1 NOT FOUND OR UNREADABLE".to_owned();
                return;
            }
            if self.save() {
                tracing::info!(path = %path.display(), "settings menu: profile 1 loaded");
                self.note = "PROFILE 1 LOADED. RESTART TO APPLY ALL".to_owned();
            }
        } else {
            self.note = match self.write_profile(&path) {
                Ok(()) => {
                    tracing::info!(path = %path.display(), "settings menu: profile 1 saved");
                    "PROFILE 1 SAVED"
                }
                Err(e) => {
                    tracing::warn!(error = %e, path = %path.display(), "settings menu: profile 1 not saved");
                    "COULD NOT SAVE PROFILE 1"
                }
            }
            .to_owned();
        }
    }

    /// Every setting the menu holds, one `VAR=value` a line. KEY BINDINGS is a line that opens
    /// a list, not a setting, and is left out.
    fn write_profile(&self, path: &std::path::Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut text = String::from("# Profile 1 of the F1 menu (SAVE PROFILE 1); LOAD PROFILE 1 reads it back.\r\n");
        for (item, value) in ITEMS.iter().zip(&self.values).filter(|(item, _)| !opens(item.var)) {
            text.push_str(&format!("{}={value}\r\n", item.var));
        }
        std::fs::write(path, text)
    }

    /// Sets the menu's values to those of a profile file; lines of settings it does not have, and
    /// values it does not offer (a card no longer in this PC), are left out. False: no file.
    fn read_profile(&mut self, path: &std::path::Path) -> bool {
        let Ok(text) = std::fs::read_to_string(path) else { return false };
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            let (key, value) = (key.trim(), value.trim());
            let Some(i) = ITEMS.iter().position(|item| item.var == key && !opens(item.var)) else { continue };
            if !ITEMS[i].values().iter().any(|(v, _)| *v == value) {
                continue;
            }
            self.values[i] = value.to_owned();
            if live(&ITEMS[i]) {
                self.apply_live(i);
            }
        }
        true
    }

    /// Changes a setting and saves it at once: many players changed settings and closed the
    /// menu without the save lines, and lost them. The save lines stay (and restart, preload).
    fn change_and_save(&mut self, i: usize, step: isize) {
        self.change(i, step);
        if self.save() && live(&ITEMS[i]) {
            self.note = "SAVED. ON NOW".to_owned();
        }
    }

    /// SHOW MENU NAMES asked: the box closes, the title has the keys back and the list stands
    /// instead, once Enter is let go and [`NAMES_AFTER`] has passed. Closed at once, the title
    /// would find Enter (or the pad's A, which the menu reads as Enter) still down and take it as
    /// a press in its own menu. Anything else that left GAME SETTINGS or the box first drops it,
    /// as any other key there does (`frame`, which asks this after the frame's keys: a key of the
    /// wait's last frame is still the box's, not the title's or the list's).
    fn names_after_enter(&mut self) {
        let Some(asked) = self.names_asked else { return };
        if !Self::open() || self.game.is_none() {
            self.names_asked = None;
            return;
        }
        // SAFETY: a plain query.
        let held = unsafe { GetAsyncKeyState(i32::from(VK_RETURN)) } < 0;
        if held || asked.elapsed() < NAMES_AFTER {
            return;
        }
        self.names_asked = None;
        self.names = true;
        crate::SETTINGS_MENU_OPEN.store(false, Ordering::Relaxed);
        self.changed = true;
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
            self.names_after_enter();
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
            // F1 while the list of SHOW MENU NAMES is shown: the box again, at GAME SETTINGS as
            // it was (any other key is the title's, as with the box closed).
            if self.names && !open {
                if vk == VK_F1 {
                    self.names = false;
                    crate::SETTINGS_MENU_OPEN.store(true, Ordering::Relaxed);
                    self.note.clear();
                    // The title had the keys meanwhile, F8 among them.
                    self.read_while_closed();
                    self.changed = true;
                }
                continue;
            }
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
            // X3D OPTION and VRAM PRESETS take every key but F1, as GAME SETTINGS does.
            if open && vk != VK_F1 && self.pages.is_open() {
                self.note = self.pages.key(vk).note.unwrap_or_default();
                self.changed = true;
                continue;
            }
            // GAME SETTINGS takes every key but F1 (Esc ends an input there, or goes back).
            if open && vk != VK_F1 && let Some(page) = self.game.as_mut() {
                let done = page.key(vk);
                if done.back {
                    self.game = None;
                }
                self.note = done.note.unwrap_or_default();
                // SHOW MENU NAMES: the box closes once Enter is up (`names_after_enter`); any
                // other key before that drops it (the line picked may be another by then, or
                // UNLOCK HIDDEN SETTINGS off).
                self.names_asked = done.names.then(std::time::Instant::now);
                self.changed = true;
                continue;
            }
            if vk == VK_F1 || (open && vk == VK_ESCAPE) {
                crate::SETTINGS_MENU_OPEN.store(!open && vk == VK_F1, Ordering::Relaxed);
                self.note.clear();
                self.picking = false;
                self.binds = None;
                self.game = None;
                self.pages.close();
                if !open {
                    self.read_while_closed();
                }
                self.changed = true;
                continue;
            }
            if !open {
                continue;
            }
            // Only an Enter right after the first one starts a preload, a clearing or an import
            // (any other key clears the note, so the line picked is the one the note is about).
            let confirmed = [CONFIRM_PRELOAD, CONFIRM_CLEAR, CONFIRM_IMPORT].contains(&self.note.as_str());
            if confirmed {
                self.note.clear();
            }
            if self.picking {
                let (n, back) = (self.imports.len() + 1, self.import_at >= self.imports.len());
                match vk {
                    VK_UP => self.import_at = (self.import_at + n - 1) % n,
                    VK_DOWN => self.import_at = (self.import_at + 1) % n,
                    VK_RETURN if back => self.picking = false,
                    VK_RETURN if !confirmed => self.note = CONFIRM_IMPORT.to_owned(),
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
                                Some(v) => format!("MOUSE SENSITIVITY: {v}"),
                                None => "COULD NOT SAVE BINDINGS.INI".to_owned(),
                            };
                        }
                        VK_RETURN if !sensitivity => {
                            let label = binds::ROWS[b.at].1;
                            b.listen();
                            self.note = format!("PRESS A KEY OR MOUSE BUTTON: {label}").chars().take(COLUMNS as usize).collect();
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
                    None => BINDS_OFF.clone_into(&mut self.note),
                },
                VK_RETURN if ITEMS.get(self.at).is_some_and(|i| i.var == GAME) => match game::Page::open() {
                    Ok(page) => {
                        self.game = Some(page);
                        self.note.clear();
                    }
                    Err(why) => why.clone_into(&mut self.note),
                },
                VK_RETURN if ITEMS.get(self.at).is_some_and(|i| i.var == x3d::VAR) => {
                    self.pages.open_x3d();
                    self.note.clear();
                }
                VK_RETURN if ITEMS.get(self.at).is_some_and(|i| i.var == vram::VAR) => {
                    self.pages.open_vram();
                    self.note.clear();
                }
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
                            tracing::info!("settings menu: saved, closing the game");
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
                    PRELOAD if !confirmed => self.note = CONFIRM_PRELOAD.to_owned(),
                    PRELOAD => {
                        if self.save() {
                            self.restart(Then::Preload);
                        }
                    }
                    CLEAR if !confirmed => self.note = CONFIRM_CLEAR.to_owned(),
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
                    SAVE_PROFILE => self.profile(false),
                    LOAD_PROFILE => self.profile(true),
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
        self.names_after_enter();
    }

    /// Records the copy of the box onto `back` (in the copy-destination state).
    pub(super) fn draw(&mut self, host: &Host, list: &HostList, back: &ID3D12Resource, (width, height): (u32, u32), format: DXGI_FORMAT) {
        if self.failed {
            return;
        }
        // Closed: the frame-rate line in the top left corner, if it is wanted and there is a rate;
        // or the list of SHOW MENU NAMES at the right edge.
        let open = Self::open();
        let names = !open && self.names;
        let line = if open || names { None } else { fps_line() };
        if !open && !names && line.is_none() {
            return;
        }
        // Our own copies are not part of a recorded frame (the recorder is in diagnostics builds).
        #[cfg(feature = "diagnostics")]
        let _ours = crate::replay::record::unrecorded();
        let scale = (height / 540).max(1);
        if self.buffers.as_ref().is_none_or(|b| (b.format, b.scale) != (format, scale)) {
            std::mem::forget(self.buffers.take());
            self.buffers = Buffers::new(host, format, scale);
            self.failed = self.buffers.is_none();
            self.changed = true;
        }
        if self.painted != line {
            self.painted = line.clone();
            self.changed = true;
        }
        let lines = if self.changed { Some(line.as_ref().map_or_else(|| self.lines(), |l| vec![l.clone()])) } else { None };
        let Some(buffers) = &mut self.buffers else { return };
        if let Some(lines) = lines {
            self.changed = false;
            buffers.write(&lines);
            buffers.widths = lines.iter().map(|l| l.chars().count()).collect();
        }
        // The whole box in the middle ([`placed`]), or of it the first line's part in the corner;
        // the list of SHOW MENU NAMES line by line at the right edge, each only as wide as it is.
        let parts: Vec<[u32; 5]> = if names {
            let widest = buffers.widths.iter().copied().max().unwrap_or(0);
            buffers.widths.iter().enumerate().filter_map(|(i, &n)| names::line_box((width, height), scale, widest, i, n)).collect()
        } else {
            let (x, y, w, h) = match &line {
                Some(l) => (0, 0, ((l.len() as u32 * CELL.0 + 2 * RIM) * scale).min(width), ((CELL.1 + 2 * RIM) * scale).min(height)),
                None => placed((width, height), scale, buffers.lines),
            };
            vec![[x, y, 0, w, h]]
        };
        let list = &list.list;
        // SAFETY: an open list and live resources; the box lies within both.
        unsafe {
            if std::mem::take(&mut buffers.fresh) {
                if std::mem::replace(&mut buffers.used, true) {
                    crate::barstat::rb(list, &[transition(&buffers.card, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_COPY_DEST)]);
                }
                list.CopyResource(&buffers.card, &buffers.uploads[buffers.turn].0);
                crate::barstat::rb(list, &[transition(&buffers.card, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
            }
            let from = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&buffers.card),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: format, Width: size(scale, TALL).0, Height: size(scale, TALL).1, Depth: 1, RowPitch: buffers.pitch },
                    },
                },
            };
            let to = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(back),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            for [x, y, top, w, h] in parts {
                let part = D3D12_BOX { left: 0, top, front: 0, right: w, bottom: top + h, back: 1 };
                list.CopyTextureRegion(&to, x, y, 0, &from, Some(&part));
            }
        }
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
        ("MoveUp", "MOVE FORWARD"),
        ("MoveDown", "MOVE BACK"),
        ("MoveLeft", "MOVE LEFT"),
        ("MoveRight", "MOVE RIGHT"),
        ("RT", "RT (SHOOT, ACCELERATE)"),
        ("LT", "LT (AIM, BRAKE)"),
        ("A", "A (CONFIRM)"),
        ("B", "B (BACK)"),
        ("X", "X"),
        ("Y", "Y (CAR IN OR OUT)"),
        ("LB", "LB"),
        ("RB", "RB"),
        ("LS", "LEFT STICK CLICK"),
        ("RS", "RIGHT STICK CLICK"),
        ("Menu", "MENU"),
        ("View", "VIEW"),
        ("DpadUp", "D-PAD UP"),
        ("DpadDown", "D-PAD DOWN"),
        ("DpadLeft", "D-PAD LEFT"),
        ("DpadRight", "D-PAD RIGHT"),
        (SENSITIVITY, "MOUSE SENSITIVITY"),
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

    /// Every setting says what it does under the list, in lines that fit the box and that the
    /// menu's letters can draw.
    #[test]
    fn every_line_says_what_it_does() {
        use super::{
            ABOUT_CLOSE, ABOUT_RESET, ABOUT_SAVE_NEXT, ABOUT_SAVE_QUIT, ABOUT_SAVE_RESTART, COLUMNS, ITEMS, about_item, glyph,
        };
        let fits = |line: &str| {
            assert!(line.chars().count() <= COLUMNS as usize, "too long: {line}");
            for c in line.chars() {
                assert!(c == ' ' || (c.is_ascii() && glyph(c as u8) != glyph(b'#')), "{c:?} in {line}");
            }
        };
        for item in ITEMS {
            let about = about_item(item.var);
            assert!(!about[0].is_empty(), "{} ({}) says nothing", item.label, item.var);
            about.iter().for_each(|l| fits(l));
        }
        for about in [ABOUT_SAVE_RESTART, ABOUT_SAVE_NEXT, ABOUT_SAVE_QUIT, ABOUT_RESET, ABOUT_CLOSE] {
            about.iter().for_each(|l| fits(l));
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
        let mut menu = Menu { started: values.clone(), values, at: row, note: String::new(), changed: true, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: None, game: None, pages: Default::default(), names: false, names_asked: None };
        assert_eq!(shown_value(&ITEMS[row], ""), "0% (OFF)");
        assert!(live(&ITEMS[row]));
        for percent in 1..=10 {
            menu.change_and_save(row, 1);
            // The same value reader feeds every newly recorded composition.
            assert!((crate::compose::shadow_lift() - percent as f32 * 0.03).abs() < 0.000001);
            assert_eq!(menu.note, "SAVED. ON NOW");
            let saved = std::fs::read_to_string(&file).unwrap();
            assert!(saved.lines().any(|line| line == format!("VICTORY_SHADOW_LIFT={}", menu.values[row])));
        }
        assert!(menu.lines().iter().any(|line| line.contains("100% (MAX)") && line.contains("LIVE")));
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

    /// ALIASED RENDER TARGETS: off ("0", the launchers' start) first, on as unset (alias_rt.rs
    /// reads anything but "0" as on), applied at the next start.
    #[test]
    fn aliased_render_targets_start_off_and_on_is_unset() {
        let item = ITEMS.iter().find(|i| i.var == "VICTORY_ALIAS_TARGETS").expect("in the menu");
        assert_eq!(item.values.iter().map(|(v, _)| *v).collect::<Vec<_>>(), ["0", ""]);
        assert_eq!(shown_value(item, "0"), "OFF (NO FG ARTIFACTS)");
        assert_eq!(shown_value(item, ""), "ON");
        assert!(!live(item));
        // Below the console's picture lines: the menu's first page is as before.
        let row = |var: &str| ITEMS.iter().position(|i| i.var == var).unwrap();
        assert!(row("VICTORY_ALIAS_TARGETS") > row(S_RES));
    }

    /// SWAP CHAIN BUFFERS: 8 first, as unset (host::buffers' default), then counts the layer
    /// takes (2 to 8), applied at the next start.
    #[test]
    fn swap_chain_buffers_start_at_eight_and_offer_only_counts_the_layer_takes() {
        let item = ITEMS.iter().find(|i| i.var == "VICTORY_SWAP_BUFFERS").expect("in the menu");
        assert_eq!(item.values.iter().map(|(v, _)| *v).collect::<Vec<_>>(), ["", "2", "3", "4", "6"]);
        assert_eq!(shown_value(item, ""), "8 (DEFAULT)");
        assert_eq!(crate::host::BUFFERS, 8);
        for (v, _) in &item.values[1..] {
            assert!(crate::host::SWAP_BUFFERS_RANGE.contains(&v.parse::<u32>().unwrap()), "{v}");
        }
        assert!(!live(item));
        let row = |var: &str| ITEMS.iter().position(|i| i.var == var).unwrap();
        assert!(row("VICTORY_SWAP_BUFFERS") > row(S_RES));
    }

    /// NVIDIA REFLEX: on (both launchers' start) first, then on + boost and off, the values
    /// `streamline::Reflex` reads; applied at the next start, below the console's picture lines.
    #[test]
    fn nvidia_reflex_starts_on_and_offers_the_three_modes() {
        let item = ITEMS.iter().find(|i| i.var == "VICTORY_REFLEX").expect("in the menu");
        assert_eq!(item.values.iter().map(|(v, _)| *v).collect::<Vec<_>>(), ["on", "boost", "off"]);
        assert_eq!(shown_value(item, "on"), "ON");
        assert_eq!(shown_value(item, "boost"), "ON + BOOST");
        assert_eq!(shown_value(item, "off"), "OFF");
        for (v, _) in item.values {
            assert!(crate::streamline::Reflex::parse(Some(v)).is_ok_and(|r| r != crate::streamline::Reflex::Auto), "{v}");
        }
        assert!(!live(item));
        assert_eq!(item.label, "NVIDIA REFLEX (RESTART)");
        let row = |var: &str| ITEMS.iter().position(|i| i.var == var).unwrap();
        assert!(row("VICTORY_REFLEX") > row(S_RES));
        assert_eq!(ITEMS.iter().filter(|i| i.var == "VICTORY_REFLEX").count(), 1);
    }

    /// Profile 1 holds every setting but KEY BINDINGS, and reading it back sets the menu to
    /// it, leaving out what the menu does not offer.
    #[test]
    fn profile_one_round_trips_the_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("victory-profile-1.txt");
        let blank = || Menu { values: ITEMS.iter().map(|_| String::new()).collect(), started: Vec::new(), at: 0, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: None, game: None, pages: Default::default(), names: false, names_asked: None };
        let row = |var: &str| ITEMS.iter().position(|i| i.var == var).unwrap();
        let (fast, render, fps) = (row("VICTORY_FAST_INPUT"), row(super::RENDER_PATH), row("VICTORY_MENU_FPS"));
        let mut saved = blank();
        saved.values[fast] = "1".to_owned();
        saved.values[render] = "feeder".to_owned();
        saved.values[fps] = "60".to_owned();
        saved.write_profile(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("VICTORY_FAST_INPUT=1\r\n"), "{text}");
        assert!(text.contains("VICTORY_MENU_RENDER_PATH=feeder\r\n"), "{text}");
        assert!(!text.contains(BINDS), "{text}");

        let mut loaded = blank();
        assert!(loaded.read_profile(&path));
        assert_eq!(loaded.values[fast], "1");
        assert_eq!(loaded.values[render], "feeder");
        assert_eq!(loaded.values[fps], "60");

        // A value the menu does not offer, and a name it does not have, change nothing.
        std::fs::write(&path, "VICTORY_MENU_FPS=7\r\nVICTORY_NOT_IN_THE_MENU=1\r\nVICTORY_FAST_INPUT=0\r\n").unwrap();
        assert!(loaded.read_profile(&path));
        assert_eq!(loaded.values[fps], "60");
        assert_eq!(loaded.values[fast], "0");
        assert!(!blank().read_profile(&dir.path().join("none.txt")));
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
    fn selection_marker_is_filled_without_changing_value_brackets() {
        let lines = ["> >", "  >"].map(|l| l.chars().collect::<Vec<_>>());
        let center_y = RIM + GLYPH.1 / 2;
        for x in 0..GLYPH.0 {
            assert!(lit(&lines, RIM + x, center_y));
            assert_eq!(lit(&lines, RIM + 2 * CELL.0 + x, center_y), x == GLYPH.0 - 1);
            assert!(!lit(&lines, RIM + x, center_y + CELL.1));
        }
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
        let mut menu = Menu { values: ITEMS.iter().map(|_| String::new()).collect(), started: Vec::new(), at: 0, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: None, game: None, pages: Default::default(), names: false, names_asked: None };
        menu.started = menu.values.clone();
        let dlss = ITEMS.iter().position(|i| i.var == "VICTORY_MENU_DLSS").expect("in the menu");
        menu.change_and_save(dlss, 1);
        let text = std::fs::read_to_string(home.join("victory-settings.txt")).expect("saved without a save line");
        assert!(text.contains("VICTORY_MENU_DLSS=quality"), "{text}");
        assert_eq!(menu.note, "SAVED. APPLIES WHEN VICTORY.EXE STARTS THE GAME");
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

        // Every note fits the box and has its letters.
        for note in [menu.note.as_str(), "SAVED. ON NOW", "SAVED. APPLIES AT THE NEXT START", "NO FOLDER FOR THE SETTINGS FILE"] {
            assert!(note.len() <= COLUMNS as usize, "{note}");
            assert!(note.bytes().all(|c| glyph(c) != glyph(b'#')), "{note}");
        }
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn every_line_fits_and_every_character_has_a_picture() {
        let mut menu = Menu { values: ITEMS.iter().map(|_| String::new()).collect(), started: Vec::new(), at: 0, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: None, game: None, pages: Default::default(), names: false, names_asked: None };
        menu.started = menu.values.clone();
        for at in 0..ITEMS.len() + ACTIONS.len() {
            menu.at = at;
            for line in menu.lines() {
                assert!(line.len() <= COLUMNS as usize, "{line}");
                for c in line.bytes() {
                    assert_ne!(glyph(c.to_ascii_uppercase()), glyph(b'#'), "{line}: {}", c as char);
                }
            }
        }
    }

    #[test]
    fn the_link_is_always_right_under_the_note() {
        let mut menu = Menu { values: ITEMS.iter().map(|_| String::new()).collect(), started: Vec::new(), at: 0, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: None, game: None, pages: Default::default(), names: false, names_asked: None };
        menu.started = menu.values.clone();
        for note in ["", "SAVED"] {
            menu.note = note.to_owned();
            for at in 0..ITEMS.len() + ACTIONS.len() {
                menu.at = at;
                let lines = menu.lines();
                assert_eq!(lines.len(), LINES as usize);
                let n = lines.len();
                assert!(lines[n - 2].starts_with("* = CHANGED") || lines[n - 2] == note, "{}", lines[n - 2]);
                assert_eq!(lines[n - 1], REPO);
                // What a preload costs, and what MFG Unlocker is, is said while it is picked, and only then.
                let about = &lines[n - 5..n - 2];
                if at == ITEMS.len() + PRELOAD {
                    assert_eq!(about, ABOUT_PRELOAD);
                } else if at == ITEMS.len() + CLEAR {
                    assert_eq!(about, ABOUT_CLEAR);
                } else if at == ITEMS.len() + EXPORT {
                    assert_eq!(about, ABOUT_EXPORT);
                } else if at == ITEMS.len() + IMPORT {
                    assert_eq!(about, ABOUT_IMPORT);
                } else if at == ITEMS.len() + SAVE_PROFILE {
                    assert_eq!(about, ABOUT_SAVE_PROFILE);
                } else if at == ITEMS.len() + LOAD_PROFILE {
                    assert_eq!(about, ABOUT_LOAD_PROFILE);
                } else if at < ITEMS.len() && ITEMS[at].var == MFG {
                    assert_eq!(about, ABOUT_MFG);
                } else if at < ITEMS.len() && ITEMS[at].var == S_RES {
                    assert_eq!(about, ABOUT_S_RES);
                } else if at < ITEMS.len() && ITEMS[at].var == FORCE_MFG {
                    assert_eq!(about, ABOUT_FORCE_MFG);
                } else if at < ITEMS.len() && ITEMS[at].var == "VICTORY_SHADOW_LIFT" {
                    assert_eq!(about, ABOUT_SHADOW_LIFT);
                } else if at < ITEMS.len() {
                    // DLSS and FRAME GENERATION may show their own notes instead.
                    if !matches!(ITEMS[at].var, DLSS | FRAMEGEN) {
                        assert_eq!(about, about_item(ITEMS[at].var));
                    }
                } else if at == ITEMS.len() + SAVE_RESTART {
                    assert_eq!(about, ABOUT_SAVE_RESTART);
                } else if at == ITEMS.len() + SAVE_NEXT {
                    assert_eq!(about, ABOUT_SAVE_NEXT);
                } else if at == ITEMS.len() + SAVE_QUIT {
                    assert_eq!(about, ABOUT_SAVE_QUIT);
                } else if at == ITEMS.len() + RESET {
                    assert_eq!(about, ABOUT_RESET);
                } else {
                    assert_eq!(about, ABOUT_CLOSE);
                }
            }
        }
        assert_eq!(ACTIONS[PRELOAD], "PRELOAD SHADERS (RESTARTS THE GAME)");
        assert!(CONFIRM_PRELOAD.len() <= COLUMNS as usize);
        assert_eq!(ACTIONS[CLEAR], "CLEAR SHADER CACHE (RESTARTS THE GAME)");
        assert_eq!(ACTIONS[RESET], "RESET ALL TO PLAY DEFAULTS");
        assert_eq!(ACTIONS[EXPORT], "EXPORT SAVE (TO SAVES IN THE GAME FOLDER)");
        assert_eq!(ACTIONS[IMPORT], "IMPORT SAVE (PICK FROM SAVES)");
        assert_eq!(ACTIONS[SAVE_PROFILE], "SAVE PROFILE 1");
        assert_eq!(ACTIONS[LOAD_PROFILE], "LOAD PROFILE 1");
        assert_eq!(ACTIONS[CLOSE], "CLOSE");
        assert_eq!(ACTIONS[SAVE_QUIT], "SAVE AND CLOSE GAME");
        assert_eq!(ACTIONS[SAVE_RESTART], "SAVE AND RESTART NOW");
        assert_eq!(ACTIONS[SAVE_NEXT], "SAVE FOR NEXT START");
        // The three that save are the last.
        assert_eq!([SAVE_QUIT, SAVE_RESTART, SAVE_NEXT], [ACTIONS.len() - 3, ACTIONS.len() - 2, ACTIONS.len() - 1]);
        let profile_notes = [
            "PROFILE 1 SAVED",
            "COULD NOT SAVE PROFILE 1",
            "PROFILE 1 NOT FOUND OR UNREADABLE",
            "PROFILE 1 LOADED. RESTART TO APPLY ALL",
        ];
        for line in ABOUT_SAVE_PROFILE.iter().chain(&ABOUT_LOAD_PROFILE).chain(&profile_notes) {
            assert!(line.len() <= COLUMNS as usize, "{line}");
            assert!(line.bytes().all(|c| glyph(c) != glyph(b'#')), "{line}");
        }
        let pick = [PICK_TITLE, PICK_HELP, PICK_NONE, PICK_BACK, CONFIRM_IMPORT, "IMPORT FAILED: THAT ZIP IS DAMAGED OR NOT A SAVE"];
        for line in ABOUT_EXPORT.iter().chain(&ABOUT_IMPORT).chain(&ABOUT_PICK).chain(&ABOUT_CLEAR).chain(&pick).chain(&[CONFIRM_CLEAR]) {
            assert!(line.len() <= COLUMNS as usize, "{line}");
            assert!(line.bytes().all(|c| glyph(c) != glyph(b'#')), "{line}");
        }
        assert!(ABOUT_MFG.iter().all(|l| l.len() <= COLUMNS as usize));
        assert!(ABOUT_FORCE_MFG.iter().all(|l| l.len() <= COLUMNS as usize && l.bytes().all(|c| glyph(c) != glyph(b'#'))));
        for line in ABOUT_NO_DLSS {
            assert!(line.len() <= COLUMNS as usize && line.bytes().all(|c| glyph(c) != glyph(b'#')), "{line}");
        }
        // DLSS download instructions must not depend on the test process environment.
        let dlss = ITEMS.iter().position(|i| i.var == DLSS).expect("in the menu");
        menu.at = dlss;
        menu.values[dlss] = "quality".to_owned();

        let lines = menu.lines_with_streamline(false);
        assert_eq!(&lines[lines.len() - 5..lines.len() - 2], ABOUT_NO_DLSS);

        // With the files there, or with DLSS off: what DLSS is.
        let lines = menu.lines_with_streamline(true);
        assert_eq!(&lines[lines.len() - 5..lines.len() - 2], about_item(DLSS));

        menu.values[dlss] = "off".to_owned();
        for configured in [false, true] {
            let lines = menu.lines_with_streamline(configured);
            assert_eq!(&lines[lines.len() - 5..lines.len() - 2], about_item(DLSS));
        }
        assert_eq!(ITEMS.iter().filter(|i| i.var == MFG).count(), 1);
        // Frame generation turned on in a run started without it (no Streamline in tests): a
        // restart is required, and the menu says so; OFF needs no word.
        for line in ABOUT_FRAMEGEN_RESTART {
            assert!(line.len() <= COLUMNS as usize && line.bytes().all(|c| glyph(c) != glyph(b'#')), "{line}");
        }
        let fg = ITEMS.iter().position(|i| i.var == FRAMEGEN).expect("in the menu");
        menu.at = fg;
        menu.values[fg] = "0".to_owned();
        menu.change(fg, 1);
        assert_eq!(menu.values[fg], "2");
        assert_eq!(menu.note, "RESTART REQUIRED TO ENABLE FRAME GENERATION");
        let lines = menu.lines();
        assert_eq!(&lines[lines.len() - 5..lines.len() - 2], ABOUT_FRAMEGEN_RESTART);
        menu.change(fg, -1);
        assert!(menu.note.is_empty());
        let lines = menu.lines();
        assert_eq!(&lines[lines.len() - 5..lines.len() - 2], about_item(FRAMEGEN));
    }

    #[test]
    fn the_picture_line_is_the_consoles() {
        let mut menu = Menu { values: ITEMS.iter().map(|_| String::new()).collect(), started: Vec::new(), at: 0, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: None, game: None, pages: Default::default(), names: false, names_asked: None };
        menu.started = menu.values.clone();
        let at = |var: &str| ITEMS.iter().position(|i| i.var == var).expect("in the menu");
        let (console, x, s, dlss) = (at(CONSOLE), at(X_RES), at(S_RES), at(DLSS));
        let shown = |menu: &Menu, label: &str| menu.lines().iter().any(|l| l.contains(label));
        "series-x".clone_into(&mut menu.values[console]);
        assert!(shown(&menu, "SERIES X PICTURE") && !shown(&menu, "SERIES S PICTURE"));
        // down from the console: the Series X line, never the hidden one
        menu.at = console;
        assert_eq!(menu.step(1), x);
        assert!(!menu.rows().contains(&s));
        "series-s".clone_into(&mut menu.values[console]);
        assert!(shown(&menu, "SERIES S PICTURE") && !shown(&menu, "SERIES X PICTURE"));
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
        assert_eq!(&menu.lines()[menu.lines().len() - 5..menu.lines().len() - 2], ABOUT_S_RES);
        for line in ABOUT_S_RES {
            assert!(line.len() <= COLUMNS as usize && line.bytes().all(|b| glyph(b) != glyph(b'#') || b == b'#'), "{line}");
        }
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
        let mut menu = Menu { values: ITEMS.iter().map(|_| String::new()).collect(), started: Vec::new(), at: 0, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: Some(b), game: None, pages: Default::default(), names: false, names_asked: None };
        menu.started = menu.values.clone();
        let mut fixed = [BINDS_TITLE, BINDS_HELP, BINDS_BACK, BINDS_OFF, "COULD NOT SAVE BINDINGS.INI", "MOUSE SENSITIVITY: 0.150"].map(str::to_owned).to_vec();
        fixed.extend(binds::ROWS.iter().map(|(_, l)| format!("PRESS A KEY OR MOUSE BUTTON: {l}")));
        for at in 0..=binds::ROWS.len() {
            menu.binds.as_mut().expect("shown").at = at;
            let lines = menu.lines();
            assert_eq!(lines.len(), 3 + ROWS + 1 + 3 + 2);
            assert_eq!(&lines[lines.len() - 5..lines.len() - 2], ABOUT_BINDS);
            assert!(lines.iter().any(|l| l.starts_with('>')));
            fixed.extend(lines);
        }
        for line in fixed.iter().map(String::as_str).chain(ABOUT_BINDS) {
            assert!(line.len() <= COLUMNS as usize, "{line}");
            for c in line.bytes() {
                assert_ne!(glyph(c.to_ascii_uppercase()), glyph(b'#'), "{line}: {}", c as char);
            }
        }
    }

    #[test]
    fn values_cycle_both_ways() {
        let mut menu = Menu { values: ITEMS.iter().map(|i| i.values[0].0.to_owned()).collect(), started: Vec::new(), at: 0, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: None, game: None, pages: Default::default(), names: false, names_asked: None };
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
        assert_eq!(shown_value(item, ""), "OFF");
        assert_eq!(shown_value(item, "1"), "ON");
        // SAFETY: isolated env var check inside menu unit tests.
        let prev = std::env::var_os("VICTORY_VEHICLE_AUTO_CENTER");
        unsafe { std::env::set_var("VICTORY_VEHICLE_AUTO_CENTER", "0") };
        let mut menu = Menu::new();
        let idx = ITEMS.iter().position(|i| i.var == "VICTORY_VEHICLE_AUTO_CENTER").unwrap();
        assert_eq!(menu.values[idx], "");
        assert_eq!(menu.started[idx], "");
        assert_eq!(shown_value(item, &menu.values[idx]), "OFF");
        // F8 switched it while the box was closed (or SHOW MENU NAMES' list stood): the box that
        // opens again shows it.
        unsafe { std::env::set_var("VICTORY_VEHICLE_AUTO_CENTER", "1") };
        menu.read_while_closed();
        assert_eq!(shown_value(item, &menu.values[idx]), "ON");
        unsafe {
            match prev {
                Some(v) => std::env::set_var("VICTORY_VEHICLE_AUTO_CENTER", v),
                None => std::env::remove_var("VICTORY_VEHICLE_AUTO_CENTER"),
            }
        }
    }

    #[test]
    fn a_shared_save_name_is_shown_in_letters_the_menu_has() {
        let names = vec!["save 2026-11-27 23-45-10.zip".to_owned(), "Jason's boat ~ 100% [\u{e9}] and a very long name that goes on and on.zip".to_owned()];
        let mut menu = Menu { values: ITEMS.iter().map(|_| String::new()).collect(), started: Vec::new(), at: ITEMS.len() + IMPORT, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: names, import_at: 0, picking: true, binds: None, game: None, pages: Default::default(), names: false, names_asked: None };
        menu.started = menu.values.clone();
        let check = |menu: &Menu| {
            let lines = menu.lines();
            assert_eq!(lines.len(), LINES as usize);
            assert_eq!(lines[lines.len() - 1], REPO);
            assert_eq!(&lines[lines.len() - 5..lines.len() - 2], ABOUT_PICK);
            for line in &lines {
                assert!(line.len() <= COLUMNS as usize, "{line}");
                assert!(line.bytes().all(|c| glyph(c.to_ascii_uppercase()) != glyph(b'#')), "{line}");
            }
            lines
        };
        let lines = check(&menu);
        assert!(lines.iter().any(|l| l == "> SAVE 2026-11-27 23-45-10.ZIP"), "{lines:?}");
        assert!(lines.iter().any(|l| l == &format!("  {PICK_BACK}")), "{lines:?}");
        menu.import_at = 1;
        check(&menu);
        menu.import_at = 2;
        assert!(check(&menu).iter().any(|l| l == &format!("> {PICK_BACK}")));
        // Many saves: the list scrolls and the box keeps its size.
        menu.imports = (0..50).map(|i| format!("save {i}.zip")).collect();
        for at in [0, 25, 49, 50] {
            menu.import_at = at;
            let lines = check(&menu);
            let picked = if at == 50 { format!("> {PICK_BACK}") } else { format!("> SAVE {at}.ZIP") };
            assert!(lines.contains(&picked), "{at}: {lines:?}");
        }
        menu.imports.clear();
        menu.import_at = 0;
        let lines = check(&menu);
        assert!(lines.iter().any(|l| l == PICK_NONE));
        assert!(lines.iter().any(|l| l == &format!("> {PICK_BACK}")));
    }

    fn blank() -> Menu {
        let values: Vec<String> = ITEMS.iter().map(|_| String::new()).collect();
        Menu { started: values.clone(), values, at: 0, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: None, game: None, pages: Default::default(), names: false, names_asked: None }
    }

    /// A line as the box draws it: every character has a picture, and it fits.
    fn drawn(line: &str) {
        assert!(line.chars().count() <= COLUMNS as usize, "too long: {line}");
        for c in line.chars() {
            assert!(c == ' ' || letter(c) != glyph(b'#'), "{c:?} in {line}");
        }
    }

    /// The German letters have pictures of their own, in the font's raster, the same for both
    /// cases; the box's dots follow characters, not bytes.
    #[test]
    fn german_letters_have_pictures_and_are_drawn_by_character() {
        let all: Vec<[u8; 7]> = "AOUÄÖÜß".chars().map(letter).collect();
        for (i, a) in all.iter().enumerate() {
            assert_ne!(*a, glyph(b'#'));
            assert!(a.iter().all(|row| *row < 1 << GLYPH.0));
            assert!(all[..i].iter().all(|b| b != a), "two letters alike");
        }
        for (small, big) in [('ä', 'Ä'), ('ö', 'Ö'), ('ü', 'Ü'), ('a', 'A'), ('ẞ', 'ß')] {
            assert_eq!(letter(small), letter(big));
        }
        assert_eq!(letter('é'), glyph(b'#'));
        // `Ü` is two bytes in UTF-8: the `X` after it is still in the third cell.
        let lines = vec!["ÜbX".chars().collect::<Vec<_>>()];
        let x = |cell: u32, dot: u32| RIM + cell * CELL.0 + dot;
        assert!(lit(&lines, x(0, 1), RIM));
        assert!(lit(&lines, x(2, 0), RIM));
        assert!(!lit(&lines, x(2, 2), RIM));
    }

    /// With HELP on, every line of the main page and of GAME SETTINGS has its note in each
    /// language, and it fits the description area under the list with the default and the value
    /// now (and, for DLSS and FRAME GENERATION, the particular note of the moment): nothing cut.
    #[test]
    fn every_line_has_help_that_fits() {
        let mut menu = blank();
        let help = ITEMS.iter().position(|i| i.var == HELP).unwrap();
        assert_eq!(shown_value(&ITEMS[help], ""), "OFF");
        assert!(live(&ITEMS[help]));
        menu.values[help] = "1".to_owned();
        let fits = |lang: Lang, value: bool, particular: usize, note: [&str; 2]| {
            let text = help::text(lang, note);
            assert!(!text.trim().is_empty(), "no help");
            let n = usize::from(value) + particular + help::wrap(text, COLUMNS as usize).len();
            assert!(n <= HELP_LINES, "{lang:?}: {n} lines: {text}");
        };
        for lang in [Lang::En, Lang::De] {
            menu.values[ITEMS.iter().position(|i| i.var == LANG).unwrap()] = if lang == Lang::De { "de" } else { "en" }.to_owned();
            for at in 0..ITEMS.len() + ACTIONS.len() {
                menu.at = at;
                let note = menu.help();
                let value = ITEMS.get(at).is_some_and(|i| default_value(i).is_some());
                // DLSS without NVIDIA's files and FRAME GENERATION that needs a restart add theirs.
                let particular = ITEMS.get(at).is_some_and(|i| matches!(i.var, DLSS | FRAMEGEN));
                fits(lang, value, if particular { i18n::about(lang, &ABOUT_NO_DLSS).iter().filter(|l| !l.is_empty()).count().max(3) } else { 0 }, note);
                if menu.hidden(at) {
                    continue;
                }
                let lines = menu.lines();
                assert_eq!(lines.len(), TALL as usize, "{at}");
                assert_eq!(lines[lines.len() - 1], REPO);
                let area = &lines[lines.len() - 2 - HELP_LINES..lines.len() - 2];
                if value {
                    let item = &ITEMS[at];
                    let default = tr(lang, &shown_value(item, default_value(item).unwrap()));
                    assert!(area[0].contains(&default), "{at}: {}", area[0]);
                    assert!(area[0].starts_with(if lang == Lang::De { "STANDARD: " } else { "DEFAULT: " }), "{}", area[0]);
                }
                let first_words: String = help::text(lang, note).split_whitespace().take(3).collect::<Vec<_>>().join(" ");
                assert!(area.iter().any(|l| l.starts_with(&first_words)), "{at}: {area:?}");
                lines.iter().for_each(|l| drawn(l));
            }
            // DLSS on without NVIDIA's files: its note too, in the area.
            let dlss = ITEMS.iter().position(|i| i.var == DLSS).unwrap();
            menu.at = dlss;
            menu.values[dlss] = "quality".to_owned();
            let lines = menu.lines_with_streamline(false);
            assert_eq!(lines.len(), TALL as usize);
            assert_eq!(lines[lines.len() - 1 - HELP_LINES], i18n::about(lang, &ABOUT_NO_DLSS)[0]);
            menu.values[dlss].clear();
        }
        // Off: the box and its three lines as before.
        menu.values[help].clear();
        menu.at = 0;
        assert_eq!(menu.lines().len(), LINES as usize);

        let dir = tempfile::tempdir().unwrap();
        let mut page = game::Page::of(dir.path().join("settings.xml"), every_game_option(), None).unwrap();
        // Our VIEW lines first, then the file's options, ADVANCED and its settings, the actions.
        let own = game::OWN;
        for lang in [Lang::En, Lang::De] {
            for at in 0..own + crate::game_settings::SPECS.len() + 1 + crate::game_settings::ADVANCED.len() + 4 {
                page.at = at;
                let header = own + crate::game_settings::SPECS.len();
                let value = at < header || (at > header && at <= header + crate::game_settings::ADVANCED.len());
                let [de, en] = page.help();
                fits(lang, value, page.range_notes().len(), [&de, &en]);
                for note in ["", "AT MOST 6 DECIMALS"] {
                    let lines = page.lines(lang, true, note, ROWS);
                    assert_eq!(lines.len() + 1, TALL as usize);
                    lines.iter().for_each(|l| drawn(l));
                }
            }
        }
        drawn(game::TITLE);
        drawn(game::KEYS);
        drawn(game::NOTE);
    }

    /// A settings.xml with every option GAME SETTINGS offers.
    fn every_game_option() -> String {
        let mut full = String::from("<rage__fwSystemSettingsCollection>\r\n");
        for spec in crate::game_settings::SPECS {
            let (group, name) = spec.key.split_once('/').unwrap();
            let value = match spec.kind {
                crate::game_settings::Kind::Bool => "true".to_owned(),
                kind => crate::game_settings::stepped(kind, "", 1),
            };
            full.push_str(&format!("  <{group}>\r\n    <{name} value=\"{value}\" />\r\n  </{group}>\r\n"));
        }
        full.push_str("</rage__fwSystemSettingsCollection>\r\n");
        full
    }

    /// Every block of three lines under a list, as the menu has them.
    fn about_blocks() -> Vec<[&'static str; 3]> {
        let mut all: Vec<[&str; 3]> = ITEMS.iter().map(|i| about_item(i.var)).collect();
        all.extend([
            ABOUT_PRELOAD, ABOUT_CLEAR, ABOUT_SAVE_PROFILE, ABOUT_LOAD_PROFILE, ABOUT_EXPORT, ABOUT_IMPORT, ABOUT_PICK,
            ABOUT_FORCE_MFG, ABOUT_MFG, ABOUT_NO_DLSS, ABOUT_FRAMEGEN_RESTART, ABOUT_S_RES, ABOUT_SHADOW_LIFT,
            ABOUT_SAVE_RESTART, ABOUT_SAVE_NEXT, ABOUT_SAVE_QUIT, ABOUT_RESET, ABOUT_CLOSE, ABOUT_BINDS, game::ABOUT_SAVE,
            game::ABOUT_PERSISTENT, game::ABOUT_BACK, game::ABOUT_ADVANCED, game::ABOUT_ADVANCED_DEFAULT,
            game::ABOUT_ADVANCED_IN_FILE, game::ABOUT_RESET_ADVANCED, game::ABOUT_FOV, game::ABOUT_LENS,
            game::ABOUT_VIGNETTE, game::ABOUT_DOF, game::ABOUT_HIDDEN, game::ABOUT_NAMES, game::ABOUT_WEATHER, game::ABOUT_MANUAL, game::ABOUT_CHANGE,
            game::ABOUT_NOT_ACTIVE,
        ]);
        all
    }

    /// The text literals of `source` before its tests, as written (escapes kept as they are).
    fn literals(source: &str) -> Vec<String> {
        let code = source.split("\n#[cfg(test)]\nmod tests").next().unwrap();
        let code = code.split("\n#[cfg(test)]\npub(super) mod tests").next().unwrap();
        let bytes = code.as_bytes();
        let (mut out, mut i) = (Vec::new(), 0);
        while i < bytes.len() {
            match bytes[i] {
                b'/' if bytes.get(i + 1) == Some(&b'/') => i += code[i..].find('\n').unwrap_or(code.len() - i),
                b'\'' => {
                    // A character ('x', '\'', '\\') or a lifetime ('static).
                    if bytes.get(i + 1) == Some(&b'\\') {
                        i += 2 + code[i + 2..].find('\'').unwrap() + 1;
                    } else if code[i + 1..].chars().nth(1) == Some('\'') {
                        i += 1 + code[i + 1..].chars().next().unwrap().len_utf8() + 1;
                    } else {
                        i += 1;
                    }
                }
                b'"' => {
                    let mut j = i + 1;
                    while bytes[j] != b'"' {
                        j += if bytes[j] == b'\\' { 2 } else { 1 };
                    }
                    out.push(code[i + 1..j].to_owned());
                    i = j + 1;
                }
                _ => i += 1,
            }
        }
        out
    }

    /// Everything the menu can show is in both languages: every text literal that can reach the
    /// box (capitals, as the menu writes them) is in `i18n`'s table, a line of a note it has, or
    /// the same in German; every line of every page, at every row and every value, rendered in
    /// German, asks the table for nothing it lacks; and every one of them fits the box and has
    /// its letters. No entry of the table is left over.
    #[test]
    fn every_shown_text_has_both_languages() {
        let blocks = about_blocks();
        for block in &blocks {
            assert!(block[0].is_empty() || i18n::has_about(block[0]), "no German for: {}", block[0]);
        }
        let firsts: std::collections::HashSet<&str> = blocks.iter().map(|b| b[0]).collect();
        for (en, de) in i18n::abouts() {
            assert!(firsts.contains(en), "left over: {en}");
            assert!(help::wrap(de, COLUMNS as usize).len() <= 3, "longer than three lines: {de}");
        }
        let lines_of_blocks: std::collections::HashSet<&str> = blocks.iter().flatten().copied().collect();
        let words: std::collections::HashSet<&str> = i18n::words().iter().map(|(en, _)| *en).collect();
        // Not the menu's: the start's notice (`warmup_notice`, the stats panel's), a file's key
        // and an environment variable's name.
        let skip = [
            REPO, "PERSISTENT", "LOCALAPPDATA", "</{ROOT}>", "FIRST START OF THIS VERSION: A ONE-TIME WARM-UP",
            "LOADS INTO THE GAME (PRESS A AT THE TITLE SCREEN)", "THIS HAPPENS ONCE PER NEW VERSION, AND IS NEEDED:",
            "WITHOUT IT THE FIRST RUN STAYS AT ABOUT 14 FPS",
        ];
        let mut shown = std::collections::HashSet::new();
        let mut lacking = Vec::new();
        for source in [include_str!("menu.rs"), include_str!("menu/game.rs"), include_str!("menu/names.rs"), include_str!("../game_settings.rs")] {
            for lit in literals(source) {
                if lit.bytes().any(|b| b.is_ascii_lowercase()) || !lit.bytes().any(|b| b.is_ascii_uppercase()) || lit.starts_with("VICTORY_") || skip.contains(&lit.as_str()) {
                    continue;
                }
                let core = lit.trim();
                if !(words.contains(core) || lines_of_blocks.contains(lit.as_str()) || i18n::same(core)) {
                    lacking.push(lit.clone());
                }
                shown.insert(core.to_owned());
            }
        }
        assert!(lacking.is_empty(), "not in both languages: {lacking:#?}");
        for (en, de) in i18n::words() {
            assert!(shown.contains(*en) || en.contains("{}") || binds::ROWS.iter().any(|(_, l)| l == en), "left over: {en}");
            drawn(&de.replace("{}", ""));
        }

        // Every page in German, every row, every value and every note.
        let _ = i18n::missed();
        let mut menu = blank();
        let lang = ITEMS.iter().position(|i| i.var == LANG).unwrap();
        menu.values[lang] = "de".to_owned();
        assert_eq!(menu.lang(), Lang::De);
        let mut seen = Vec::new();
        for help in ["", "1"] {
            menu.values[ITEMS.iter().position(|i| i.var == HELP).unwrap()] = help.to_owned();
            for at in 0..ITEMS.len() + ACTIONS.len() {
                menu.at = at;
                let values: Vec<&str> = ITEMS.get(at).map_or(vec![""], |i| i.values.iter().map(|(v, _)| *v).collect());
                for value in values {
                    if at < ITEMS.len() && ITEMS[at].var != LANG {
                        menu.values[at] = value.to_owned();
                    }
                    for configured in [false, true] {
                        seen.extend(menu.lines_with_streamline(configured));
                    }
                }
                if at < ITEMS.len() && ITEMS[at].var != LANG {
                    menu.values[at].clear();
                }
                // Each label with the longest mark, whole (the list cuts it at the box's edge): in
                // its column and the box, or no wider than the English is already.
                if let Some(item) = ITEMS.get(at) {
                    let mark = if live(item) { " *LIVE" } else { " *" };
                    for (_, shown) in item.values {
                        let line = |lang: Lang| format!("> {:<27} < {} >{mark}", tr(lang, item.label), tr(lang, shown)).chars().count();
                        assert!(tr(Lang::De, item.label).chars().count() <= item.label.len().max(27), "{}", item.label);
                        assert!(line(Lang::De) <= line(Lang::En).max(COLUMNS as usize), "too long: {} {shown}", item.label);
                    }
                }
            }
        }
        let notes = [
            CONFIRM_PRELOAD, CONFIRM_CLEAR, CONFIRM_IMPORT, "RESTART REQUIRED TO ENABLE FRAME GENERATION", "SAVED. ON NOW",
            "SAVED. APPLIES AT THE NEXT START", "SAVED. APPLIES WHEN VICTORY.EXE STARTS THE GAME", "NO FOLDER FOR THE SETTINGS FILE",
            "COULD NOT SAVE THE SETTINGS FILE", "SAVED. START THE LAUNCHER AGAIN YOURSELF", "SAVED, BUT THE RESTART FAILED",
            "WARMED UP, BUT THE MARK WOULD NOT WRITE: THIS RUN GOES ON", "SAVE FOLDERS NOT KNOWN IN THIS START",
            "EXPORTED TO SAVES: SAVE 2026-11-29 16-00-00.ZIP", "NOTHING TO EXPORT: THE GAME HAS NOT SAVED YET",
            "EXPORT FAILED: THE GAME FOLDER CANNOT BE WRITTEN", "NO SAVE TO IMPORT: PUT ONE IN SAVES FIRST", "IMPORT FAILED: NO SAVE IN THAT ZIP",
            "IMPORT FAILED: THAT ZIP IS DAMAGED OR NOT A SAVE", "IMPORTED, BUT THE RESTART FAILED: CLOSE THE GAME NOW",
            "RESET. PLAY DEFAULTS AT THE NEXT START", "PROFILE 1 SAVED", "COULD NOT SAVE PROFILE 1", "PROFILE 1 NOT FOUND OR UNREADABLE",
            "PROFILE 1 LOADED. RESTART TO APPLY ALL", BINDS_OFF, "COULD NOT SAVE BINDINGS.INI", "MOUSE SENSITIVITY: 0.150",
            "DATA FOLDER NOT KNOWN IN THIS START", "NO SETTINGS.XML YET: THE GAME WRITES IT WHEN IT SAVES", "SETTINGS.XML COULD NOT BE READ",
        ];
        menu.at = 0;
        for note in notes {
            menu.note = note.to_owned();
            seen.extend(menu.lines());
        }
        menu.note.clear();
        // The lists of saves and of key bindings.
        menu.picking = true;
        for imports in [vec![], vec!["save 1.zip".to_owned()]] {
            menu.imports = imports;
            for at in 0..=menu.imports.len() {
                menu.import_at = at;
                seen.extend(menu.lines());
            }
        }
        menu.picking = false;
        menu.binds = Some(binds::Binds::of("RT = Mouse1\r\n"));
        for at in 0..=binds::ROWS.len() {
            menu.binds.as_mut().unwrap().at = at;
            seen.extend(menu.lines());
            if let Some((_, label)) = binds::ROWS.get(at) {
                for note in [format!("PRESS A KEY OR MOUSE BUTTON: {label}"), format!("{label}: W")] {
                    menu.note = note;
                    seen.extend(menu.lines());
                }
            }
            menu.note.clear();
        }
        menu.binds = None;
        // GAME SETTINGS: every option, typing and every refusal.
        let dir = tempfile::tempdir().unwrap();
        let mut page = game::Page::of(dir.path().join("settings.xml"), every_game_option(), Some(dir.path().join("kept.txt"))).unwrap();
        // The VIEW lines in each state their hooks can be in.
        use crate::view_fx::State;
        for state in [State::NotInstalled, State::Active, State::Missing, State::Refused] {
            crate::view_fx::set_fov_state(state);
            crate::view_fx::set_lens_flare_state(state);
            crate::view_fx::set_vignette_state(state);
            crate::view_fx::set_dof_state(state);
            crate::view_fx::set_hidden_state(state);
            crate::view_fx::set_weather_state(state);
            crate::view_fx::set_manual_state(state);
            // The depth of field as this run has it, and waiting for the next start.
            for pending in [false, true] {
                crate::view_fx::set_dof_off_now(pending != crate::view_fx::dof_off());
                for at in 0..game::OWN + crate::game_settings::SPECS.len() + 1 + crate::game_settings::ADVANCED.len() + 4 {
                    page.at = at;
                    for help in [false, true] {
                        seen.extend(page.lines(Lang::De, help, "", ROWS));
                    }
                }
            }
        }
        crate::view_fx::set_dof_off_now(crate::view_fx::dof_off());
        crate::view_fx::set_fov_state(State::NotInstalled);
        crate::view_fx::set_lens_flare_state(State::NotInstalled);
        crate::view_fx::set_vignette_state(State::NotInstalled);
        crate::view_fx::set_dof_state(State::NotInstalled);
        crate::view_fx::set_hidden_state(State::NotInstalled);
        crate::view_fx::set_weather_state(State::NotInstalled);
        crate::view_fx::set_manual_state(State::NotInstalled);
        page.at = 0;
        use crate::game_settings::{Kind, Reject};
        let mut refusals: Vec<String> = Vec::new();
        for r in [Reject::Empty, Reject::Comma, Reject::TwoPoints, Reject::PointInWhole, Reject::Minus, Reject::NotANumber, Reject::TooManyDecimals, Reject::TooLong, Reject::OutOfRange] {
            for kind in [Kind::Bool, Kind::Int { min: 0, max: 30, step: 1 }, Kind::Float { min: -2.0, max: 1.0, step: 0.25 }] {
                refusals.push(r.say(kind));
            }
        }
        let game_notes = [
            "INPUT CANCELLED", "TYPE A VALUE, ENTER SETS IT, ESC CANCELS", "NOTHING CHANGED", "COULD NOT WRITE SETTINGS.XML",
            "SAVED, BUT THE KEPT VALUES COULD NOT BE WRITTEN", "4 SAVED. APPLIES AT THE NEXT START OF THE GAME",
            "PERSISTENT ON: SAVED VALUES COME BACK AT EVERY START", "PERSISTENT OFF: SAVE WRITES ONCE",
            "COULD NOT WRITE VICTORY-GAME-SETTINGS.TXT", "NOT SAVED: BACK AGAIN DROPS THE CHANGES",
            "SAVED, APPLIES AT ONCE", "APPLIES AT ONCE, BUT COULD NOT SAVE THE SETTINGS FILE",
            "SAVED, APPLIES AT THE NEXT START", "COULD NOT SAVE: NOT FOR THE NEXT START",
            "NO SETTINGS.XML YET: THE GAME WRITES IT WHEN IT SAVES", "ONLY 0.7 TO 1.5",
            "SAVED, APPLIES WHEN THE GAME'S MENU OPENS NEXT", "SAVED, BUT NOT ACTIVE: NOTHING CHANGES IN THE GAME",
            names::OFF, names::NOT_ACTIVE,
        ];
        for note in refusals.iter().map(String::as_str).chain(game_notes) {
            seen.extend(page.lines(Lang::De, false, note, ROWS));
        }
        // SHOW MENU NAMES' list, as the box draws it.
        menu.names = true;
        let list = menu.lines();
        assert_eq!(list, names::lines(Lang::De));
        seen.extend(list);
        menu.names = false;
        let missed = i18n::missed();
        assert!(missed.is_empty(), "not in German: {missed:?}");
        for line in &seen {
            drawn(line);
        }
        // And English is as it always was.
        menu.values[lang] = "en".to_owned();
        let _ = menu.lines();
        assert!(i18n::missed().is_empty());
    }

    /// LANGUAGE / SPRACHE: English unless `de`, live, saved, and only the display changes: the
    /// settings file keeps the same names and values in either language.
    #[test]
    fn the_language_is_live_saved_and_leaves_the_settings_file_as_it_was() {
        struct Restore(Vec<(&'static str, Option<std::ffi::OsString>)>);
        impl Drop for Restore {
            fn drop(&mut self) {
                for (key, value) in &self.0 {
                    // SAFETY: the two variables this test set, put back (tests run one at a time here).
                    unsafe {
                        match value {
                            Some(value) => std::env::set_var(key, value),
                            None => std::env::remove_var(key),
                        }
                    }
                }
            }
        }
        let _restore = Restore([super::LANG, "VICTORY_MENU_FILE"].map(|key| (key, std::env::var_os(key))).into());
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("victory-settings.txt");
        // SAFETY: as above.
        unsafe { std::env::set_var("VICTORY_MENU_FILE", &file) };
        let mut menu = blank();
        let lang = ITEMS.iter().position(|i| i.var == LANG).unwrap();
        // After the console's picture lines, as every newer line, and first of them.
        assert_eq!(lang, ITEMS.iter().position(|i| i.var == S_RES).unwrap() + 1);
        assert_eq!(ITEMS[lang].label, "LANGUAGE / SPRACHE");
        assert!(live(&ITEMS[lang]));
        assert_eq!(shown_value(&ITEMS[lang], ""), "ENGLISH");
        assert_eq!(menu.lang(), Lang::En);
        let fps = ITEMS.iter().position(|i| i.var == "VICTORY_MENU_FPS").unwrap();
        menu.change_and_save(fps, 1);
        let english = std::fs::read_to_string(&file).unwrap();
        menu.change_and_save(lang, 1);
        assert_eq!(menu.values[lang], "de");
        assert_eq!(std::env::var(super::LANG).as_deref(), Ok("de"));
        assert_eq!(menu.lang(), Lang::De);
        let saved = std::fs::read_to_string(&file).unwrap();
        assert!(saved.contains("VICTORY_MENU_LANG=de\r\n"), "{saved}");
        assert_eq!(saved.replace("VICTORY_MENU_LANG=de\r\n", ""), english);
        assert_eq!(menu.note, "SAVED. ON NOW");
        menu.at = lang;
        let lines = menu.lines();
        assert_eq!(lines[0], "EINSTELLUNGEN                F1 ODER ESC SCHLIESST");
        assert_eq!(lines[lines.len() - 2], "GESPEICHERT. JETZT AKTIV");
        assert!(lines.iter().any(|l| l.starts_with("> LANGUAGE / SPRACHE") && l.contains("< DEUTSCH > LIVE")), "{lines:?}");
        menu.at = fps;
        let lines = menu.lines();
        assert!(lines.iter().any(|l| l.starts_with("> BILDRATEN-GRENZE") && l.contains("< KEINE >")), "{lines:?}");
        // German saved changes nothing else: the same file after a change in German.
        menu.change_and_save(fps, 1);
        let german = std::fs::read_to_string(&file).unwrap();
        assert!(german.contains("VICTORY_MENU_FPS=120\r\n") && !german.contains("KEINE"), "{german}");
        menu.change_and_save(lang, 1);
        assert_eq!(menu.lang(), Lang::En);
        assert_eq!(menu.lines()[0], "SETTINGS                       F1 OR ESC CLOSES");
    }

    /// HELP's DEFAULT is the value a start of scripts\play-foxhound.ps1 has with nothing saved:
    /// where it sets the switch, the value it sets.
    #[test]
    fn defaults_are_what_the_launcher_starts_with() {
        let script = include_str!("../../../../scripts/play-foxhound.ps1");
        let settings = script.split("$settings = @{").nth(1).and_then(|s| s.split("\n}").next()).expect("the launcher's settings");
        let mut set = std::collections::HashMap::new();
        for part in settings.lines().filter(|l| !l.trim_start().starts_with('#')).flat_map(|l| l.split(';')) {
            if let Some((k, v)) = part.split_once('=') {
                let v = v.trim();
                if let Some(v) = v.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
                    set.insert(k.trim().to_owned(), v.to_owned());
                }
            }
        }
        assert!(set.len() > 20, "{set:?}");
        let mut checked = 0;
        for item in ITEMS {
            let Some(default) = default_value(item) else { continue };
            assert!(item.values.iter().any(|(v, _)| *v == default), "{}: {default}", item.var);
            if let Some(v) = set.get(item.var) {
                assert_eq!(default, v, "{}", item.var);
                checked += 1;
            }
        }
        assert!(checked >= 15, "{checked}");
        // The launcher's own choices.
        let first = |var: &str| default_value(ITEMS.iter().find(|i| i.var == var).unwrap()).unwrap();
        assert!(script.contains("[string]$Dlss = 'quality'") && first(DLSS) == "quality");
        assert!(script.contains("[int]$Fps = 1000") && first("VICTORY_MENU_FPS") == "1000");
        assert!(script.contains("[string]$FgType = 'auto'") && first("VICTORY_MENU_FG_TYPE") == "auto");
        assert!(script.contains("[string]$Res = '1440'") && first(X_RES) == "1440");
        assert_eq!(first(CONSOLE), "series-x");
        assert_eq!(first(super::RENDER_PATH), "standard");
        assert_eq!(first(LANG), "en");
        assert_eq!(first(HELP), "");
        assert!(default_value(ITEMS.iter().find(|i| i.var == GAME).unwrap()).is_none());
    }

    /// The box with HELP on is taller and grows downwards from where it stood; at every output
    /// the launchers make (and the Series S picture sizes) it stays within the picture.
    #[test]
    fn the_box_grows_downwards_and_fits_the_picture() {
        for (width, height) in [(3840, 2160), (2560, 1440), (1920, 1080), (1280, 720), (1113, 626), (960, 540), (640, 360)] {
            let scale = (height / 540).max(1);
            let (x, y, w, h) = placed((width, height), scale, LINES);
            let (tx, ty, tw, th) = placed((width, height), scale, TALL);
            assert!(x + w <= width && y + h <= height && tx + tw <= width && ty + th <= height, "{width}x{height}");
            assert_eq!((tx, tw), (x, w));
            if height >= 540 {
                // Whole, from the same top, only longer.
                assert_eq!((w, h), size(scale, LINES), "{width}x{height}");
                assert_eq!((tw, th), size(scale, TALL), "{width}x{height}");
                assert_eq!(ty, y, "{width}x{height}");
                assert!(th > h);
            }
        }
        assert_eq!(TALL as usize, LINES as usize - 3 + HELP_LINES);
    }

    /// GAME SETTINGS opens from its line and goes back with Esc; it is no setting of its own.
    #[test]
    fn game_settings_is_a_line_that_opens_a_page() {
        let item = ITEMS.iter().find(|i| i.var == GAME).expect("in the menu");
        assert_eq!(item.values, &[("", "ENTER OPENS")]);
        assert!(opens(GAME) && opens(BINDS) && !opens(HELP));
        let dir = tempfile::tempdir().unwrap();
        let mut menu = blank();
        menu.values[ITEMS.iter().position(|i| i.var == "VICTORY_FAST_INPUT").unwrap()] = "1".to_owned();
        let profile = dir.path().join("p.txt");
        menu.write_profile(&profile).unwrap();
        let text = std::fs::read_to_string(&profile).unwrap();
        assert!(!text.contains(GAME) && text.contains("VICTORY_MENU_HELP="), "{text}");
        let page = game::Page::of(dir.path().join("settings.xml"), game::tests::FILE.to_owned(), None).unwrap();
        menu.game = Some(page);
        let lines = menu.lines();
        assert_eq!(lines[0], game::TITLE);
        // Our VIEW lines at the top, the file's options after them.
        assert!(lines.iter().any(|l| l.starts_with("> FIELD OF VIEW (FOV)")), "{lines:?}");
        assert!(lines.iter().any(|l| l.starts_with("  LENS FLARES")), "{lines:?}");
        assert!(lines.iter().any(|l| l.starts_with("  UNLOCK HIDDEN SETTINGS")), "{lines:?}");
        assert!(lines.iter().any(|l| l.starts_with("  GAMMA (BRIGHTNESS)") && l.contains("[=====-----] 15")), "{lines:?}");
    }

    /// GAME SETTINGS' VIEW lines save one variable each: it replaces its old line, every other
    /// `VICTORY_` line stays, and an empty value is written as unset.
    #[test]
    fn a_view_line_saves_its_one_variable() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("victory-settings.txt");
        std::fs::write(&file, "# x\r\nVICTORY_MENU_DLSS=quality\r\nVICTORY_FOV=1.2\r\nnot a setting\r\n").unwrap();
        assert!(save_var_in(&file, "VICTORY_FOV", "1.05"));
        assert!(save_var_in(&file, "VICTORY_LENS_FLARE", "0"));
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("VICTORY_MENU_DLSS=quality\r\n") && text.contains("VICTORY_FOV=1.05\r\n") && text.contains("VICTORY_LENS_FLARE=0\r\n"), "{text}");
        assert_eq!(text.matches("VICTORY_FOV=").count(), 1);
        assert!(save_var_in(&file, "VICTORY_LENS_FLARE", ""));
        assert!(std::fs::read_to_string(&file).unwrap().contains("VICTORY_LENS_FLARE=\r\n"));
    }

    #[test]
    fn a_restart_asks_its_start_for_what_it_was_picked_for() {
        assert_eq!(Then::Play.switch(), "");
        assert_eq!(Then::Preload.switch(), "$env:VICTORY_PRELOAD='1'; ");
        assert_eq!(Then::ClearShaders.switch(), "$env:VICTORY_CLEAR_SHADERS='1'; ");
    }
}
