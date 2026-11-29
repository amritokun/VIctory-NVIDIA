//! The view settings at the top of GAME SETTINGS (F1): the camera's field of view, the title's
//! lens flares, its vignette and its depth of field. What they are set to lives here, read by the
//! hooks in the title's code (`victory_hle::viewhook`) and changed by the menu while the game
//! runs; all start from their switches (`VICTORY_FOV`, `VICTORY_LENS_FLARE`, `VICTORY_VIGNETTE`,
//! `VICTORY_DOF`), which the menu saves into the settings file as any setting.
//!
//! - FOV (`VICTORY_FOV`, a factor, `1` or unset: the game's own view): tan(fov/2) of every
//!   perspective the title sets up with the output's shape is multiplied by it, in
//!   `grcViewport::Perspective` (the method of Kemerd's VIctory-NVIDIA-RT, GPL-3: the vertical
//!   field is widened, the shape kept). 0.70 to 1.50, typed with a point.
//! - LENS FLARE (`VICTORY_LENS_FLARE=0`: off; else the game's): with it off, the title's own
//!   timecycle modifier `PhotoMode_LensFlaresMin` (its photo mode's "lens flares at the least")
//!   is applied at full strength every frame, beside the modifiers the title applies there.
//! - VIGNETTE (`VICTORY_VIGNETTE=0`: off; else the game's): with it off, every vignette the
//!   title draws gets the strength 0, the one it has when nothing asks for a vignette: where it
//!   packs a vignette's values for the graphics card, whatever asked for it. Live.
//! - DEPTH OF FIELD (`VICTORY_DOF=0`: off; else the game's): with it off at the start, the
//!   title's depth of field is set up as "none", the way it is when its setup fails: no blur by
//!   distance anywhere, cutscenes and scopes too. Not live: a change applies at the next start
//!   (the title decides it once, and its resources follow that; see `viewhook`).
//!
//! - UNLOCK HIDDEN SETTINGS (`VICTORY_HIDDEN_SETTINGS=1`: on; else off, the game's): the rows of
//!   the game's own settings menu that the console build hides (Camera, first person; Controller,
//!   first person aim and look) are shown, by the place in the title's data that hides them
//!   (`victory_hle::hiddenrows`). The game keeps what is set there itself; nothing of ours is
//!   written into its settings.
//!
//! - WEATHER FIX (`VICTORY_WEATHER_FIX=1`: on; else off, the game's): the season of the weather
//!   follows the story's progress, after VI-Patch's PS5 "Weather fix" (ZiZc3; findings by idarius
//!   and TaPiOn-), so it no longer stays in winter, without rain or storms
//!   (`victory_hle::weatherfix`). Live: read at each run of the weather's update.
//!
//! Whether each hook is in (`State`) is said by the menu, so a line that cannot work says so
//! instead of seeming to.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};

use crate::game_settings::{self as gs, Kind};

/// The factor's switch, and the lens flares'.
pub const FOV_VAR: &str = "VICTORY_FOV";
pub const LENS_FLARE_VAR: &str = "VICTORY_LENS_FLARE";
/// The vignette's switch, and the depth of field's (`0`: off; else the game's).
pub const VIGNETTE_VAR: &str = "VICTORY_VIGNETTE";
pub const DOF_VAR: &str = "VICTORY_DOF";
/// The hidden settings rows' switch (`1`: shown).
pub const HIDDEN_VAR: &str = "VICTORY_HIDDEN_SETTINGS";
/// The weather fix's switch (`1`: on).
pub const WEATHER_VAR: &str = "VICTORY_WEATHER_FIX";
/// The factor's range, the slider's step, and the game's own (no change).
pub const FOV_MIN: f64 = 0.70;
pub const FOV_MAX: f64 = 1.50;
pub const FOV_STEP: f64 = 0.05;
pub const FOV_DEFAULT: f64 = 1.0;
/// The factor as the input and the slider take it (the GAME SETTINGS rules: a point, no comma,
/// at most six decimals, inside the range).
pub const FOV_KIND: Kind = Kind::Float { min: FOV_MIN, max: FOV_MAX, step: FOV_STEP };

/// Whether a hook is in the title's code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Not tried (not the title this was found in, or not started yet).
    NotInstalled = 0,
    /// In, and doing its work.
    Active = 1,
    /// Tried, and refused: the title's bytes were not those expected (logged).
    Refused = 2,
    /// In, but what it needs of the title is missing (the lens flares' modifier, logged).
    Missing = 3,
}

