//! The Accept's guard: VIctory's look at what the game's Settings menu hands
//! its SetSettings, before the settings service sees it
//! (`apps/victory/src/pc_settings.rs`). Two paths hand it something, and a
//! cave before each calls here: Accept builds an object from the current
//! settings and the working copy (its GUARD cave calls
//! [`victory_settings_accept`]), and the menu's apply hands the working copy
//! itself — the menu's close does so whenever the copy still differs from the
//! current settings (its cave calls [`victory_settings_apply`]).
//!
//! Accept copies the menu's working copy's video settings — the settings
//! collection `crate::display_settings` reads, the object's
//! `+0x450..+0x668`, [`RANGE`] bytes — over the object it built from the
//! current settings. The guard works on that range of three objects: the
//! working copy, the current settings (what the object held before the copy)
//! and the object itself. It:
//!
//! - puts the stock Graphics tab's rows back as the current settings have
//!   them, at every output ([`GRAPHICS_ROWS`], [`ADVANCED_ROWS`]), and
//!   records the changes for the next start ([`crate::stock_rows`], where
//!   the rows and their kept choices are described): the reset is
//!   triggered by the title's settings-change detector (vSync,
//!   refreshRate, tripleBuffered, outputIndex, resolution and graphics
//!   fields); 2 of 3 observed resets at 3840x2160 output hung, both
//!   same-size; the hang's own cause is not identified, and #2862 reports
//!   an out-of-memory crash when a stock Graphics change is confirmed. The
//!   rows apply live only with `VICTORY_LIVE_RESETS=1` ([`live_resets`]),
//!   which also has the Resolution row and the scene rows change the
//!   output and the scene live: then the stock rows go through below
//!   3840x2160, and at 3840x2160 too with `VICTORY_STOCK_GRAPHICS_4K=1`,
//!   and nothing is recorded;
//! - never hands SetSettings a render-scaling row ([`SCALING_MODE`]) drawing
//!   a scene past 2560x1440 pixels at the output ([`scene`]): such a scene
//!   needs the render-target heap past its stock size, which is committed at
//!   start. A changed row is put back; the value the settings keep, where a
//!   new output outgrows it, is set to the stock 2/3 ([`fitting`]).
//!
//! The collection is three of the title's settings structs one after the
//! other. The retail build's structure descriptors give every member's
//! offset in it (each struct: its vtable, a base u32, its members from
//! `+0x10`):
//!
//! | range              | what                                                        |
//! |--------------------|-------------------------------------------------------------|
//! | `+0x10..+0x90`     | the graphics struct: the console's Display rows at          |
//! |                    | `+0x20..+0x44`, the Graphics tab's 19 rows at              |
//! |                    | `+0x44..+0x90`                                              |
//! | `+0x90..+0x1D8`    | the advanced graphics struct: its 80 members at            |
//! |                    | `+0xA0..+0x1D4`, scalingMode at `+0x144`                   |
//! | `+0x1D8..+0x218`   | the video struct: uiOverlay, uiResolution, adapterIndex,    |
//! |                    | outputIndex, refreshRate, resolutionFullscreen,            |
//! |                    | tripleBuffered, frameRateLimit, vSync                      |
//!
//! The video struct is `display_settings`' table (and the two legacy UI
//! members before adapterIndex); the apply (`0x22434A0`) reads the members
//! where the descriptors put them.

use std::ops::Range;
use std::sync::{LazyLock, Once, OnceLock};

/// Where the video settings start in a settings object: the collection
/// `display_settings` reads is the current settings', from here.
pub const VIDEO: usize = 0x450;

/// The bytes the ACCEPT cave copies: the collection, whole.
pub const RANGE: usize = 0x218;

/// The members of the three structs, each range as the title's copy
/// constructors copy it: what [`changed`] compares. The rest of the range
/// is each struct's head (its vtable and base u32) or padding the
/// constructors leave alone, which no row changes.
const MEMBERS: &[Range<usize>] = &[0x20..0x90, 0xa0..0x1d4, 0x1e8..0x218];

/// The Graphics tab's rows in the collection (`+0x44..+0x90`): the graphics
/// struct's members 9..=27, from ambientLightingQuality to waterQuality.
/// The struct's first nine members (`+0x20..+0x44`) are the console's
/// Display rows, which go through as they did.
pub const GRAPHICS_ROWS: Range<usize> = 0x44..0x90;

/// The Advanced Graphics struct's members in the collection (`+0xA0..+0x1D4`).
pub const ADVANCED_ROWS: Range<usize> = 0xa0..0x1d4;

/// The render-scaling row, scalingMode (name hash `0x56D25A85`), in the
/// collection: the Advanced Graphics struct's `+0xB4`, a u32 naming one of
/// [`RATIOS`].
pub const SCALING_MODE: usize = 0x144;

/// scalingMode's values 1..=15 as the scene's share of the output's sides,
/// (numerator, denominator): the title's own table (`0x3E3FBF0`: the
/// numerators at `0x655BC78`, the denominators at `0x655BCB4`). Value 0, and
/// any past 15, is 1:1.
const RATIOS: [(u32, u32); 15] = [
    (1, 2),
    (2, 3),
    (3, 4),
    (4, 5),
    (5, 6),
    (7, 8),
    (9, 10),
    (11, 12),
    (14, 15),
    (29, 30),
    (5, 4),
    (3, 2),
    (7, 4),
    (2, 1),
    (5, 2),
];

/// The most pixels a scene may have: 2560x1440's, the stock Series X scene,
/// the largest known to fit the render-target heap.
const SCENE_LIMIT: (u32, u32) = (2560, 1440);

/// The output the stock Graphics rows do not apply at live.
const STOCK_OUTPUT: (u32, u32) = (3840, 2160);

/// What is put back: the two stock blocks.
const STOCK_BLOCKS: [Range<usize>; 2] = [GRAPHICS_ROWS, ADVANCED_ROWS];

/// The render-scaling row's u32.
const SCALING_FIELD: Range<usize> = SCALING_MODE..SCALING_MODE + 4;

/// scalingMode's stock value, 2/3: the Series X scene, 2560x1440 at the
/// 3840x2160 output.
const STOCK_MODE: u32 = 2;

/// scalingMode's smallest scene, 1/2: what is set where nothing fits.
const SMALLEST_MODE: u32 = 1;

/// `VICTORY_STOCK_GRAPHICS_4K=1`: the stock Graphics rows apply at a
/// 3840x2160 output too, for the same-size reset's live gate.
static THROUGH_4K: LazyLock<bool> =
    LazyLock::new(|| std::env::var("VICTORY_STOCK_GRAPHICS_4K").is_ok_and(|v| v.trim() == "1"));

/// `VICTORY_LIVE_RESETS=1`: the one switch for every live device reset.
/// The Resolution row changes the output live, the scene rows (DLSS
/// Quality, Series S Render Resolution, Series X Picture's 1080p to 1440p)
/// change the scene live, and the stock Graphics rows go through SetSettings
/// as the title applies them, below 3840x2160 and, with
/// `VICTORY_STOCK_GRAPHICS_4K=1`, there too. Experimental and off by
/// default: that reset hung in game. Without it every one of them is kept
/// for the next start — the stock rows by [`crate::stock_rows`], the others
/// by `pc_rows` — and none is applied live.
pub fn live_resets() -> bool {
    static LIVE_RESETS: LazyLock<bool> = LazyLock::new(|| std::env::var("VICTORY_LIVE_RESETS").is_ok_and(|v| v.trim() == "1"));
    *LIVE_RESETS
}

