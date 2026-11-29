//! The host half of the Resolution, Refresh Rate, Window Mode, VSync, DLSS
//! Frame Generation, Frame Generation Type and DLSS Model rows of the
//! game's Settings > DISPLAY page — the last three the launcher's own
//! choices, on the members the console build leaves unused (outputIndex,
//! frameRateLimit, uiOverlay). The widgets are the
//! title's u32 steppers with VIctory's vtables
//! (`apps/victory/src/pc_settings.rs`, cave C2): the count, get and set
//! slots are stubs in VIctory's near page that call the four functions here
//! by address, on the title's UI thread.
//!
//! A row is named by its member's name hash (joaat_cs of the member's
//! name) and edits that member in the menu's working copy of the settings:
//! the `field` the stubs pass (`[widget+0x50]`) is resolutionFullscreen's
//! `{w, h}`, refreshRate's `{num, den}` or adapterIndex's u32 (Window
//! Mode). Leaving the menu with its changes kept commits the working copy.
//! The Resolution row writes its member too where the session's output
//! follows it live (the native output path with the rows, Series X:
//! [`follow_output_live`]): the menu's apply then makes the size the
//! output, and the game resets its device to it ([`output_applied`], which
//! also saves it for the next start). Elsewhere the output is fixed when
//! the image is prepared: the row keeps its choice for the next start and
//! never writes the settings. Nor does the VSync row write vSync (its
//! `field`): the game resets its graphics device for a committed vSync,
//! and the row sets only the layer's presents
//! ([`display_settings::vsync`]). Those choices, and the launcher rows'
//! (which never write the settings either), are saved when the menu is
//! left and dropped when it reverts its changes: hooks at the menu's close
//! and revert (`apps/victory/src/pc_settings.rs`) call
//! [`victory_settings_closed`] and [`victory_settings_reverted`].
//!
//! The stepper shows its value looked up as a text key, so the stubs step
//! through keys: a row's value at an index is shown as the key
//! [`victory_row_text`] answers for it ([`pc_text::value_key`]: the row's
//! first key plus the index), under which its name is registered with
//! [`pc_text::register`] at the first call.
//!
//! None of them panics or unwinds into the title: every index is bounded,
//! every lookup checked, a file that cannot be written logged.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, Once};

use crate::display_settings::{self, WINDOW_MODE_NAMES};
use crate::launcher_settings;
use crate::pc_text;

/// resolutionFullscreen's name hash: the Resolution row.
pub const RESOLUTION: u32 = 0xd556_d2ea;
/// refreshRate's: the Refresh Rate row.
pub const REFRESH_RATE: u32 = 0xf4df_495e;
/// adapterIndex's: the Window Mode row.
pub const WINDOW_MODE: u32 = 0x7c9e_4cac;
/// vSync's: the VSync row.
pub const VSYNC: u32 = 0xe9e6_7b25;
/// outputIndex's name hash: the DLSS Frame Generation row (the Monitor
/// row's member, relabelled — its value is never read or written).
pub const FRAMEGEN: u32 = 0xe666_7002;
/// frameRateLimit's: the Frame Generation Type row (likewise).
pub const FG_TYPE: u32 = 0x72a4_5e99;
/// uiOverlay's: the DLSS Model row (likewise).
pub const DLSS_MODEL: u32 = 0x091f_9f90;

/// The VSync row's values, the game's vSync 0..=2.
const VSYNC_NAMES: [&str; 3] = ["Off", "Every Refresh", "Every Second Refresh"];
/// The VSync row's choice not saved yet, a vSync value ([`NO_VSYNC`]:
/// none): saved when the menu is left ([`save_vsync`]) or dropped when the
/// menu reverts its changes ([`victory_settings_reverted`]).
static VSYNC_CHOSEN: AtomicU32 = AtomicU32::new(NO_VSYNC);
/// No VSync choice ([`VSYNC_CHOSEN`]).
const NO_VSYNC: u32 = u32::MAX;

/// The resolution chosen in the row and not saved yet, packed `w | h << 32`
/// (0: none): saved with the menu's settings ([`save_resolution`]) or
/// dropped when the menu reverts them ([`victory_settings_reverted`]).
static CHOSEN: AtomicU64 = AtomicU64::new(0);
/// The resolution the next start runs at as far as this session knows,
/// packed (0: none saved — the session's own): `resolution=` in VIctory's
/// settings file, read at the first look when the row offers it, then each
/// one saved.
static SAVED: LazyLock<AtomicU64> = LazyLock::new(|| {
    let saved = display_settings::settings_file()
        .and_then(|file| display_settings::parse_size(&display_settings::saved_value(file, "resolution")?))
        .filter(|size| display_settings::modes().contains(size));
    AtomicU64::new(saved.map_or(0, pack))
});
/// Whether the session's output follows the Resolution row live
/// ([`follow_output_live`]).
static LIVE: AtomicBool = AtomicBool::new(false);

/// The launcher rows' values, as the launcher takes them
/// (`victory-settings.txt`, [`launcher_settings`]): the value the F1 menu
/// saves for the same setting, and the name the row shows for it.
const FRAMEGEN_VALUES: [(&str, &str); 6] =
    [("0", "Off"), ("2", "2X"), ("3", "3X"), ("4", "4X"), ("5", "5X"), ("6", "6X")];
const FG_TYPE_VALUES: [(&str, &str); 4] = [("auto", "Auto"), ("dlss", "DLSS"), ("fsr", "FSR 3"), ("fsr4", "FSR 4 (Experimental)")];
const MODEL_VALUES: [(&str, &str); 6] = [("", "Default"), ("auto", "Auto"), ("k", "K"), ("j", "J"), ("m", "M"), ("l", "L")];