impl State {
    fn of(v: u8) -> State {
        match v {
            1 => State::Active,
            2 => State::Refused,
            3 => State::Missing,
            _ => State::NotInstalled,
        }
    }
}

struct Live {
    fov_bits: AtomicU32,
    lens_flare_off: AtomicBool,
    vignette_off: AtomicBool,
    /// The depth of field asked off (for the next start, once the menu changed it), and whether
    /// this run's title has it off (set at the start, `viewhook`).
    dof_off: AtomicBool,
    dof_off_now: AtomicBool,
    fov_state: AtomicU8,
    lens_state: AtomicU8,
    vignette_state: AtomicU8,
    dof_state: AtomicU8,
    hidden_on: AtomicBool,
    hidden_state: AtomicU8,
    weather_on: AtomicBool,
    weather_state: AtomicU8,
}

/// What puts the hidden rows' switch into the title (`victory_hle::hiddenrows`), once it has
/// found the place: called with each change from the menu.
static HIDDEN_APPLY: OnceLock<fn(bool)> = OnceLock::new();

fn live() -> &'static Live {
    static LIVE: OnceLock<Live> = OnceLock::new();
    LIVE.get_or_init(|| {
        let fov = std::env::var(FOV_VAR).ok().map_or(FOV_DEFAULT, |v| match parse_fov(&v) {
            Ok(f) => f,
            Err(why) => {
                tracing::warn!(value = %v, why = %why, "{FOV_VAR}: not a factor from {FOV_MIN} to {FOV_MAX}; the game's own view");
                FOV_DEFAULT
            }
        });
        Live {
            fov_bits: AtomicU32::new((fov as f32).to_bits()),
            lens_flare_off: AtomicBool::new(off(LENS_FLARE_VAR)),
            vignette_off: AtomicBool::new(off(VIGNETTE_VAR)),
            dof_off: AtomicBool::new(off(DOF_VAR)),
            dof_off_now: AtomicBool::new(false),
            fov_state: AtomicU8::new(State::NotInstalled as u8),
            lens_state: AtomicU8::new(State::NotInstalled as u8),
            vignette_state: AtomicU8::new(State::NotInstalled as u8),
            dof_state: AtomicU8::new(State::NotInstalled as u8),
            hidden_on: AtomicBool::new(std::env::var(HIDDEN_VAR).as_deref() == Ok("1")),
            hidden_state: AtomicU8::new(State::NotInstalled as u8),
            weather_on: AtomicBool::new(std::env::var(WEATHER_VAR).as_deref() == Ok("1")),
            weather_state: AtomicU8::new(State::NotInstalled as u8),
        }
    })
}

/// Whether a switch of ours that is on unless `0` is `0` (off).
fn off(var: &str) -> bool {
    std::env::var(var).as_deref() == Ok("0")
}

/// Whether the hidden settings rows are asked shown.
pub fn hidden_on() -> bool {
    live().hidden_on.load(Ordering::Relaxed)
}

/// The hidden rows shown or not from now on, and put into the title if the place was found.
pub fn set_hidden(on: bool) {
    live().hidden_on.store(on, Ordering::Relaxed);
    if let Some(apply) = HIDDEN_APPLY.get() {
        apply(on);
    }
}

/// `apply` puts each change of the switch into the title (the first one given stays).
pub fn on_hidden_change(apply: fn(bool)) {
    let _ = HIDDEN_APPLY.set(apply);
}

pub fn hidden_state() -> State {
    State::of(live().hidden_state.load(Ordering::Relaxed))
}

pub fn set_hidden_state(s: State) {
    live().hidden_state.store(s as u8, Ordering::Relaxed);
}

/// Whether the weather fix is asked on (live: the hook reads it at each run of the update).
pub fn weather_fix_on() -> bool {
    live().weather_on.load(Ordering::Relaxed)
}

pub fn set_weather_fix(on: bool) {
    live().weather_on.store(on, Ordering::Relaxed);
}

pub fn weather_state() -> State {
    State::of(live().weather_state.load(Ordering::Relaxed))
}

pub fn set_weather_state(s: State) {
    live().weather_state.store(s as u8, Ordering::Relaxed);
}

