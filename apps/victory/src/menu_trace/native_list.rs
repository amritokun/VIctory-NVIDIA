//! The title's native list row (◀ ▶), driven by a VIctory [`ListSetting`].
//!
//! This is the only place that touches the title's row objects. The title
//! makes a list row from a pooled row: cleared fields, a setting descriptor,
//! then the option type's function table. We do the same to a pooled row
//! the title just appended, but with an empty descriptor (so the title never
//! reflects over a setting of its own) and a copy of the quality list's
//! function table in which four slots are ours:
//!
//! | slot | title's role | ours                                        |
//! |------|--------------|---------------------------------------------|
//! | 7    | refresh      | range 0..=last, value = the chosen option   |
//! | 8    | enabled      | from the setting dependency                 |
//! | 9    | publish      | send enabled, visible, value, index, range  |
//! | 11   | commit       | keep and save the player's pick             |
//!
//! Slot 2 stays the quality list's so the UI draws a ◀ ▶ row. The row's
//! option type ID selects the labels supplied by VIctory.

use std::sync::{Mutex, MutexGuard};

use victory_loader::{LoadedImage, read_memory};

use super::settings_list::{ListSetting, Rows};
use crate::title_pattern::find_once;

/// The quality list's builder case, from its init call through its option
/// type hash: the function tables and defaults every list row gets.
const LIST_CASE: &str = "48 89 F9 48 89 F2 E8 ?? ?? ?? ?? C5 F8 28 05 ?? ?? ?? ?? \
                         48 8D 05 ?? ?? ?? ?? 48 89 07 48 8D 05 ?? ?? ?? ?? 48 89 47 08 \
                         48 8D 05 ?? ?? ?? ?? 48 89 47 10 48 8D 05 ?? ?? ?? ?? 48 89 47 60 \
                         C5 F8 11 47 68 48 C7 47 78 00 00 00 00 C7 47 58 78 2A 1C FF";
/// Sends one int of a row to the UI: (row field, value, ui, key).
const PUBLISH_INT: &str = "48 83 EC 38 4C 89 C0 4C 8B 05 ?? ?? ?? ?? 89 54 24 34 4D 85 C0 74 12 \
                           44 89 4C 24 20 48 8D 54 24 34 49 89 C1 E8 ?? ?? ?? ?? 90 48 83 C4 38 C3";
/// Sends one flag of a row to the UI: (row field, value, ui, key).
const PUBLISH_FLAG: &str = "48 83 EC 38 4C 89 C0 4C 8B 05 ?? ?? ?? ?? 88 54 24 37 4D 85 C0 74 12 \
                            44 89 4C 24 20 48 8D 54 24 37 49 89 C1 E8 ?? ?? ?? ?? 90 48 83 C4 38 C3";
/// The stock list commit posts this event to refresh its UI properties.
const NOTIFY_CHANGED: &str = "56 57 48 83 EC 48 48 8D 7C 24 30 48 89 CE 48 8D 54 24 2C 48 89 F9 \
                              C7 02 17 7E 41 72 E8 ?? ?? ?? ?? 48 8D 05 ?? ?? ?? ?? 48 89 07 48 89 77 10";

/// The quality list's option type hash, kept with its class.
const OPTION_TYPE: u32 = 0xff1c_2a78;
/// The row kind word the title gives list rows (toggles and sliders differ).
const LIST_KIND: u32 = 0xe870_16bd;

/// UI keys the stock list row publishes under.
mod key {
    pub(super) const ENABLED: u32 = 0x654f_7df1;
    pub(super) const VISIBLE: u32 = 0x769b_5cd3;
    pub(super) const VALUE: u32 = 0xf4e5_3011;
    pub(super) const INDEX: u32 = 0x3dbc_f2f4;
    pub(super) const RANGE: u32 = 0x3790_f4f2;
}

/// Row fields, from the stock list row's init, refresh and publish.
mod field {
    pub(super) const SECOND_TABLE: usize = 0x08;
    pub(super) const THIRD_TABLE: usize = 0x10;
    pub(super) const CLEARED: std::ops::Range<usize> = 0x18..0x3b;
    pub(super) const NAME: usize = 0x1c;
    pub(super) const HELP: usize = 0x20;
    pub(super) const KIND: usize = 0x34;
    pub(super) const STATE: usize = 0x38;
    pub(super) const VISIBLE: usize = 0x39;
    pub(super) const EDITABLE: usize = 0x3a;
    pub(super) const DESCRIPTOR: [usize; 3] = [0x40, 0x48, 0x50];
    pub(super) const OPTION_TYPE: usize = 0x58;
    /// Sub-object whose table holds the deleter and commit (slots 10, 11).
    pub(super) const COMMIT_SIDE: usize = 0x60;
    pub(super) const VALUE: usize = 0x68;
    pub(super) const MIN: usize = 0x6c;
    pub(super) const MAX: usize = 0x70;
    pub(super) const STEP: usize = 0x74;
    pub(super) const INDEX: usize = 0x78;
    pub(super) const RANGE: usize = 0x7c;
}

