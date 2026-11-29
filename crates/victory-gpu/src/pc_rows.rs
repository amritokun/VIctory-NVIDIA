//! The host half of the Resolution, Refresh Rate, Window Mode and VSync
//! rows of the game's Settings > DISPLAY page. Their widgets are the
//! title's u32 steppers with VIctory's vtables
//! (`apps/victory/src/pc_settings.rs`, cave C2): the count, get and set
//! slots are stubs in VIctory's near page that call the four functions here
//! by address, on the title's UI thread.
//!
//! A row is named by its member's name hash (joaat_cs of the member's
//! name) and edits that member in the menu's working copy of the settings:
//! the `field` the stubs pass (`[widget+0x50]`) is resolutionFullscreen's
//! `{w, h}`, refreshRate's `{num, den}`, adapterIndex's u32 (Window Mode)
//! or vSync's u32. Leaving the menu with its changes kept commits the
//! working copy. The Resolution row writes its member too where the
//! session's output follows it live (the native output path with the rows,
//! Series X: [`follow_output_live`]): the menu's apply then makes the size
//! the output, and the game resets its device to it ([`output_applied`],
//! which also saves it for the next start). Elsewhere the output is fixed
//! when the image is prepared: the row keeps its choice for the next start
//! and never writes the settings. That choice is saved when the menu is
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

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{LazyLock, Once};

use crate::display_settings::{self, WINDOW_MODE_NAMES};
use crate::pc_text;

/// resolutionFullscreen's name hash: the Resolution row.
pub const RESOLUTION: u32 = 0xd556_d2ea;
/// refreshRate's: the Refresh Rate row.
pub const REFRESH_RATE: u32 = 0xf4df_495e;
/// adapterIndex's: the Window Mode row.
pub const WINDOW_MODE: u32 = 0x7c9e_4cac;
/// vSync's: the VSync row.
pub const VSYNC: u32 = 0xe9e6_7b25;

/// The VSync row's values, the game's vSync 0..=2.
const VSYNC_NAMES: [&str; 3] = ["Off", "Every Refresh", "Every Second Refresh"];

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

/// One of the rows; its value is its member's name hash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
enum Row {
    Resolution = RESOLUTION,
    RefreshRate = REFRESH_RATE,
    WindowMode = WINDOW_MODE,
    VSync = VSYNC,
}

impl Row {
    const ALL: [Row; 4] = [Row::Resolution, Row::RefreshRate, Row::WindowMode, Row::VSync];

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
    /// three shown as Windowed. VSync: the member, a value past the three
    /// shown as every second refresh (as the layer takes it).
    ///
    /// # Safety
    ///
    /// `field` is the row's member: 8 readable bytes for Resolution and
    /// Refresh Rate, 4 for Window Mode and VSync.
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
            // SAFETY: the caller's promise.
            Row::VSync => vsync_index(unsafe { field.cast::<u32>().read_unaligned() }),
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
/// Rate, Window Mode and VSync write the value into `field`, the working
/// copy the menu commits — a rate as `{hz, 1}`, and only when it is another
/// rate than the member's — and so does Resolution where the output follows
/// it live. Elsewhere Resolution keeps its choice until the menu is left
/// ([`choose_resolution`]) and leaves the settings alone. Nothing for a row
/// that is not ours. `widget` is only logged.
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
        Row::WindowMode | Row::VSync => unsafe { field.cast::<u32>().write_unaligned(index as u32) },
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

/// The menu reverts its changes (NO to keeping them): the Resolution row's
/// choice goes with them.
pub extern "win64" fn victory_settings_reverted() {
    if let Some((w, h)) = unpack(CHOSEN.swap(0, Ordering::Relaxed)) {
        tracing::info!("settings rows: the Resolution choice {w}x{h} is dropped with the menu's other changes");
    }
}

/// The menu closes: a Resolution choice still pending is saved, as the game
/// saves its own settings when the menu is left (and a NO has dropped it
/// already).
pub extern "win64" fn victory_settings_closed() {
    save_resolution();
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

/// The VSync row's index for the member's `value`: every second refresh
/// past the three, as the layer takes it (`display_settings`).
fn vsync_index(value: u32) -> usize {
    (value as usize).min(VSYNC_NAMES.len() - 1)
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
        assert_eq!(vsync_index(1), 1);
        assert_eq!(vsync_index(7), 2, "past the three: every second refresh");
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

    /// VSync edits its u32 member as Window Mode does.
    #[test]
    fn vsync_edits_its_member() {
        assert_eq!(victory_row_count(VSYNC), 3);
        let mut member = 2u32;
        let field = (&raw mut member).cast::<u8>();
        // SAFETY: `member` is 4 bytes, readable and writable.
        unsafe {
            assert_eq!(victory_row_get(VSYNC, null(), field), 2);
            victory_row_set(VSYNC, null_mut(), 0, field);
            assert_eq!(victory_row_get(VSYNC, null(), field), 0);
            victory_row_set(VSYNC, null_mut(), 5, field);
        }
        assert_eq!(member, 2);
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
        assert_eq!(victory_row_text(WINDOW_MODE, 3), 0, "past the values");
    }
}