/// A factor typed or saved (empty: the game's own), checked as the GAME SETTINGS input checks a
/// decimal: a point, no comma, inside 0.70 to 1.50.
pub fn parse_fov(text: &str) -> Result<f64, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(FOV_DEFAULT);
    }
    gs::parse_input(FOV_KIND, text).map_err(|r| r.say(FOV_KIND))?.parse::<f64>().map_err(|e| e.to_string())
}

/// The factor as the settings file and the menu write it: `1`, `1.05`, `0.875`.
pub fn fov_text(f: f64) -> String {
    let rounded = (f * 1e6).round() / 1e6;
    format!("{rounded}")
}

/// The factor now (1: the game's own view).
pub fn fov_factor() -> f32 {
    f32::from_bits(live().fov_bits.load(Ordering::Relaxed))
}

/// Sets the factor from now on (clamped to its range).
pub fn set_fov(f: f64) {
    live().fov_bits.store((f.clamp(FOV_MIN, FOV_MAX) as f32).to_bits(), Ordering::Relaxed);
}

/// Whether the lens flares are asked off.
pub fn lens_flare_off() -> bool {
    live().lens_flare_off.load(Ordering::Relaxed)
}

pub fn set_lens_flare_off(off: bool) {
    live().lens_flare_off.store(off, Ordering::Relaxed);
}

pub fn fov_state() -> State {
    State::of(live().fov_state.load(Ordering::Relaxed))
}

pub fn set_fov_state(s: State) {
    live().fov_state.store(s as u8, Ordering::Relaxed);
}

pub fn lens_flare_state() -> State {
    State::of(live().lens_state.load(Ordering::Relaxed))
}

pub fn set_lens_flare_state(s: State) {
    live().lens_state.store(s as u8, Ordering::Relaxed);
}

/// Whether the vignette is asked off (live).
pub fn vignette_off() -> bool {
    live().vignette_off.load(Ordering::Relaxed)
}

pub fn set_vignette_off(off: bool) {
    live().vignette_off.store(off, Ordering::Relaxed);
}

pub fn vignette_state() -> State {
    State::of(live().vignette_state.load(Ordering::Relaxed))
}

pub fn set_vignette_state(s: State) {
    live().vignette_state.store(s as u8, Ordering::Relaxed);
}

/// Whether the depth of field is asked off: at the start, as the switch had it; after the menu
/// changed it, for the next start.
pub fn dof_off() -> bool {
    live().dof_off.load(Ordering::Relaxed)
}

pub fn set_dof_off(off: bool) {
    live().dof_off.store(off, Ordering::Relaxed);
}

/// Whether this run's title has its depth of field off (`viewhook` set it up so at the start).
pub fn dof_off_now() -> bool {
    live().dof_off_now.load(Ordering::Relaxed)
}

pub fn set_dof_off_now(off: bool) {
    live().dof_off_now.store(off, Ordering::Relaxed);
}

/// Whether what is asked differs from what this run has: it applies at the next start.
pub fn dof_pending() -> bool {
    dof_off() != dof_off_now()
}

pub fn dof_state() -> State {
    State::of(live().dof_state.load(Ordering::Relaxed))
}

pub fn set_dof_state(s: State) {
    live().dof_state.store(s as u8, Ordering::Relaxed);
}

/// How far an aspect may be from the output's and still be the picture's own view (Kemerd's
/// band: 2% of the ratio). Shadow maps, cube faces and reflections (1:1 and the like) are far
/// outside it.
pub const ASPECT_TOLERANCE: f32 = 0.02;
/// Fields of view this wide or wider (degrees) are left alone: not a camera's.
pub const WIDEST: f32 = 160.0;

/// The field of view (degrees, vertical) a perspective of `aspect` set up with `fov` gets for
/// `factor`, when the output is `output_aspect` wide to 1 high: tan(fov/2) times the factor, the
/// shape kept. `None`: left as it is (factor 1, another shape, not a camera's field).
pub fn widened(fov: f32, aspect: f32, factor: f32, output_aspect: f32) -> Option<f32> {
    if !(factor.is_finite() && (factor - 1.0).abs() > 1e-6) {
        return None;
    }
    if !(fov.is_finite() && fov > 0.0 && fov < WIDEST && aspect.is_finite() && output_aspect.is_finite() && output_aspect > 0.0) {
        return None;
    }
    if (aspect - output_aspect).abs() > ASPECT_TOLERANCE * output_aspect {
        return None;
    }
    let half = (fov.to_radians() * 0.5).tan() * factor;
    let out = 2.0 * half.atan().to_degrees();
    (out.is_finite() && out > 0.0 && out < 180.0).then_some(out)
}

