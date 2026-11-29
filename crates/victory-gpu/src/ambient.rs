//! A stand-in for the indirect light the title traces rays for.
//!
//! With the ray-tracing structure builder off (`crate::pipeline::builder_runs`)
//! the title's rays find nothing. Its program that resolves the diffuse light
//! of its screen probes (`CS_ScreenProbes_TemporalResolve_*`) then leaves the
//! sky's light outdoors, nothing indoors (walls are black where no lamp or
//! sun reaches) and, in blocks of the picture's tiles, what the probes'
//! memory held. Right after that program the light is raised to an estimate
//! and bounded by a multiple of it.
//!
//! That a stand-in can be put there, and in which of the program's images,
//! is beloooo's find (VIctory-Belobug-AMD, 06031237, 4f45ab88, cd9f78ce,
//! GPL-3.0-or-later), which puts a constant there, shaded in creases from the
//! scene's depth. The estimate here is worked out from the frame instead, so
//! it follows the hour, the room and its lamps by itself: the light the
//! visible surfaces send out (the title keeps it for its own screen traces:
//! `CS_CacheScreenSpaceRadiance`, the frame before) is averaged in 64x36
//! cells, and every point gets the mean of the cells weighted by the share of
//! its surroundings they cover, as a directional value (first-order harmonics
//! at 160x90 points, taken between them by depth).
//!
//! What it assumes: what is not on screen sends out what is (with a slow
//! mean of the last seconds, so that turning into a dark corner is not black
//! at once). No occlusion but the creases'.
//!
//! `VICTORY_AMBIENT`:
//! - unset or `0`/`off`: the title's own output.
//! - a number: that share of the estimate (1: all of it).
//! - `constant:<level>`: the constant, as beloooo's fork has it.
//!
//! `VICTORY_PROBE_NEUTRAL=<level>` replaces diffuse screen-probe light with
//! neutral irradiance (positive finite, capped at 2; unset/0: unchanged).
//! This opt-in workaround removes stale flashing colour and valid indirect
//! colour alike. It follows only direct, nonempty diffuse resolves, requires
//! the existing stand-in to be enabled, and does not read depth or UI pixels.
//!
//! `VICTORY_AMBIENT_SHADE=<strength>,<radius in metres>` sets the creases.
//! `VICTORY_AMBIENT_ONCE=1`: one bounce of the title's own light, without the
//! stand-in's light coming back to it ([`once`]).
//!
//! `VICTORY_AMBIENT_FLOOR=<level>` ([`Floor`]): the least diffuse light
//! anywhere, a fixed brightness on screen, for nights and deep shadows the
//! estimate finds almost nothing for (it is a share of what the frame shows,
//! and a dark frame shows little). The title's light is in its own units:
//! physical light divided by a lux factor `f` its lighting programs share
//! (`ComputeLuxCompressionInfo`, from the scene's range, 16 bytes: `f, 1/f,
//! ..`), and what is shown is that times `f` and the exposure `E` (2^EV),
//! read by its composite (`PS_Composite`'s vertex program from a 1x1 RGBA16F
//! target `PS_CalculateExposure` writes: 2^EV, EV, the target EV). The
//! program the estimate keeps its light from, `CS_CacheScreenSpaceRadiance`,
//! reads both ([`EXPOSURE`], [`LUX`]; its native code: `x f`, a weight
//! `1 / (1 + luminance x E)`, `x 1/f`), so right after it the two are copied
//! to the cells' buffer, and the raise puts the light at no less than
//! `level / (f E)`: a white surface shows `level` before tone mapping and
//! the title's local exposure, at any exposure. (The light the resolve
//! writes is `x 1/f` too: its native code.) Both change in steps with the
//! frame; the floor follows them a frame late. The scene's hue (half of it)
//! tints the floor: blue at night, warm under lamps.
//!
//! Where the exposure is not found the floor is an absolute level in the
//! light's own units, no brighter than the scene's slow mean (never brighter
//! than the day's light), and a line says so. The level can be changed
//! while the title runs ([`tuning`]); a line every ten seconds says the
//! exposure, the factor and the floor.
//!
//! `VICTORY_AMBIENT_DAY=<level>` ([`Day`]): daylight. In the day the
//! title's exposure sits at its lowest (EV -12.9) and the lux factor at its
//! highest (256), so the keep's cap on bright places (20 in the light's
//! units, about 0.7 on screen there, 10 to 30 at night) holds sunlit
//! surfaces and the sky well under what they send out, and the estimate
//! with them. With a day level the cap is a fixed brightness on screen
//! where that is more, and the least light is also a share of the bright
//! surfaces' light: shadows follow the sun. `VICTORY_AMBIENT_STATS=1` says
//! the numbers to tune by every five seconds ([`note_stats`]).
//!
//! The air of a room is lit by the same probes: without rays they hold the
//! sky's light indoors too, a brown veil at sunset. `VICTORY_AMBIENT_AIR`
//! bounds what the air scatters by a multiple of the light around.
//!
//! Reflections are traced too, at half the picture's size: rays the
//! title's screen-space march resolves (`CS_ResolveScreenSpace`) take the
//! light seen on screen; the others go to the structures, find nothing, and
//! `CS_RayMiss` gives each the sky's light from the sky's cube maps (in a
//! cutscene frame, capture haze2: 10 to 30 against 0.01 to 0.1 for the room
//! the eyes and floors are in, and blue). `VICTORY_AMBIENT_SPECULAR` puts in,
//! right after that program, the same estimate taken along the reflected
//! direction ([`Role::Miss`]); the screen-space resolve that comes next
//! still writes what it found over it.

use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};

use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::s;

use crate::host::{HostList, host};

/// Programs of the title the stand-in follows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Role {
    /// Resolves the diffuse light.
    Resolve,
    /// Keeps the light visible surfaces send out.
    Radiance,
    /// Adds the lamps' light to what the air scatters (the last program
    /// that writes that volume before it is summed up along the view).
    Air,
    /// Gives the reflection rays that found nothing the sky's light
    /// (`CS_RayMiss`, not `CS_RayMiss_Volumetrics` nor the screen probes').
    Miss,
}

/// The program's part in this, by its name in the container.
pub(crate) fn role(container: &[u8]) -> Option<Role> {
    let has = |name: &[u8]| container.windows(name.len()).any(|w| w == name);
    if has(b"CS_ScreenProbes_TemporalResolve") {
        Some(Role::Resolve)
    } else if has(b"CS_CacheScreenSpaceRadiance") {
        Some(Role::Radiance)
    } else if has(b"CS_AccumulateLocalLightInscatteringVolume") {
        Some(Role::Air)
    } else if is_miss(container) {
        Some(Role::Miss)
    } else {
        None
    }
}

/// `CS_RayMiss_` and the eight hex digits of a variant's hash.
fn is_miss(container: &[u8]) -> bool {
    const NAME: &[u8] = b"CS_RayMiss_";
    container.windows(NAME.len() + 9).any(|w| {
        w.starts_with(NAME) && w[NAME.len()..NAME.len() + 8].iter().all(u8::is_ascii_hexdigit) && w[NAME.len() + 8] == b'_'
    })
}

/// Where the resolve writes the diffuse light (R9G9B9E5 as 32-bit integers)
/// and reads the scene's depth, and where the other writes the light of
/// visible surfaces: root parameter and place in its table, in dwords.
pub(crate) const LIGHT: (u8, u32) = (1, 176);
pub(crate) const DEPTH: (u8, u32) = (0, 464);
pub(crate) const RADIANCE: (u8, u32) = (1, 16);
/// Where the light the air scatters is.
pub(crate) const AIR: (u8, u32) = (1, 32);
/// Where the miss program writes the reflected light (R11G11B10, half the
/// picture's size) and where it reads the depth it is given (a 32-bit depth
/// of the picture's size).
pub(crate) const MISS_LIGHT: (u8, u32) = (1, 104);
pub(crate) const MISS_DEPTH: (u8, u32) = (0, 1000);
/// Where the radiance program ([`Role::Radiance`]) reads the title's
/// exposure (a 1x1 float texture: 2^EV, EV, ...) and its lux factor (a
/// buffer of four floats: `f, 1/f, ..`), in its first table.
pub(crate) const EXPOSURE: (u8, u32) = (0, 784);
pub(crate) const LUX: (u8, u32) = (0, 168);
/// The miss program's first root constant: which surfaces its rays are of.
pub(crate) const MISS_OPAQUE: u32 = 0;
pub(crate) const MISS_ALPHA: u32 = 1;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Set {
    Off,
    Estimate(f32),
    Constant(f32),
}

fn parse(set: &str) -> Set {
    let set = set.trim();
    let number = |t: &str| t.trim().parse::<f32>().ok().filter(|v| v.is_finite() && *v > 0.0);
    match set.strip_prefix("constant:") {
        Some(level) => number(level).map_or(Set::Off, Set::Constant),
        None => number(set).map_or(Set::Off, Set::Estimate),
    }
}

fn set() -> Set {
    static SET: OnceLock<Set> = OnceLock::new();
    *SET.get_or_init(|| parse(&std::env::var("VICTORY_AMBIENT").unwrap_or_default()))
}

/// Whether a stand-in is on (for the diffuse light or for reflections):
/// set, and the title's rays find nothing.
pub(crate) fn on() -> bool {
    (set() != Set::Off || specular().is_some() || floor_on()) && !crate::pipeline::builder_runs()
}

/// Whether the indirect-light floor is currently active (`VICTORY_AMBIENT_FLOOR`,
/// `VICTORY_AMBIENT_DAY` or `ambient.txt`, polled live once per second).
pub(crate) fn floor_on() -> bool {
    let tuning = tuning();
    tuning.floor != Floor::Off || tuning.day.on()
}

/// `VICTORY_AMBIENT_SPECULAR=<share>[,<sky>]`: reflections whose rays found
/// nothing take `share` of the estimate along the reflected direction
/// instead of the sky's light; `sky` (0 to 1, 0 if not given) of them stays
/// the title's sky, made no brighter than the estimate. Unset or 0: the
/// title's sky.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Specular {
    share: f32,
    sky: f32,
}

fn parse_specular(set: &str) -> Option<Specular> {
    let mut parts = set.split(',').map(|t| t.trim().parse::<f32>().ok().filter(|v| v.is_finite()));
    let share = parts.next().flatten().filter(|v| *v > 0.0)?;
    let sky = parts.next().flatten().map_or(0.0, |v| v.clamp(0.0, 1.0));
    Some(Specular { share, sky })
}

fn specular() -> Option<Specular> {
    static SET: OnceLock<Option<Specular>> = OnceLock::new();
    *SET.get_or_init(|| parse_specular(&std::env::var("VICTORY_AMBIENT_SPECULAR").unwrap_or_default()))
}

/// `VICTORY_AMBIENT_ONCE=1`: the estimate is one bounce of the light the
/// title's own lighting put there, not of the stand-in's too.
///
/// The light the visible surfaces send out (the estimate's source) is that of
/// the frame before, which the stand-in had raised: its own light comes back
/// to it, reflected. With a share `level` of what surfaces send out, and
/// surfaces sending out a share `a` of the light they get (`e` their own),
/// the light settles at `level * e / (1 - level * a)` instead of
/// `level * (a * l + e)`: at 0.8 and walls that send out 0.6, 1.9 times
/// one bounce, more near pale surfaces and lamps (the overexposed rooms).
/// With this switch the raise notes, at the 25 places of each cell that the
/// next keep reads, which share of the light there is the title's own; the
/// keep counts each place's light by that share. Light that is the
/// surface's own (lamps) is counted down as well where the stand-in raised
/// it: shortcut, no albedo to tell the two apart.
fn once() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_AMBIENT_ONCE").is_some_and(|v| v == "1"))
}

/// The least diffuse light anywhere (`VICTORY_AMBIENT_FLOOR`; unset or 0:
/// none).
/// - `<level>`: on screen, as the title's exposure shows it: the light at
///   each point is at least `level / (f E)` (the lux factor and the
///   exposure, see the module's docs), so a white surface shows `level`
///   before tone mapping (0.18 is the usual middle grey; 0.05 to 0.15 lifts
///   nights and shadows without washing them out), a surface of albedo `a`
///   `a level`.
/// - `absolute:<level>`: in the light's own units, at most the scene's slow
///   mean: what a level is taken as while the exposure has not been found.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Floor {
    Off,
    Screen(f32),
    Absolute(f32),
}

fn parse_floor(set: &str) -> Floor {
    let set = set.trim();
    let number = |t: &str| t.trim().parse::<f32>().ok().filter(|v| v.is_finite() && *v > 0.0);
    match set.strip_prefix("absolute:") {
        Some(level) => number(level).map_or(Floor::Off, Floor::Absolute),
        None => number(set).map_or(Floor::Off, Floor::Screen),
    }
}

/// What can be changed while the title runs: the floor, the share of the
/// estimate in place of `VICTORY_AMBIENT`'s (with an estimate set), and the
/// day's light ([`Day`]).
#[derive(Clone, Copy, PartialEq, Debug)]
struct Tuning {
    floor: Floor,
    share: Option<f32>,
    day: Day,
}

/// `VICTORY_AMBIENT_DAY=<level>`: light for daytime shadows, which follows the
/// sun by itself (unset or 0: none, and the keep's cap as it was).
///
/// In daylight the title's exposure sits at its lowest (EV -12.9) and the
/// lux factor at its highest (256), and the keep's cap on bright places (20
/// in the light's units, for lamps and glints) is about 0.7 on screen there,
/// against 10 to 30 at night and in rooms: sunlit walls and the sky count
/// at a fraction of what they send out, and so does the estimate that gives
/// shadows their light. With a day level:
/// - `cap`: the keep's cap is `cap / (f E)` on screen where that is more than
///   20 (8 if not given, about what the cap is in a room at night): bright
///   surfaces count in full in the day, nights are as they were.
/// - `bound`: the title's own light (the sky's, outdoors) is held to that
///   multiple of the estimate (4 if not given, as without a day level).
/// - `level`: the least light anywhere is also `level / SHOWN` times the
///   bright surfaces' light (`sun`: the luminance that share of the cells
///   outside the sky is under, 0.75 if not given, followed slowly), so a
///   shadowed surface shows about `level` of a sunlit one of the same
///   colour ([`SHOWN`]). It goes with the sun: at night the bright surfaces
///   are dim and the night's floor (`VICTORY_AMBIENT_FLOOR`) is the larger.
///   Shaded in creases and tinted as the floor is.
/// What a surface shows of the diffuse light it gets, as measured
/// (`VICTORY_AMBIENT_STATS`, 2026-11-28, frames where the floor alone lit
/// the picture: the light put in 0.29 on screen, the surfaces 0.064 and
/// 0.129, a mean of 0.2 to 0.23 of it, albedo and the title's `1/pi`
/// together). The day's level is a share of the bright surfaces divided by
/// it, so that it reads as shadow against sun.
const SHOWN: f32 = 0.25;