/// The scene rows' live apply, registered by `apps/victory`'s `pc_settings`
/// once its image patches are in: called on the title's UI thread before
/// SetSettings on both paths (Accept's object and the menu's apply), with
/// `applied` what SetSettings is handed, `current` the current settings and
/// `working` the menu's working copy — settings objects, the collection at
/// `+VIDEO`. It writes what a live scene change needs into `applied` (the
/// outputIndex toggle that makes the title's change detector reset the
/// device same-size) and into the image, and — `applied` being Accept's
/// object, not `working` — the same toggle into `working`, so the close's
/// apply finds the two equal and the detector does not reset a second
/// time.
static SCENE_APPLY: OnceLock<unsafe fn(*mut u8, *const u8, *mut u8)> = OnceLock::new();

/// Registers the scene rows' live apply ([`SCENE_APPLY`]); the first
/// registration stands.
pub fn set_scene_apply(apply: unsafe fn(*mut u8, *const u8, *mut u8)) {
    let _ = SCENE_APPLY.set(apply);
}

/// The share of the output scalingMode `mode` names ([`RATIOS`]); 1:1 for
/// value 0 and any past 15.
pub fn ratio(mode: u32) -> (u32, u32) {
    RATIOS.get(mode.wrapping_sub(1) as usize).copied().unwrap_or((1, 1))
}

/// The scene scalingMode `mode` draws at an output of `output`: each side
/// `output * numerator / denominator` in whole pixels, as the title sizes it
/// (`0x1DE4030`).
pub fn scene(output: (u32, u32), mode: u32) -> (u32, u32) {
    let (num, den) = ratio(mode);
    (output.0 * num / den, output.1 * num / den)
}

/// `scene`'s pixels.
fn pixels(scene: (u32, u32)) -> u64 {
    u64::from(scene.0) * u64::from(scene.1)
}

/// Whether `scene` has more pixels than 2560x1440.
pub fn too_large(scene: (u32, u32)) -> bool {
    pixels(scene) > pixels(SCENE_LIMIT)
}

/// The scalingMode set in place of one that does not fit `output` (its
/// [`scene`] past 2560x1440): the stock 2/3 where it fits, else the value
/// whose scene has the most pixels within 2560x1440, else 1/2, the smallest
/// scene there is.
pub fn fitting(output: (u32, u32)) -> u32 {
    let fits = |mode: u32| !too_large(scene(output, mode));
    if fits(STOCK_MODE) {
        return STOCK_MODE;
    }
    (0..=RATIOS.len() as u32)
        .filter(|&mode| fits(mode))
        .max_by_key(|&mode| pixels(scene(output, mode)))
        .unwrap_or(SMALLEST_MODE)
}

/// The scalingMode a start applies for one kept as `mode`, with `output` the
/// output the session runs at: `mode`, unless its [`scene`] at `output` is
/// past 2560x1440, when it is [`fitting`] — [`guard`]'s rule for the row as
/// the settings hold it. The render-scaling row is the only stock member the
/// output limits: the guard's other rules put the two stock blocks back
/// whole, or keep a live change of this row from SetSettings.
pub fn start_mode(output: (u32, u32), mode: u32) -> u32 {
    if too_large(scene(output, mode)) {
        fitting(output)
    } else {
        mode
    }
}

/// One u32 of the collection the working copy changes: where it is in the
/// collection ([`RANGE`]), what the current settings hold and what the
/// working copy does. A u32 holding two bools (two 1-byte members side by
/// side) is one field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Changed {
    /// The u32's offset in the collection.
    pub offset: usize,
    /// The current settings' value.
    pub old: u32,
    /// The working copy's.
    pub new: u32,
}

/// The u32 at `at` in `bytes`, whatever its alignment.
fn u32_at(bytes: &[u8; RANGE], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

/// The u32s of the members ([`MEMBERS`]) where `working` differs from
/// `current`, in offset order.
pub fn changed(working: &[u8; RANGE], current: &[u8; RANGE]) -> Vec<Changed> {
    MEMBERS
        .iter()
        .flat_map(|range| range.clone().step_by(4))
        .filter_map(|at| {
            let (old, new) = (u32_at(current, at), u32_at(working, at));
            (old != new).then_some(Changed { offset: at, old, new })
        })
        .collect()
}

/// The member at `offset` among the fields `display_settings` names (its
/// table, the two legacy UI members beside them) and scalingMode, for the
/// log; None for any other.
pub fn field(offset: usize) -> Option<&'static str> {
    match offset {
        0x144 => Some("scalingMode"),
        0x1e8 => Some("uiOverlay"),
        0x1ec | 0x1f0 => Some("uiResolution"),
        0x1f4 => Some("adapterIndex"),
        0x1f8 => Some("outputIndex"),
        0x1fc | 0x200 => Some("refreshRate"),
        0x204 | 0x208 => Some("resolutionFullscreen"),
        0x20c => Some("tripleBuffered"),
        0x210 => Some("frameRateLimit"),
        0x214 => Some("vSync"),
        _ => None,
    }
}

/// The render-scaling row put back: the share it asked for, and the scene
/// that made the guard refuse it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scaling {
    /// Its [`ratio`].
    pub ratio: (u32, u32),
    /// Its [`scene`] at the output.
    pub scene: (u32, u32),
}

/// The render-scaling row set by VIctory, the menu's change absent or put
/// back: the share the output made too large, and the one put in its place
/// ([`fitting`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rescaled {
    /// The share that did not fit: its [`ratio`].
    pub from: (u32, u32),
    /// The share set: its [`ratio`].
    pub to: (u32, u32),
}

/// What [`guard`] found and did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Every field the working copy changes.
    pub changes: Vec<Changed>,
    /// Those among the Graphics tab's rows and the Advanced Graphics
    /// struct's members: the stock Graphics rows.
    pub graphics: Vec<Changed>,
    /// Whether [`Self::graphics`] were put back: the rule that keeps the
    /// stock rows from SetSettings.
    pub graphics_kept: bool,
    /// The render-scaling row put back, with the scene it asked for.
    pub scaling: Option<Scaling>,
    /// The render-scaling row set by VIctory, with the share the output
    /// made too large.
    pub rescaled: Option<Rescaled>,
}

/// Whether `offset` is in the stock Graphics rows.
fn is_graphics(offset: usize) -> bool {
    GRAPHICS_ROWS.contains(&offset) || ADVANCED_ROWS.contains(&offset)
}