/// Function-table slots we replace (see the module docs).
mod slot {
    pub(super) const REFRESH: usize = 7;
    pub(super) const ENABLED: usize = 8;
    pub(super) const PUBLISH: usize = 9;
    pub(super) const COMMIT_SIDE: usize = 10;
    pub(super) const COMMIT: usize = 11;
}

type Publish = unsafe extern "win64" fn(usize, u32, usize, u32);
type Notify = unsafe extern "win64" fn(usize);

/// What every native list row needs from the title, found once.
pub(super) struct NativeList {
    publish_int: Publish,
    publish_flag: Publish,
    notify_changed: Option<Notify>,
    /// The quality list's table with our slots: 12 entries.
    table: &'static [usize; 12],
    second: usize,
    third: usize,
    defaults: [u8; 16],
}

static NATIVE: std::sync::OnceLock<NativeList> = std::sync::OnceLock::new();
static ROWS: Rows = Rows::new();

#[cfg(test)]
pub(super) fn change_notifier_located() -> bool {
    NATIVE.get().is_some_and(|native| native.notify_changed.is_some())
}

/// The title appends each property key to this inline path before dispatch.
const UI_PATH_CAPACITY: usize = 48;
const UI_PATH_KEYS_OFFSET: usize = 0x10;
const UI_PATH_DEPTH_OFFSET: usize = 0xd0;

#[repr(C)]
struct UiPath {
    data: *const u32,
    count: usize,
    keys: [u32; UI_PATH_CAPACITY],
    depth: i32,
}

const _: () = assert!(std::mem::offset_of!(UiPath, keys) == UI_PATH_KEYS_OFFSET);
const _: () = assert!(std::mem::offset_of!(UiPath, depth) == UI_PATH_DEPTH_OFFSET);

impl UiPath {
    fn copy_keys(ui: usize) -> Option<Vec<u32>> {
        let header = read_memory(ui, UI_PATH_KEYS_OFFSET)?;
        let data = usize::from_le_bytes(header[..8].try_into().ok()?);
        let count = usize::from_le_bytes(header[8..].try_into().ok()?);
        if data != ui.checked_add(UI_PATH_KEYS_OFFSET)? || !(1..UI_PATH_CAPACITY).contains(&count) {
            return None;
        }
        let depth = read_memory(ui.checked_add(UI_PATH_DEPTH_OFFSET)?, 4)?;
        if i32::from_le_bytes(depth.try_into().ok()?) != count as i32 {
            return None;
        }
        let bytes = read_memory(data, count * size_of::<u32>())?;
        Some(bytes.as_chunks::<4>().0.iter().copied().map(u32::from_le_bytes).collect())
    }

    fn with_keys(keys: &[u32], send: impl FnOnce(usize)) {
        let mut path = Self {
            data: std::ptr::null(),
            count: keys.len(),
            keys: [0; UI_PATH_CAPACITY],
            depth: keys.len() as i32,
        };
        path.keys[..keys.len()].copy_from_slice(keys);
        path.data = path.keys.as_ptr();
        send((&raw mut path) as usize);
    }
}

// Publication and commit can arrive on different title threads. This registry
// owns only widget keys and is cleared when the title releases the old rows.
static PUBLISHED_PATHS: Mutex<Vec<(usize, Vec<u32>)>> = Mutex::new(Vec::new());

fn published_paths() -> MutexGuard<'static, Vec<(usize, Vec<u32>)>> {
    PUBLISHED_PATHS.lock().unwrap_or_else(|error| error.into_inner())
}


fn remember_path(paths: &mut Vec<(usize, Vec<u32>)>, row: usize, keys: Vec<u32>) {
    // A visible slot can be reused by a different row after scrolling.
    paths.retain(|(bound, path)| *bound != row && *path != keys);
    paths.push((row, keys));
}