#[derive(Clone, Copy, PartialEq, Debug)]
struct Day {
    level: f32,
    cap: f32,
    sun: f32,
    /// The most the title's own light may be, as a multiple of the estimate
    /// (`bound=`; 4 if not given, as without a day level).
    bound: f32,
}

impl Day {
    const OFF: Day = Day { level: 0.0, cap: 0.0, sun: 0.75, bound: 4.0 };

    fn on(&self) -> bool {
        self.level > 0.0
    }
}

/// `<level>` and then any of `cap=<on screen>`, `sun=<share>` and
/// `bound=<multiple>`, by spaces
/// or commas; what is not a number of 0 or more is taken as 0 (the share:
/// as its default).
fn parse_day(set: &str, day: &mut Day) {
    let number = |t: &str| t.trim().parse::<f32>().ok().filter(|v| v.is_finite() && *v >= 0.0);
    for token in set.split([',', ' ', '\t', '\r', '\n']).filter(|t| !t.is_empty()) {
        match token.split_once('=') {
            Some(("day", v)) => day.level = number(v).unwrap_or(0.0),
            Some(("cap", v)) => day.cap = number(v).unwrap_or(0.0),
            Some(("sun", v)) => day.sun = number(v).map_or(Day::OFF.sun, |v| v.clamp(0.05, 0.99)),
            Some(("bound", v)) => day.bound = number(v).filter(|v| *v > 0.0).unwrap_or(Day::OFF.bound),
            Some(_) => {}
            None => day.level = number(token).unwrap_or(0.0),
        }
    }
}

/// The tuning from the switches and the file's text (`<floor>[,<share>]`,
/// then any of `day=<level>`, `cap=<on screen>`, `sun=<share>` by spaces;
/// the file goes over the switches, an empty or unreadable first field
/// leaves the switch's floor).
fn parse_tuning(switch: &str, day_switch: &str, file: Option<&str>) -> Tuning {
    let mut day = Day::OFF;
    parse_day(day_switch, &mut day);
    let mut tuning = Tuning { floor: parse_floor(switch), share: None, day };
    if let Some(text) = file {
        let (keys, plain): (Vec<&str>, Vec<&str>) = text.split_whitespace().partition(|t| t.contains('='));
        let plain = plain.concat();
        let mut parts = plain.split(',');
        if let Some(floor) = parts.next().filter(|t| !t.trim().is_empty()) {
            tuning.floor = parse_floor(floor);
        }
        tuning.share = parts.next().and_then(|t| t.trim().parse::<f32>().ok()).filter(|v| v.is_finite() && *v >= 0.0);
        for key in keys {
            parse_day(key, &mut tuning.day);
        }
    }
    if tuning.day.on() && tuning.day.cap == 0.0 {
        tuning.day.cap = 8.0;
    }
    if !tuning.day.on() {
        tuning.day = Day::OFF;
    }
    tuning
}

/// The floor, the share and the day's light as they are now.
/// `VICTORY_AMBIENT_FLOOR` and `VICTORY_AMBIENT_DAY` are read again every
/// second (the F1 menu changes them: LIGHT FLOOR (NIGHTS), (DAYS)), and so
/// is the file `ambient.txt` in `%LOCALAPPDATA%\victory` (or `VICTORY_HOME`)
/// holding `<floor>[,<share>]` and then any of `day=<level>`, `cap=<on
/// screen>`, `sun=<share>` (e.g. `0.1 day=0.25`), which goes over them:
/// edited while the title runs, the light follows within a second. Each
/// change is a line.
fn tuning() -> Tuning {
    static AT: Mutex<Option<(std::time::Instant, Tuning)>> = Mutex::new(None);
    let mut at = AT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((when, tuning)) = *at
        && when.elapsed() < std::time::Duration::from_secs(1)
    {
        return tuning;
    }
    let home = std::env::var_os("VICTORY_HOME")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(|d| std::path::Path::new(&d).join("victory")));
    let file = home.and_then(|home| std::fs::read_to_string(home.join("ambient.txt")).ok());
    let tuning = parse_tuning(
        &std::env::var("VICTORY_AMBIENT_FLOOR").unwrap_or_default(),
        &std::env::var("VICTORY_AMBIENT_DAY").unwrap_or_default(),
        file.as_deref(),
    );
    if at.is_none_or(|(_, was)| was != tuning) {
        tracing::info!(
            floor = ?tuning.floor,
            share = ?tuning.share,
            day = tuning.day.level,
            day_cap = tuning.day.cap,
            day_sun = tuning.day.sun,
            day_bound = tuning.day.bound,
            "the indirect light's floor, share and day light (VICTORY_AMBIENT_FLOOR, VICTORY_AMBIENT_DAY, ambient.txt)"
        );
    }
    *at = Some((std::time::Instant::now(), tuning));
    tuning
}

/// The floor in the light's units, as the raise works it out: `level / (f
/// E)` on screen (`exposed`: the title's exposure `E` and lux factor `f`),
/// else an absolute level, no brighter than the scene's slow mean.
fn floor_light(floor: Floor, exposed: Option<(f32, f32)>, mean: f32) -> f32 {
    match (floor, exposed) {
        (Floor::Off, _) => 0.0,
        (Floor::Screen(level), Some((e, f))) if e * f > 0.0 => level / (e * f),
        (Floor::Screen(level) | Floor::Absolute(level), _) => level.min(mean.max(0.0)),
    }
}

/// `VICTORY_AMBIENT_STATS=1`: every five seconds a line with numbers to tune
/// by ([`note_stats`]): what the title's resolve left, the estimate, the floor
/// and what was put in, and how bright the surfaces the keep reads are, all
/// as they show on screen. Costs a pass of one group a frame.
fn stats_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_AMBIENT_STATS").is_some_and(|v| v == "1"))
}

/// Whether the radiance program's exposure and lux factor are wanted (for the
/// floor or the numbers).
pub(crate) fn exposure_wanted() -> bool {
    floor_on() || stats_on()
}

/// The keep's cap on a place's luminance, in the light's units, as its
/// shader works it out: 20, or with the day's light `cap` on screen (`/ (f
/// E)`, `fe`) where that is more.
fn keep_cap(cap: f32, fe: Option<f32>) -> f32 {
    match fe {
        Some(fe) if cap > 0.0 && fe > 0.0 => (cap / fe).max(20.0),
        _ => 20.0,
    }
}

/// The day's part of the floor in the light's units, as the raise works it
/// out: `level / SHOWN` of the bright surfaces' light `sun` (before the
/// creases' shade and the tint).
fn day_light(day: Day, sun: f32) -> f32 {
    if day.on() { day.level / SHOWN * sun.max(0.0) } else { 0.0 }
}

/// The most the air scatters, as a multiple of the light around
/// (`VICTORY_AMBIENT_AIR=<multiple>`; unset or 0: what the title has).
fn air() -> f32 {
    static SET: OnceLock<f32> = OnceLock::new();
    *SET.get_or_init(|| {
        let set = std::env::var("VICTORY_AMBIENT_AIR").unwrap_or_default();
        set.trim().parse().ok().filter(|v: &f32| v.is_finite() && *v > 0.0).unwrap_or(0.0)
    })
}

/// Opt-in chromatic probe-garbage scrub (`VICTORY_AMBIENT_CHROMA_SCRUB=1`; off
/// by default): drops acid-green and electric-cyan spikes left by unbuilt or
/// stale screen probes on thin foliage edges while preserving neutral daylight,
/// blue sky, coastal/deep water tones, warm lighting, and natural foliage
/// bounce.
fn chroma_scrub() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| chroma_scrub_for(std::env::var_os("VICTORY_AMBIENT_CHROMA_SCRUB").as_deref()))
}

fn chroma_scrub_for(env: Option<&std::ffi::OsStr>) -> bool {
    env.is_some_and(|v| v == "1")
}

/// Strength and radius of the creases' shade.
fn shade() -> [f32; 2] {
    static SET: OnceLock<[f32; 2]> = OnceLock::new();
    *SET.get_or_init(|| {
        let mut shade = [1.0, 0.6];
        let set = std::env::var("VICTORY_AMBIENT_SHADE").unwrap_or_default();
        for (to, v) in shade.iter_mut().zip(set.split(',')) {
            if let Ok(v) = v.trim().parse() {
                *to = v;
            }
        }
        shade
    })
}

const SOURCE: &str = r#"
#ifdef EXPOSE
#define RS "RootConstants(num32BitConstants=20, b0), DescriptorTable(SRV(t1)), SRV(t2), UAV(u1), UAV(u3)"
#else
#define RS "RootConstants(num32BitConstants=20, b0), DescriptorTable(SRV(t0, flags=DESCRIPTORS_VOLATILE)), DescriptorTable(UAV(u0)), UAV(u1), UAV(u2)"
#endif
#define CX 64
#define CY 36
#define CELLS (CX * CY)
#define PX 160
#define PY 90
// What a surface shows of the diffuse light it gets (`SHOWN`).
#define SHOWN 0.25
cbuffer Set : register(b0) {
    float level; float constant; float strength; float radius;
    float near; float tan_y; uint width; uint height;
    float follow; float most; float air; float once;
    // The floor (`Floor`): its level, and 0 off, 1 on screen, 2 absolute;
    // whether the lux factor's buffer is bound (`expose`).
    float floor_level; float floor_mode; float has_lux; float stats;
    // The day's light (`Day`): its level (0 off), the keep's cap on screen
    // (0: 20 in the light's units), the share of cells under the bright
    // surfaces' light.
    float day; float cap; float sun_q;
    // `VICTORY_AMBIENT_CHROMA_SCRUB=1`.
    uint chroma_scrub;
};
Texture2D<float> depth : register(t0);
// Cells: the light they send out (then, at CELLS, the slow mean), from
// CELLS + 1 on where they are, from SHARES on the share of the title's own
// light at each of the 25 places of a cell the keep reads (x; y: written),
// at EXPOSED the title's exposure E, its lux factor f, f E, and whether
// they were found (w: 1 both, 2 the exposure alone, f taken as 1).
#define SHARES (2 * CELLS + 1)
#define EXPOSED (SHARES + 25 * CELLS)
// For the numbers (`VICTORY_AMBIENT_STATS`): at RAISED two a point of the
// raise's 160x90 grid (the title's light, it bounded, the estimate, the
// floor; the light put in, whether sky, the openness, the bound), at KEPT
// the luminance of the 25 places of each cell the keep read (7 a cell).
#define RAISED (EXPOSED + 1)
#define KEPT (RAISED + 2 * PX * PY)
// The bright surfaces' light (`Day`): followed slowly, this frame's, and
// whether found (w).
#define DAYLIGHT (KEPT + 7 * CELLS)
RWStructuredBuffer<float4> cells : register(u1);
// Three a point: red, green and blue, each a mean and a direction.
RWStructuredBuffer<float4> points : register(u2);
static const float3 LUMA = float3(0.2126, 0.7152, 0.0722);

// The point seen at a texel, in metres from the eye (x right, y up, z away).
float3 seen(int2 p, float2 size) {
    float d = depth.Load(int3(clamp(p, int2(0, 0), int2(size) - 1), 0));
    float z = min(near / max(d, 1e-7), 1000.0);
    float2 ndc = (float2(p) + 0.5) / size * 2.0 - 1.0;
    return float3(ndc.x * tan_y * size.x / size.y * z, -ndc.y * tan_y * z, z);
}

#ifdef KEEP
RWTexture2D<float3> radiance : register(u0);
[RootSignature(RS)]
[numthreads(8, 4, 1)]
void keep(uint3 at : SV_DispatchThreadID) {
    uint w, h;
    radiance.GetDimensions(w, h);
    // Lamps and glints count, but not for everything: up to 20 in the
    // light's units, or with the day's light up to `cap` on screen where
    // that is more.
    float most_l = 20.0;
    if (cap > 0.0) {
        float4 ex = cells[EXPOSED];
        if (ex.w > 0.0) most_l = max(most_l, cap / max(ex.z, 1e-20));
    }
    float3 sum = 0;
    float uncapped = 0;
    float seen_l[28];
    for (uint k = 0; k < 28; k++) seen_l[k] = 0.0;
    for (uint y = 0; y < 5; y++) for (uint x = 0; x < 5; x++) {
        uint2 p = uint2((float2(at.xy) + (float2(x, y) + 0.5) / 5.0) * float2(w, h) / float2(CX, CY));
        float3 c = max(radiance[p], 0.0);
        c = any(isnan(c)) || any(isinf(c)) ? 0.0 : c;
        seen_l[y * 5 + x] = dot(c, LUMA);
        uncapped += dot(c, LUMA);
        c /= max(1.0, dot(c, LUMA) / most_l);
        // Not the stand-in's own light, reflected (`once`).
        float4 share = cells[SHARES + (at.y * CX + at.x) * 25 + y * 5 + x];
        sum += once > 0.0 && share.y > 0.0 ? c * saturate(share.x) : c;
    }
    // (In w the luminance as it was, for the bright surfaces' light.)
    cells[at.y * CX + at.x] = float4(sum / 25.0, uncapped / 25.0);
    if (stats > 0.0) {
        for (uint j = 0; j < 7; j++) {
            cells[KEPT + (at.y * CX + at.x) * 7 + j] = float4(seen_l[4 * j], seen_l[4 * j + 1], seen_l[4 * j + 2], seen_l[4 * j + 3]);
        }
    }
}
groupshared float3 red3[256];
groupshared uint bright[128];
// The slow mean; and the bright surfaces' light (`Day`): the luminance a
// share `sun_q` of the cells outside the sky (by where the last frame's
// points were) are under, as they were before the cap, in quarter stops
// from 2^-16, followed as slowly.
[RootSignature(RS)]
[numthreads(256, 1, 1)]
void mean(uint t : SV_GroupIndex) {
    if (t < 128) bright[t] = 0;
    GroupMemoryBarrierWithGroupSync();
    float3 sum = 0;
    for (uint i = t; i < CELLS; i += 256) {
        float4 c = cells[i];
        sum += c.rgb;
        if (cells[CELLS + 1 + i].z < 999.0) {
            InterlockedAdd(bright[uint(clamp(floor((log2(max(c.a, 1e-12)) + 16.0) * 4.0), 0.0, 127.0))], 1);
        }
    }
    red3[t] = sum;
    GroupMemoryBarrierWithGroupSync();
    for (uint s = 128; s > 0; s >>= 1) {
        if (t < s) red3[t] += red3[t + s];
        GroupMemoryBarrierWithGroupSync();
    }
    if (t != 0) return;
    float4 was = cells[CELLS];
    float3 now = red3[0] / CELLS;
    cells[CELLS] = float4(was.a > 0.0 ? lerp(was.rgb, now, follow) : now, 1.0);
    uint all = 0;
    for (uint b = 0; b < 128; b++) all += bright[b];
    if (all == 0) return;
    uint below = 0;
    float found = 0.0;
    for (uint k = 0; k < 128; k++) {
        below += bright[k];
        if (float(below) >= sun_q * float(all)) {
            found = exp2((float(k) + 0.5) / 4.0 - 16.0);
            break;
        }
    }
    float4 d = cells[DAYLIGHT];
    cells[DAYLIGHT] = float4(d.w > 0.0 ? lerp(d.x, found, follow) : found, found, 0.0, 1.0);
}
#endif