/// RAGE's `joaat` hash of a name (lower-cased), as the title keys its timecycle modifiers.
pub const fn joaat(name: &str) -> u32 {
    let b = name.as_bytes();
    let mut h: u32 = 0;
    let mut i = 0;
    while i < b.len() {
        h = h.wrapping_add(b[i].to_ascii_lowercase() as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        i += 1;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

/// The modifier of the title's photo mode that turns the lens flares down to their least.
pub const LENS_FLARES_MIN: u32 = joaat("PhotoMode_LensFlaresMin");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_factor_is_checked_as_the_game_settings_input_checks_a_decimal() {
        assert_eq!(parse_fov("1"), Ok(1.0));
        assert_eq!(parse_fov("1.25"), Ok(1.25));
        assert_eq!(parse_fov(" 0.7 "), Ok(0.7));
        assert_eq!(parse_fov(""), Ok(1.0));
        assert_eq!(parse_fov("1,2").unwrap_err(), "NO COMMA, USE A POINT");
        assert_eq!(parse_fov("1.2.3").unwrap_err(), "ONLY ONE POINT");
        assert_eq!(parse_fov("-1").unwrap_err(), "NO MINUS HERE");
        assert!(parse_fov("1.6").unwrap_err().starts_with("ONLY 0.7 TO 1.5"));
        assert!(parse_fov("0.69").is_err());
        assert!(parse_fov("abc").is_err());
        assert_eq!(fov_text(1.0), "1");
        assert_eq!(fov_text(1.05), "1.05");
        assert_eq!(fov_text(0.875), "0.875");
    }

    #[test]
    fn only_the_outputs_shape_is_widened_and_tan_half_scales_by_the_factor() {
        let wide = 16.0 / 9.0;
        // The game's own: nothing.
        assert_eq!(widened(50.0, wide, 1.0, wide), None);
        // tan(fov'/2) = tan(fov/2) * k.
        let out = widened(50.0, wide, 1.2, wide).unwrap();
        let ratio = (out.to_radians() / 2.0).tan() / (50f32.to_radians() / 2.0).tan();
        assert!((ratio - 1.2).abs() < 1e-4, "{ratio}");
        assert!(widened(50.0, wide, 0.8, wide).unwrap() < 50.0);
        // Within 2% of the output's shape; a 1:1 shadow or cube face, another shape: left.
        assert!(widened(50.0, wide * 1.015, 1.2, wide).is_some());
        assert_eq!(widened(90.0, 1.0, 1.2, wide), None);
        assert_eq!(widened(50.0, 16.0 / 9.0, 1.2, 21.0 / 9.0), None);
        assert!(widened(50.0, 21.0 / 9.0, 1.2, 21.0 / 9.0).is_some());
        // Not a camera's field, or nonsense.
        assert_eq!(widened(170.0, wide, 1.2, wide), None);
        assert_eq!(widened(0.0, wide, 1.2, wide), None);
        assert_eq!(widened(f32::NAN, wide, 1.2, wide), None);
        // An output without a shape (a size of 0 high) is no shape to compare with: nothing, not everything.
        assert_eq!(widened(50.0, wide, 1.2, f32::INFINITY), None);
        assert_eq!(widened(50.0, wide, 1.2, f32::NAN), None);
        assert_eq!(widened(50.0, wide, 1.2, 0.0), None);
        // The widest asked stays under 180.
        assert!(widened(159.0, wide, 1.5, wide).unwrap() < 180.0);
    }

    #[test]
    fn the_modifier_hash_is_rages_joaat() {
        // The value published for this name (VI-Patch's PS5 "No lens flare", the same build).
        assert_eq!(LENS_FLARES_MIN, 0x17e9_ad94);
        assert_eq!(joaat("photomode_lensflaresmin"), LENS_FLARES_MIN);
        // The seasons of the game's weather data, by the hashes it stores (and VI-Patch uses).
        assert_eq!([joaat("winter"), joaat("spring"), joaat("summer"), joaat("autumn")], [0x3eac_282a, 0x6a4f_dbc9, 0x91f6_d955, 0x6c51_f409]);
    }
}