/// The native property publisher skips a dispatch when the supplied cache
/// already has this value. Rendering must still receive a UI update after
/// Refresh, which writes the same values into the row's native fields.
unsafe fn send_property(publisher: Publish, value: u32, ui: usize, key: u32) {
    let mut cache = !value;
    // SAFETY: callers provide the title's synchronous property publisher and
    // a live path. The publisher reads and updates this scratch cache.
    unsafe { publisher((&raw mut cache) as usize, value, ui, key) };
}


impl NativeList {
    /// The title has freed the previous screen's rows before rebuilding.
    pub(super) fn clear_rows(&self) {
        ROWS.clear();
        published_paths().clear();
    }

    /// Finds the title's list row parts; None (said why) in another build.
    pub(super) fn locate(image: &LoadedImage) -> Option<&'static Self> {
        let case = find_once(image, "native list builder", LIST_CASE)?;
        let publish_int = find_once(image, "native row int publisher", PUBLISH_INT)?;
        let publish_flag = find_once(image, "native row flag publisher", PUBLISH_FLAG)?;
        let notify_changed = find_once(image, "settings changed notifier", NOTIFY_CHANGED);
        let base = image.base();
        let at = base + case;
        // SAFETY: the pattern matched these instructions; each rel32 is read
        // from inside the matched bytes.
        let (defaults, table, second, third, side) = unsafe {
            (
                rel(at, 15, 19),
                rel(at, 22, 26),
                rel(at, 32, 36),
                rel(at, 43, 47),
                rel(at, 54, 58),
            )
        };
        // Our copy serves the commit side from its slot 10: only valid if the
        // title's commit-side table is the primary table's slot 10, and all
        // we read lies inside the image.
        let end = base + image.info().size_of_image as usize;
        if side != table + slot::COMMIT_SIDE * 8
            || table < base
            || table + 12 * 8 > end
            || defaults + 16 > end
        {
            eprintln!(
                "VIctory: native list rows not installed: the list row tables have another layout"
            );
            return None;
        }
        // SAFETY: checked just above: the quality list's 12-entry function
        // table and its 16 default bytes, inside the mapped image.
        let (mut copy, defaults) = unsafe {
            (
                std::ptr::read_unaligned(table as *const [usize; 12]),
                std::ptr::read_unaligned(defaults as *const [u8; 16]),
            )
        };
        copy[slot::REFRESH] = refresh as *const () as usize;
        copy[slot::ENABLED] = enabled as *const () as usize;
        copy[slot::PUBLISH] = publish as *const () as usize;
        copy[slot::COMMIT] = commit as *const () as usize;
        // SAFETY: both publishers matched their patterns, whose signature is
        // (row field, value, ui, key).
        let native = unsafe {
            Self {
                publish_int: std::mem::transmute::<usize, Publish>(base + publish_int),
                publish_flag: std::mem::transmute::<usize, Publish>(base + publish_flag),
                notify_changed: notify_changed.map(|rva| std::mem::transmute::<usize, Notify>(base + rva)),
                table: Box::leak(Box::new(copy)),
                second,
                third,
                defaults,
            }
        };
        tracing::info!(target: "menu_trace", table = %format_args!("title+{:#x}", table - base),
                       "native list row located");
        NATIVE.set(native).ok()?;
        NATIVE.get()
    }

    pub(super) fn option_type(setting: &'static ListSetting) -> Option<u32> {
        let labels: Vec<_> = setting.labels().iter().map(|label| label.id()).collect();
        super::option_labels::register(
            setting as *const ListSetting as usize,
            setting.name().id(),
            &labels,
            OPTION_TYPE,
        )
    }

    /// Turns the pooled row the title just appended into a list row.
    ///
    /// # Safety
    /// The row is live and has yet to be shown. Call only on the menu thread.
    pub(super) unsafe fn adopt(&self, row: usize, setting: &'static ListSetting, option_type: u32) {
        ROWS.bind(row, setting);
        // SAFETY: the caller's row; these stores mirror the title's init
        // and list builder, minus the descriptor (left empty on purpose).
        unsafe {
            std::ptr::write_bytes(
                (row + field::CLEARED.start) as *mut u8,
                0,
                field::CLEARED.len(),
            );
            for off in field::DESCRIPTOR {
                put(row, off, 0usize);
            }
            // The whole 8-byte word: the type hash is written below, the
            // 4 bytes after it stay 0 as the title's init leaves them.
            put(row, field::OPTION_TYPE, 0usize);
            put(row, field::EDITABLE, 1u8);
            put(row, 0, self.table.as_ptr() as usize);
            put(row, field::SECOND_TABLE, self.second);
            put(row, field::THIRD_TABLE, self.third);
            put(
                row,
                field::COMMIT_SIDE,
                self.table.as_ptr().add(slot::COMMIT_SIDE) as usize,
            );
            put(row, field::VALUE, self.defaults);
            put(row, field::INDEX, 0usize);
            put(row, field::OPTION_TYPE, option_type);
            put(row, field::NAME, setting.name().id());
            put(row, field::HELP, setting.help(false).id());
            put(row, field::KIND, LIST_KIND);
        }
        // The builder's defaults leave max = min, so ◀ ▶ could not move;
        // the title refreshes each row it builds, and so do we.
        refresh(row);
    }
}

