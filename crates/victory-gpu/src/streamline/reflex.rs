//! NVIDIA Reflex through Streamline as an option of its own: `VICTORY_REFLEX`
//! = `off` | `on` | `boost` (F1 > NVIDIA REFLEX (RESTART)).
//!
//! Until 2026-11-29 Reflex was loaded only with DLSS Frame Generation, set to
//! low latency only while frame generation was on, and `slReflexSleep` was
//! never called: the PC latency (PCL) markers all sat at our present. The
//! Streamline 2.14.16 guides (`docs/ProgrammingGuideReflex.md` 4.0 and 5.0,
//! `docs/ProgrammingGuidePCL.md` 3.0) ask for three things this module does:
//! `slReflexSetOptions` at least once (also with the mode off), `slReflexSleep`
//! once a frame "where the application should sleep" (the Reflex SDK: right
//! before the frame's simulation, so its input is read as late as possible),
//! and every marker of a frame sent with that frame's token, whatever the mode.
//!
//! Unset, `VICTORY_REFLEX` keeps the old behaviour: low latency while DLSS
//! Frame Generation is on, off otherwise, and Streamline is not loaded for
//! Reflex alone. `on` and `boost` load Streamline with Reflex and PCL also
//! without frame generation (and without DLSS). Frame generation needs
//! Reflex: with it on, `off` is raised to low latency, and the log says so.
//! Only `boost` stays as it is with frame generation.
//!
//! Where a frame of the title begins. The title is an Xbox executable and
//! paces itself through the console's frame pipeline: it waits for the
//! frame-origin event (`WaitFrameEventX`, [`crate::frame::wait`]), which
//! hands out the token of the frame it is about to simulate, and passes that
//! token back in the first field of the planes it presents (`queue::Plane`,
//! `PresentX`). That origin wait is the console's own "next frame of the game
//! logic starts here" and the only one we can see: the title's simulation and
//! its command lists are interleaved in its own code between the two. So:
//!
//! - origin wait ended, token `F` handed out ([`frame_begins`], title thread):
//!   `slReflexSleep(F)`, then `eSimulationStart(F)`. The sleep is after our own
//!   frame clock (`VICTORY_FRAME_INTERVAL_*`) and before the title gets the
//!   token, so it is the last thing before the frame's simulation.
//! - the title's `PresentX` of the planes with token `F` begins
//!   ([`title_presents`], title thread): `eSimulationEnd(F)` and
//!   `eRenderSubmitStart(F)`. shortcut: the title's simulation and its own
//!   submissions are one span to us (origin to PresentX); render submit is
//!   ours, from its PresentX to the host present.
//! - our host present of that frame ([`super::present_begins`], the line's
//!   thread with `VICTORY_THIN`/`VICTORY_ASYNC_SUBMIT`, else inside the
//!   title's PresentX): `eRenderSubmitEnd(F)` and `ePresentStart(F)` right
//!   before the swap chain's Present, `ePresentEnd(F)` right after it
//!   ([`super::present_ends`]).
//!
//! The token is the origin wait's frame number, carried from the title's
//! PresentX to the host present by the present count ([`latency_frame`]),
//! and every marker and the sleep ask Streamline for it anew by that number
//! (`slGetNewFrameToken` with the index) instead of keeping its pointer.
//! A plane whose token is 0 (no origin wait seen) falls back to the present
//! count, logged once; `victory check`'s presents, which have no title,
//! keep the old markers all at the present.
//!
//! What is not proven: that this lowers the latency in the game. Nothing here
//! was run against the title; the placement follows the guides and the
//! console's frame pipeline, and the per-second line ([`line`]) says what the
//! calls returned.

use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering::*};

use super::{FUNCTIONS, Functions, SL, abi, frame_token};

/// `VICTORY_REFLEX`: what was asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reflex {
    /// Unset: low latency while DLSS Frame Generation is on, else off.
    #[default]
    Auto,
    Off,
    On,
    Boost,
}

impl Reflex {
    /// `off` (or `0`), `on` (or `1`), `boost`, in any case; unset or empty, [`Reflex::Auto`].
    pub fn parse(value: Option<&str>) -> Result<Self, String> {
        let Some(value) = value.map(str::trim).filter(|v| !v.is_empty()) else { return Ok(Reflex::Auto) };
        match value.to_ascii_lowercase().as_str() {
            "off" | "0" => Ok(Reflex::Off),
            "on" | "1" => Ok(Reflex::On),
            "boost" => Ok(Reflex::Boost),
            _ => Err(format!("VICTORY_REFLEX={value}: not one of off, on, boost")),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Reflex::Auto => "auto (with frame generation)",
            Reflex::Off => "off",
            Reflex::On => "on",
            Reflex::Boost => "on + boost",
        }
    }