/// The decision over the collection ([`RANGE`] bytes) of the working copy
/// (`working`), the current settings (`current`) and the object Accept hands
/// SetSettings (`applied`, its bytes the working copy's already):
/// [`changed`], then what goes back into `applied`. Without `live_resets`
/// the stock Graphics rows ([`STOCK_BLOCKS`]) go back to the current
/// settings' at every output; with it ([`live_resets`]) while `output` is
/// 3840x2160 they do too, unless `through_4k`, and else a changed
/// render-scaling row goes back when the scene it asks for at `output` is
/// past 2560x1440. Last, the row as the object then holds it — the current
/// settings' value, the menu not having changed it or its change put back —
/// is set to [`fitting`] where its scene at `output` is past 2560x1440. The
/// video struct always goes through. Pure.
pub fn guard(
    working: &[u8; RANGE],
    current: &[u8; RANGE],
    applied: &mut [u8; RANGE],
    output: (u32, u32),
    live_resets: bool,
    through_4k: bool,
) -> Report {
    let changes = changed(working, current);
    let graphics = changes.iter().copied().filter(|c| is_graphics(c.offset)).collect();
    let mut report = Report { changes, graphics, ..Report::default() };
    if !live_resets || (output == STOCK_OUTPUT && !through_4k) {
        for range in STOCK_BLOCKS {
            applied[range.clone()].copy_from_slice(&current[range]);
        }
        report.graphics_kept = true;
    } else {
        let mode = u32_at(working, SCALING_MODE);
        let scene = scene(output, mode);
        if mode != u32_at(current, SCALING_MODE) && too_large(scene) {
            applied[SCALING_FIELD.clone()].copy_from_slice(&current[SCALING_FIELD.clone()]);
            report.scaling = Some(Scaling { ratio: ratio(mode), scene });
        }
    }
    let kept = u32_at(applied, SCALING_MODE);
    if kept == u32_at(current, SCALING_MODE) && too_large(scene(output, kept)) {
        let set = fitting(output);
        applied[SCALING_FIELD].copy_from_slice(&set.to_le_bytes());
        report.rescaled = Some(Rescaled { from: ratio(kept), to: ratio(set) });
    }
    report
}

/// The collection of the settings object at `object` ([`VIDEO`]): its
/// members ([`MEMBERS`]), the rest zero.
///
/// # Safety
///
/// `object` is a settings object.
unsafe fn stage(object: *const u8) -> [u8; RANGE] {
    let mut range = [0; RANGE];
    for members in MEMBERS {
        // SAFETY: the caller's promise.
        unsafe {
            std::ptr::copy_nonoverlapping(
                object.add(VIDEO + members.start),
                range.as_mut_ptr().add(members.start),
                members.len(),
            );
        }
    }
    range
}