/// The launcher rows, in the order [`PENDING`] holds their choices.
const LAUNCHER_ROWS: [Row; 3] = [Row::FrameGen, Row::FgType, Row::DlssModel];

/// The choice made in one of the launcher's rows and not saved yet, as the
/// value the launcher takes (`None`: none): saved when the menu is left
/// ([`save_launcher_rows`]) or dropped when the menu reverts its changes
/// ([`victory_settings_reverted`]). Only the title's UI thread touches it,
/// from the row stubs and the menu's close and revert hooks.
static PENDING: [Mutex<Option<String>>; 3] = [Mutex::new(None), Mutex::new(None), Mutex::new(None)];

/// The choice pending in `row`, if it is one of the launcher's.
fn pending(row: Row) -> Option<String> {
    LAUNCHER_ROWS
        .iter()
        .position(|r| *r == row)
        .and_then(|at| PENDING[at].lock().unwrap_or_else(|e| e.into_inner()).clone())
}

/// Keeps `value` as `row`'s choice until the settings are saved or
/// reverted; no choice when it is what the launcher setting holds already.
fn choose(row: Row, value: &str) {
    let Some(at) = LAUNCHER_ROWS.iter().position(|r| *r == row) else { return };
    let held = row.launcher().expect("a launcher row").0;
    let same = launcher_settings::value(held) == value;
    *PENDING[at].lock().unwrap_or_else(|e| e.into_inner()) = (!same).then(|| value.to_owned());
}

/// One of the rows; its value is its member's name hash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
enum Row {
    Resolution = RESOLUTION,
    RefreshRate = REFRESH_RATE,
    WindowMode = WINDOW_MODE,
    VSync = VSYNC,
    FrameGen = FRAMEGEN,
    FgType = FG_TYPE,
    DlssModel = DLSS_MODEL,
}

impl Row {
    const ALL: [Row; 7] = [Row::Resolution, Row::RefreshRate, Row::WindowMode, Row::VSync, Row::FrameGen, Row::FgType, Row::DlssModel];

    /// The launcher setting this row is, with the values it takes and the
    /// names the row shows for them; None for the game's own rows.
    fn launcher(self) -> Option<(&'static str, &'static [(&'static str, &'static str)])> {
        match self {
            Row::FrameGen => Some((launcher_settings::FRAMEGEN, &FRAMEGEN_VALUES)),
            Row::FgType => Some((launcher_settings::FG_TYPE, &FG_TYPE_VALUES)),
            Row::DlssModel => Some((launcher_settings::DLSS_PRESET, &MODEL_VALUES)),
            _ => None,
        }
    }

    /// The row whose member's name hash is `name_hash`, if it is one of ours.
    fn of(name_hash: u32) -> Option<Row> {
        Row::ALL.into_iter().find(|row| *row as u32 == name_hash)
    }

    /// How many values it steps through: the offered sizes and rates
    /// ([`display_settings::modes`], [`display_settings::refresh_rates`]),
    /// the three window modes, the three vSyncs — no more than a row's
    /// keys leave room for ([`pc_text::ROW_VALUES`]).
    fn count(self) -> usize {
        let count = match self {
            Row::Resolution => display_settings::modes().len(),
            Row::RefreshRate => display_settings::refresh_rates().len(),
            Row::WindowMode => WINDOW_MODE_NAMES.len(),
            Row::VSync => VSYNC_NAMES.len(),
            row => row.launcher().map_or(1, |(_, values)| values.len()),
        };
        count.min(pc_text::ROW_VALUES as usize)
    }

    /// The name of its value at `index` ("2560 x 1440", "120 Hz",
    /// "Borderless", "Every Refresh"), or None past its values.
    fn value_name(self, index: usize) -> Option<String> {
        match self {
            Row::Resolution => display_settings::modes().get(index).map(|(w, h)| format!("{w} x {h}")),
            Row::RefreshRate => display_settings::refresh_rates().get(index).map(|hz| format!("{hz} Hz")),
            Row::WindowMode => WINDOW_MODE_NAMES.get(index).map(|name| (*name).to_owned()),
            Row::VSync => VSYNC_NAMES.get(index).map(|name| (*name).to_owned()),
            row => row.launcher().and_then(|(_, values)| values.get(index).map(|(_, name)| (*name).to_owned())),
        }
    }

    /// The index of the value it shows for its member at `field`.
    /// Resolution: where the output follows it live, the member —
    /// resolutionFullscreen in the working copy, the output or the size
    /// picked and not applied yet; elsewhere the size chosen and not saved
    /// yet, else the one saved for the next start ([`shown_resolution`]),
    /// else the session's own, the member (which the native output path's
    /// settings-store stub keeps at the output size and the stock path
    /// starts at the reported display size). Refresh Rate: the offered
    /// rate nearest the member's. Window Mode: the member, a value past the
    /// three shown as Windowed. VSync: the choice not saved yet, else the
    /// one the layer presents with, else Off ([`vsync_now`]) — never the
    /// member. The launcher's rows: the choice not saved yet, else what the
    /// launcher setting holds — never the member, which the game keeps for
    /// itself.
    ///
    /// # Safety
    ///
    /// `field` is the row's member: 8 readable bytes for Resolution and
    /// Refresh Rate, 4 for Window Mode. VSync and the launcher's rows read
    /// nothing of it.
    unsafe fn shown(self, field: *const u8) -> usize {
        match self {
            Row::Resolution => {
                // SAFETY: the caller's promise.
                let member = || unsafe { read_pair(field) };
                let size = if LIVE.load(Ordering::Relaxed) { member() } else { shown_resolution().unwrap_or_else(member) };
                resolution_index(display_settings::modes(), size)
            }
            Row::RefreshRate => {
                // SAFETY: the caller's promise.
                let (num, den) = unsafe { read_pair(field) };
                refresh_index(display_settings::refresh_rates(), num, den)
            }
            // SAFETY: the caller's promise.
            Row::WindowMode => window_mode_index(unsafe { field.cast::<u32>().read_unaligned() }),
            Row::VSync => vsync_now(chosen_vsync(), display_settings::vsync()) as usize,
            // The choice pending, else the launcher setting's value; a
            // value it does not take (a run started without the launcher's
            // choices) shows as the first.
            Row::FrameGen | Row::FgType | Row::DlssModel => {
                let (var, values) = self.launcher().expect("a launcher row");
                let value = pending(self).unwrap_or_else(|| launcher_settings::value(var));
                values.iter().position(|(v, _)| *v == value.as_str()).unwrap_or(0)
            }
        }
    }
}