/// The target of a rel32 at `at + disp`, relative to `at + next`.
///
/// # Safety
/// `at + disp` is readable (inside matched code).
unsafe fn rel(at: usize, disp: usize, next: usize) -> usize {
    // SAFETY: the caller's guarantee.
    let d = unsafe { std::ptr::read_unaligned((at + disp) as *const i32) };
    (at + next).wrapping_add_signed(d as isize)
}

/// Stores `value` at `row + off`.
///
/// # Safety
/// The caller owns the row's memory for the store.
unsafe fn put<T>(row: usize, off: usize, value: T) {
    // SAFETY: the caller's guarantee.
    unsafe { std::ptr::write_unaligned((row + off) as *mut T, value) }
}

/// Reads the i32 at `row + off`.
///
/// # Safety
/// As [`put`].
unsafe fn get_i32(row: usize, off: usize) -> i32 {
    // SAFETY: the caller's guarantee.
    unsafe { std::ptr::read_unaligned((row + off) as *const i32) }
}

/// Slot 7: the row's range and value, from its setting.
extern "win64" fn refresh(row: usize) {
    let Some(bound) = ROWS.get(row) else { return };
    let (chosen, last) = bound.setting.selection();
    let (chosen, last) = (chosen as u32, last as u32);
    // SAFETY: the title calls this with its live row on the menu thread.
    unsafe {
        put(row, field::HELP, bound.setting.help(bound.save_failed).id());
        put(row, field::MIN, 0u32);
        put(row, field::MAX, last);
        put(row, field::STEP, 1u32);
        put(row, field::VALUE, chosen);
        put(row, field::INDEX, chosen);
        put(row, field::RANGE, last);
    }
    tracing::debug!(target: "menu_trace", row = %format_args!("{row:#x}"), chosen, last, "list row refresh");
}

/// Slot 8: publishes whether this control applies to the selected provider.
extern "win64" fn enabled(row: usize) -> bool {
    let enabled = ROWS.get(row).is_some_and(|bound| bound.setting.enabled());
    // SAFETY: this is a live row on the menu thread.
    unsafe { put(row, field::STATE, u8::from(!enabled)) };
    enabled
}

/// Slot 9: sends the row's state to the UI context `ui`.
///
/// `ui` lives on the caller's stack: valid during this call only. Never
/// keep it (publishing to it later wrote through a dangling pointer).
extern "win64" fn publish(row: usize, ui: usize) {
    if ROWS.get(row).is_none() {
        return;
    }
    if let Some(keys) = UiPath::copy_keys(ui) {
        let mut paths = published_paths();
        let previous_row = paths.iter().find(|(_, path)| *path == keys).map(|(row, _)| *row);
        tracing::debug!(target: "menu_trace", row, ?keys, ?previous_row,
            thread = ?std::thread::current().id(), "native widget path captured");
        remember_path(&mut paths, row, keys);
    } else if let Some(header) = read_memory(ui, UI_PATH_KEYS_OFFSET) {
        let data = usize::from_le_bytes(header[..8].try_into().unwrap());
        let count = usize::from_le_bytes(header[8..].try_into().unwrap());
        let depth = read_memory(ui.saturating_add(UI_PATH_DEPTH_OFFSET), 4)
            .and_then(|bytes| bytes.try_into().ok()).map(i32::from_le_bytes);
        tracing::debug!(target: "menu_trace", row, count, ?depth,
            inline = ui.checked_add(UI_PATH_KEYS_OFFSET) == Some(data), "native widget path rejected");
    }
    publish_values(row, ui, false);
}