/// `changes` as the log lists them: `+0x44: 2 -> 1, +0x108: 0 -> 2`.
fn listed(changes: &[Changed]) -> String {
    changes
        .iter()
        .map(|c| format!("{:#x}: {:#x} -> {:#x}", c.offset, c.old, c.new))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A share as the log writes it: `2/3`.
fn share(ratio: (u32, u32)) -> String {
    format!("{}/{}", ratio.0, ratio.1)
}

/// Says what the guard found and did for `which` of the two paths: a line per
/// changed field, their count, then what was put back or set — the stock
/// Graphics rows, kept for the next start or (with `live_resets`, at a
/// 3840x2160 output only) not applied — or, with `VICTORY_STOCK_GRAPHICS_4K=1`
/// at a 3840x2160 output, that they went through, once.
fn log(report: &Report, output: (u32, u32), which: &'static str, live_resets: bool) {
    for Changed { offset, old, new } in &report.changes {
        let name = field(*offset).map_or(String::new(), |name| format!(" ({name})"));
        tracing::info!("settings rows: the working copy changes {offset:#x}{name}: {old:#x} -> {new:#x}");
    }
    let (w, h) = output;
    let count = report.changes.len();
    tracing::info!(
        count,
        "settings rows: {which} hands SetSettings {count} changed field(s) of the video settings at {w}x{h} output"
    );
    if report.graphics_kept {
        if !report.graphics.is_empty() {
            if live_resets {
                tracing::warn!(
                    "settings rows: stock Graphics changes are not applied at 3840x2160 output: {}",
                    listed(&report.graphics)
                );
            } else {
                tracing::warn!(
                    "settings rows: stock Graphics changes are not applied live (VICTORY_LIVE_RESETS=1 has them live): {}; \
                     they are kept for the next start",
                    listed(&report.graphics)
                );
            }
        }
    } else if !report.graphics.is_empty() && output == STOCK_OUTPUT {
        static NOTED: Once = Once::new();
        NOTED.call_once(|| {
            tracing::info!(
                "settings rows: VICTORY_STOCK_GRAPHICS_4K=1: stock Graphics changes are applied at 3840x2160 output"
            );
        });
    }
    if let Some(Scaling { ratio, scene: (sw, sh) }) = report.scaling {
        tracing::warn!(
            "settings rows: render scaling {} is not applied at {w}x{h} output: \
             its scene would be larger than 2560x1440 (render-target heap): {sw}x{sh}",
            share(ratio)
        );
    }
    if let Some(Rescaled { from, to }) = report.rescaled {
        tracing::warn!(
            "settings rows: render scaling {} set to {} at {w}x{h} output: \
             {} would be larger than 2560x1440 (render-target heap)",
            share(from),
            share(to),
            share(from)
        );
    }
}

/// The caves' call, on the title's UI thread, before SetSettings: `working`
/// is the menu's working copy (the controller's `+0x10`), `current` the
/// current settings, `applied` what SetSettings is handed — Accept's object,
/// its copied range already the working copy's, or the working copy itself —
/// and `output` the session's output, `w | h << 32`: the page's word on the
/// native output path or the scene rows' live apply, else `current`'s
/// resolutionFullscreen. The scene rows' live apply ([`SCENE_APPLY`],
/// `apps/victory`'s) runs first, on `applied` and `current` themselves, so
/// a scene change's outputIndex toggle is in `applied` before [`guard`]
/// reads the collections; [`guard`] then decides over the three
/// collections, what it puts back is written into `applied`, the stock rows
/// put back are recorded for the next start
/// ([`crate::stock_rows::record`]; without `live_resets`, and where a start
/// installed the keeper — with whether `applied` is `working` itself, the
/// menu's apply's path, which puts the copy back in place), and [`log`]
/// says what happened, naming `which`.
/// `live_resets` is `VICTORY_LIVE_RESETS`'s value and `through_4k`
/// `VICTORY_STOCK_GRAPHICS_4K`'s, parameters so the two paths can be
/// exercised without the process's environment.
///
/// # Safety
///
/// `working`, `current` and `applied` are settings objects, this thread's:
/// their members ([`MEMBERS`], from [`VIDEO`]) readable, and `applied`'s
/// [`GRAPHICS_ROWS`] and [`ADVANCED_ROWS`] writable.
unsafe fn guard_call(
    working: *const u8,
    current: *const u8,
    applied: *mut u8,
    output: u64,
    which: &'static str,
    live_resets: bool,
    through_4k: bool,
) {
    // The menu's apply hands SetSettings the working copy itself: its
    // put-backs go into it, in place.
    let in_place = applied == working.cast_mut();
    // SAFETY: the caller's promise.
    let (working_ptr, current_ptr) = (working as *mut u8, current);
    let (working, current) = unsafe { (stage(working), stage(current)) };
    // A scene change the rows made live first: it may write `applied`'s
    // outputIndex (the same-size reset's trigger) before the guard reads it.
    if let Some(apply) = SCENE_APPLY.get() {
        // SAFETY: the caller's promise, and `applied` is `working` or the
        // object Accept built, this thread's to write its video fields;
        // `current` is the settings object itself, not its staged view,
        // and `working`'s are writable too (`victory_settings_accept`'s
        // signature keeps it `const` for the read the stage makes).
        unsafe { apply(applied, current_ptr, working_ptr) };
    }
    let mut object = working;
    let output = (output as u32, (output >> 32) as u32);
    let report = guard(&working, &current, &mut object, output, live_resets, through_4k);
    if !live_resets {
        crate::stock_rows::record(&report.graphics, &working, in_place);
    }
    // What the guard put back, written into the object; nothing else of it
    // is touched.
    let put_back: &[Range<usize>] = if report.graphics_kept {
        &STOCK_BLOCKS
    } else if report.scaling.is_some() || report.rescaled.is_some() {
        std::slice::from_ref(&SCALING_FIELD)
    } else {
        &[]
    };
    for range in put_back {
        // SAFETY: the caller's promise; `applied` may be `working` itself
        // (the apply's in-place guard), so the ranges may overlap —
        // `ptr::copy` is what overlapping allows.
        unsafe {
            std::ptr::copy(
                object[range.clone()].as_ptr(),
                applied.add(VIDEO + range.start),
                range.len(),
            );
        }
    }
    log(&report, output, which, live_resets);
}

/// [`guard_call`] for Accept's object: the GUARD cave's call, before Accept's
/// SetSettings.
///
/// # Safety
///
/// As [`guard_call`]'s.
pub unsafe extern "win64" fn victory_settings_accept(
    working: *const u8,
    current: *const u8,
    applied: *mut u8,
    output: u64,
) {
    // SAFETY: the caller's promise.
    unsafe { guard_call(working, current, applied, output, "Accept", live_resets(), *THROUGH_4K) };
}

/// [`guard_call`] for the menu's apply, which hands SetSettings the working
/// copy itself: the guard's put-backs go into it, in place. The cave at the
/// apply's entry calls it.
///
/// # Safety
///
/// `working` and `current` are settings objects, this thread's: their members
/// ([`MEMBERS`], from [`VIDEO`]) readable, and `working`'s [`GRAPHICS_ROWS`]
/// and [`ADVANCED_ROWS`] writable.
pub unsafe extern "win64" fn victory_settings_apply(working: *mut u8, current: *const u8, output: u64) {
    // SAFETY: the caller's promise.
    unsafe { guard_call(working, current, working, output, "the menu's apply", live_resets(), *THROUGH_4K) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A collection whose member bytes are `seed` plus their offset, so
    /// every field tells where it is.
    fn collection(seed: u8) -> [u8; RANGE] {
        let mut range = [0; RANGE];
        for members in MEMBERS {
            for (at, byte) in range[members.clone()].iter_mut().enumerate() {
                *byte = seed.wrapping_add(at as u8);
            }
        }
        range
    }

    /// `value` as a u32 at `at`.
    fn put(range: &mut [u8; RANGE], at: usize, value: u32) {
        range[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }

    /// A settings object whose [`VIDEO`]..[`VIDEO + RANGE`] is
    /// [`collection`]'s, the rest `seed`.
    fn object(seed: u8) -> Vec<u8> {
        let mut object = vec![seed; VIDEO + RANGE];
        object[VIDEO..].copy_from_slice(&collection(seed));
        object
    }

    /// `output` as the caves pack it, `w | h << 32`.
    fn packed((w, h): (u32, u32)) -> u64 {
        u64::from(w) | u64::from(h) << 32
    }

    /// The stock rows' fields where `applied` differs from `current`.
    fn stock_changes(applied: &[u8; RANGE], current: &[u8; RANGE]) -> Vec<Changed> {
        changed(applied, current).into_iter().filter(|c| is_graphics(c.offset)).collect()
    }

    /// Every field the working copy changes is listed, in offset order, with
    /// what each side holds; the members' names are the display fields'.
    #[test]
    fn changed_fields_are_the_members_that_differ() {
        let current = collection(0x10);
        assert!(changed(&current, &current).is_empty());
        let mut working = current;
        put(&mut working, 0x44, 0x1122_3344);
        working[0xb1] ^= 0xff;
        put(&mut working, 0x144, 11);
        put(&mut working, 0x1fc, 120);
        put(&mut working, 0x204, 2560);
        working[0x20c] = 1;
        // The structs' heads and the padding the constructors leave alone are no field.
        working[0x1d4..0x1d8].fill(0xee);
        working[0x1e4..0x1e8].fill(0xee);
        assert_eq!(
            changed(&working, &current),
            [
                Changed { offset: 0x44, old: u32_at(&current, 0x44), new: 0x1122_3344 },
                Changed { offset: 0xb0, old: u32_at(&current, 0xb0), new: u32_at(&working, 0xb0) },
                Changed { offset: 0x144, old: u32_at(&current, 0x144), new: 11 },
                Changed { offset: 0x1fc, old: u32_at(&current, 0x1fc), new: 120 },
                Changed { offset: 0x204, old: u32_at(&current, 0x204), new: 2560 },
                Changed {
                    offset: 0x20c,
                    old: u32_at(&current, 0x20c),
                    new: u32_at(&working, 0x20c),
                },
            ]
        );
        for (offset, name) in [
            (0x1e8, "uiOverlay"),
            (0x1ec, "uiResolution"),
            (0x1f0, "uiResolution"),
            (0x1f4, "adapterIndex"),
            (0x1f8, "outputIndex"),
            (0x1fc, "refreshRate"),
            (0x200, "refreshRate"),
            (0x204, "resolutionFullscreen"),
            (0x208, "resolutionFullscreen"),
            (0x20c, "tripleBuffered"),
            (0x210, "frameRateLimit"),
            (0x214, "vSync"),
            (0x144, "scalingMode"),
        ] {
            assert_eq!(field(offset), Some(name), "{offset:#x}");
        }
        assert_eq!((field(0x44), field(0x1e4), field(0x1d4)), (None, None, None));
    }

    /// Without the switch the Graphics tab's rows and the Advanced Graphics
    /// members go back to the current settings' values at every output,
    /// whatever `VICTORY_STOCK_GRAPHICS_4K`, and nothing else does: the
    /// console's Display rows, the video struct and the structs' heads are
    /// the working copy's still.
    #[test]
    fn without_the_switch_the_stock_rows_are_put_back_at_every_output() {
        for output in [(3840, 2160), (2560, 1600), (2560, 1440), (1920, 1080), (3840, 1600), (1280, 720), (0, 0)] {
            for through_4k in [false, true] {
                let mut current = collection(0x10);
                put(&mut current, 0x144, STOCK_MODE); // fits, so the row is only put back
                let mut working = current;
                for at in [0x24, 0x44, 0x8c, 0xa0, 0x144, 0x1d0, 0x1f4, 0x204] {
                    put(&mut working, at, 0xdead_beef);
                }
                working[0xb1] ^= 0xff;
                let mut applied = working;
                let report = guard(&working, &current, &mut applied, output, false, through_4k);
                for range in [GRAPHICS_ROWS, ADVANCED_ROWS] {
                    assert_eq!(&applied[range.clone()], &current[range.clone()], "{range:#x?} at {output:?}");
                }
                assert_eq!(&applied[0x20..0x44], &working[0x20..0x44], "the console's Display rows go through");
                assert_eq!(&applied[0x1d4..], &working[0x1d4..], "the padding and the video struct go through");
                assert_eq!(&applied[..0x20], &working[..0x20], "the collection's head is left");
                assert!(report.graphics_kept);
                assert_eq!(
                    report.graphics.iter().map(|c| c.offset).collect::<Vec<_>>(),
                    [0x44, 0x8c, 0xa0, 0xb0, 0x144, 0x1d0]
                );
                assert_eq!(
                    report.changes.len(),
                    report.graphics.len() + 3,
                    "the Display row, adapterIndex and resolutionFullscreen too"
                );
                assert_eq!(report.scaling, None, "the scaling row is among the rows put back");

                // Without a stock change the guard says so, and writes the same bytes.
                let mut untouched = current;
                let report = guard(&current, &current, &mut untouched, output, false, through_4k);
                assert_eq!(untouched, current);
                assert!(report.graphics.is_empty() && report.graphics_kept);
            }
        }
    }

    /// Without the switch, a working copy changing every stock member and the
    /// video struct's reset-triggering members besides hands SetSettings no
    /// changed stock field at any output: both stock blocks read as the
    /// current settings do, the video struct as the working copy has it
    /// (the host-side rows never write those members), the console's Display
    /// rows too, and every stock change is among the guard's.
    #[test]
    fn without_the_switch_set_settings_is_handed_no_changed_stock_field() {
        for output in [(2560, 1600), (3840, 2160), (2560, 1440), (1920, 1080), (3840, 1600), (1280, 720)] {
            let mut current = collection(0x10);
            put(&mut current, 0x144, STOCK_MODE); // fits every output here, so the row is only put back
            let mut working = current;
            for at in GRAPHICS_ROWS.clone().chain(ADVANCED_ROWS.clone()).step_by(4) {
                put(&mut working, at, u32_at(&current, at).wrapping_add(1));
            }
            for second in [0x141, 0x159] {
                working[second] ^= 1; // the second bool of a field, its u32 already changed
            }
            for at in [0x1f8, 0x1fc, 0x204, 0x214] {
                put(&mut working, at, u32_at(&current, at).wrapping_add(1));
            }
            working[0x20c] ^= 1;
            let mut applied = working;
            let report = guard(&working, &current, &mut applied, output, false, false);
            assert!(stock_changes(&applied, &current).is_empty(), "{output:?}");
            assert_eq!(report.graphics.len(), 96, "{output:?}: 19 Graphics rows and 77 Advanced Graphics fields");
            assert!(report.graphics_kept && report.scaling.is_none() && report.rescaled.is_none());
            assert_eq!(&applied[0x1d8..], &working[0x1d8..], "{output:?}: the video struct is the working copy's");
            assert_eq!(&applied[0x20..0x44], &working[0x20..0x44], "{output:?}: the console's Display rows go through");
        }
    }

    /// With the switch the stock rows apply live below 3840x2160, and at
    /// 3840x2160 they are put back unless `VICTORY_STOCK_GRAPHICS_4K=1`.
    #[test]
    fn with_the_switch_the_stock_rows_are_live_below_3840x2160() {
        let mut current = collection(0x10);
        put(&mut current, 0x144, STOCK_MODE);
        let mut working = current;
        for at in [0x44, 0x8c, 0xa0, 0x144, 0x1d0, 0x1f4, 0x204] {
            put(&mut working, at, 0xdead_beef);
        }
        working[0xb1] ^= 0xff;
        // Live below 3840x2160, the scaling row unchanged (it has its own
        // rule): every other stock change goes through.
        let mut through = working;
        put(&mut through, 0x144, STOCK_MODE);
        for output in [(3840, 1600), (2560, 1440), (2560, 1600), (1920, 1080), (0, 0)] {
            let mut applied = through;
            let report = guard(&through, &current, &mut applied, output, true, false);
            assert_eq!(applied, through, "{output:?}");
            assert!(!report.graphics_kept && report.scaling.is_none());
            assert_eq!(report.graphics.len(), 5, "{output:?}");
        }
        let mut applied = working;
        let report = guard(&working, &current, &mut applied, (3840, 2160), true, false);
        for range in [GRAPHICS_ROWS, ADVANCED_ROWS] {
            assert_eq!(&applied[range.clone()], &current[range.clone()], "{range:#x?}");
        }
        assert_eq!(&applied[0x20..0x44], &working[0x20..0x44]);
        assert_eq!(&applied[0x1d4..], &working[0x1d4..], "the video struct goes through");
        assert_eq!(&applied[0x1d4..0x1e8], &working[0x1d4..0x1e8], "the padding is left");
        assert!(report.graphics_kept);
        assert_eq!(
            report.graphics.iter().map(|c| c.offset).collect::<Vec<_>>(),
            [0x44, 0x8c, 0xa0, 0xb0, 0x144, 0x1d0]
        );
        assert_eq!(
            report.changes.len(),
            report.graphics.len() + 2,
            "adapterIndex and resolutionFullscreen too"
        );
        assert_eq!(report.scaling, None, "the scaling row is among the rows put back");

        // Without a stock change the guard says so, and writes the same bytes.
        let mut untouched = current;
        let report = guard(&current, &current, &mut untouched, (3840, 2160), true, false);
        assert_eq!(untouched, current);
        assert!(report.graphics.is_empty() && report.graphics_kept);
    }

    /// `VICTORY_STOCK_GRAPHICS_4K=1` lets the stock Graphics rows through at
    /// a 3840x2160 output with the switch; the scaling row is still weighed
    /// there.
    #[test]
    fn the_switch_lets_the_stock_graphics_rows_through() {
        let current = collection(0x10);
        let mut working = current;
        put(&mut working, 0x44, 7);
        put(&mut working, 0x144, 2);
        let mut applied = working;
        let report = guard(&working, &current, &mut applied, (3840, 2160), true, true);
        assert_eq!(applied, working, "2:3 at 3840x2160 is the stock scene");
        assert!(!report.graphics_kept && report.scaling.is_none() && report.graphics.len() == 2);

        put(&mut working, 0x144, 14);
        let mut applied = working;
        let report = guard(&working, &current, &mut applied, (3840, 2160), true, true);
        assert_eq!(applied[0x44], working[0x44], "the Graphics row went through");
        assert_eq!(&applied[..0x144], &working[..0x144]);
        assert_eq!(&applied[0x148..], &working[0x148..]);
        assert_eq!(
            u32_at(&applied, SCALING_MODE),
            STOCK_MODE,
            "refused, and the committed 1/1 does not fit at 3840x2160 either: the stock 2/3"
        );
        assert_eq!(report.scaling, Some(Scaling { ratio: (2, 1), scene: (7680, 4320) }));
        assert_eq!(report.rescaled, Some(Rescaled { from: (1, 1), to: (2, 3) }));
    }

    /// The ratios are the title's table; the scene is each side's whole
    /// pixels, as the title rounds it, 1:1 past the table.
    #[test]
    fn the_scene_is_the_output_by_the_ratio() {
        assert_eq!(ratio(0), (1, 1));
        assert_eq!(ratio(1), (1, 2));
        assert_eq!(ratio(10), (29, 30));
        assert_eq!(ratio(15), (5, 2));
        assert_eq!((ratio(16), ratio(u32::MAX)), ((1, 1), (1, 1)));
        assert_eq!(scene((3840, 2160), 10), (3712, 2088));
        assert_eq!(scene((3840, 2160), 2), (2560, 1440));
        assert_eq!(scene((1920, 1200), 16), (1920, 1200));
        assert!(too_large(scene((3840, 2160), 0)));
        assert!(!too_large((2560, 1440)), "the limit itself fits");
    }

    /// The render-scaling row goes back to the current settings' value, only
    /// when the working copy changes it and the scene it asks for at the
    /// output is past 2560x1440 — weighed alone (the switch on, and at
    /// 3840x2160 with `VICTORY_STOCK_GRAPHICS_4K`): at 3840x2160 only 1/2
    /// and 2/3 apply, at 2560x1440 every value up to 29/30, at 1920x1080 up
    /// to 5/4. Without the switch, or at 3840x2160 without
    /// `VICTORY_STOCK_GRAPHICS_4K`, the rule puts the row back with the
    /// rest, whatever its scene.
    #[test]
    fn render_scaling_past_2560x1440_is_put_back() {
        for (output, applied_modes) in [
            ((3840, 2160), 1..=2),
            ((2560, 1440), 0..=10),
            ((2560, 1600), 1..=9),
            ((1920, 1080), 0..=11),
            ((1280, 720), 0..=14),
        ] {
            for mode in 0..=16u32 {
                let mut current = collection(0x10);
                put(&mut current, 0x144, 99); // no value the row shows, so every mode is a change
                let mut working = current;
                put(&mut working, 0x144, mode);
                let mut applied = working;
                let report = guard(&working, &current, &mut applied, output, true, true);
                let asked = scene(output, mode);
                // Past 15 the title draws 1:1, as for 0.
                if applied_modes.contains(&if mode > 15 { 0 } else { mode }) {
                    assert_eq!(applied, working, "{output:?} {mode}");
                    assert_eq!(report.scaling, None);
                } else {
                    // Put back; then, the committed 1/1 not fitting at this
                    // output either, set as the output needs.
                    let kept = if too_large(scene(output, 99)) { fitting(output) } else { 99 };
                    assert_eq!(u32_at(&applied, SCALING_MODE), kept, "{output:?} {mode}");
                    assert_eq!(&applied[..0x140], &working[..0x140]);
                    assert_eq!(&applied[0x148..], &working[0x148..]);
                    assert_eq!(
                        report.scaling,
                        Some(Scaling { ratio: ratio(mode), scene: asked }),
                        "{output:?} {mode}"
                    );
                    assert_eq!(report.rescaled.is_some(), kept != 99, "{output:?} {mode}");
                    assert!(too_large(asked));
                }
                // A row that does not change, and fits, is never touched.
                let mut held = collection(0x10);
                put(&mut held, 0x144, 1);
                let mut same = held;
                let report = guard(&held, &held, &mut same, output, true, true);
                assert_eq!((same, report.scaling, report.rescaled), (held, None, None));
            }
        }
        // A smaller scene applies, live.
        let mut current = collection(0x10);
        put(&mut current, 0x144, 14);
        let mut working = current;
        put(&mut working, 0x144, 2);
        let mut applied = working;
        let report = guard(&working, &current, &mut applied, (2560, 1440), true, false);
        assert_eq!((applied, report.scaling), (working, None));
        // At 3840x2160 without VICTORY_STOCK_GRAPHICS_4K the stock rows'
        // rule comes first: the row is put back with its section, even
        // where its scene would fit.
        put(&mut current, 0x144, 1);
        let mut working = current;
        put(&mut working, 0x144, 2);
        let mut applied = working;
        let report = guard(&working, &current, &mut applied, (3840, 2160), true, false);
        assert_eq!(&applied[SCALING_FIELD.clone()], &current[SCALING_FIELD.clone()]);
        assert!(report.graphics_kept && report.scaling.is_none() && report.rescaled.is_none());
        assert_eq!(report.graphics, [Changed { offset: SCALING_MODE, old: 1, new: 2 }]);
        // Without the switch, at any output: the same.
        for output in [(2560, 1440), (1920, 1080)] {
            let mut applied = working;
            let report = guard(&working, &current, &mut applied, output, false, false);
            assert_eq!(&applied[SCALING_FIELD.clone()], &current[SCALING_FIELD.clone()]);
            assert!(report.graphics_kept && report.scaling.is_none() && report.rescaled.is_none());
        }
    }

    /// The value the settings keep can be too large for the output being
    /// applied: left as it is (the menu did not change the row, or its change
    /// was put back), it is set to the stock 2/3 where 2/3 fits, else to the
    /// largest value that fits, else 1/2. A changed row that fits is left
    /// alone.
    #[test]
    fn a_scene_the_output_outgrows_is_set_to_two_thirds() {
        assert_eq!((fitting((3840, 2160)), fitting((1280, 720))), (2, 2), "the stock 2/3 wherever it fits");
        assert_eq!(fitting((5760, 2160)), 1, "2/3 does not fit: 1/2, the largest that does");
        assert_eq!(fitting((6000, 3000)), 1, "nothing fits: the smallest scene");
        let stock = Rescaled { from: (1, 1), to: (2, 3) };
        // 1/1 kept, the Resolution row making the output 3840x2160: with and
        // without the switch, with and without VICTORY_STOCK_GRAPHICS_4K.
        for (live_resets, through_4k) in [(false, false), (false, true), (true, false), (true, true)] {
            let mut current = collection(0x10);
            put(&mut current, 0x144, 0);
            let mut want = current;
            put(&mut want, 0x144, STOCK_MODE);
            let mut applied = current;
            let report = guard(&current, &current, &mut applied, (3840, 2160), live_resets, through_4k);
            assert_eq!(applied, want);
            assert!(report.changes.is_empty() && report.scaling.is_none());
            assert_eq!((report.graphics_kept, report.rescaled), (!live_resets || !through_4k, Some(stock)));
            // Where it fits, the kept value stays.
            let mut applied = current;
            let report = guard(&current, &current, &mut applied, (2560, 1440), live_resets, through_4k);
            assert_eq!((applied, report.rescaled), (current, None));
        }
        // 2/1 kept at 1280x720 (a 2560x1440 scene), the output then 2560x1440.
        let mut current = collection(0x10);
        put(&mut current, 0x144, 14);
        let mut applied = current;
        let report = guard(&current, &current, &mut applied, (2560, 1440), false, false);
        assert_eq!(&applied[SCALING_FIELD.clone()], &STOCK_MODE.to_le_bytes());
        assert_eq!(report.rescaled, Some(Rescaled { from: (2, 1), to: (2, 3) }));
        // Where 2/3 does not fit either: the largest that does.
        let mut applied = current;
        let report = guard(&current, &current, &mut applied, (5760, 2160), false, false);
        assert_eq!(&applied[SCALING_FIELD.clone()], &1u32.to_le_bytes());
        assert_eq!(report.rescaled, Some(Rescaled { from: (2, 1), to: (1, 2) }));
        // A changed row that fits is left alone, live.
        let mut working = current;
        put(&mut working, 0x144, 2);
        let mut applied = working;
        let report = guard(&working, &current, &mut applied, (2560, 1440), true, false);
        assert_eq!((applied, report.scaling, report.rescaled), (working, None, None));
    }

    /// The cave's call: what the guard puts back is in the object it was
    /// handed, the rest of the object's range is as the cave copied it.
    #[test]
    fn the_caves_call_writes_what_the_guard_puts_back() {
        let (mut current, mut working) = (object(0x10), object(0x30));
        current[VIDEO + SCALING_MODE..VIDEO + SCALING_MODE + 4].copy_from_slice(&STOCK_MODE.to_le_bytes());
        working[VIDEO + 0x44..VIDEO + 0x48].copy_from_slice(&7u32.to_le_bytes());
        working[VIDEO + 0x144..VIDEO + 0x148].copy_from_slice(&14u32.to_le_bytes());
        working[VIDEO + 0x1f4..VIDEO + 0x1f8].copy_from_slice(&2u32.to_le_bytes());

        // Live, at 3840x2160: the stock rows are put back.
        let mut applied = working.clone();
        // SAFETY: three settings objects' worth of bytes, this thread's.
        unsafe {
            guard_call(working.as_ptr(), current.as_ptr(), applied.as_mut_ptr(), packed((3840, 2160)), "Accept", true, false);
        }
        assert_eq!(&applied[VIDEO + 0x44..VIDEO + 0x90], &current[VIDEO + 0x44..VIDEO + 0x90]);
        assert_eq!(&applied[VIDEO + 0xa0..VIDEO + 0x1d4], &current[VIDEO + 0xa0..VIDEO + 0x1d4]);
        assert_eq!(&applied[..VIDEO + 0x44], &working[..VIDEO + 0x44]);
        assert_eq!(&applied[VIDEO + 0x1d4..], &working[VIDEO + 0x1d4..]);

        // Live, below 3840x2160: only the scaling row that does not fit.
        let mut applied = working.clone();
        // SAFETY: as above.
        unsafe {
            guard_call(working.as_ptr(), current.as_ptr(), applied.as_mut_ptr(), packed((2560, 1440)), "Accept", true, false);
        }
        assert_eq!(&applied[VIDEO + 0x144..VIDEO + 0x148], &current[VIDEO + 0x144..VIDEO + 0x148]);
        assert_eq!(&applied[VIDEO + 0x140..VIDEO + 0x144], &working[VIDEO + 0x140..VIDEO + 0x144]);
        applied[VIDEO + 0x144..VIDEO + 0x148].copy_from_slice(&working[VIDEO + 0x144..VIDEO + 0x148]);
        assert_eq!(applied, working, "nothing else is touched below 3840x2160, live");

        // The kept 1/1 does not fit a 3840x1600 output, live: the stock 2/3
        // is set in the object, nothing else touched.
        current[VIDEO + SCALING_MODE..VIDEO + SCALING_MODE + 4].copy_from_slice(&0u32.to_le_bytes());
        working[VIDEO + SCALING_MODE..VIDEO + SCALING_MODE + 4].copy_from_slice(&0u32.to_le_bytes());
        let mut applied = working.clone();
        // SAFETY: as above.
        unsafe {
            guard_call(working.as_ptr(), current.as_ptr(), applied.as_mut_ptr(), packed((3840, 1600)), "Accept", true, false);
        }
        assert_eq!(&applied[VIDEO + SCALING_MODE..VIDEO + SCALING_MODE + 4], &STOCK_MODE.to_le_bytes());
        applied[VIDEO + SCALING_MODE..VIDEO + SCALING_MODE + 4].copy_from_slice(&0u32.to_le_bytes());
        assert_eq!(applied, working, "nothing else is touched");

        // Without the switch, at a 2560x1600 output: both stock blocks are
        // the current settings' in the object — the scaling row too, by the
        // rule above — and the video struct, the Display rows and the rest
        // of the object are the working copy's.
        let mut applied = working.clone();
        // SAFETY: as above.
        unsafe {
            guard_call(working.as_ptr(), current.as_ptr(), applied.as_mut_ptr(), packed((2560, 1600)), "Accept", false, false);
        }
        assert_eq!(&applied[VIDEO + 0x44..VIDEO + 0x144], &current[VIDEO + 0x44..VIDEO + 0x144]);
        assert_eq!(&applied[VIDEO + 0x148..VIDEO + 0x1d4], &current[VIDEO + 0x148..VIDEO + 0x1d4]);
        assert_eq!(&applied[VIDEO + SCALING_MODE..VIDEO + SCALING_MODE + 4], &STOCK_MODE.to_le_bytes());
        assert_eq!(&applied[..VIDEO + 0x44], &working[..VIDEO + 0x44]);
        assert_eq!(&applied[VIDEO + 0x1d4..], &working[VIDEO + 0x1d4..]);
        assert_eq!(&applied[VIDEO + 0x1f4..VIDEO + 0x1f8], &2u32.to_le_bytes(), "adapterIndex is the working copy's");

        // The menu's apply, in place, without the switch at 2560x1600: the
        // stock rows are put back in the working copy itself.
        let mut held = working.clone();
        // SAFETY: as above.
        unsafe { guard_call(held.as_mut_ptr(), current.as_ptr(), held.as_mut_ptr(), packed((2560, 1600)), "the menu's apply", false, true) };
        assert_eq!(&held[VIDEO + 0x44..VIDEO + 0x144], &current[VIDEO + 0x44..VIDEO + 0x144], "the stock rows are put back in the working copy");
        assert_eq!(&held[..VIDEO + 0x44], &working[..VIDEO + 0x44]);
        assert_eq!(&held[VIDEO + 0x1d4..], &working[VIDEO + 0x1d4..], "the video struct goes through");
    }

    /// Accept's object and the menu's apply enforce the same rules: without
    /// the switch the stock rows are put back at every output; with it they
    /// are read-only at 3840x2160 unless `VICTORY_STOCK_GRAPHICS_4K` has
    /// them through, and the render-scaling row never passes a
    /// 2560x1440-pixel scene. `guard_call` takes both switches as parameters
    /// so both paths can be run without the process's environment.
    #[test]
    fn accept_and_apply_enforce_the_same_rules() {
        for (output, live_resets, through_4k) in [
            ((3840, 2160), true, false),
            ((3840, 2160), true, true),
            ((2560, 1440), true, false),
            ((3840, 1600), true, true),
            ((3840, 2160), false, false),
            ((3840, 2160), false, true),
            ((2560, 1600), false, false),
            ((2560, 1440), false, true),
            ((3840, 1600), false, true),
        ] {
            let mut current = object(0x10);
            // The scaling row as the settings keep it: one that does not
            // fit the output, so a change that is put back sets a fitting
            // one.
            current[VIDEO + SCALING_MODE..VIDEO + SCALING_MODE + 4].copy_from_slice(&0u32.to_le_bytes());
            let mut working = object(0x30);
            working[VIDEO + 0x44..VIDEO + 0x48].copy_from_slice(&7u32.to_le_bytes());
            working[VIDEO + 0xa0..VIDEO + 0xa4].copy_from_slice(&9u32.to_le_bytes());
            working[VIDEO + SCALING_MODE..VIDEO + SCALING_MODE + 4].copy_from_slice(&14u32.to_le_bytes());
            working[VIDEO + 0x204..VIDEO + 0x208].copy_from_slice(&3840u32.to_le_bytes());

            // Accept: its object, the working copy's range already in it.
            let mut applied = working.clone();
            // SAFETY: three settings objects' worth of bytes, this thread's.
            unsafe {
                guard_call(
                    working.as_ptr(),
                    current.as_ptr(),
                    applied.as_mut_ptr(),
                    packed(output),
                    "Accept",
                    live_resets,
                    through_4k,
                );
            }
            // The apply: the working copy itself, in place.
            let mut held = working.clone();
            // SAFETY: as above.
            unsafe {
                guard_call(held.as_mut_ptr(), current.as_ptr(), held.as_mut_ptr(), packed(output), "the menu's apply", live_resets, through_4k);
            }
            assert_eq!(
                &applied[VIDEO..VIDEO + RANGE],
                &held[VIDEO..VIDEO + RANGE],
                "{output:?} live_resets={live_resets} through_4k={through_4k}: Accept's object and the apply's working copy agree"
            );
            let applied_range = &applied[VIDEO..VIDEO + RANGE];
            let kept = u32::from_le_bytes(applied_range[SCALING_MODE..SCALING_MODE + 4].try_into().unwrap());
            // The stock blocks as the current settings have them where the
            // rule puts them back (else the working copy's), the video
            // struct as the working copy's, and the scaling row as the
            // fitting value set where the kept scene is too large.
            let at = |range: &Range<usize>| VIDEO + range.start..VIDEO + range.end;
            let mut want = working[VIDEO..VIDEO + RANGE].to_vec();
            let put_back = !live_resets || (output == (3840, 2160) && !through_4k);
            if put_back {
                want[GRAPHICS_ROWS.clone()].copy_from_slice(&current[at(&GRAPHICS_ROWS)]);
                want[ADVANCED_ROWS.clone()].copy_from_slice(&current[at(&ADVANCED_ROWS)]);
            }
            // The row as the object holds it after the put-backs — the
            // current settings' where its change was put back — is set to
            // the fitting value where its scene is too large.
            let at_mode = |object: &[u8]| u32::from_le_bytes(object[VIDEO + SCALING_MODE..VIDEO + SCALING_MODE + 4].try_into().unwrap());
            let mut want_mode = at_mode(&working);
            if put_back || (want_mode != at_mode(&current) && too_large(scene(output, want_mode))) {
                want_mode = at_mode(&current);
            }
            if too_large(scene(output, want_mode)) {
                want_mode = fitting(output);
            }
            want[SCALING_MODE..SCALING_MODE + 4].copy_from_slice(&want_mode.to_le_bytes());
            assert_eq!(kept, want_mode, "{output:?} live_resets={live_resets} through_4k={through_4k}");
            assert_eq!(applied_range, &want[..], "{output:?} live_resets={live_resets} through_4k={through_4k}");
            let row = u32::from_le_bytes(applied_range[0x44..0x48].try_into().unwrap());
            assert_eq!(
                row,
                if put_back { u32::from_le_bytes(current[at(&GRAPHICS_ROWS)][..4].try_into().unwrap()) } else { 7 },
                "{output:?} live_resets={live_resets} through_4k={through_4k}"
            );
            // Nothing outside the collection is touched on either path.
            assert_eq!(&applied[..VIDEO], &working[..VIDEO]);
            assert_eq!(&held[..VIDEO], &working[..VIDEO]);
            assert_eq!(&held[VIDEO + 0x1e8..VIDEO + RANGE], &working[VIDEO + 0x1e8..VIDEO + RANGE], "the video struct goes through");
        }
    }

    /// A stand-in for `apps/victory`'s scene apply, registered once for the
    /// tests: for the working object [`SCENE_ON`] names — this test's — it
    /// toggles `applied`'s outputIndex off `current`'s committed value and,
    /// `applied` not being `working` (Accept's object), the same toggle
    /// into `working`; for every other call — the other tests' — nothing,
    /// so the process-wide hook cannot disturb them and they cannot spend
    /// this test's one application.
    static SCENE_ON: AtomicUsize = AtomicUsize::new(0);

    unsafe fn test_scene_apply(applied: *mut u8, current: *const u8, working: *mut u8) {
        // SAFETY: the caller's promise, as `guard_call`'s.
        unsafe {
            if working as usize != SCENE_ON.load(Ordering::Relaxed) {
                return;
            }
            SCENE_ON.store(0, Ordering::Relaxed);
            let committed = current.add(VIDEO + 0x1f8).cast::<u32>().read_unaligned();
            let toggle = if committed == 0 { u32::MAX } else { 0 };
            applied.add(VIDEO + 0x1f8).cast::<u32>().write_unaligned(toggle);
            if applied != working {
                working.add(VIDEO + 0x1f8).cast::<u32>().write_unaligned(toggle);
            }
        }
    }

    /// Accept with a live scene change, then the close's apply: the scene
    /// apply's outputIndex toggle lands in Accept's object and the working
    /// copy both, so the two are equal on it afterwards and the second call
    /// — the pending choice consumed — toggles nothing. Without the
    /// working-copy write the close's apply would see outputIndex differ
    /// and reset the device a second time.
    #[test]
    fn a_live_scene_apply_does_not_reset_twice() {
        set_scene_apply(test_scene_apply);
        let mut current = object(0x10);
        let mut working = object(0x30);
        SCENE_ON.store(working.as_ptr() as usize, Ordering::Relaxed);
        // A launcher choice the scene apply runs on: the working copy's
        // DLSS row differs from the current settings'.
        working[VIDEO + 0x1f8..VIDEO + 0x1fc].copy_from_slice(&7u32.to_le_bytes());
        current[VIDEO + 0x1f8..VIDEO + 0x1fc].copy_from_slice(&0u32.to_le_bytes());

        // Accept: its object, the working copy's range already in it.
        let mut applied = working.clone();
        // SAFETY: three settings objects' worth of bytes, this thread's.
        unsafe {
            victory_settings_accept(working.as_ptr(), current.as_ptr(), applied.as_mut_ptr(), packed((2560, 1440)));
        }
        assert_eq!(
            &applied[VIDEO + 0x1f8..VIDEO + 0x1fc],
            &u32::MAX.to_le_bytes(),
            "the toggle is in Accept's object"
        );
        assert_eq!(
            &working[VIDEO + 0x1f8..VIDEO + 0x1fc],
            &u32::MAX.to_le_bytes(),
            "and in the working copy, so the close's apply finds them equal"
        );

        // The menu closes and its apply runs, the working copy itself what
        // SetSettings is handed.
        // SAFETY: as above.
        unsafe {
            victory_settings_apply(working.as_mut_ptr(), current.as_ptr(), packed((2560, 1440)));
        }
        assert_eq!(
            &working[VIDEO + 0x1f8..VIDEO + 0x1fc],
            &u32::MAX.to_le_bytes(),
            "no second toggle: the choice was consumed once"
        );
        assert_eq!(
            &applied[VIDEO + 0x1f8..VIDEO + 0x1fc],
            &working[VIDEO + 0x1f8..VIDEO + 0x1fc],
            "applied and working agree on outputIndex"
        );
    }
}