#ifdef EXPOSE
Texture2D<float4> exposure : register(t1);
ByteAddressBuffer lux : register(t2);
// For the line every ten seconds: what was found, and the slow mean.
RWStructuredBuffer<float4> said : register(u3);
// Right after the radiance program: the exposure and the lux factor it read.
// What is not a positive number leaves the last values found.
[RootSignature(RS)]
[numthreads(1, 1, 1)]
void expose() {
    float4 e = exposure.Load(int3(0, 0, 0));
    float f = has_lux > 0.0 ? asfloat(lux.Load(0)) : 1.0;
    bool fine = e.x > 0.0 && f > 0.0 && !isinf(e.x) && !isinf(f) && !isnan(e.x) && !isnan(f) && e.x * f > 1e-20;
    if (fine) cells[EXPOSED] = float4(e.x, f, e.x * f, has_lux > 0.0 ? 1.0 : 2.0);
    said[0] = cells[EXPOSED];
    said[1] = float4(cells[CELLS].rgb, e.y);
    said[39] = cells[DAYLIGHT];
}
#endif

#ifdef PLACE
[RootSignature(RS)]
[numthreads(8, 4, 1)]
void place(uint3 at : SV_DispatchThreadID) {
    float2 size = float2(width, height);
    float3 p = seen(int2((float2(at.xy) + 0.5) * size / float2(CX, CY)), size);
    cells[CELLS + 1 + at.y * CX + at.x] = float4(p, p.z * p.z);
}
#endif

#ifdef GATHER
[RootSignature(RS)]
[numthreads(8, 2, 1)]
void gather(uint3 at : SV_DispatchThreadID) {
    float2 size = float2(width, height);
    float3 p = seen(int2((float2(at.xy) + 0.5) * size / float2(PX, PY)), size);
    float r2 = 0.25 + 0.0025 * p.z * p.z;
    float whole = 0;
    float3 toward = 0, light = 0, red = 0, green = 0, blue = 0;
    for (uint i = 0; i < CELLS; i++) {
        float4 c = cells[CELLS + 1 + i];
        float3 L = cells[i].rgb;
        float3 d = c.xyz - p;
        float dd = dot(d, d);
        float w = c.w / (dd + r2);
        float3 dir = d / sqrt(dd + 0.25 * r2);
        whole += w;
        toward += w * dir;
        light += w * L;
        red += w * L.r * dir;
        green += w * L.g * dir;
        blue += w * L.b * dir;
    }
    whole = max(whole, 1e-6);
    light /= whole;
    toward /= whole;
    uint at0 = (at.y * PX + at.x) * 3;
    points[at0] = float4(red / whole - light.r * toward, light.r);
    points[at0 + 1] = float4(green / whole - light.g * toward, light.g);
    points[at0 + 2] = float4(blue / whole - light.b * toward, light.b);
}
#endif

#ifdef AIR
RWTexture3D<float3> scattered : register(u0);
// No more than a multiple of the light around: of the room as the last
// seconds showed it, and of the surface seen in this direction (towards a
// window the air outside may be as bright as the sky is).
[RootSignature(RS)]
[numthreads(8, 8, 2)]
void clear_air(uint3 at : SV_DispatchThreadID) {
    uint w, h, d;
    scattered.GetDimensions(w, h, d);
    if (at.x >= w || at.y >= h || at.z >= d) return;
    uint2 q = min(uint2((float2(at.xy) + 0.5) / float2(w, h) * float2(PX, PY)), uint2(PX - 1, PY - 1));
    uint at0 = (q.y * PX + q.x) * 3;
    float3 seen_there = float3(points[at0].w, points[at0 + 1].w, points[at0 + 2].w);
    float far = float(at.z) / float(d);
    float cap = air * lerp(dot(cells[CELLS].rgb, LUMA), dot(seen_there, LUMA), far);
    float3 c = scattered[at];
    float has = dot(c, LUMA);
    if (has > cap) scattered[at] = c * (cap / has);
}
#endif

#ifdef REFLECT
RWTexture2D<float3> reflected : register(u0);
// Each texel of the reflections' image (half the picture's size): the light
// the points around send along the reflected direction, as `raise` takes it
// along the normal; `level` is the share, `constant` the share of the
// title's sky kept, made no brighter than that.
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void reflect_light(uint3 at : SV_DispatchThreadID) {
    uint w, h;
    reflected.GetDimensions(w, h);
    if (at.x >= w || at.y >= h) return;
    float2 size = float2(width, height);
    int2 p = int2((float2(at.xy) + 0.5) * size / float2(w, h));
    float3 c = seen(p, size);
    // Nothing is reflected by the sky.
    if (c.z >= 999.0) return;
    float3 l = seen(p + int2(-1, 0), size), r = seen(p + int2(1, 0), size);
    float3 u = seen(p + int2(0, -1), size), d = seen(p + int2(0, 1), size);
    float3 dx = abs(l.z - c.z) < abs(r.z - c.z) ? c - l : r - c;
    float3 dy = abs(u.z - c.z) < abs(d.z - c.z) ? c - u : d - c;
    float3 n = normalize(cross(dy, dx) + float3(0, 0, -1e-9));
    if (dot(n, c) > 0.0) n = -n;
    float3 v = normalize(c);
    float3 ray = v - 2.0 * dot(v, n) * n;
    float2 g = (float2(p) + 0.5) / size * float2(PX, PY) - 0.5;
    int2 g0 = int2(floor(g));
    float2 f = g - float2(g0);
    float4 sr = 0, sg = 0, sb = 0;
    float sum = 0;
    for (int k = 0; k < 4; k++) {
        int2 q = clamp(g0 + int2(k & 1, k >> 1), int2(0, 0), int2(PX, PY) - 1);
        float z = seen(int2((float2(q) + 0.5) * size / float2(PX, PY)), size).z;
        float2 b = float2(k & 1 ? f.x : 1 - f.x, k >> 1 ? f.y : 1 - f.y);
        float wgt = (b.x * b.y + 1e-3) / (0.02 + abs(z - c.z) / c.z);
        uint at0 = (q.y * PX + q.x) * 3;
        sr += wgt * points[at0];
        sg += wgt * points[at0 + 1];
        sb += wgt * points[at0 + 2];
        sum += wgt;
    }
    float3 all = float3(sr.w, sg.w, sb.w) / sum;
    // Radiance from the first moments: three times the direction's share
    // for an even spread of directions, a little less for a smooth image.
    float3 found = all + 2.0 * float3(dot(sr.xyz, ray), dot(sg.xyz, ray), dot(sb.xyz, ray)) / sum;
    found = clamp(found, 0.1 * all, 3.0 * all);
    found = lerp(found, cells[CELLS].rgb, 0.2) * level;
    found = any(isnan(found)) || any(isinf(found)) ? 0.0 : max(found, 0.0);
    float3 was = reflected[at.xy];
    was = any(isnan(was)) || any(isinf(was)) ? 0.0 : max(was, 0.0);
    float has = dot(was, LUMA);
    was *= min(1.0, dot(found, LUMA) / max(has, 1e-6));
    reflected[at.xy] = lerp(found, was, constant);
}
#endif

#ifdef BOUND
RWTexture2D<float3> reflected : register(u0);
// The same image where the scene's depth was not among the program's tables
// (no point, no normal, so no reflected direction): each texel takes the
// light the points around the surface seen there hold, whatever its
// direction, and the room's slow mean before any point was gathered
// (`strength`: 1 once they were). `level` and `constant` as above.
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void bound_light(uint3 at : SV_DispatchThreadID) {
    uint w, h;
    reflected.GetDimensions(w, h);
    if (at.x >= w || at.y >= h) return;
    float3 found = cells[CELLS].rgb;
    if (strength > 0.0) {
        uint2 q = min(uint2((float2(at.xy) + 0.5) / float2(w, h) * float2(PX, PY)), uint2(PX - 1, PY - 1));
        uint at0 = (q.y * PX + q.x) * 3;
        float3 seen_there = float3(points[at0].w, points[at0 + 1].w, points[at0 + 2].w);
        found = lerp(seen_there, found, 0.2);
    }
    found *= level;
    found = any(isnan(found)) || any(isinf(found)) ? 0.0 : max(found, 0.0);
    float3 was = reflected[at.xy];
    was = any(isnan(was)) || any(isinf(was)) ? 0.0 : max(was, 0.0);
    float has = dot(was, LUMA);
    was *= min(1.0, dot(found, LUMA) / max(has, 1e-6));
    reflected[at.xy] = lerp(found, was, constant);
}
#endif

#ifdef RAISE
RWTexture2D<uint> light : register(u0);
float3 unpack(uint v) {
    return float3(v & 511, (v >> 9) & 511, (v >> 18) & 511) * exp2(float(v >> 27) - 24.0);
}
uint pack(float3 c) {
    c = clamp(c, 0.0, 65408.0);
    float top = max(c.r, max(c.g, c.b));
    int e = clamp(int(floor(log2(max(top, 1e-9)))) + 16, 0, 31);
    float scale = exp2(float(24 - e));
    if (top * scale >= 511.5) { e = min(e + 1, 31); scale = exp2(float(24 - e)); }
    uint3 m = min(uint3(c * scale + 0.5), 511u);
    return m.r | (m.g << 9) | (m.b << 18) | (uint(e) << 27);
}
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void raise(uint3 at : SV_DispatchThreadID) {
    float2 size = float2(width, height);
    if (at.x >= width || at.y >= height) return;
    int2 p = int2(at.xy);
    float3 c = seen(p, size);
    float3 l = seen(p + int2(-1, 0), size), r = seen(p + int2(1, 0), size);
    float3 u = seen(p + int2(0, -1), size), d = seen(p + int2(0, 1), size);
    float3 dx = abs(l.z - c.z) < abs(r.z - c.z) ? c - l : r - c;
    float3 dy = abs(u.z - c.z) < abs(d.z - c.z) ? c - u : d - c;
    float3 n = normalize(cross(dy, dx) + float3(0, 0, -1e-9));
    if (dot(n, c) > 0.0) n = -n;
    // How open it is (as in beloooo's cd9f78ce).
    float open = 1.0;
    float px = min(radius * size.y / (2.0 * tan_y * c.z), 128.0);
    float noise = frac(52.9829189 * frac(dot(float2(p), float2(0.06711056, 0.00583715))));
    if (strength > 0.0 && px >= 1.5 && c.z < 400.0) {
        float sum = 0.0;
        const int N = 12;
        for (int i = 0; i < N; i++) {
            float a = i * 2.399963 + noise * 6.2831853;
            float2 o = float2(cos(a), sin(a)) * (sqrt((i + 0.5) / N) * px);
            float3 v = seen(p + int2(round(o)), size) - c;
            float vv = dot(v, v);
            float over = dot(v, n) - 0.004 * c.z - 0.005;
            sum += max(over, 0.0) / sqrt(vv + 1e-6) * saturate(1.0 - vv / (radius * radius));
        }
        open = saturate(1.0 - strength * 2.0 * sum / N);
    }
    // The floor (`floor_light`): on screen, level / (f E) where the title's
    // exposure was found, else an absolute level at most the slow mean; of
    // the scene's hue, half of it, as bright as the level says.
    // With the day's light, also `day / SHOWN` of the bright surfaces' light
    // (`Day`).
    float3 lifted = 0.0;
    if (floor_mode > 0.0 || day > 0.0) {
        float4 ex = cells[EXPOSED];
        float3 mean = cells[CELLS].rgb;
        float mean_l = dot(mean, LUMA);
        float lift = floor_mode < 0.5 ? 0.0 : floor_mode < 1.5 && ex.w > 0.0 ? floor_level / max(ex.z, 1e-20) : min(floor_level, mean_l);
        float4 sun = cells[DAYLIGHT];
        if (day > 0.0 && sun.w > 0.0) lift = max(lift, day * sun.x / SHOWN);
        float3 hue = mean_l > 1e-9 && !any(isnan(mean)) && !any(isinf(mean)) ? lerp(1.0, clamp(mean / mean_l, 0.0, 4.0), 0.5) : 1.0;
        hue /= max(dot(hue, LUMA), 1e-6);
        lifted = clamp(hue * lift * open, 0.0, 60000.0);
        lifted = any(isnan(lifted)) ? 0.0 : lifted;
    }
    float3 found;
    if (constant > 0.0) {
        found = max(float3(1.0, 0.98, 0.94) * constant * open, lifted);
        light[p] = pack(found);
        return;
    }
    // Between the four points around, those at its own depth first; which
    // four is dithered a little.
    float2 g = (float2(p) + 0.5) / size * float2(PX, PY) - 0.5 + (noise - 0.5) * 0.5;
    int2 g0 = int2(floor(g));
    float2 f = g - float2(g0);
    float4 sr = 0, sg = 0, sb = 0;
    float sum = 0;
    for (int k = 0; k < 4; k++) {
        int2 q = clamp(g0 + int2(k & 1, k >> 1), int2(0, 0), int2(PX, PY) - 1);
        float z = seen(int2((float2(q) + 0.5) * size / float2(PX, PY)), size).z;
        float2 b = float2(k & 1 ? f.x : 1 - f.x, k >> 1 ? f.y : 1 - f.y);
        float w = (b.x * b.y + 1e-3) / (0.02 + abs(z - c.z) / c.z);
        uint at0 = (q.y * PX + q.x) * 3;
        sr += w * points[at0];
        sg += w * points[at0 + 1];
        sb += w * points[at0 + 2];
        sum += w;
    }
    float3 all = float3(sr.w, sg.w, sb.w) / sum;
    found = all + 1.2 * float3(dot(sr.xyz, n), dot(sg.xyz, n), dot(sb.xyz, n)) / sum;
    found = clamp(found, 0.2 * all, 2.5 * all);
    found = lerp(found, cells[CELLS].rgb, 0.2) * level * open;
    found = (isnan(found) || isinf(found)) ? 0.0 : max(found, 0.0);
    float3 was = unpack(light[p]);
    was = (isnan(was) || isinf(was)) ? 0.0 : max(was, 0.0);
    // Magenta/violet garbage the probes' memory held (green far under red and
    // blue): dropped, as VIctory-Belobug-AMD does (ambient.rs, "Filter magenta
    // garbage probes"). Seen on an RTX 5080 as a purple-blue glow on a lit
    // sheet of paper in the prison cell; not an AMD-only fault.
    if (was.g < 0.5 * min(was.r, was.b) && max(was.r, was.b) > 0.02) was = 0.0;
    // And the bluer kind of it (blue over 2.5x green and over red): left as
    // a faint violet by the line above. The sky's light keeps green above
    // 0.4x blue, sunsets keep blue low, so neither is touched.
    if (was.b > 2.5 * was.g && was.b > was.r && was.b > 0.02) was = 0.0;
    if (chroma_scrub != 0) {
        // Opt-in chromatic probe-garbage scrub (`VICTORY_AMBIENT_CHROMA_SCRUB=1`):
        // acid-green (> 2.5x max(r, b)) and electric-cyan (r < 0.35 * min(g, b))
        // spikes left by unbuilt/stale screen probes on thin foliage edges.
        // Daylight, blue sky, coastal/deep water tones, warm sunset/lamp light,
        // and natural foliage bounce stay within these channel ratios.
        if (was.g > 2.5 * max(was.r, was.b) && was.g > 0.02) was = 0.0;
        if (was.r < 0.35 * min(was.g, was.b) && max(was.g, was.b) > 0.02) was = 0.0;
    }
    float was_raw = dot(was, LUMA);
    // What the program left counts as far as it can be true: the sky's light
    // outdoors, not the blocks of other memory. (With no estimate, the floor
    // alone, all of it does.)
    float top = 0.0;
    if (level > 0.0) {
        top = max(dot(found, LUMA) * most, 1e-6);
        float has = dot(was, LUMA);
        was *= min(1.0, top / max(has, 1e-6));
    }
    float3 now = max(max(was, found), lifted);
    light[p] = pack(now);
    if (stats > 0.0) {
        uint2 gq = min(uint2(float2(p) * float2(PX, PY) / size), uint2(PX - 1, PY - 1));
        uint2 q = uint2((float2(gq) + 0.5) * size / float2(PX, PY));
        if (q.x == uint(p.x) && q.y == uint(p.y)) {
            uint i = RAISED + 2 * (gq.y * PX + gq.x);
            cells[i] = float4(was_raw, dot(was, LUMA), dot(found, LUMA), dot(lifted, LUMA));
            cells[i + 1] = float4(dot(now, LUMA), c.z >= 999.0 ? 1.0 : 0.0, open, top);
        }
    }
    if (once > 0.0) {
        // At the places the next keep reads, the share of the light that is
        // the title's own.
        float2 gc = (float2(p) + 0.5) / size * float2(CX, CY);
        uint2 cell = min(uint2(gc), uint2(CX - 1, CY - 1));
        uint2 k = min(uint2((gc - float2(cell)) * 5.0), uint2(4, 4));
        uint2 q = uint2((float2(cell) + (float2(k) + 0.5) / 5.0) * size / float2(CX, CY));
        if (q.x == uint(p.x) && q.y == uint(p.y)) {
            float share = dot(was, LUMA) / max(dot(now, LUMA), 1e-6);
            cells[SHARES + (cell.y * CX + cell.x) * 25 + k.y * 5 + k.x] = float4(share, 1.0, 0.0, 0.0);
        }
    }
}
#endif