    /// Whether Streamline is loaded with Reflex and PCL without frame generation.
    pub fn loads_alone(self) -> bool {
        matches!(self, Reflex::On | Reflex::Boost)
    }

    /// The `sl::ReflexMode` to set with DLSS Frame Generation on or off, and
    /// whether `off` was raised to low latency for frame generation.
    pub fn mode(self, framegen: bool) -> (u32, bool) {
        match self {
            Reflex::Boost => (abi::REFLEX_LOW_LATENCY_WITH_BOOST, false),
            Reflex::On => (abi::REFLEX_LOW_LATENCY, false),
            Reflex::Off if framegen => (abi::REFLEX_LOW_LATENCY, true),
            Reflex::Auto if framegen => (abi::REFLEX_LOW_LATENCY, false),
            Reflex::Off | Reflex::Auto => (abi::REFLEX_OFF, false),
        }
    }
}

/// `sl::ReflexMode`'s name.
pub(super) fn mode_name(mode: u32) -> &'static str {
    match mode {
        abi::REFLEX_OFF => "off",
        abi::REFLEX_LOW_LATENCY => "on",
        abi::REFLEX_LOW_LATENCY_WITH_BOOST => "on + boost",
        _ => "?",
    }
}

/// No mode set yet.
const NONE: u32 = u32::MAX;
/// The mode last set, and what `slReflexSetOptions` answered.
static MODE: AtomicU32 = AtomicU32::new(NONE);
static OPTIONS_CODE: AtomicI32 = AtomicI32::new(0);
/// Since the last line: sleeps, failed ones, microseconds slept; and markers, failed ones.
static SLEEPS: AtomicU64 = AtomicU64::new(0);
static SLEEPS_FAILED: AtomicU64 = AtomicU64::new(0);
static SLEPT_US: AtomicU64 = AtomicU64::new(0);
static MARKS: AtomicU64 = AtomicU64::new(0);
static MARKS_FAILED: AtomicU64 = AtomicU64::new(0);
/// The last failure's code (0: none since the start).
static SLEEP_CODE: AtomicI32 = AtomicI32::new(0);
static MARK_CODE: AtomicI32 = AtomicI32::new(0);
/// The frame [`frame_begins`] last began (0: none yet).
static BEGUN: AtomicU64 = AtomicU64::new(0);

/// `slReflexSetOptions` with `mode` (no frame limit, no hot key, the default
/// thread: the header says most integrations leave those unset). The caller
/// holds [`super::calls`]: the call is not thread safe.
pub(super) fn set_mode(functions: &Functions, mode: u32, why: &str) -> Option<i32> {
    let set = functions.reflex_set_options?;
    let options = abi::ReflexOptions {
        base: abi::BaseStructure::new(abi::REFLEX_OPTIONS, 1),
        mode,
        frame_limit_us: 0,
        use_markers_to_optimize: false,
        virtual_key: 0,
        id_thread: 0,
    };
    // SAFETY: filled options of the header's layout (`abi`'s checks), alive through the call.
    let code = unsafe { set(&options) };
    MODE.store(mode, Relaxed);
    OPTIONS_CODE.store(code, Relaxed);
    if code == abi::RESULT_OK {
        tracing::info!(mode = mode_name(mode), code, "Streamline: Reflex set ({why})");
    } else {
        tracing::warn!(mode = mode_name(mode), code, result = abi::result_name(code), "Streamline: slReflexSetOptions failed ({why})");
    }
    Some(code)
}

/// A PCL marker for frame `frame`, its token asked for anew.
pub(super) fn mark(functions: &Functions, marker: u32, frame: u32) {
    let (Some(set), Some(sl)) = (functions.pcl_set_marker, SL.get()) else { return };
    let Some(token) = frame_token(sl, frame) else {
        MARKS_FAILED.fetch_add(1, Relaxed);
        return;
    };
    // SAFETY: a marker of `sl::PCLMarker` and a token Streamline just gave.
    let code = unsafe { set(marker, token) };
    MARKS.fetch_add(1, Relaxed);
    if code != abi::RESULT_OK {
        MARKS_FAILED.fetch_add(1, Relaxed);
        MARK_CODE.store(code, Relaxed);
    }
}

