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
//! - MANUAL WEATHER (not saved: the game's weather is its world's state, and the game does not
//!   save it either): a weather type of the game asked for from the menu and held, the way a
//!   mission's script asks for one, until GAME DECIDES lets it go (`victory_hle::weatherpick`).
//!   How it changes (`VICTORY_WEATHER_CHANGE`, seconds, 0 at once) is a preference, saved.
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

/// MANUAL WEATHER's choices: weather types of the game, by their names in its weather data
/// (`<WeatherTypes>` of the weather file in `common.rpf`, 168 types, each of these there once;
/// the game finds them by the joaat of the lower-cased name, as its season lists in `data.rpf`
/// name them). The base ones the game's own indirection list leads to (`RAIN` to `AM_Rain` and the
/// like), plus a few it has besides, each named after what its data gives it (precipitation,
/// atmosphere, clouds, thunder modifiers). The menu's names are in the same order
/// (`host::menu::game`).
pub const WEATHERS: [&str; 20] = [
    "AM_HighPressure",
    "AM_Clear",
    "AM_Sunny",
    "AM_Scattered_Clouds",
    "AM_Mixed",
    "AM_Clouds",
    "AM_Overcast",
    "AM_Haze",
    "AM_Misty",
    "AM_Fog",
    "AM_VeryFoggy",
    "AM_Seafog",
    "AM_Drizzle",
    "AM_Shower",
    "AM_Rain",
    "AM_HeavyRain",
    "AM_Thunder_Lightning",
    "AM_Thunder_Storm",
    "AM_Tropical_Storm",
    "AM_Hurricane",
];

/// The change to a weather picked, in seconds (0: at once), and its switch (saved: a preference,
/// not the game's state).
pub const WEATHER_CHANGE_VAR: &str = "VICTORY_WEATHER_CHANGE";
pub const WEATHER_CHANGES: [u32; 4] = [0, 10, 30, 60];

/// What became of the last weather asked for (said by the menu).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Manual {
    /// Nothing asked, or let go again: the game decides.
    Game = 0,
    /// Asked, waiting for the game's next weather update (it does none while paused).
    Waiting = 1,
    /// Changing to it (the change asked over seconds).
    Changing = 2,
    /// Held by the game as asked, until GAME DECIDES.
    Held = 3,
    /// Not done: a mission or script holds the weather itself.
    Mission = 4,
    /// Not done: the game has no weather of that name loaded.
    NotThere = 5,
    /// The game set another weather since (a mission, a script): ours was let go.
    Ended = 6,
}

impl Manual {
    fn of(v: u8) -> Manual {
        match v {
            1 => Manual::Waiting,
            2 => Manual::Changing,
            3 => Manual::Held,
            4 => Manual::Mission,
            5 => Manual::NotThere,
            6 => Manual::Ended,
            _ => Manual::Game,
        }
    }
}

struct Picked {
    /// Asked and not yet done: 0 nothing, 1 let go (GAME DECIDES), 2 + i: weather `i`.
    asked: AtomicU32,
    /// The weather held or being changed to (`1 + i`; 0: none of ours).
    now: AtomicU32,
    outcome: AtomicU8,
    state: AtomicU8,
    change: AtomicU32,
}

fn picked() -> &'static Picked {
    static PICKED: OnceLock<Picked> = OnceLock::new();
    PICKED.get_or_init(|| {
        let change = std::env::var(WEATHER_CHANGE_VAR).ok().and_then(|v| v.trim().parse::<u32>().ok()).filter(|s| WEATHER_CHANGES.contains(s)).unwrap_or(0);
        Picked { asked: AtomicU32::new(0), now: AtomicU32::new(0), outcome: AtomicU8::new(Manual::Game as u8), state: AtomicU8::new(State::NotInstalled as u8), change: AtomicU32::new(change) }
    })
}

/// Asks for weather `i` of [`WEATHERS`] (None: GAME DECIDES), for the game's next weather update.
pub fn ask_weather(i: Option<usize>) {
    let p = picked();
    let code = match i {
        Some(i) if i < WEATHERS.len() => 2 + i as u32,
        _ => 1,
    };
    // WAITING first, then what is asked: the hook (another thread) says what became of it only
    // after it took it, so its word is the last one. The other way round it could take and
    // answer between the two, and WAITING would stand over its answer for good.
    p.outcome.store(Manual::Waiting as u8, Ordering::Release);
    p.asked.store(code, Ordering::Release);
}

/// What is asked and not done yet (taken: the hook does it now): None nothing, Some(None) let
/// go, Some(Some(i)) weather `i`.
pub fn take_asked() -> Option<Option<usize>> {
    match picked().asked.swap(0, Ordering::AcqRel) {
        0 => None,
        1 => Some(None),
        n => Some(Some((n - 2) as usize)),
    }
}

/// The weather of ours held or being changed to (index in [`WEATHERS`]).
pub fn weather_now() -> Option<usize> {
    match picked().now.load(Ordering::Acquire) {
        0 => None,
        n => Some(n as usize - 1),
    }
}

pub fn set_weather_now(i: Option<usize>) {
    picked().now.store(i.map_or(0, |i| i as u32 + 1), Ordering::Release);
}

pub fn manual_outcome() -> Manual {
    Manual::of(picked().outcome.load(Ordering::Relaxed))
}

pub fn set_manual_outcome(m: Manual) {
    picked().outcome.store(m as u8, Ordering::Relaxed);
}

/// Whether MANUAL WEATHER's place in the game's code was found (`victory_hle::weatherpick`).
pub fn manual_state() -> State {
    State::of(picked().state.load(Ordering::Relaxed))
}

pub fn set_manual_state(s: State) {
    picked().state.store(s as u8, Ordering::Relaxed);
}

/// The change asked, in seconds (0: at once).
pub fn weather_change() -> u32 {
    picked().change.load(Ordering::Relaxed)
}

pub fn set_weather_change(s: u32) {
    let s = if WEATHER_CHANGES.contains(&s) { s } else { 0 };
    picked().change.store(s, Ordering::Relaxed);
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

    /// The weathers offered: each once; asking is taken once, and GAME DECIDES is a request too.
    #[test]
    fn a_weather_asked_is_taken_once() {
        let names: std::collections::HashSet<u32> = WEATHERS.iter().map(|w| joaat(w)).collect();
        assert_eq!(names.len(), WEATHERS.len());
        let _ = take_asked();
        assert_eq!(take_asked(), None);
        ask_weather(Some(14));
        assert_eq!(manual_outcome(), Manual::Waiting);
        assert_eq!(take_asked(), Some(Some(14)));
        assert_eq!(take_asked(), None);
        ask_weather(None);
        assert_eq!(take_asked(), Some(None));
        ask_weather(Some(WEATHERS.len()));
        assert_eq!(take_asked(), Some(None), "out of the list: GAME DECIDES");
        set_weather_change(25);
        assert_eq!(weather_change(), 0, "only the offered changes");
        set_weather_change(30);
        assert_eq!(weather_change(), 30);
        set_weather_change(0);
        set_manual_outcome(Manual::Game);
    }
}