#ifdef STATS
// The numbers for the line (`VICTORY_AMBIENT_STATS`), summed from what the
// keep and the raise noted, into the processor's buffer from its third
// entry on (`said`; the exposure pass writes the first two).
RWStructuredBuffer<float4> said_out : register(u2);
groupshared uint hist[128];
groupshared float red[256];
float total(float v, uint t) {
    red[t] = v;
    GroupMemoryBarrierWithGroupSync();
    for (uint s = 128; s > 0; s >>= 1) {
        if (t < s) red[t] += red[t + s];
        GroupMemoryBarrierWithGroupSync();
    }
    float r = red[0];
    GroupMemoryBarrierWithGroupSync();
    return r;
}
[RootSignature(RS)]
[numthreads(256, 1, 1)]
void stats_sum(uint t : SV_GroupIndex) {
    if (t < 128) hist[t] = 0;
    GroupMemoryBarrierWithGroupSync();
    float4 ex = cells[EXPOSED];
    float fe = ex.w > 0.0 ? ex.z : 1.0;
    float n = 0, was_raw = 0, was_b = 0, est = 0, lift = 0, now = 0, open = 0, cut = 0;
    float by_floor = 0, by_est = 0, by_was = 0, sky = 0;
    for (uint i = t; i < PX * PY; i += 256) {
        float4 a = cells[RAISED + 2 * i];
        float4 b = cells[RAISED + 2 * i + 1];
        if (b.y > 0.5) { sky += 1.0; continue; }
        n += 1.0; was_raw += a.x; was_b += a.y; est += a.z; lift += a.w; now += b.x; open += b.z;
        cut += a.x > a.y * 1.05 + 1e-9 ? 1.0 : 0.0;
        if (a.w > 0.0 && a.w >= max(a.y, a.z)) by_floor += 1.0;
        else if (a.z >= a.y) by_est += 1.0;
        else by_was += 1.0;
    }
    float kg = 0, kg_cap = 0, over = 0, ng = 0, ks = 0, ns = 0;
    for (uint c = t; c < CELLS; c += 256) {
        bool is_sky = cells[CELLS + 1 + c].z >= 999.0;
        for (uint k = 0; k < 7; k++) {
            float4 v = cells[KEPT + c * 7 + k];
            for (uint j = 0; j < 4; j++) {
                if (4 * k + j >= 25) break;
                float l = max(v[j], 0.0);
                float ls = l * fe;
                uint bin = uint(clamp(floor((log2(max(ls, 1e-12)) + 10.0) * 4.0), 0.0, 63.0));
                InterlockedAdd(hist[(is_sky ? 64 : 0) + bin], 1);
                if (is_sky) { ks += ls; ns += 1.0; }
                else { kg += ls; kg_cap += min(l, 20.0) * fe; over += l > 20.0 ? 1.0 : 0.0; ng += 1.0; }
            }
        }
    }
    float4 s0 = float4(total(n, t), total(was_raw, t), total(was_b, t), total(est, t));
    float4 s1 = float4(total(lift, t), total(now, t), total(open, t), total(cut, t));
    float4 s2 = float4(total(by_floor, t), total(by_est, t), total(by_was, t), total(sky, t));
    float4 s3 = float4(total(kg, t), total(kg_cap, t), total(over, t), total(ng, t));
    float4 s4 = float4(total(ks, t), total(ns, t), 0.0, 0.0);
    GroupMemoryBarrierWithGroupSync();
    if (t == 0) {
        said_out[2] = s0; said_out[3] = s1; said_out[4] = s2; said_out[5] = s3; said_out[6] = s4;
    }
    if (t < 32) said_out[7 + t] = float4(hist[4 * t], hist[4 * t + 1], hist[4 * t + 2], hist[4 * t + 3]);
}
#endif
"#;

/// Bytes of the cells' buffer and of the points'.
const CELLS: u64 = 64 * 36;
const CELL_BYTES: u64 = (2 * CELLS + 1 + 25 * CELLS + 1 + 2 * 160 * 90 + 7 * CELLS + 1) * 16;
const POINT_BYTES: u64 = 160 * 90 * 48;
/// Bytes the processor reads of what the exposure pass found and of the
/// numbers (`said`: 2 + 5 + 32 entries of four floats, then the bright
/// surfaces' light).
const SAID_BYTES: u64 = 40 * 16;

struct Pass {
    root: ID3D12RootSignature,
    keep: ID3D12PipelineState,
    mean: ID3D12PipelineState,
    place: ID3D12PipelineState,
    gather: ID3D12PipelineState,
    raise: ID3D12PipelineState,
    air: ID3D12PipelineState,
    reflect: ID3D12PipelineState,
    stats: ID3D12PipelineState,
    /// The copy of the title's exposure and lux factor, with its own root
    /// signature (a texture's table and a root view of a buffer).
    expose: (ID3D12RootSignature, ID3D12PipelineState),
    /// `None`: it did not compile (the others stand all the same).
    bound: Option<ID3D12PipelineState>,
    cells: ID3D12Resource,
    points: ID3D12Resource,
    /// What the exposure pass found, mapped for the processor.
    said: (ID3D12Resource, usize),
}
// SAFETY: D3D12 objects are free-threaded; the mapping lives as the buffer.
unsafe impl Send for Pass {}
// SAFETY: as above.
unsafe impl Sync for Pass {}

fn make(
    device: &ID3D12Device,
    buffer: impl Fn(u64) -> Option<ID3D12Resource>,
    shared: impl Fn(u64) -> Option<(ID3D12Resource, *mut u8)>,
) -> windows::core::Result<Pass> {
    let mut root: Option<ID3D12RootSignature> = None;
    let pipeline = |part: &str, entry, root: &mut Option<ID3D12RootSignature>| -> windows::core::Result<ID3D12PipelineState> {
        let code = crate::host::compile(&format!("#define {part}\n{SOURCE}"), entry, s!("cs_5_1"))?;
        // SAFETY: the root signature is inside the shader; plain creations.
        unsafe {
            if root.is_none() {
                *root = Some(device.CreateRootSignature(0, &code)?);
            }
            let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&*root),
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                ..Default::default()
            };
            device.CreateComputePipelineState(&desc)
        }
    };
    let keep = pipeline("KEEP", s!("keep"), &mut root)?;
    let mean = pipeline("KEEP", s!("mean"), &mut root)?;
    let place = pipeline("PLACE", s!("place"), &mut root)?;
    let gather = pipeline("GATHER", s!("gather"), &mut root)?;
    let raise = pipeline("RAISE", s!("raise"), &mut root)?;
    let air = pipeline("AIR", s!("clear_air"), &mut root)?;
    let reflect = pipeline("REFLECT", s!("reflect_light"), &mut root)?;
    let stats = pipeline("STATS", s!("stats_sum"), &mut root)?;
    let mut expose_root = None;
    let expose = pipeline("EXPOSE", s!("expose"), &mut expose_root)?;
    let bound = pipeline("BOUND", s!("bound_light"), &mut root)
        .inspect_err(|e| tracing::warn!(error = %e, "no stand-in for reflections without the scene's depth"))
        .ok();
    let made = |bytes| buffer(bytes).ok_or_else(windows::core::Error::empty);
    let (said, data) = shared(SAID_BYTES).ok_or_else(windows::core::Error::empty)?;
    // SAFETY: the mapping holds the whole buffer.
    unsafe { std::ptr::write_bytes(data, 0, SAID_BYTES as usize) };
    Ok(Pass {
        root: root.ok_or_else(windows::core::Error::empty)?,
        keep,
        mean,
        place,
        gather,
        raise,
        air,
        reflect,
        stats,
        expose: (expose_root.ok_or_else(windows::core::Error::empty)?, expose),
        bound,
        cells: made(CELL_BYTES)?,
        points: made(POINT_BYTES)?,
        said: (said, data as usize),
    })
}

static PASS: OnceLock<Option<Pass>> = OnceLock::new();

fn build() -> Option<Pass> {
    let host = host()?;
    make(&host.device, |bytes| host.uav_buffer(bytes), |bytes| host.shared_buffer(bytes))
        .inspect_err(|e| tracing::warn!(error = %e, "no stand-in for the indirect light"))
        .ok()
}

/// Whether the passes are made by a thread of ours and left out until they
/// are (`VICTORY_AMBIENT_ASIDE=1`). Made by the list thread that first wants
/// them, the seven creations took the driver as long as the title's own
/// pipelines in a run with an empty cache, tens of seconds; the list threads
/// behind it waited too, the submission they were translating stood at the
/// head of the line, and the present behind it with the title's thread in it
/// past the title's 30 s watchdog.
fn aside() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_AMBIENT_ASIDE").is_some_and(|v| v == "1"))
}

fn pass() -> Option<&'static Pass> {
    if !aside() {
        return PASS.get_or_init(build).as_ref();
    }
    static ASKED: std::sync::Once = std::sync::Once::new();
    ASKED.call_once(|| {
        let made = std::thread::Builder::new()
            .name("victory-ambient".into())
            .spawn(|| {
                let began = std::time::Instant::now();
                PASS.get_or_init(build);
                tracing::info!(
                    ms = began.elapsed().as_millis() as u64,
                    "the passes of the stand-in for the indirect light are made"
                );
            });
        if let Err(e) = made {
            tracing::warn!(error = %e, "no thread to make the stand-in for the indirect light");
            let _ = PASS.set(None);
        }
    });
    PASS.get()?.as_ref()
}

fn uav_barrier(list: &ID3D12GraphicsCommandList) {
    let barrier = D3D12_RESOURCE_BARRIER { Type: D3D12_RESOURCE_BARRIER_TYPE_UAV, ..Default::default() };
    // SAFETY: an open list; the barrier names no resource.
    unsafe { list.ResourceBarrier(&[barrier]) };
}

fn parse_neutral(value: &str) -> Option<f32> {
    value.trim().parse::<f32>().ok().filter(|v| v.is_finite() && *v > 0.0).map(|v| v.min(2.0))
}

pub(crate) fn neutral_level() -> Option<f32> {
    static LEVEL: OnceLock<Option<f32>> = OnceLock::new();
    *LEVEL.get_or_init(|| parse_neutral(&std::env::var("VICTORY_PROBE_NEUTRAL").unwrap_or_default()))
}

fn neutral_image(role: Role, desc: &D3D12_RESOURCE_DESC) -> bool {
    role == Role::Resolve
        && desc.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D
        && desc.Format == windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R32_UINT
        && desc.SampleDesc.Count == 1
        && desc.DepthOrArraySize == 1
        && desc.Width > 0 && desc.Width <= u64::from(u32::MAX) && desc.Height > 0
}

/// A default UAV uses mip zero; explicit views must name a 2D R32_UINT
/// mip-zero colour plane so full-resource dispatch bounds are valid.
pub(crate) fn neutral_uav(words: Option<&[u32; 10]>) -> bool {
    words.is_none_or(|d| crate::resource::pc_format(d[0]) == 42 && d[1] == 4 && d[4] == 0 && d[5] == 0)
}