/// Whether the title's side sends markers (PCL is in): with it, the present
/// sends only its own.
fn markers(functions: &Functions) -> bool {
    functions.pcl_set_marker.is_some()
}

/// The title's frame-origin wait handed out frame `frame` (on the title's
/// thread, before the title sees the token): Reflex sleeps here, then the
/// frame's simulation starts.
pub(crate) fn frame_begins(frame: u64) {
    let (Some(functions), Some(sl)) = (FUNCTIONS.get(), SL.get()) else { return };
    if functions.reflex_sleep.is_none() && !markers(functions) {
        return;
    }
    let id = frame as u32;
    if let Some(sleep) = functions.reflex_sleep {
        match frame_token(sl, id) {
            Some(token) => {
                let began = std::time::Instant::now();
                // SAFETY: a token Streamline just gave; the call is thread safe (`sl_reflex.h`).
                let code = unsafe { sleep(token) };
                SLEPT_US.fetch_add(began.elapsed().as_micros() as u64, Relaxed);
                SLEEPS.fetch_add(1, Relaxed);
                if code != abi::RESULT_OK {
                    SLEEPS_FAILED.fetch_add(1, Relaxed);
                    SLEEP_CODE.store(code, Relaxed);
                }
            }
            None => {
                SLEEPS_FAILED.fetch_add(1, Relaxed);
            }
        }
    }
    mark(functions, abi::SIMULATION_START, id);
    BEGUN.fetch_max(frame, Relaxed);
}

/// Title presents by their number (`queue::presented`): the latency frame
/// each belongs to, with [`MARKED`] set when the title's side sent its
/// markers. 64 presents back is far more than the line holds.
const KEPT: usize = 64;
const MARKED: u64 = 1 << 63;
static PRESENT_OF: [AtomicU64; KEPT] = [const { AtomicU64::new(0) }; KEPT];
static FRAME_OF: [AtomicU64; KEPT] = [const { AtomicU64::new(0) }; KEPT];

/// The latency frame of a present: the title's plane token, or the present's
/// number where the token is 0.
fn frame_of(present: u64, token: u64) -> u64 {
    if token != 0 { token } else { present }
}

/// The title's PresentX of its present `present` begins, its planes carrying
/// the frame token `token` (on the title's thread): the frame's simulation
/// ends and its render submission begins.
pub(crate) fn title_presents(present: u64, token: u64) {
    let Some(functions) = FUNCTIONS.get() else { return };
    if !markers(functions) {
        return;
    }
    if token == 0 {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::warn!(present, "Reflex: the title presented a plane without a frame token; its markers use the present's number");
        }
    }
    let frame = frame_of(present, token);
    let id = frame as u32;
    // A frame begun on no origin wait we saw (none, or before Streamline's device): it starts here.
    if token == 0 || token > BEGUN.load(Relaxed) {
        mark(functions, abi::SIMULATION_START, id);
    }
    mark(functions, abi::SIMULATION_END, id);
    mark(functions, abi::RENDER_SUBMIT_START, id);
    let slot = present as usize % KEPT;
    FRAME_OF[slot].store(frame | MARKED, Relaxed);
    PRESENT_OF[slot].store(present, Release);
}

/// The latency frame of present `present` and whether the title's side
/// marked its start; a present no title made (`victory check`): its own
/// number, unmarked.
pub(super) fn latency_frame(present: u64) -> (u32, bool) {
    let slot = present as usize % KEPT;
    if PRESENT_OF[slot].load(Acquire) == present && present != 0 {
        let frame = FRAME_OF[slot].load(Relaxed);
        if PRESENT_OF[slot].load(Acquire) == present {
            return ((frame & !MARKED) as u32, frame & MARKED != 0);
        }
    }
    (present as u32, false)
}