fn publish_values(row: usize, ui: usize, replay: bool) {
    let (Some(native), Some(bound)) = (NATIVE.get(), ROWS.get(row)) else {
        return;
    };
    if ui == 0 {
        return;
    }
    let (chosen, last) = bound.setting.selection();
    let (chosen, last) = (chosen as u32, last as u32);
    let available = u32::from(bound.setting.enabled());
    // SAFETY: a live bound row and a live widget path supplied by the title or rebuilt above. Each
    // publisher dispatches synchronously using private scratch storage.
    unsafe {
        put(row, field::HELP, bound.setting.help(bound.save_failed).id());
        put(row, field::STATE, u8::from(available == 0));
        put(row, field::EDITABLE, available as u8);
        put(row, field::VISIBLE, available as u8);
        if !replay {
            send_availability(native, available, ui);
        }
        send_property(native.publish_int, chosen, ui, key::VALUE);
        send_property(native.publish_int, chosen, ui, key::INDEX);
        send_property(native.publish_int, last, ui, key::RANGE);
        if replay {
            // Repaint availability after the option value and counter updates.
            send_availability(native, available, ui);
        }
    }
    tracing::debug!(target: "menu_trace", row = %format_args!("{row:#x}"), chosen, last, available, replay,
                   "list row publish");
}

/// Sends the editable state and the title widget's lock-presentation flag.
unsafe fn send_availability(native: &NativeList, available: u32, ui: usize) {
    // SAFETY: the caller supplies the live UI path for this row.
    unsafe {
        send_property(native.publish_flag, available, ui, key::ENABLED);
        send_property(native.publish_flag, available, ui, key::VISIBLE);
    }
}

fn republish_rows() {
    let paths = published_paths().clone();
    tracing::debug!(target: "menu_trace", rows = paths.len(), thread = ?std::thread::current().id(), "refreshing native widget paths");
    for (row, path) in paths {
        refresh(row);
        UiPath::with_keys(&path, |ui| publish_values(row, ui, true));
    }
}


/// Slot 11, called through the commit side at row+0x60 after ◀ or ▶: keep
/// and save the pick.
///
/// Refreshes the custom row before asking the title to republish the list.
extern "win64" fn commit(side: usize) {
    let row = side - field::COMMIT_SIDE;
    let Some(bound) = ROWS.get(row) else { return };
    // SAFETY: live row, menu thread.
    let raw = unsafe { get_i32(row, field::VALUE) };
    let (min, max, step) = unsafe {
        (get_i32(row, field::MIN), get_i32(row, field::MAX), get_i32(row, field::STEP))
    };
    let (chosen, last) = bound.setting.selection();
    let choice = bound.setting.choice_from_input(raw, chosen, last);
    tracing::debug!(target: "menu_trace", setting = bound.setting.name().english(),
        row = %format_args!("{row:#x}"), raw, choice, min, max, step, chosen, last, "list row commit");
    if bound.setting.enabled() {
        let result = bound.setting.choose(choice);
        ROWS.result(row, result.is_err());
        if let Err(e) = result {
            tracing::warn!(target: "menu_trace", raw, error = %e, "menu choice not saved, kept the old one");
        }
    }
    refresh(row);
    if let Some(notify_changed) = NATIVE.get().and_then(|native| native.notify_changed) {
        // SAFETY: the matched notifier takes the setting context. VIctory rows
        // have an empty context, so this posts the menu update with no stock setting.
        unsafe { notify_changed(0) };
        tracing::debug!(target: "menu_trace", row = %format_args!("{row:#x}"), "list row change posted");
    }
    republish_rows();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copied_ui_path_can_be_rebuilt_without_title_pointers() {
        let keys = [1, 2, 3, 4, 5];
        UiPath::with_keys(&keys, |ui| assert_eq!(UiPath::copy_keys(ui).as_deref(), Some(keys.as_slice())));
        assert!(UiPath::copy_keys(0).is_none());
    }

    #[test]
    fn rebinding_a_widget_slot_evicts_the_old_row() {
        let mut paths = Vec::new();
        remember_path(&mut paths, 1, vec![10]);
        remember_path(&mut paths, 2, vec![20]);
        remember_path(&mut paths, 1, vec![20]);
        assert_eq!(paths, [(1, vec![20])]);
    }

    #[test]
    fn publication_uses_a_cache_value_that_forces_dispatch() {
        unsafe extern "win64" fn record(cache: usize, value: u32, result: usize, _: u32) {
            if unsafe { (cache as *const u32).read_unaligned() } != value {
                unsafe { (result as *mut Option<u32>).write(Some(value)) };
            }
        }
        for value in [0, 1, 3, u32::MAX] {
            let mut result = None;
            unsafe { send_property(record, value, (&raw mut result) as usize, 0) };
            assert_eq!(result, Some(value));
        }
    }
}