const NEUTRAL_SOURCE: &str = r#"
#define RS "RootConstants(num32BitConstants=3, b0), DescriptorTable(UAV(u0))"
cbuffer Params : register(b0) { float level; uint width; uint height; };
RWTexture2D<uint> light : register(u0);
uint pack(float3 c) {
    float peak = max(c.r, max(c.g, c.b));
    int exponent = max(-16, int(floor(log2(max(peak, 1e-9))))) + 1;
    float scale = exp2(float(exponent - 9));
    uint3 m = uint3(floor(c / scale + 0.5));
    if (max(m.r, max(m.g, m.b)) > 511) {
        exponent++; scale *= 2; m = uint3(floor(c / scale + 0.5));
    }
    return (uint(exponent + 15) << 27) | m.r | (m.g << 9) | (m.b << 18);
}
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void neutral(uint3 at : SV_DispatchThreadID) {
    if (at.x >= width || at.y >= height) return;
    light[at.xy] = pack(float3(1.0, 0.98, 0.94) * level);
}
"#;

struct NeutralPass {
    root: ID3D12RootSignature,
    pipeline: ID3D12PipelineState,
}

fn make_neutral(device: &ID3D12Device) -> windows::core::Result<NeutralPass> {
    let code = crate::host::compile(NEUTRAL_SOURCE, s!("neutral"), s!("cs_5_1"))?;
    // SAFETY: the shader contains its root signature; the code lives through creation.
    unsafe {
        let root: ID3D12RootSignature = device.CreateRootSignature(0, &code)?;
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::transmute_copy(&root),
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
            ..Default::default()
        };
        Ok(NeutralPass { root, pipeline: device.CreateComputePipelineState(&desc)? })
    }
}

/// Replaces only the diffuse probe UAV, before materials and the UI are composed.
/// Called after a direct nonempty dispatch, even when no matching depth exists.
pub(crate) fn neutral_after(list: &HostList, role: Role, desc: &D3D12_RESOURCE_DESC, image: D3D12_GPU_DESCRIPTOR_HANDLE) -> bool {
    let Some(level) = neutral_level().filter(|_| neutral_image(role, desc)) else { return false };
    static PASS: OnceLock<Option<NeutralPass>> = OnceLock::new();
    let Some(pass) = PASS.get_or_init(|| {
        make_neutral(&host()?.device)
            .inspect_err(|error| tracing::warn!(%error, "neutral probe replacement unavailable"))
            .ok()
    }) else { return false };
    let words = [level.to_bits(), desc.Width as u32, desc.Height];
    let l = &list.list;
    // SAFETY: the title just wrote this UAV; its heap remains set and its
    // lifetime is held by the title's dispatch. No depth descriptor is bound.
    unsafe {
        uav_barrier(l);
        l.SetComputeRootSignature(&pass.root);
        l.SetComputeRoot32BitConstants(0, 3, words.as_ptr().cast(), 0);
        l.SetComputeRootDescriptorTable(1, image);
        l.SetPipelineState(&pass.pipeline);
        l.Dispatch((desc.Width as u32).div_ceil(8), desc.Height.div_ceil(8), 1);
        uav_barrier(l);
    }
    static SAID: std::sync::Once = std::sync::Once::new();
    SAID.call_once(|| tracing::info!(level, "neutral probe replacement recorded (VICTORY_PROBE_NEUTRAL)"));
    true
}

/// Whether the light of a frame has been kept: the estimate has something
/// to begin with.
static KEPT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the points have been gathered once (by either stand-in): what
/// [`without_depth`] may read of them.
static GATHERED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `VICTORY_AMBIENT_SPECULAR_BOUND=1` (off by default): a dispatch of the miss
/// program whose tables hold the rays' image and no depth of the picture is
/// followed all the same, by [`without_depth`].
///
/// Why: in the title's first minutes (the office of the opening, sessions
/// 2026-11-28 00:37 and 00:45) the place of the depth held a 1x1 texture and
/// no table entry was a depth of twice the image's size, so the stand-in ran
/// in no frame for about three minutes: 241 to 570 dispatches every ten
/// seconds left with the sky's light, in a room a hundred times darker. Skin,
/// glasses and eyes mirrored the sky.
fn bound_asked() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_AMBIENT_SPECULAR_BOUND").is_some_and(|v| v == "1"))
}

/// What the passes read and write, as views in the heap the list has set.
pub(crate) struct Views {
    /// The image the title's program just wrote.
    pub(crate) image: D3D12_GPU_DESCRIPTOR_HANDLE,
    /// The scene's depth, for [`Role::Resolve`].
    pub(crate) depth: D3D12_GPU_DESCRIPTOR_HANDLE,
    /// The size of the image, and how many slices it has.
    pub(crate) size: [u32; 2],
    pub(crate) slices: u32,
    /// The size of the depth (the image's but for [`Role::Miss`]).
    pub(crate) depth_size: [u32; 2],
    /// For [`Role::Radiance`]: the title's exposure ([`EXPOSURE`]), and the
    /// host address of its lux factor ([`LUX`]), where they were found.
    pub(crate) exposure: Option<D3D12_GPU_DESCRIPTOR_HANDLE>,
    pub(crate) lux: Option<u64>,
}

/// For the line every ten seconds: what the stand-in for reflections did.
struct Said {
    /// Dispatches of the miss program it followed, frames they were in,
    /// and those it left as they were: of water, and before a frame's
    /// light was kept (or no tables).
    ran: AtomicU64,
    frames: AtomicU64,
    water: AtomicU64,
    not_ready: AtomicU64,
    /// Those followed without a depth ([`without_depth`]).
    bound: AtomicU64,
    last_frame: AtomicU64,
    /// Bit 0 opaque surfaces, 1 alpha, 2 water, 3 others.
    layers: AtomicU64,
}

static SAID_MISS: Said = Said {
    ran: AtomicU64::new(0),
    frames: AtomicU64::new(0),
    water: AtomicU64::new(0),
    not_ready: AtomicU64::new(0),
    bound: AtomicU64::new(0),
    last_frame: AtomicU64::new(u64::MAX),
    layers: AtomicU64::new(0),
};

/// What came of a dispatch of the miss program, counted for the line.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum MissNote {
    Ran(u32),
    Water,
    NotReady,
    /// Followed without a depth ([`without_depth`]).
    Bound,
}

/// Counts what came of a dispatch of the miss program; every ten seconds an
/// info line says it, so a run shows that the stand-in ran and where.
pub(crate) fn note_miss(note: MissNote) {
    use AtomicOrdering::Relaxed;
    if specular().is_none() {
        return;
    }
    let s = &SAID_MISS;
    match note {
        MissNote::Ran(layer) => {
            s.ran.fetch_add(1, Relaxed);
            s.layers.fetch_or(1 << layer.min(3), Relaxed);
            let frame = crate::frame::current();
            if s.last_frame.swap(frame, Relaxed) != frame {
                s.frames.fetch_add(1, Relaxed);
            }
        }
        MissNote::Water => {
            s.water.fetch_add(1, Relaxed);
        }
        MissNote::NotReady => {
            s.not_ready.fetch_add(1, Relaxed);
        }
        MissNote::Bound => {
            s.bound.fetch_add(1, Relaxed);
        }
    }
    static LAST: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let now = std::time::Instant::now();
    let Some(since) = *last else {
        *last = Some(now);
        return;
    };
    if now.duration_since(since).as_secs_f32() < 10.0 {
        return;
    }
    *last = Some(now);
    let layers = s.layers.swap(0, Relaxed);
    let named: Vec<&str> = [(1, "opaque"), (2, "alpha"), (4, "water"), (8, "other")]
        .iter()
        .filter(|(bit, _)| layers & bit != 0)
        .map(|(_, name)| *name)
        .collect();
    let Specular { share, sky } = specular().unwrap_or(Specular { share: 0.0, sky: 0.0 });
    tracing::info!(
        "a stand-in for reflections (VICTORY_AMBIENT_SPECULAR={share},{sky}) in the last {:.0} s: \
         {} frames, {} dispatches of CS_RayMiss followed (surfaces: {}), each by an estimate along \
         the reflected direction put in right after it (before CS_ResolveScreenSpace); {} of water or the alpha layer \
         and {} before a frame's light was kept left as the title had them; {} without a depth among their tables \
         given the light around instead, whatever its direction (VICTORY_AMBIENT_SPECULAR_BOUND=1: now {})",
        now.duration_since(since).as_secs_f32(),
        s.frames.swap(0, Relaxed),
        s.ran.swap(0, Relaxed),
        if named.is_empty() { "none".to_owned() } else { named.join(", ") },
        s.water.swap(0, Relaxed),
        s.not_ready.swap(0, Relaxed),
        s.bound.swap(0, Relaxed),
        if bound_asked() { "on" } else { "off" },
    );
}

/// Every ten seconds while a floor is set, a line: the title's exposure and
/// lux factor as the last radiance pass found them (read back from the card a
/// few frames late), the scene's slow mean as it shows on screen, and the
/// floor in the light's units; once, where the exposure was not found, that
/// the floor is an absolute one.
fn note_floor(pass: &Pass, floor: Floor, exposure: bool, lux: bool) {
    static LAST: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    static FALLBACK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if floor == Floor::Off {
        return;
    }
    if !exposure && !FALLBACK.swap(true, AtomicOrdering::Relaxed) {
        tracing::warn!(
            ?floor,
            "the indirect light's floor: the title's exposure is not where CS_CacheScreenSpaceRadiance reads it \
             (EXPOSURE); until it is found, the floor is an absolute level in the light's units, at most the scene's slow mean"
        );
    }
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let now = std::time::Instant::now();
    if last.is_some_and(|since| now.duration_since(since).as_secs_f32() < 10.0) {
        return;
    }
    *last = Some(now);
    // SAFETY: the mapping of a buffer the pass keeps; the card writes it now
    // and then, and a torn read only gives a wrong line.
    let said: [f32; 8] = unsafe { (pass.said.1 as *const [f32; 8]).read_volatile() };
    let [e, f, _, found, r, g, b, ev] = said;
    let mean = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let exposed = (found > 0.0).then_some((e, f));
    tracing::info!(
        ?floor,
        exposure = e,
        ev,
        lux_factor = f,
        lux_found = found == 1.0,
        lux_bound = lux,
        mean,
        mean_on_screen = mean * e * f,
        floor_light = floor_light(floor, exposed, mean),
        "the indirect light's floor: the title's exposure (2^EV) and lux factor, the scene's slow mean (luminance, \
         the light's units and on screen), the floor in the light's units (level / (exposure x factor) on screen; \
         absolute: at most the mean)"
    );
}

/// The luminance below which a share `q` (0 to 1) of the places counted in
/// `hist` are: bins of a quarter stop from 2^-10 (bin `b` holds
/// `[2^(b/4-10), 2^((b+1)/4-10))`), taken at a bin's middle (geometric). 0
/// for an empty histogram.
fn percentile(hist: &[f32], q: f32) -> f32 {
    let all: f32 = hist.iter().sum();
    if all <= 0.0 {
        return 0.0;
    }
    let mut below = 0.0;
    for (b, n) in hist.iter().enumerate() {
        below += n;
        if below >= q * all {
            return 2f32.powf((b as f32 + 0.5) / 4.0 - 10.0);
        }
    }
    2f32.powf((hist.len() as f32 - 0.5) / 4.0 - 10.0)
}

/// Every five seconds with `VICTORY_AMBIENT_STATS=1`, the numbers the stats
/// pass summed (read back a few frames late), as they show on screen (`x f
/// E`): over the raise's grid outside the sky, the means of the title's own
/// light (as it left it and as bounded), the estimate, the floor and the light
/// put in, which of the three won, and the openness; over the places the keep
/// read, how bright the surfaces are (percentiles, uncapped, outside the sky
/// and of the sky) and how many are over the keep's cap.
fn note_stats(pass: &Pass, day: Day) {
    static LAST: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let now = std::time::Instant::now();
    if last.is_some_and(|since| now.duration_since(since).as_secs_f32() < 5.0) {
        return;
    }
    *last = Some(now);
    // SAFETY: the mapping of a buffer the pass keeps, SAID_BYTES long; a
    // torn read only gives a wrong line.
    let said: [f32; 160] = unsafe { (pass.said.1 as *const [f32; 160]).read_volatile() };
    let fe = if said[3] > 0.0 { said[2] } else { 1.0 };
    let n = said[8].max(1.0);
    let mean = |i: usize| said[i] / n * fe;
    let (ground, sky) = (&said[28..92], &said[92..156]);
    let p = |h: &[f32], q| percentile(h, q);
    let ng = said[23].max(1.0);
    tracing::info!(
        exposure_x_lux = fe,
        ev = said[7],
        title = mean(9),
        title_bounded = mean(10),
        estimate = mean(11),
        floor = mean(12),
        put_in = mean(13),
        open = said[14] / n,
        bound_cut = said[15] / n,
        won_floor = said[16] / n,
        won_estimate = said[17] / n,
        won_title = said[18] / n,
        sky_share = said[19] / (said[19] + said[8]).max(1.0),
        surfaces_mean = said[20] / ng,
        surfaces_mean_capped = said[21] / ng,
        over_cap = said[22] / ng,
        surfaces_p10 = p(ground, 0.1),
        surfaces_p25 = p(ground, 0.25),
        surfaces_p50 = p(ground, 0.5),
        surfaces_p75 = p(ground, 0.75),
        surfaces_p90 = p(ground, 0.9),
        surfaces_p98 = p(ground, 0.98),
        sky_mean = said[24] / said[25].max(1.0),
        sky_p50 = p(sky, 0.5),
        sun = said[156] * fe,
        day_floor = day_light(day, said[156]) * fe,
        cap = keep_cap(day.cap, (said[3] > 0.0).then_some(fe)) * fe,
        "the indirect light's numbers (VICTORY_AMBIENT_STATS), on screen (x f E): outside the sky, means of the title's resolve (as left, as bounded), the estimate, the floor, the light put in, shares won; the surfaces the keep reads (uncapped percentiles, mean capped at 20, share over 20) and the sky; the bright surfaces' light and the day's floor"
    );
}