/// The count slot (main slot 7): how many values the row named
/// `name_hash` steps through, `n`: the stepper's range becomes the row's
/// first key to that plus `n - 1` ([`victory_row_text`]). At least 1; 1
/// for a row that is not ours.
pub extern "win64" fn victory_row_count(name_hash: u32) -> u32 {
    let count = Row::of(name_hash).map_or(1, |row| {
        register_names();
        u32::try_from(row.count()).unwrap_or(u32::MAX).max(1)
    });
    #[cfg(feature = "diagnostics")]
    trace("count", name_hash, count);
    count
}

/// The get (main slots 7 and 9): the index of the value the row named
/// `name_hash` shows ([`Row::shown`]). 0 for a row that is not ours.
///
/// # Safety
///
/// `field` is null or the row's member as the stubs pass it: 8 readable
/// bytes for Resolution and Refresh Rate, 4 for Window Mode and VSync.
pub unsafe extern "win64" fn victory_row_get(name_hash: u32, _widget: *const u8, field: *const u8) -> u32 {
    let row = Row::of(name_hash).filter(|_| !field.is_null());
    // SAFETY: the caller's promise. The index is below the row's count.
    let index = row.map_or(0, |row| unsafe { row.shown(field) as u32 });
    #[cfg(feature = "diagnostics")]
    trace("get", name_hash, index);
    index
}

/// The set (slot 1 of the table at `widget+0x60`): the row named
/// `name_hash` was stepped to `index` (past its values: its last). Refresh
/// Rate and Window Mode write the value into `field`, the working copy the
/// menu saves — a rate as `{hz, 1}`, and only when it is another rate than
/// the member's — and so does Resolution where the output follows it live.
/// Elsewhere Resolution, and VSync and the launcher's rows everywhere, keep
/// their choice until the settings are saved ([`choose_resolution`],
/// [`choose_vsync`], [`choose`]) and leave the settings alone. Nothing for
/// a row that is not ours. `widget` is only logged.
///
/// # Safety
///
/// `field` is null or the row's member as for [`victory_row_get`], and
/// writable.
pub unsafe extern "win64" fn victory_row_set(name_hash: u32, widget: *mut u8, index: u32, field: *mut u8) {
    let Some(row) = Row::of(name_hash) else {
        return;
    };
    if field.is_null() {
        return;
    }
    let index = (index as usize).min(row.count().saturating_sub(1));
    match row {
        Row::Resolution => {
            if let Some(&size) = display_settings::modes().get(index) {
                // SAFETY: the caller's promise.
                let member = unsafe { read_pair(field) };
                if !LIVE.load(Ordering::Relaxed) {
                    choose_resolution(size, member);
                } else if member != size {
                    // SAFETY: the caller's promise.
                    unsafe { write_pair(field, size) };
                }
            }
        }
        Row::RefreshRate => {
            // SAFETY: the caller's promise.
            let member = unsafe { read_pair(field) };
            if let Some(value) = refresh_member(display_settings::refresh_rates(), index, member) {
                // SAFETY: the caller's promise.
                unsafe { write_pair(field, value) };
            }
        }
        // SAFETY: the caller's promise; the index is below 3.
        Row::WindowMode => unsafe { field.cast::<u32>().write_unaligned(index as u32) },
        // vSync is never written: the game resets its graphics device for a
        // committed vSync, and the row sets only the layer's presents.
        Row::VSync => choose_vsync(index as u32),
        // The launcher's rows keep their choice host-side: the members they
        // came with are the game's own (an output index, a frame-rate
        // limit, a UI flag) and are never written.
        Row::FrameGen | Row::FgType | Row::DlssModel => {
            if let Some(value) = row.launcher().and_then(|(_, values)| values.get(index).map(|(v, _)| *v)) {
                choose(row, value);
            }
        }
    }
    tracing::info!(
        ?widget,
        "settings rows: {row:?} set to {}",
        row.value_name(index).unwrap_or_default()
    );
}

/// The count slot's first key and the stepper's values: the text key under
/// which [`pc_text::victory_text`] answers the name of the row's value at
/// `index` — the row's first key plus the index — or 0 for a row or an
/// index that is not ours.
pub extern "win64" fn victory_row_text(name_hash: u32, index: u32) -> u32 {
    let key = Row::of(name_hash).map_or(0, |row| {
        register_names();
        if (index as usize) < row.count() { pc_text::value_key(name_hash, index) } else { 0 }
    });
    #[cfg(feature = "diagnostics")]
    trace("text", name_hash, key);
    key
}

/// Diagnostics: logs what a row function answered for the member named
/// `name_hash` — each count, and a get or text when its answer for that
/// member changes (the get runs at every bind).
#[cfg(feature = "diagnostics")]
fn trace(call: &'static str, name_hash: u32, answer: u32) {
    use std::sync::{Mutex, PoisonError};
    static LAST: Mutex<Vec<(&str, u32, u32)>> = Mutex::new(Vec::new());
    if call != "count" {
        let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
        match last.iter_mut().find(|(c, h, _)| *c == call && *h == name_hash) {
            Some((_, _, seen)) if *seen == answer => return,
            Some((_, _, seen)) => *seen = answer,
            None => last.push((call, name_hash, answer)),
        }
    }
    tracing::info!("settings rows: {call} for {name_hash:#010x} ({:?}): {answer:#x}", Row::of(name_hash));
}