/// For the per-second statistics line: the mode Reflex is in and what its
/// calls answered, when Streamline has Reflex or PCL in.
pub(super) fn line(frames: f64) {
    let Some(functions) = FUNCTIONS.get() else { return };
    if functions.reflex_set_options.is_none() && functions.reflex_sleep.is_none() && !markers(functions) {
        return;
    }
    let [sleeps, failed, slept, marks, marks_failed] =
        [&SLEEPS, &SLEEPS_FAILED, &SLEPT_US, &MARKS, &MARKS_FAILED].map(|c| c.swap(0, Relaxed));
    let mode = MODE.load(Relaxed);
    let code = OPTIONS_CODE.load(Relaxed);
    tracing::info!(
        "Reflex: {}{}; slReflexSleep {} ({sleeps} calls, {failed} failed{}, {:.2} ms a frame asleep); PCL markers {} ({marks} sent, {marks_failed} failed{})",
        if mode == NONE { "mode never set" } else { mode_name(mode) },
        if mode != NONE && code != abi::RESULT_OK { format!(" (slReflexSetOptions {}, {code})", abi::result_name(code)) } else { String::new() },
        if functions.reflex_sleep.is_some() { "called once a frame" } else { "not available, not called" },
        last_code(failed, &SLEEP_CODE),
        slept as f64 / 1000.0 / frames.max(1.0),
        if markers(functions) { "on" } else { "not available" },
        last_code(marks_failed, &MARK_CODE),
    );
}

fn last_code(failed: u64, code: &AtomicI32) -> String {
    let code = code.load(Relaxed);
    if failed == 0 || code == 0 { String::new() } else { format!(", the last {} ({code})", abi::result_name(code)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_switch_reads_off_on_and_boost_and_unset_is_auto() {
        assert_eq!(Reflex::parse(None), Ok(Reflex::Auto));
        assert_eq!(Reflex::parse(Some("")), Ok(Reflex::Auto));
        assert_eq!(Reflex::parse(Some("  ")), Ok(Reflex::Auto));
        for (value, reflex) in [
            ("off", Reflex::Off),
            ("OFF", Reflex::Off),
            ("0", Reflex::Off),
            ("on", Reflex::On),
            (" On ", Reflex::On),
            ("1", Reflex::On),
            ("boost", Reflex::Boost),
            ("Boost", Reflex::Boost),
        ] {
            assert_eq!(Reflex::parse(Some(value)), Ok(reflex), "{value:?}");
        }
        for value in ["auto", "2", "low", "on+boost", "yes"] {
            assert!(Reflex::parse(Some(value)).is_err(), "{value:?}");
        }
    }

    #[test]
    fn only_on_and_boost_load_streamline_without_frame_generation() {
        assert!(!Reflex::Auto.loads_alone());
        assert!(!Reflex::Off.loads_alone());
        assert!(Reflex::On.loads_alone());
        assert!(Reflex::Boost.loads_alone());
    }

    #[test]
    fn frame_generation_never_runs_with_reflex_off() {
        use abi::{REFLEX_LOW_LATENCY as ON, REFLEX_LOW_LATENCY_WITH_BOOST as BOOST, REFLEX_OFF as OFF};
        assert_eq!(Reflex::Auto.mode(false), (OFF, false));
        assert_eq!(Reflex::Auto.mode(true), (ON, false));
        assert_eq!(Reflex::Off.mode(false), (OFF, false));
        assert_eq!(Reflex::Off.mode(true), (ON, true));
        assert_eq!(Reflex::On.mode(false), (ON, false));
        assert_eq!(Reflex::On.mode(true), (ON, false));
        assert_eq!(Reflex::Boost.mode(false), (BOOST, false));
        assert_eq!(Reflex::Boost.mode(true), (BOOST, false));
        for reflex in [Reflex::Auto, Reflex::Off, Reflex::On, Reflex::Boost] {
            assert_ne!(reflex.mode(true).0, OFF, "{reflex:?}");
        }
    }

    #[test]
    fn a_present_carries_its_planes_token_and_falls_back_to_its_number() {
        assert_eq!(frame_of(7, 41), 41);
        assert_eq!(frame_of(7, 0), 7);
        // Not recorded (no title, as in `victory check`): its own number, unmarked.
        assert_eq!(latency_frame(1_000_003), (1_000_003, false));
        let slot = 1_000_005 % KEPT;
        FRAME_OF[slot].store(900 | MARKED, Relaxed);
        PRESENT_OF[slot].store(1_000_005, Release);
        assert_eq!(latency_frame(1_000_005), (900, true));
        // The slot taken by a later present: the earlier one is not found there.
        assert_eq!(latency_frame(1_000_005 - KEPT as u64), ((1_000_005 - KEPT) as u32, false));
    }
}