/// After a dispatch of the miss program whose tables hold the rays' image
/// (`views.image`) and no depth of the picture, in `list` with the program's
/// view heap set ([`bound_asked`]). No point and no normal can be had, so no
/// reflected direction: every texel takes the light the points gathered
/// around the surface seen there (last frame's, by its place on screen), and
/// the room's slow mean before any were gathered. The screen-space resolve
/// that comes next still writes what it found over it, as after [`after`].
/// Replaces the list's compute root signature and pipeline; false if it
/// recorded nothing (the switch is off, or no frame's light was kept yet).
pub(crate) fn without_depth(list: &HostList, views: &Views) -> bool {
    use std::sync::atomic::Ordering;
    let Some(Specular { share, sky }) = specular() else {
        return false;
    };
    if !bound_asked() || !KEPT.load(Ordering::Relaxed) {
        return false;
    }
    let Some(pass) = pass() else {
        return false;
    };
    let Some(bound) = &pass.bound else {
        return false;
    };
    static SAID: std::sync::Once = std::sync::Once::new();
    SAID.call_once(|| {
        tracing::info!(
            size = ?views.size,
            share,
            sky,
            "a stand-in for reflections without the scene's depth (VICTORY_AMBIENT_SPECULAR_BOUND=1)"
        );
    });
    list.keep(&pass.cells);
    list.keep(&pass.points);
    let gathered = if GATHERED.load(Ordering::Relaxed) { 1.0f32 } else { 0.0 };
    let mut words = [0u32; 12];
    for (to, v) in words.iter_mut().zip([share, sky, gathered]) {
        *to = v.to_bits();
    }
    let l = &list.list;
    // SAFETY: an open list with the heap of the view set; the title's program
    // has just written the image through this view, so its texture is in the
    // state the view needs; the pass reads no depth (the table is given the
    // image's view, as the keep is: `draw.rs`); buffers the list keeps.
    unsafe {
        uav_barrier(l);
        l.SetComputeRootSignature(&pass.root);
        l.SetComputeRoot32BitConstants(0, 12, words.as_ptr().cast(), 0);
        l.SetComputeRootDescriptorTable(1, views.image);
        l.SetComputeRootDescriptorTable(2, views.image);
        l.SetComputeRootUnorderedAccessView(3, pass.cells.GetGPUVirtualAddress());
        l.SetComputeRootUnorderedAccessView(4, pass.points.GetGPUVirtualAddress());
        l.SetPipelineState(bound);
        l.Dispatch(views.size[0].div_ceil(8), views.size[1].div_ceil(8), 1);
        uav_barrier(l);
    }
    true
}