/// Registers every row value's name with [`pc_text`] under its
/// [`pc_text::value_key`], once: the rows' lists are fixed for the session.
fn register_names() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        for row in Row::ALL {
            for index in 0..row.count() {
                if let Some(name) = row.value_name(index) {
                    pc_text::register(pc_text::value_key(row as u32, index as u32), name);
                }
            }
        }
        tracing::info!(
            resolutions = display_settings::modes().len(),
            refresh_rates = display_settings::refresh_rates().len(),
            "settings rows: the rows' values are named"
        );
    });
}

/// The size the Resolution row shows when it is not the session's: chosen
/// and not saved yet, else saved for the next start. None: the session's
/// own size is shown.
fn shown_resolution() -> Option<(u32, u32)> {
    unpack(CHOSEN.load(Ordering::Relaxed)).or_else(|| unpack(SAVED.load(Ordering::Relaxed)))
}

/// Keeps `size` as the Resolution row's choice until the settings are
/// saved or reverted; no choice when it is the size the next start runs at
/// already (the saved one, else `session`, the session's own).
fn choose_resolution(size: (u32, u32), session: (u32, u32)) {
    let next_start = unpack(SAVED.load(Ordering::Relaxed)).unwrap_or(session);
    CHOSEN.store(if size == next_start { 0 } else { pack(size) }, Ordering::Relaxed);
}

/// Saves the Resolution row's choice, when there is one (only where the
/// output does not follow the row live): shown as the saved size from now
/// on, and the output size of the next start.
fn save_resolution() {
    let Some(size) = unpack(CHOSEN.swap(0, Ordering::Relaxed)) else {
        return;
    };
    save_size(size, "the next start runs at it");
}

/// Writes `size` as `resolution=WxH`, the output size of the next start
/// (Series X), with `then` in the log line. Logged, not fatal, when the
/// file cannot be written.
fn save_size((w, h): (u32, u32), then: &str) {
    SAVED.store(pack((w, h)), Ordering::Relaxed);
    let Some(file) = display_settings::settings_file() else {
        return;
    };
    match display_settings::save_value(file, "resolution", &format!("{w}x{h}")) {
        Ok(()) => tracing::info!("settings rows: Resolution {w}x{h} saved; {then}"),
        Err(error) => {
            tracing::warn!(%error, path = %file.display(), "settings rows: the resolution choice was not saved");
        }
    }
}

/// The session's output follows the Resolution row live from now on
/// (`apps/victory`'s native output path, with the rows): the row edits
/// resolutionFullscreen in the menu's working copy, as the other rows edit
/// theirs, and the menu's apply makes it the output ([`output_applied`]).
pub fn follow_output_live() {
    LIVE.store(true, Ordering::Relaxed);
}

/// The menu's apply made `size` the session's output, before it hands its
/// working copy to the game's SetSettings, whose device reset makes the
/// output at that size; saved for the next start too.
pub fn output_applied(size: (u32, u32)) {
    save_size(size, "the game resets its device to it now");
}

/// The menu's apply found a resolutionFullscreen the Resolution row does
/// not offer in its working copy (none the row writes): the output stays.
pub fn output_refused((w, h): (u32, u32)) {
    tracing::warn!("settings rows: the menu applied a resolution of {w}x{h}, which the Resolution row does not offer: the output stays");
}

/// The VSync row's value as shown, and the one a choice is weighed
/// against: `chosen`, the choice not saved yet, else `followed`, the one
/// the layer presents with ([`display_settings::vsync`]), else 0 — Off,
/// which the stock presents are (at once, tearing where allowed).
fn vsync_now(chosen: Option<u32>, followed: Option<u32>) -> u32 {
    chosen.or(followed).unwrap_or(0)
}

/// The VSync row's choice not saved yet, if there is one.
fn chosen_vsync() -> Option<u32> {
    let value = VSYNC_CHOSEN.load(Ordering::Relaxed);
    (value != NO_VSYNC).then_some(value)
}

/// Keeps `value` as the VSync row's choice until the settings are saved or
/// reverted; no choice when it is what the layer presents with already.
fn choose_vsync(value: u32) {
    let same = value == vsync_now(None, display_settings::vsync());
    VSYNC_CHOSEN.store(if same { NO_VSYNC } else { value }, Ordering::Relaxed);
}

/// Saves the VSync row's choice, when there is one: the layer presents with
/// it from its next look at the settings (a few times a second), and later
/// starts from their first frame ([`display_settings::set_vsync`]).
fn save_vsync() {
    let value = VSYNC_CHOSEN.swap(NO_VSYNC, Ordering::Relaxed);
    if value == NO_VSYNC {
        return;
    }
    display_settings::set_vsync(value);
    let name = Row::VSync.value_name(value as usize).unwrap_or_default();
    tracing::info!("settings rows: VSync saved as {name}; the presents take it now");
}

/// Takes the launcher rows' choices, when there are any: what both menus
/// show from now on ([`launcher_settings::set`]), and what
/// [`save_launcher_rows`] writes and applies.
fn take_launcher_choices() -> Vec<(&'static str, String)> {
    let mut saved = Vec::new();
    for (at, &row) in LAUNCHER_ROWS.iter().enumerate() {
        let Some(value) = PENDING[at].lock().unwrap_or_else(|e| e.into_inner()).take() else {
            continue;
        };
        let (var, _) = row.launcher().expect("a launcher row");
        launcher_settings::set(var, &value);
        let when = taken(
            row,
            crate::streamline::framegen_live(),
            crate::streamline::fg_type_live(&value),
            crate::streamline::upscaling(),
        );
        tracing::info!("settings rows: {:?} saved as {value:?}; {when}", row);
        saved.push((var, value));
    }
    saved
}

/// When a launcher row's saved choice runs, for its line in the log: what [`apply_launcher`] has
/// the run take at once — frame generation's level where frame generation was loaded at the start
/// (`framegen_live`), its type as well unless it is to or from experimental FSR 4 (`type_live`),
/// the DLSS model where DLSS upscales (`dlss_live`) — and anything else at the next start.
fn taken(row: Row, framegen_live: bool, type_live: bool, dlss_live: bool) -> &'static str {
    match row {
        Row::FrameGen if framegen_live => "this run takes it at the next presents",
        Row::FgType if framegen_live && type_live => "this run takes it at the next presents",
        Row::DlssModel if dlss_live => "DLSS takes it from the next upscaling",
        _ => "the next start runs it",
    }
}

/// Saves the launcher rows' choices, when there are any
/// ([`take_launcher_choices`]): written to the launcher's settings file —
/// the same one the F1 menu writes — and applied where the run can take
/// them at once ([`apply_launcher`]). Logged, not fatal, when the file
/// cannot be written.
fn save_launcher_rows() {
    let saved = take_launcher_choices();
    if saved.is_empty() {
        return;
    }
    match launcher_settings::save(&saved) {
        Ok(Some(path)) => {
            tracing::info!(path = %path.display(), "settings rows: the launcher's rows are saved with its settings")
        }
        Ok(None) => tracing::warn!("settings rows: no settings file is known for the launcher: the choices hold for this run"),
        Err(error) => tracing::warn!(%error, "settings rows: the launcher's settings file was not written: the choices hold for this run"),
    }
    apply_launcher(&saved);
}