/// After the title's program of that role, in `list` with the program's view
/// heap set. Replaces the list's compute root signature and pipeline; false
/// if it recorded nothing.
pub(crate) fn after(list: &HostList, role: Role, views: &Views) -> bool {
    use std::sync::atomic::Ordering;
    let Some(pass) = pass() else {
        return false;
    };
    // The share of the estimate, and the constant (for reflections: the
    // share of the title's sky kept); the keep runs for either stand-in, and
    // for the floor, which works without an estimate too (the title's own
    // light, raised to the floor).
    let tuning = tuning();
    let floor = tuning.floor != Floor::Off || tuning.day.on();
    let (level, constant) = match (role, set(), specular()) {
        (Role::Miss, _, Some(s)) => (s.share, s.sky),
        (Role::Miss, _, None) => return false,
        (Role::Radiance, Set::Off, reflections) if reflections.is_some() || floor => (0.0, 0.0),
        (Role::Resolve, Set::Off, _) if floor => (0.0, 0.0),
        (_, Set::Off, _) => return false,
        (_, Set::Estimate(level), _) => (tuning.share.unwrap_or(level), 0.0f32),
        (_, Set::Constant(level), _) => (0.0, level),
    };
    let estimate = role == Role::Miss || constant == 0.0;
    if role != Role::Radiance && estimate && !KEPT.load(Ordering::Relaxed) {
        if role == Role::Miss {
            note_miss(MissNote::NotReady);
        }
        return false;
    }
    if role == Role::Air && (constant > 0.0 || air() == 0.0) {
        return false;
    }
    static SAID: Mutex<u32> = Mutex::new(0);
    {
        let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
        if *said < 5 {
            *said += 1;
            tracing::info!(?role, size = ?views.size, level, constant, "a stand-in for the indirect light");
        }
    }
    list.keep(&pass.cells);
    list.keep(&pass.points);
    let [strength, radius] = shade();
    let floats = [level, constant, strength, radius, 0.1, 0.45];
    let mut words = [0u32; 20];
    for (to, v) in words.iter_mut().zip(floats) {
        *to = v.to_bits();
    }
    words[6] = views.depth_size[0];
    words[7] = views.depth_size[1];
    words[8] = 0.04f32.to_bits();
    words[9] = tuning.day.bound.to_bits();
    words[10] = air().to_bits();
    words[11] = if once() { 1.0f32 } else { 0.0 }.to_bits();
    let (floor_level, floor_mode) = match tuning.floor {
        Floor::Off => (0.0, 0.0),
        Floor::Screen(level) => (level, 1.0),
        Floor::Absolute(level) => (level, 2.0),
    };
    words[12] = if role == Role::Resolve { floor_level } else { 0.0f32 }.to_bits();
    words[13] = if role == Role::Resolve { floor_mode } else { 0.0f32 }.to_bits();
    words[14] = if views.lux.is_some() { 1.0f32 } else { 0.0 }.to_bits();
    words[15] = if stats_on() { 1.0f32 } else { 0.0 }.to_bits();
    let day = tuning.day;
    words[16] = if role == Role::Resolve { day.level } else { 0.0f32 }.to_bits();
    words[17] = day.cap.to_bits();
    words[18] = day.sun.to_bits();
    words[19] = u32::from(chroma_scrub());
    let l = &list.list;
    // SAFETY: an open list with the heap of the views set; the title's
    // program has just used both views, so their textures are in the states
    // these views need; buffers the list keeps.
    unsafe {
        uav_barrier(l);
        l.SetComputeRootSignature(&pass.root);
        l.SetComputeRoot32BitConstants(0, words.len() as u32, words.as_ptr().cast(), 0);
        l.SetComputeRootDescriptorTable(1, views.depth);
        l.SetComputeRootDescriptorTable(2, views.image);
        l.SetComputeRootUnorderedAccessView(3, pass.cells.GetGPUVirtualAddress());
        l.SetComputeRootUnorderedAccessView(4, pass.points.GetGPUVirtualAddress());
        let run = |pso: &ID3D12PipelineState, x, y, z| {
            l.SetPipelineState(pso);
            l.Dispatch(x, y, z);
            uav_barrier(l);
        };
        match role {
            Role::Radiance => {
                run(&pass.keep, 8, 9, 1);
                run(&pass.mean, 1, 1, 1);
                KEPT.store(true, Ordering::Relaxed);
                // The title's exposure and lux factor, for the floor, from
                // the views the radiance program has just read.
                if floor || stats_on() {
                    if let Some(exposure) = views.exposure {
                        list.keep(&pass.said.0);
                        l.SetComputeRootSignature(&pass.expose.0);
                        l.SetComputeRoot32BitConstants(0, words.len() as u32, words.as_ptr().cast(), 0);
                        l.SetComputeRootDescriptorTable(1, exposure);
                        // (Not read without the lux factor's buffer: the shader
                        // takes 1.)
                        l.SetComputeRootShaderResourceView(2, views.lux.unwrap_or(pass.cells.GetGPUVirtualAddress()));
                        l.SetComputeRootUnorderedAccessView(3, pass.cells.GetGPUVirtualAddress());
                        l.SetComputeRootUnorderedAccessView(4, pass.said.0.GetGPUVirtualAddress());
                        run(&pass.expose.1, 1, 1, 1);
                    }
                    if floor {
                        note_floor(pass, tuning.floor, views.exposure.is_some(), views.lux.is_some());
                    }
                }
            }
            Role::Air => run(&pass.air, views.size[0].div_ceil(8), views.size[1].div_ceil(8), views.slices.div_ceil(2)),
            Role::Resolve => {
                if constant == 0.0 {
                    run(&pass.place, 8, 9, 1);
                    run(&pass.gather, 20, 45, 1);
                    GATHERED.store(true, Ordering::Relaxed);
                }
                run(&pass.raise, views.size[0].div_ceil(8), views.size[1].div_ceil(8), 1);
                if stats_on() && constant == 0.0 {
                    list.keep(&pass.said.0);
                    l.SetComputeRootUnorderedAccessView(4, pass.said.0.GetGPUVirtualAddress());
                    run(&pass.stats, 1, 1, 1);
                    note_stats(pass, tuning.day);
                }
            }
            Role::Miss => {
                // The points afresh, from this frame's depth: the diffuse
                // stand-in makes them later in the frame.
                run(&pass.place, 8, 9, 1);
                run(&pass.gather, 20, 45, 1);
                GATHERED.store(true, Ordering::Relaxed);
                run(&pass.reflect, views.size[0].div_ceil(8), views.size[1].div_ceil(8), 1);
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every pass compiles: one that did not would take the stand-in away
    /// at the first frame (and the one without a depth, itself alone).
    #[test]
    fn the_passes_compile() {
        let passes = [
            ("KEEP", s!("keep")),
            ("KEEP", s!("mean")),
            ("PLACE", s!("place")),
            ("GATHER", s!("gather")),
            ("RAISE", s!("raise")),
            ("AIR", s!("clear_air")),
            ("REFLECT", s!("reflect_light")),
            ("BOUND", s!("bound_light")),
        ];
        for (part, entry) in passes {
            let code = crate::host::compile(&format!("#define {part}
{SOURCE}"), entry, s!("cs_5_1"));
            assert!(code.is_ok(), "{part}: {:?}", code.err());
        }
    }

    #[test]
    fn neutral_probe_settings_and_image_scope() {
        for value in ["", "0", "off", "-1", "nan", "inf", "constant:0.3"] {
            assert_eq!(parse_neutral(value), None, "{value}");
        }
        assert_eq!(parse_neutral(" 0.3 "), Some(0.3));
        assert_eq!(parse_neutral("100"), Some(2.0));
        assert!(neutral_uav(None));
        let mut view = [0u32; 10];
        view[0] = 42;
        view[1] = 4;
        assert!(neutral_uav(Some(&view)));
        for (word, value) in [(0, 26), (1, 5), (4, 1), (5, 1)] {
            let mut invalid = view;
            invalid[word] = value;
            assert!(!neutral_uav(Some(&invalid)));
        }
        let image = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R32_UINT,
            Width: 1280, Height: 720, DepthOrArraySize: 1,
            SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        };
        assert!(neutral_image(Role::Resolve, &image));
        for role in [Role::Radiance, Role::Air, Role::Miss] {
            assert!(!neutral_image(role, &image));
        }
        for bad in [
            D3D12_RESOURCE_DESC { Width: 0, ..image },
            D3D12_RESOURCE_DESC { DepthOrArraySize: 2, ..image },
            D3D12_RESOURCE_DESC { Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R11G11B10_FLOAT, ..image },
            D3D12_RESOURCE_DESC { Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE3D, ..image },
        ] {
            assert!(!neutral_image(Role::Resolve, &bad));
        }
    }

    #[test]
    fn neutral_probe_replaces_colour_without_depth_and_preserves_bounds() {
        use crate::indirect::tests::WarpHarness;
        use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R32_UINT, DXGI_SAMPLE_DESC};

        let mut gpu = WarpHarness::new().expect("a D3D12 WARP adapter");
        let pass = make_neutral(&gpu.device).unwrap();
        let (initial, initial_bytes, _) = gpu.shared_buffer(256);
        let (readback, readback_bytes, _) = gpu.shared_buffer(256);
        // Synthetic RGB9E5: ~0.6 gray, bright gray, saturated RGB and magenta.
        // These catch both accidental luminance caps and colour rejection.
        let gray = (15u32 << 27) | 307 | (307 << 9) | (307 << 18);
        let bright = (19u32 << 27) | 256 | (256 << 9) | (256 << 18);
        let red = (19u32 << 27) | 256;
        let green = (19u32 << 27) | (256 << 9);
        let blue = (19u32 << 27) | (256 << 18);
        let magenta = red | blue;
        let sentinel = 0xdeadbeef;
        // SAFETY: live mapped buffers and D3D12 objects, all kept until the
        // submitted command list completes. No depth descriptor exists here.
        unsafe {
            std::ptr::copy_nonoverlapping([0, gray, bright, red, green, blue, magenta, sentinel].as_ptr(), initial_bytes.cast(), 8);
            let mut texture = None;
            gpu.device.CreateCommittedResource(
                &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                D3D12_HEAP_FLAG_NONE,
                &D3D12_RESOURCE_DESC {
                    Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                    Width: 8, Height: 1, DepthOrArraySize: 1, MipLevels: 1,
                    Format: DXGI_FORMAT_R32_UINT,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                    ..Default::default()
                },
                D3D12_RESOURCE_STATE_COPY_DEST, None, &mut texture,
            ).unwrap();
            let texture: ID3D12Resource = texture.unwrap();
            let heap: ID3D12DescriptorHeap = gpu.device.CreateDescriptorHeap(
                &D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, NumDescriptors: 1,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE, ..Default::default()
                },
            ).unwrap();
            gpu.device.CreateUnorderedAccessView(
                &texture, None::<&ID3D12Resource>, None, heap.GetCPUDescriptorHandleForHeapStart(),
            );
            let placed = |r: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(r),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                            Format: DXGI_FORMAT_R32_UINT, Width: 8, Height: 1, Depth: 1, RowPitch: 256,
                        },
                    },
                },
            };
            let image = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&texture),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            let l = &gpu.list;
            l.CopyTextureRegion(&image, 0, 0, 0, &placed(&initial), None);
            l.ResourceBarrier(&[crate::host::transition(&texture, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)]);
            l.SetDescriptorHeaps(&[Some(heap.clone())]);
            l.SetComputeRootSignature(&pass.root);
            let mut words = [0u32; 3];
            words[0] = 0.3f32.to_bits();
            words[1] = 7;
            words[2] = 1;
            l.SetComputeRoot32BitConstants(0, 3, words.as_ptr().cast(), 0);
            l.SetComputeRootDescriptorTable(1, heap.GetGPUDescriptorHandleForHeapStart());
            l.SetPipelineState(&pass.pipeline);
            l.Dispatch(1, 1, 1);
            l.ResourceBarrier(&[crate::host::transition(&texture, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
            l.CopyTextureRegion(&placed(&readback), 0, 0, 0, &image, None);
            gpu.submit_and_wait();
            let pixels = std::slice::from_raw_parts(readback_bytes.cast::<u32>(), 8);
            let rgb = |v: u32| {
                let scale = 2.0f32.powi((v >> 27) as i32 - 24);
                [v & 511, (v >> 9) & 511, (v >> 18) & 511].map(|n| n as f32 * scale)
            };
            let neutral = |pixel| {
                for (value, wanted) in rgb(pixel).iter().zip([0.3, 0.294, 0.282]) {
                    assert!((value - wanted).abs() < 0.002, "neutral ambient {:?}", rgb(pixel));
                }
            };
            for pixel in &pixels[..7] { neutral(*pixel); }
            assert_eq!(pixels[7], sentinel, "pixels outside the declared size stay intact");
            eprintln!("depth-free ambient readback: {:?}", rgb(pixels[0]));
        }
    }

    #[test]
    fn settings() {
        assert_eq!(parse(""), Set::Off);
        assert_eq!(parse("off"), Set::Off);
        assert_eq!(parse("0"), Set::Off);
        assert_eq!(parse("0.8"), Set::Estimate(0.8));
        assert_eq!(parse("constant:0.3"), Set::Constant(0.3));
        assert_eq!(parse("constant:nan"), Set::Off);
    }

    #[test]
    fn specular_settings() {
        assert_eq!(parse_specular(""), None);
        assert_eq!(parse_specular("0"), None);
        assert_eq!(parse_specular("off"), None);
        assert_eq!(parse_specular("1"), Some(Specular { share: 1.0, sky: 0.0 }));
        assert_eq!(parse_specular("0.6, 0.25"), Some(Specular { share: 0.6, sky: 0.25 }));
        assert_eq!(parse_specular("0.6,7"), Some(Specular { share: 0.6, sky: 1.0 }));
        assert_eq!(parse_specular("0.6,x"), Some(Specular { share: 0.6, sky: 0.0 }));
    }

    #[test]
    fn roles_by_name() {
        assert_eq!(role(b"..CS_ScreenProbes_TemporalResolve_a911b49c_Wrapped.."), Some(Role::Resolve));
        assert_eq!(role(b"..CS_CacheScreenSpaceRadiance_eed2fc35.."), Some(Role::Radiance));
        assert_eq!(role(b"CS_AccumulateLocalLightInscatteringVolume_7e2f5eef"), Some(Role::Air));
        assert_eq!(role(b"CS_TemporalResolve"), None);
        assert_eq!(role(b"..CS_RayMiss_de6b91a6_Wrapped.."), Some(Role::Miss));
        assert_eq!(role(b"..CS_RayMiss_Volumetrics_3c5d8c00_Wrapped.."), None);
        assert_eq!(role(b"..CS_ScreenProbe_RayMiss_80a88544_Wrapped.."), None);
    }

    /// The keep and raise as they act on the light, frame after frame, for
    /// surfaces that send out `a` of the light they get and the title's own
    /// light `title` on each (`VICTORY_AMBIENT_ONCE`'s model): the light it
    /// settles at on each surface.
    fn settle(level: f32, a: f32, title: &[f32], once: bool) -> Vec<f32> {
        let mut light = title.to_vec();
        let mut share = vec![1.0f32; title.len()];
        for _ in 0..500 {
            // Keep: what the surfaces sent out (the frame before), counted by
            // the share of the title's own light there with `once`.
            let sent: f32 = light
                .iter()
                .zip(&share)
                .map(|(l, s)| a * l * if once { *s } else { 1.0 })
                .sum::<f32>()
                / title.len() as f32;
            // Raise: never below the title's own light.
            for (i, t) in title.iter().enumerate() {
                light[i] = t.max(level * sent);
                share[i] = t / light[i].max(1e-6);
            }
        }
        light
    }

    /// Without it the stand-in's own light comes back to it: a lit wall and a
    /// dark one settle at `level a t / 2 / (1 - level a / 2)` on the dark one,
    /// a third more than one bounce at walls that send out 0.6, three
    /// quarters more at 0.9. With it, one bounce of the title's light.
    #[test]
    fn once_is_one_bounce_of_the_titles_light() {
        for a in [0.6f32, 0.9] {
            let one_bounce = 0.8 * a * 1.0 / 2.0;
            let fed = settle(0.8, a, &[1.0, 0.0], false)[1];
            let once = settle(0.8, a, &[1.0, 0.0], true)[1];
            assert!(
                (fed - one_bounce / (1.0 - 0.8 * a / 2.0)).abs() < 1e-4,
                "a={a}: fed back {fed}"
            );
            assert!((once - one_bounce).abs() < 1e-4, "a={a}: once {once}");
            assert!(fed > 1.3 * once);
        }
        // Where the title's light is above the estimate nothing changes.
        assert_eq!(settle(0.8, 0.6, &[1.0, 1.0], true), vec![1.0, 1.0]);
    }

    #[test]
    fn floor_settings() {
        assert_eq!(parse_floor(""), Floor::Off);
        assert_eq!(parse_floor("0"), Floor::Off);
        assert_eq!(parse_floor("off"), Floor::Off);
        assert_eq!(parse_floor("-0.1"), Floor::Off);
        assert_eq!(parse_floor(" 0.1 "), Floor::Screen(0.1));
        assert_eq!(parse_floor("absolute:0.02"), Floor::Absolute(0.02));
        assert_eq!(parse_floor("absolute:inf"), Floor::Off);
    }

    /// The file goes over the switch; an empty first field leaves the
    /// switch's floor; the second field is the estimate's share.
    #[test]
    fn tuning_from_the_switch_and_the_file() {
        let t = |switch, file| parse_tuning(switch, "", file);
        let off = Day::OFF;
        assert_eq!(t("0.1", None), Tuning { floor: Floor::Screen(0.1), share: None, day: off });
        assert_eq!(t("0.1", Some("0.2\r\n")), Tuning { floor: Floor::Screen(0.2), share: None, day: off });
        assert_eq!(t("0.1", Some("0")), Tuning { floor: Floor::Off, share: None, day: off });
        assert_eq!(t("0.1", Some(" ,0.6")), Tuning { floor: Floor::Screen(0.1), share: Some(0.6), day: off });
        assert_eq!(t("", Some("absolute:0.05, 1")), Tuning { floor: Floor::Absolute(0.05), share: Some(1.0), day: off });
        assert_eq!(t("", Some("0.1,x")), Tuning { floor: Floor::Screen(0.1), share: None, day: off });
    }

    /// The day's light from its switch and the file's keys; the cap is 8 on
    /// screen with a day level and none without.
    #[test]
    fn day_settings() {
        let day = |switch: &str, file| parse_tuning("0.1", switch, file).day;
        assert_eq!(day("", None), Day::OFF);
        assert_eq!(day("0", None), Day::OFF);
        assert_eq!(day("off", None), Day::OFF);
        assert_eq!(day("0.25", None), Day { level: 0.25, cap: 8.0, sun: 0.75, bound: 4.0 });
        assert_eq!(day("0.25,cap=16,sun=0.5", None), Day { level: 0.25, cap: 16.0, sun: 0.5, bound: 4.0 });
        assert_eq!(day("0.25 sun=7", None), Day { level: 0.25, cap: 8.0, sun: 0.99, bound: 4.0 });
        // The file's keys go over the switch, and the floor stays.
        assert_eq!(day("0.25", Some("0.1 day=0.4")), Day { level: 0.4, cap: 8.0, sun: 0.75, bound: 4.0 });
        assert_eq!(day("0.25", Some("day=0")), Day::OFF);
        assert_eq!(day("", Some("0.1,0.8 day=0.3 cap=4\r\n")), Day { level: 0.3, cap: 4.0, sun: 0.75, bound: 4.0 });
        assert_eq!(day("0.3,bound=10", None).bound, 10.0);
        assert_eq!(day("0.3 bound=0", None).bound, 4.0);
        // Without a day level the bound is 4, as it was.
        assert_eq!(day("", Some("bound=10")).bound, 4.0);
        let both = parse_tuning("", "", Some("0.15,0.8 day=0.3"));
        assert_eq!((both.floor, both.share), (Floor::Screen(0.15), Some(0.8)));
        // A cap alone does nothing without a day level.
        assert_eq!(day("", Some("cap=16")), Day::OFF);
    }

    /// On screen the floor shows the same at every exposure and lux factor:
    /// what the composite shows of the light (`x f E`) is the level. Without
    /// the exposure it is absolute, and never above the slow mean.
    #[test]
    fn the_floor_is_fixed_on_screen() {
        let level = 0.1;
        for (e, f) in [(2f32.powf(-5.5), 1.0), (2f32.powf(4.0), 0.25), (1.0, 64.0), (2f32.powf(-12.0), 1.0 / 512.0)] {
            let light = floor_light(Floor::Screen(level), Some((e, f)), 0.0);
            assert!((light * f * e - level).abs() < 1e-6 * level.max(1.0), "e={e} f={f}: {light}");
        }
        // Darker on screen at a lower exposure (night: E up, light down).
        assert!(floor_light(Floor::Screen(level), Some((8.0, 1.0)), 0.0) < floor_light(Floor::Screen(level), Some((1.0, 1.0)), 0.0));
        // No exposure: absolute, at most the mean.
        assert_eq!(floor_light(Floor::Screen(0.1), None, 0.03), 0.03);
        assert_eq!(floor_light(Floor::Screen(0.1), None, 5.0), 0.1);
        assert_eq!(floor_light(Floor::Absolute(0.1), Some((1.0, 1.0)), 0.02), 0.02);
        assert_eq!(floor_light(Floor::Screen(0.1), Some((0.0, 1.0)), 0.5), 0.1);
        assert_eq!(floor_light(Floor::Off, Some((1.0, 1.0)), 1.0), 0.0);
    }

    /// Quarter-stop bins from 2^-10: the middle of the bin a share falls in.
    #[test]
    fn percentiles_of_the_histogram() {
        let mut h = vec![0.0f32; 64];
        assert_eq!(percentile(&h, 0.5), 0.0);
        // 2^0 is bin 40, 2^-2 bin 32.
        h[32] = 3.0;
        h[40] = 1.0;
        let mid = |b: f32| 2f32.powf((b + 0.5) / 4.0 - 10.0);
        assert_eq!(percentile(&h, 0.1), mid(32.0));
        assert_eq!(percentile(&h, 0.75), mid(32.0));
        assert_eq!(percentile(&h, 0.9), mid(40.0));
        assert!((percentile(&h, 0.9) - 1.0).abs() < 0.1);
    }

    /// The cap and the day's floor at the exposures the logs show: a clear
    /// day (EV -12.9, f 256, the slow mean 4 to 12 in the light's units) and
    /// a night (EV -3.6, f 16): in the day the cap goes from 0.7 on screen
    /// to 8, at night it stays 20 in the light's units; the day's floor is
    /// a share of the bright surfaces in the day and under the night's floor
    /// (0.1 on screen) at night.
    #[test]
    fn the_day_follows_the_sun() {
        let day_fe = 2f32.powf(-12.9) * 256.0;
        let night_fe = 2f32.powf(-3.6) * 16.0;
        assert!((20.0 * day_fe - 0.67).abs() < 0.01);
        assert!((keep_cap(8.0, Some(day_fe)) * day_fe - 8.0).abs() < 1e-3);
        assert_eq!(keep_cap(8.0, Some(night_fe)), 20.0);
        assert_eq!(keep_cap(0.0, Some(day_fe)), 20.0);
        assert_eq!(keep_cap(8.0, None), 20.0);
        let day = parse_tuning("0.1", "0.25", None).day;
        // Sunlit surfaces at 1.5 on screen in the day, 0.05 at night.
        let shadow = day_light(day, 1.5 / day_fe) * day_fe;
        assert!((shadow - 1.5).abs() < 1e-3, "{shadow}");
        // A surface that shows SHOWN of its light shows a quarter of a
        // sunlit one.
        assert!((SHOWN * shadow / 1.5 - 0.25).abs() < 1e-3);
        assert!(day_light(day, 0.05 / night_fe) < floor_light(Floor::Screen(0.1), Some((2f32.powf(-3.6), 16.0)), 0.0));
        assert_eq!(day_light(Day::OFF, 100.0), 0.0);
    }

    /// Every part compiles with the system's compiler (no device needed).
    #[test]
    fn the_parts_compile() {
        for (part, entry) in [
            ("KEEP", s!("keep")),
            ("KEEP", s!("mean")),
            ("PLACE", s!("place")),
            ("GATHER", s!("gather")),
            ("RAISE", s!("raise")),
            ("AIR", s!("clear_air")),
            ("REFLECT", s!("reflect_light")),
            ("EXPOSE", s!("expose")),
            ("STATS", s!("stats_sum")),
            ("BOUND", s!("bound_light")),
        ] {
            crate::host::compile(&format!("#define {part}\n{SOURCE}"), entry, s!("cs_5_1"))
                .unwrap_or_else(|e| panic!("{part}: {e}"));
        }
    }

    /// A single NaN, Inf, or negative channel is scrubbed without zeroing
    /// the remaining valid channels.
    #[test]
    fn scrub_channel_keeps_valid_channels() {
        let scrub = |v: [f32; 3]| -> [f32; 3] {
            v.map(|c| if c.is_nan() || c.is_infinite() { 0.0 } else { c.max(0.0) })
        };
        assert_eq!(scrub([f32::NAN, 0.4, 0.8]), [0.0, 0.4, 0.8]);
        assert_eq!(scrub([0.3, f32::INFINITY, 0.7]), [0.3, 0.0, 0.7]);
        assert_eq!(scrub([0.2, -0.5, 0.9]), [0.2, 0.0, 0.9]);
    }

    /// The passes compile with the system's compiler and the host takes them.
    #[test]
    fn the_passes_build() {
        let Some(host) = host() else {
            return;
        };
        make(&host.device, |bytes| host.uav_buffer(bytes), |bytes| host.shared_buffer(bytes)).expect("the passes");
    }

    fn pack_rgb9e5(c: [f32; 3]) -> u32 {
        let c = c.map(|v| v.clamp(0.0, 65408.0));
        let top = c[0].max(c[1]).max(c[2]);
        let mut e = (top.max(1e-9).log2().floor() as i32 + 16).clamp(0, 31);
        let mut scale = ((24 - e) as f32).exp2();
        if top * scale >= 511.5 {
            e = (e + 1).min(31);
            scale = ((24 - e) as f32).exp2();
        }
        let m = c.map(|v| ((v * scale + 0.5) as u32).min(511));
        m[0] | (m[1] << 9) | (m[2] << 18) | ((e as u32) << 27)
    }

    fn unpack_rgb9e5(v: u32) -> [f32; 3] {
        let scale = (((v >> 27) as f32) - 24.0).exp2();
        [
            (v & 511) as f32 * scale,
            ((v >> 9) & 511) as f32 * scale,
            ((v >> 18) & 511) as f32 * scale,
        ]
    }

    #[test]
    fn chroma_scrub_is_opt_in() {
        use std::ffi::OsStr;
        let s = OsStr::new;
        assert!(!chroma_scrub_for(None));
        assert!(!chroma_scrub_for(Some(s(""))));
        assert!(!chroma_scrub_for(Some(s("0"))));
        assert!(!chroma_scrub_for(Some(s("off"))));
        assert!(chroma_scrub_for(Some(s("1"))));
    }

    /// Runs the compiled `RAISE` compute shader on D3D12 hardware and WARP in
    /// both default (scrub off) and opt-in (`VICTORY_AMBIENT_CHROMA_SCRUB=1`)
    /// modes, proving:
    /// - default mode keeps existing magenta/violet probe filtering verbatim
    ///   while leaving acid-green/electric-cyan untouched;
    /// - opt-in mode additionally scrubs acid-green and electric-cyan spikes;
    /// - neutral daylight, blue sky, coastal/deep water tones, warm sunset/lamp
    ///   lighting, and natural/deep foliage bounce are preserved in both modes.
    #[test]
    fn raise_opt_in_chroma_scrub_filters_spikes_and_preserves_scene_tones_on_hardware_and_warp() {
        use crate::host::transition;
        use crate::indirect::tests::WarpHarness;
        use windows::Win32::Graphics::Dxgi::Common::{
            DXGI_FORMAT_R32_FLOAT, DXGI_FORMAT_R32_UINT, DXGI_SAMPLE_DESC,
        };
        use windows::core::Interface;

        let debug = cfg!(feature = "diagnostics") && crate::switch::on("VICTORY_D3D12_DEBUG");
        if debug {
            let _ = host();
        }

        // Spatial estimate `found` is uniform (0.2, 0.2, 0.2), `most = 4.0`,
        // so `top = 0.8`. Every input below has luminance < 0.75 so the
        // luminance cap alone would NOT reject any of them.
        // Columns: (name, input rgb, scrubbed_when_off, scrubbed_when_on).
        let inputs: [(&str, [f32; 3], bool, bool); 12] = [
            ("magenta_garbage", [0.70, 0.05, 0.70], true, true),
            ("violet_garbage", [0.10, 0.10, 0.80], true, true),
            ("acid_green_garbage", [0.05, 0.70, 0.05], false, true),
            ("electric_cyan_garbage", [0.02, 0.60, 0.70], false, true),
            ("neutral_daylight", [0.55, 0.54, 0.52], false, false),
            ("blue_sky", [0.25, 0.42, 0.75], false, false),
            ("coastal_water", [0.22, 0.48, 0.56], false, false),
            ("deep_water", [0.16, 0.36, 0.58], false, false),
            ("warm_sunset", [0.75, 0.45, 0.22], false, false),
            ("warm_lamp", [0.78, 0.52, 0.28], false, false),
            ("natural_foliage_bounce", [0.28, 0.52, 0.24], false, false),
            ("deep_foliage_bounce", [0.24, 0.56, 0.22], false, false),
        ];

        let mut ran = 0;
        for (label, software) in [("hardware", false), ("warp", true)] {
            let Some(mut harness) = WarpHarness::on(software) else {
                eprintln!("no {label} D3D12 device; skipped");
                continue;
            };
            let pass = make(
                &harness.device,
                |bytes| Some(harness.default_uav(bytes)),
                |bytes| {
                    let mut res: Option<ID3D12Resource> = None;
                    // SAFETY: plain test readback buffer creation and persistent map.
                    unsafe {
                        harness
                            .device
                            .CreateCommittedResource(
                                &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() },
                                D3D12_HEAP_FLAG_NONE,
                                &D3D12_RESOURCE_DESC {
                                    Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                                    Width: bytes,
                                    Height: 1,
                                    DepthOrArraySize: 1,
                                    MipLevels: 1,
                                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                                    Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                                    ..Default::default()
                                },
                                D3D12_RESOURCE_STATE_COPY_DEST,
                                None,
                                &mut res,
                            )
                            .ok()?;
                        let res = res?;
                        let mut ptr = std::ptr::null_mut();
                        res.Map(0, None, Some(&mut ptr)).ok()?;
                        Some((res, ptr.cast()))
                    }
                },
            )
            .expect("ambient passes build");

            // SAFETY: plain D3D12 resource/descriptor creation and mapped buffers.
            unsafe {
                if let Ok(queue) = harness.device.cast::<ID3D12InfoQueue>() {
                    queue.ClearStoredMessages();
                }
                let make_buf = |heap_type, width, state| -> ID3D12Resource {
                    let mut res: Option<ID3D12Resource> = None;
                    harness
                        .device
                        .CreateCommittedResource(
                            &D3D12_HEAP_PROPERTIES {
                                Type: heap_type,
                                ..Default::default()
                            },
                            D3D12_HEAP_FLAG_NONE,
                            &D3D12_RESOURCE_DESC {
                                Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                                Width: width,
                                Height: 1,
                                DepthOrArraySize: 1,
                                MipLevels: 1,
                                SampleDesc: DXGI_SAMPLE_DESC {
                                    Count: 1,
                                    Quality: 0,
                                },
                                Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                                ..Default::default()
                            },
                            state,
                            None,
                            &mut res,
                        )
                        .unwrap();
                    res.unwrap()
                };
                let make_tex = |format, flags| -> ID3D12Resource {
                    let mut res: Option<ID3D12Resource> = None;
                    harness
                        .device
                        .CreateCommittedResource(
                            &D3D12_HEAP_PROPERTIES {
                                Type: D3D12_HEAP_TYPE_DEFAULT,
                                ..Default::default()
                            },
                            D3D12_HEAP_FLAG_NONE,
                            &D3D12_RESOURCE_DESC {
                                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                                Width: 12,
                                Height: 1,
                                DepthOrArraySize: 1,
                                MipLevels: 1,
                                Format: format,
                                SampleDesc: DXGI_SAMPLE_DESC {
                                    Count: 1,
                                    Quality: 0,
                                },
                                Flags: flags,
                                ..Default::default()
                            },
                            D3D12_RESOURCE_STATE_COPY_DEST,
                            None,
                            &mut res,
                        )
                        .unwrap();
                    res.unwrap()
                };

                let light = make_tex(
                    DXGI_FORMAT_R32_UINT,
                    D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                );
                let depth = make_tex(DXGI_FORMAT_R32_FLOAT, D3D12_RESOURCE_FLAG_NONE);
                let up_light = make_buf(
                    D3D12_HEAP_TYPE_UPLOAD,
                    256,
                    D3D12_RESOURCE_STATE_GENERIC_READ,
                );
                let up_depth = make_buf(
                    D3D12_HEAP_TYPE_UPLOAD,
                    256,
                    D3D12_RESOURCE_STATE_GENERIC_READ,
                );
                let up_cells = make_buf(
                    D3D12_HEAP_TYPE_UPLOAD,
                    CELL_BYTES,
                    D3D12_RESOURCE_STATE_GENERIC_READ,
                );
                let up_points = make_buf(
                    D3D12_HEAP_TYPE_UPLOAD,
                    POINT_BYTES,
                    D3D12_RESOURCE_STATE_GENERIC_READ,
                );
                let readback = make_buf(
                    D3D12_HEAP_TYPE_READBACK,
                    256,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                );

                let mut ptr = std::ptr::null_mut();
                up_light.Map(0, None, Some(&mut ptr)).unwrap();
                for (i, &(_, rgb, _, _)) in inputs.iter().enumerate() {
                    ptr.cast::<u32>().add(i).write(pack_rgb9e5(rgb));
                }
                up_light.Unmap(0, None);

                up_depth.Map(0, None, Some(&mut ptr)).unwrap();
                for i in 0..12usize {
                    ptr.cast::<f32>().add(i).write(0.1);
                }
                up_depth.Unmap(0, None);

                up_cells.Map(0, None, Some(&mut ptr)).unwrap();
                std::ptr::write_bytes(ptr.cast::<u8>(), 0, CELL_BYTES as usize);
                let mean_at = ptr.cast::<f32>().add((CELLS as usize) * 4);
                std::ptr::copy_nonoverlapping([0.2f32, 0.2, 0.2, 1.0].as_ptr(), mean_at, 4);
                up_cells.Unmap(0, None);

                up_points.Map(0, None, Some(&mut ptr)).unwrap();
                let floats = ptr.cast::<f32>();
                let count = (POINT_BYTES / 16) as usize;
                for i in 0..count {
                    std::ptr::copy_nonoverlapping(
                        [0.0f32, 0.0, 0.0, 0.2].as_ptr(),
                        floats.add(i * 4),
                        4,
                    );
                }
                up_points.Unmap(0, None);

                let heap: ID3D12DescriptorHeap = harness
                    .device
                    .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                        Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                        NumDescriptors: 2,
                        Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                        ..Default::default()
                    })
                    .unwrap();
                let step = harness
                    .device
                    .GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV)
                    as usize;
                let cpu0 = heap.GetCPUDescriptorHandleForHeapStart();
                let cpu1 = D3D12_CPU_DESCRIPTOR_HANDLE {
                    ptr: cpu0.ptr + step,
                };
                harness.device.CreateShaderResourceView(&depth, None, cpu0);
                harness.device.CreateUnorderedAccessView(
                    &light,
                    None::<&ID3D12Resource>,
                    None,
                    cpu1,
                );
                let gpu0 = heap.GetGPUDescriptorHandleForHeapStart();
                let gpu1 = D3D12_GPU_DESCRIPTOR_HANDLE {
                    ptr: gpu0.ptr + step as u64,
                };

                let placed = |resource: &ID3D12Resource, format| D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(resource),
                    Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                        PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                            Offset: 0,
                            Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                                Format: format,
                                Width: 12,
                                Height: 1,
                                Depth: 1,
                                RowPitch: 256,
                            },
                        },
                    },
                };
                let sub = |resource: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(resource),
                    Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                        SubresourceIndex: 0,
                    },
                };

                // Upload depth, cells, and points once.
                harness.list.CopyTextureRegion(
                    &sub(&depth),
                    0,
                    0,
                    0,
                    &placed(&up_depth, DXGI_FORMAT_R32_FLOAT),
                    None,
                );
                harness.list.CopyBufferRegion(&pass.cells, 0, &up_cells, 0, CELL_BYTES);
                harness.list.CopyBufferRegion(&pass.points, 0, &up_points, 0, POINT_BYTES);
                harness.list.ResourceBarrier(&[
                    transition(
                        &depth,
                        D3D12_RESOURCE_STATE_COPY_DEST,
                        D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                    ),
                    transition(
                        &pass.cells,
                        D3D12_RESOURCE_STATE_COPY_DEST,
                        D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                    ),
                    transition(
                        &pass.points,
                        D3D12_RESOURCE_STATE_COPY_DEST,
                        D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                    ),
                ]);
                harness.submit_and_wait();

                for scrub_on in [false, true] {
                    let list = &harness.list;
                    list.CopyTextureRegion(
                        &sub(&light),
                        0,
                        0,
                        0,
                        &placed(&up_light, DXGI_FORMAT_R32_UINT),
                        None,
                    );
                    list.ResourceBarrier(&[transition(
                        &light,
                        D3D12_RESOURCE_STATE_COPY_DEST,
                        D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                    )]);

                    // RS: RootConstants(13, b0), SRV(t0)=depth, UAV(u0)=light, UAV(u1)=cells, UAV(u2)=points.
                    let mut words = [0u32; 13];
                    words[0] = 1.0f32.to_bits(); // level
                    words[1] = 0.0f32.to_bits(); // constant
                    words[2] = 0.0f32.to_bits(); // strength
                    words[3] = 0.6f32.to_bits(); // radius
                    words[4] = 0.1f32.to_bits(); // near
                    words[5] = 0.45f32.to_bits(); // tan_y
                    words[6] = 12; // width
                    words[7] = 1; // height
                    words[8] = 0.04f32.to_bits(); // follow
                    words[9] = 4.0f32.to_bits(); // most
                    words[10] = 0.0f32.to_bits(); // air
                    words[11] = 0.0f32.to_bits(); // once
                    words[12] = u32::from(scrub_on); // chroma_scrub

                    list.SetDescriptorHeaps(&[Some(heap.clone())]);
                    list.SetComputeRootSignature(&pass.root);
                    list.SetPipelineState(&pass.raise);
                    list.SetComputeRoot32BitConstants(0, 13, words.as_ptr().cast(), 0);
                    list.SetComputeRootDescriptorTable(1, gpu0);
                    list.SetComputeRootDescriptorTable(2, gpu1);
                    list.SetComputeRootUnorderedAccessView(3, pass.cells.GetGPUVirtualAddress());
                    list.SetComputeRootUnorderedAccessView(4, pass.points.GetGPUVirtualAddress());
                    list.Dispatch(2, 1, 1);

                    list.ResourceBarrier(&[transition(
                        &light,
                        D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                        D3D12_RESOURCE_STATE_COPY_SOURCE,
                    )]);
                    list.CopyTextureRegion(
                        &placed(&readback, DXGI_FORMAT_R32_UINT),
                        0,
                        0,
                        0,
                        &sub(&light),
                        None,
                    );
                    list.ResourceBarrier(&[transition(
                        &light,
                        D3D12_RESOURCE_STATE_COPY_SOURCE,
                        D3D12_RESOURCE_STATE_COPY_DEST,
                    )]);
                    harness.submit_and_wait();

                    readback.Map(0, None, Some(&mut ptr)).unwrap();
                    let got = std::slice::from_raw_parts(ptr.cast::<u32>(), 12);
                    for (i, &(name, input_rgb, scrub_off, scrub_when_on)) in
                        inputs.iter().enumerate()
                    {
                        let out_rgb = unpack_rgb9e5(got[i]);
                        let should_scrub = if scrub_on { scrub_when_on } else { scrub_off };
                        let want = if should_scrub {
                            [0.2, 0.2, 0.2]
                        } else {
                            input_rgb.map(|c| c.max(0.2))
                        };
                        for ch in 0..3 {
                            assert!(
                                (out_rgb[ch] - want[ch]).abs() < 0.015,
                                "{label} scrub={scrub_on} pixel {i} ({name}) ch {ch}: got {out_rgb:?}, want {want:?}"
                            );
                        }
                    }
                    readback.Unmap(0, None);
                }

                if let Ok(queue) = harness.device.cast::<ID3D12InfoQueue>() {
                    let mut severities = [
                        D3D12_MESSAGE_SEVERITY_CORRUPTION,
                        D3D12_MESSAGE_SEVERITY_ERROR,
                    ];
                    let filter = D3D12_INFO_QUEUE_FILTER {
                        AllowList: D3D12_INFO_QUEUE_FILTER_DESC {
                            NumSeverities: severities.len() as u32,
                            pSeverityList: severities.as_mut_ptr(),
                            ..Default::default()
                        },
                        ..Default::default()
                    };
                    queue.PushRetrievalFilter(&filter).unwrap();
                    assert_eq!(
                        queue.GetNumStoredMessagesAllowedByRetrievalFilter(),
                        0,
                        "{label}: D3D12 debug layer errors"
                    );
                    queue.PopRetrievalFilter();
                } else {
                    assert!(
                        !debug,
                        "{label}: expected D3D12 info queue under VICTORY_D3D12_DEBUG=1"
                    );
                }
            }
            ran += 1;
        }
        assert!(ran > 0, "no D3D12 device available for ambient chroma test");
    }
}