/// Applies what the run can take at once of the launcher rows' saved
/// choices: the frame generation both rows name together — its level with
/// its type, the swap chain remade as the kind needs (experimental FSR 4's
/// type only at the next start, [`crate::streamline::fg_kind_for`]) — and
/// the DLSS model, which Streamline takes from the next upscaling on. What a
/// run cannot take holds for its next start, which the file says.
fn apply_launcher(saved: &[(&'static str, String)]) {
    if saved.iter().any(|(var, _)| *var != launcher_settings::DLSS_PRESET) {
        let times = launcher_settings::value(launcher_settings::FRAMEGEN).parse().unwrap_or(0);
        let kind = crate::streamline::fg_kind_for(&launcher_settings::value(launcher_settings::FG_TYPE));
        crate::streamline::request_framegen(times, kind);
    }
    if saved.iter().any(|(var, _)| *var == launcher_settings::DLSS_PRESET)
        && let Some(preset) = crate::streamline::plan::preset(&launcher_settings::value(launcher_settings::DLSS_PRESET))
    {
        crate::streamline::set_dlss_preset(preset);
    }
}

/// The menu reverts its changes (NO to keeping them): the choices the rows
/// keep host-side, the Resolution row's, the VSync row's and the launcher
/// rows', go with them.
pub extern "win64" fn victory_settings_reverted() {
    if let Some((w, h)) = unpack(CHOSEN.swap(0, Ordering::Relaxed)) {
        tracing::info!("settings rows: the Resolution choice {w}x{h} is dropped with the menu's other changes");
    }
    let vsync = VSYNC_CHOSEN.swap(NO_VSYNC, Ordering::Relaxed);
    if vsync != NO_VSYNC {
        let name = Row::VSync.value_name(vsync as usize).unwrap_or_default();
        tracing::info!("settings rows: the VSync choice {name} is dropped with the menu's other changes");
    }
    for &row in &LAUNCHER_ROWS {
        if let Some(value) = pending(row) {
            let at = LAUNCHER_ROWS.iter().position(|r| *r == row).expect("a launcher row");
            *PENDING[at].lock().unwrap_or_else(|e| e.into_inner()) = None;
            tracing::info!("settings rows: a choice of {:?} ({value:?}) is dropped with the menu's other changes", row);
        }
    }
}

/// The menu closes: a choice still pending — the Resolution row's, the
/// VSync row's or one of the launcher's — is saved, as the game saves its
/// own settings when the menu is left (and a NO has dropped it already).
pub extern "win64" fn victory_settings_closed() {
    save_resolution();
    save_vsync();
    save_launcher_rows();
}

/// `(w, h)` as one qword, `w | h << 32`.
fn pack((w, h): (u32, u32)) -> u64 {
    u64::from(w) | u64::from(h) << 32
}

/// [`pack`] undone; None for 0 (no size).
fn unpack(packed: u64) -> Option<(u32, u32)> {
    (packed != 0).then_some((packed as u32, (packed >> 32) as u32))
}

/// The index of the entry of `list` nearest by `distance` (the first of
/// equals); 0 for an empty list.
fn nearest<T: Copy>(list: &[T], distance: impl Fn(T) -> u64) -> usize {
    list.iter().enumerate().min_by_key(|&(_, &value)| distance(value)).map_or(0, |(index, _)| index)
}

/// The index of the size in `modes` nearest `(w, h)`.
fn resolution_index(modes: &[(u32, u32)], (w, h): (u32, u32)) -> usize {
    nearest(modes, |(mw, mh)| u64::from(mw.abs_diff(w)) + u64::from(mh.abs_diff(h)))
}

/// The index of the rate in `rates` nearest `num / den` Hz (`den` 0 taken
/// as 1): the rate the row shows, and the one Fullscreen takes
/// (`crate::window_mode`).
pub(crate) fn refresh_index(rates: &[u32], num: u32, den: u32) -> usize {
    let den = u64::from(den.max(1));
    nearest(rates, |hz| (u64::from(hz) * den).abs_diff(u64::from(num)))
}

/// The Window Mode row's index for the member's `value`: Windowed past the
/// three.
fn window_mode_index(value: u32) -> usize {
    if (value as usize) < WINDOW_MODE_NAMES.len() { value as usize } else { 0 }
}

/// The refreshRate member for the rate at `index` of `rates`, `{hz, 1}`;
/// None when `member` already is that rate (or there is none).
fn refresh_member(rates: &[u32], index: usize, member: (u32, u32)) -> Option<(u32, u32)> {
    let hz = *rates.get(index)?;
    (refresh_index(rates, member.0, member.1) != index).then_some((hz, 1))
}

/// The `{u32, u32}` member at `field`.
///
/// # Safety
///
/// `field` points to 8 readable bytes.
unsafe fn read_pair(field: *const u8) -> (u32, u32) {
    let field = field.cast::<u32>();
    // SAFETY: the caller's promise; no alignment is assumed.
    unsafe { (field.read_unaligned(), field.add(1).read_unaligned()) }
}

/// Writes the `{u32, u32}` member at `field`.
///
/// # Safety
///
/// `field` points to 8 writable bytes.
unsafe fn write_pair(field: *mut u8, (a, b): (u32, u32)) {
    let field = field.cast::<u32>();
    // SAFETY: the caller's promise; no alignment is assumed.
    unsafe {
        field.write_unaligned(a);
        field.add(1).write_unaligned(b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::{null, null_mut};

    /// The rows are their members' name hashes (joaat_cs of the names);
    /// every other member is not a row.
    #[test]
    fn rows_are_named_by_their_members() {
        assert_eq!(Row::of(0xd556_d2ea), Some(Row::Resolution));
        assert_eq!(Row::of(0xf4df_495e), Some(Row::RefreshRate));
        assert_eq!(Row::of(0x7c9e_4cac), Some(Row::WindowMode));
        assert_eq!(Row::of(0xe9e6_7b25), Some(Row::VSync));
        assert_eq!(Row::of(FRAMEGEN), Some(Row::FrameGen));
        assert_eq!(Row::of(FG_TYPE), Some(Row::FgType));
        assert_eq!(Row::of(DLSS_MODEL), Some(Row::DlssModel));
        assert_eq!(Row::of(0x1388_07b2), None, "uiResolution");
        assert_eq!(victory_row_count(0x1388_07b2), 1);
        assert_eq!(victory_row_text(0x1388_07b2, 0), 0);
        let mut member = [7u32, 9];
        let field = member.as_mut_ptr().cast::<u8>();
        // SAFETY: `member` is 8 bytes, readable and writable.
        unsafe {
            assert_eq!(victory_row_get(0x1388_07b2, null(), field), 0);
            victory_row_set(0x1388_07b2, null_mut(), 1, field);
        }
        assert_eq!(member, [7, 9], "not ours: left alone");
    }

    /// A member's value is shown as the nearest one offered.
    #[test]
    fn members_map_to_the_nearest_value() {
        let modes = [(1280, 720), (1920, 1080), (2560, 1440), (3840, 2160)];
        assert_eq!(resolution_index(&modes, (2560, 1440)), 2);
        assert_eq!(resolution_index(&modes, (2560, 1600)), 2);
        assert_eq!(resolution_index(&modes, (0, 0)), 0);
        assert_eq!(resolution_index(&[], (2560, 1440)), 0);
        let rates = [60, 120, 144];
        assert_eq!(refresh_index(&rates, 60_000, 1001), 0, "59.94 Hz");
        assert_eq!(refresh_index(&rates, 120, 1), 1);
        assert_eq!(refresh_index(&rates, 143_856, 1000), 2);
        assert_eq!(refresh_index(&rates, 0, 0), 0);
        assert_eq!(refresh_index(&rates, 90, 1), 0, "the first of equals");
        assert_eq!(refresh_index(&[], 60, 1), 0);
        assert_eq!(window_mode_index(2), 2);
        assert_eq!(window_mode_index(3), 0);
    }

    /// A rate is written as `{hz, 1}`, and not over a member that already
    /// is that rate.
    #[test]
    fn refresh_rate_is_written_only_when_it_changes() {
        let rates = [60, 120, 144];
        assert_eq!(refresh_member(&rates, 1, (60, 1)), Some((120, 1)));
        assert_eq!(refresh_member(&rates, 0, (60_000, 1001)), None);
        assert_eq!(refresh_member(&rates, 2, (143_856, 1000)), None);
        assert_eq!(refresh_member(&rates, 3, (60, 1)), None);
    }

    /// Window Mode edits its u32 member through the stubs' calls; a step
    /// past the last value is the last.
    #[test]
    fn window_mode_edits_its_member() {
        assert_eq!(victory_row_count(WINDOW_MODE), 3);
        let mut member = 0u32;
        let field = (&raw mut member).cast::<u8>();
        // SAFETY: `member` is 4 bytes, readable and writable.
        unsafe {
            victory_row_set(WINDOW_MODE, null_mut(), 1, field);
            assert_eq!(victory_row_get(WINDOW_MODE, null(), field), 1);
            victory_row_set(WINDOW_MODE, null_mut(), 9, field);
        }
        assert_eq!(member, 2);
        member = 5;
        let field = (&raw mut member).cast::<u8>();
        // SAFETY: as above.
        assert_eq!(unsafe { victory_row_get(WINDOW_MODE, null(), field) }, 0, "past the three: Windowed");
    }

    /// VSync never writes its member (a committed vSync resets the game's
    /// device), nor reads it: it shows its choice, else what the layer
    /// presents with, else Off (the stock presents), and keeps a choice
    /// until the menu is left — the layer then presents with it — or
    /// reverts its changes. (No settings file is bound in the tests: a
    /// saved value is only kept.)
    #[test]
    fn vsync_keeps_its_choice_and_writes_nothing() {
        // (The menu's close and revert also take the other rows' choices.)
        let _shared = launcher_settings::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(victory_row_count(VSYNC), 3);
        assert_eq!(vsync_now(None, None), 0, "never chosen: Off, as the stock presents are");
        assert_eq!(vsync_now(None, Some(2)), 2);
        assert_eq!(vsync_now(Some(1), Some(2)), 1);
        let mut member = 7u32;
        let field = (&raw mut member).cast::<u8>();
        let shown = || {
            // SAFETY: `member` is 4 bytes, readable and writable.
            unsafe { victory_row_get(VSYNC, null(), field) }
        };
        let set = |index: u32| {
            // SAFETY: as above.
            unsafe { victory_row_set(VSYNC, null_mut(), index, field) }
        };
        display_settings::set_vsync(0);
        assert_eq!((shown(), chosen_vsync()), (0, None));
        set(2);
        assert_eq!((shown(), chosen_vsync(), display_settings::vsync()), (2, Some(2), Some(0)), "chosen, not saved yet");
        set(0);
        assert_eq!((shown(), chosen_vsync()), (0, None), "back at what the layer presents with: no choice");
        set(1);
        victory_settings_reverted();
        assert_eq!((shown(), chosen_vsync(), display_settings::vsync()), (0, None, Some(0)), "reverted: dropped");
        set(1);
        victory_settings_closed();
        assert_eq!((shown(), chosen_vsync(), display_settings::vsync()), (1, None, Some(1)), "left: the layer presents with it");
        set(9);
        assert_eq!(shown(), 2, "past the values: the last");
        victory_settings_closed();
        assert_eq!(display_settings::vsync(), Some(2));
        assert_eq!(member, 7, "the member is never written");
    }

    /// The launcher's rows never touch their members and keep a choice
    /// until the menu is left or reverts its changes; what they show is the
    /// choice, else what the launcher setting holds. Leaving the menu takes
    /// the choices as [`take_launcher_choices`] does here, then writes the
    /// launcher's file and asks the layer for them: neither is done in the
    /// tests.
    #[test]
    fn launcher_rows_keep_their_choice_and_write_nothing() {
        let _shared = launcher_settings::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let held = |var: &str| launcher_settings::value(var);
        let was = [held(launcher_settings::FRAMEGEN), held(launcher_settings::FG_TYPE), held(launcher_settings::DLSS_PRESET)];
        let member = [0x1234_5678u32, 0x9abc_def0];
        let field = member.as_ptr().cast::<u8>();
        let shown = |row: u32| {
            // SAFETY: `member` is 8 bytes, readable; the launcher's rows
            // read nothing of it.
            unsafe { victory_row_get(row, null(), field) }
        };
        let set = |row: u32, index: u32| {
            // SAFETY: as above, and writable; nothing is written.
            unsafe { victory_row_set(row, null_mut(), index, field.cast_mut()) }
        };
        let pending_rows = || LAUNCHER_ROWS.iter().filter(|row| pending(**row).is_some()).count();
        assert_eq!((victory_row_count(FRAMEGEN), victory_row_count(FG_TYPE), victory_row_count(DLSS_MODEL)), (6, 4, 6));
        let starts = [shown(FRAMEGEN), shown(FG_TYPE), shown(DLSS_MODEL)];
        assert_eq!(starts[0], 0, "a value the launcher does not take shows as the first");
        assert_eq!(pending_rows(), 0);
        set(FRAMEGEN, 4);
        set(DLSS_MODEL, 1);
        assert_eq!((shown(FRAMEGEN), shown(DLSS_MODEL)), (4, 1));
        assert_eq!(pending_rows(), 2, "two choices not saved yet");
        set(DLSS_MODEL, 0);
        assert_eq!(shown(DLSS_MODEL), 0, "back at the held value: no choice");
        assert_eq!(pending_rows(), 1, "the other choice is still pending");
        victory_settings_reverted();
        assert_eq!(shown(FRAMEGEN), starts[0], "reverted: dropped");
        assert_eq!(pending_rows(), 0);
        set(FRAMEGEN, 2);
        set(DLSS_MODEL, 3);
        assert_eq!(
            take_launcher_choices(),
            [(launcher_settings::FRAMEGEN, "3".to_owned()), (launcher_settings::DLSS_PRESET, "j".to_owned())]
        );
        assert_eq!(
            (held(launcher_settings::FRAMEGEN), held(launcher_settings::DLSS_PRESET)),
            ("3".to_owned(), "j".to_owned()),
            "taken: shown as the launcher settings' values"
        );
        assert_eq!((shown(FRAMEGEN), shown(DLSS_MODEL)), (2, 3));
        assert_eq!(pending_rows(), 0, "taken");
        assert_eq!(member, [0x1234_5678, 0x9abc_def0], "the members are never written");
        for (var, value) in [
            (launcher_settings::FRAMEGEN, &was[0]),
            (launcher_settings::FG_TYPE, &was[1]),
            (launcher_settings::DLSS_PRESET, &was[2]),
        ] {
            launcher_settings::set(var, value);
        }
    }

    /// A saved launcher row's line in the log says when it runs: at once where the run takes it
    /// (the FrameGen row saved as "2" while frame generation ran said "the next start runs it").
    #[test]
    fn a_saved_launcher_row_says_when_it_runs() {
        let (now, upscaling, next) =
            ("this run takes it at the next presents", "DLSS takes it from the next upscaling", "the next start runs it");
        assert_eq!(taken(Row::FrameGen, true, true, true), now);
        assert_eq!(taken(Row::FrameGen, false, true, true), next, "frame generation not loaded at the start");
        assert_eq!(taken(Row::FgType, true, true, false), now);
        assert_eq!(taken(Row::FgType, true, false, true), next, "to or from experimental FSR 4");
        assert_eq!(taken(Row::FgType, false, true, true), next);
        assert_eq!(taken(Row::DlssModel, false, false, true), upscaling);
        assert_eq!(taken(Row::DlssModel, true, true, false), next, "no DLSS in this run");
    }

    /// Refresh Rate offers 60 Hz and the host's higher rates, whatever the
    /// host's are, and shows and writes them.
    #[test]
    fn refresh_rate_edits_its_member() {
        let rates = display_settings::refresh_rates();
        assert_eq!(rates.first(), Some(&60), "60 Hz first, no lower rate: {rates:?}");
        assert_eq!(victory_row_count(REFRESH_RATE) as usize, rates.len());
        let sixty = 0;
        let mut member = [60_000u32, 1001];
        let field = member.as_mut_ptr().cast::<u8>();
        // SAFETY: `member` is 8 bytes, readable and writable.
        unsafe {
            assert_eq!(victory_row_get(REFRESH_RATE, null(), field), sixty, "59.94 Hz shown as 60");
            victory_row_set(REFRESH_RATE, null_mut(), sixty, field);
        }
        assert_eq!(member, [60_000, 1001], "already 60 Hz: left alone");
        let field = member.as_mut_ptr().cast::<u8>();
        for index in (0..rates.len() as u32).rev() {
            // SAFETY: as above.
            unsafe {
                victory_row_set(REFRESH_RATE, null_mut(), index, field);
                assert_eq!(victory_row_get(REFRESH_RATE, null(), field), index);
            }
        }
        let written = if rates.len() > 1 { [rates[0], 1] } else { [60_000, 1001] };
        assert_eq!(member, written);
    }

    /// Resolution, where the output does not follow it live, shows the
    /// session's size until a choice is made, then the choice — and never
    /// writes its member. A choice is kept until the menu is left (saved,
    /// then shown as the next start's) or reverts its changes (dropped); the
    /// size the next start runs at already is none. (No settings file is
    /// bound in the tests: a saved choice is only kept.)
    #[test]
    fn resolution_keeps_its_choice_until_the_menu_is_left() {
        // (The menu's close and revert also take the launcher rows' choices.)
        let _shared = launcher_settings::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let modes = display_settings::modes();
        let session = modes.iter().position(|size| *size == (2560, 1440)).unwrap() as u32;
        let last = modes.len() as u32 - 1;
        let other = if session == 0 { 1 } else { 0 };
        let mut member = [2560u32, 1440];
        let field = member.as_mut_ptr().cast::<u8>();
        let shown = || {
            // SAFETY: `member` is 8 bytes, readable and writable.
            unsafe { victory_row_get(RESOLUTION, null(), field) }
        };
        let set = |index: u32| {
            // SAFETY: as above.
            unsafe { victory_row_set(RESOLUTION, null_mut(), index, field) }
        };
        let chosen = || unpack(CHOSEN.load(Ordering::Relaxed));
        let size = |index: u32| Some(modes[index as usize]);
        assert_eq!((shown(), chosen()), (session, None));
        set(last);
        assert_eq!((shown(), chosen()), (last, size(last)));
        set(u32::MAX);
        assert_eq!(shown(), last, "past the values: the last");
        set(session);
        assert_eq!((shown(), chosen()), (session, None), "back at the session's: no choice");
        set(last);
        victory_settings_reverted();
        assert_eq!((shown(), chosen()), (session, None), "reverted: dropped");
        set(last);
        victory_settings_closed();
        assert_eq!((shown(), chosen()), (last, None), "leaving the menu saves it: shown as the next start's");
        set(session);
        assert_eq!(chosen(), size(session), "the session's size is a change from the saved one");
        set(last);
        assert_eq!(chosen(), None, "back at the saved one");
        set(other);
        victory_settings_closed();
        assert_eq!((shown(), chosen()), (other, None), "leaving the menu saves it again");
        assert_eq!(member, [2560, 1440]);
    }

    /// Every value's name is answered under the key the stub binds.
    #[test]
    fn value_names_are_registered_under_their_keys() {
        let name = |row: u32, index: u32| {
            let key = victory_row_text(row, index);
            assert_ne!(key, 0);
            assert_eq!(key, pc_text::value_key(row, index));
            let text = pc_text::victory_text(key);
            assert!(!text.is_null(), "{row:#x} {index}");
            // SAFETY: a NUL-terminated string that lives for the process.
            unsafe { std::ffi::CStr::from_ptr(text.cast()) }.to_str().unwrap().to_owned()
        };
        for (index, expected) in WINDOW_MODE_NAMES.iter().enumerate() {
            assert_eq!(name(WINDOW_MODE, index as u32), *expected);
        }
        for (index, expected) in VSYNC_NAMES.iter().enumerate() {
            assert_eq!(name(VSYNC, index as u32), *expected);
        }
        let (w, h) = display_settings::modes()[0];
        assert_eq!(name(RESOLUTION, 0), format!("{w} x {h}"));
        assert_eq!(name(REFRESH_RATE, 0), format!("{} Hz", display_settings::refresh_rates()[0]));
        let rows: [(u32, &[(&str, &str)]); 3] = [(FRAMEGEN, &FRAMEGEN_VALUES), (FG_TYPE, &FG_TYPE_VALUES), (DLSS_MODEL, &MODEL_VALUES)];
        for (row, values) in rows {
            for (index, (_, expected)) in values.iter().enumerate() {
                assert_eq!(name(row, index as u32), *expected);
            }
            assert_eq!(victory_row_text(row, values.len() as u32), 0, "past the values");
        }
        assert_eq!(victory_row_text(WINDOW_MODE, 3), 0, "past the values");
    }
}
