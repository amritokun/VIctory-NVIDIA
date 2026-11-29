//! Build the native Graphics tab with VIctory's controls.

use std::cell::Cell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::Result;
use victory_loader::{LoadedImage, Redirect, read_memory};

use crate::title_pattern::{find_once, matches as pattern_matches, parse_pattern};

use super::GRAPHICS_LABEL;
use super::upscaling::UpscalingSection;

const DISPLAY_LABEL: u32 = 0x8cb1_18f1;
const VISIT_SITE: &str = "48 8D 54 24 40 49 89 73 18 4C 89 1A 4C 89 4A 08 \
                          4C 8D 0D ?? ?? ?? ?? 4C 89 52 10 4C 89 4A 18 E8 ?? ?? ?? ?? \
                          48 8D 54 24 34";
const VISIT_CALL: usize = 31;
const VISIT_ENTRY: &str = "48 83 EC 58 48 8D 44 24 28 4C 8D 0D ?? ?? ?? ?? \
                           48 89 10 48 8D 54 24 38 4C 89 40 08 4C 8D 05 2D 00 00 00";
const MAKE_SITE: &str = "C5 F8 29 01 48 8B 43 10 48 89 41 10 E8 ?? ?? ?? ?? 48 85 C0 74 ??";
const MAKE_CALL: usize = 12;
const MAKE_ENTRY: &str = "56 57 53 48 83 EC 20 48 8B 01 48 89 CE 48 85 C0 74 ?? \
                           48 8B 40 08 48 8B 08";
const FINALIZE_SITE: &str = "48 8D 54 24 34 48 89 F1 89 2A E8 ?? ?? ?? ?? \
                             89 C7 8B 03 3D DF 3A 24 1B";
const FINALIZE_CALL: usize = 10;
const FINALIZE_ENTRY: &str = "41 56 56 57 53 48 83 EC 28 48 89 CF 48 8B 89 20 02 00 00 \
                              48 89 D6 44 8B 87 1C 02 00 00";
// The settings group's visible header, just before the UI item is created.
const HEADER_SITE: &str = "41 C7 02 16 D6 73 71 48 8B 4E 08 4C 8B 4E 10 8B 11 \
                           48 89 F9 4C 89 54 24 20 E8 ?? ?? ?? ?? 4C 8B 7E 08";
const HEADER_CALL: usize = 25;
const HEADER_ENTRY: &str = "41 57 41 56 41 55 41 54 56 57 53 48 83 EC 20 \
                            44 39 81 04 01 00 00 0F 86 ?? ?? ?? ?? 4C 8B A1 08 01 00 00";
// The constructor call for the shared settings row pool. The caller passes
// the configured row capacity and the 0x90-byte slot size.
const ROW_POOL_SITE: &str = "41 B8 DD E5 4A B7 41 89 C1 E8 ?? ?? ?? ?? \
                             31 C9 B2 05 89 C6 E8 ?? ?? ?? ?? 48 8D 4C 24 20 \
                             48 89 C2 E8 ?? ?? ?? ?? B9 38 00 00 00 E8 ?? ?? ?? ?? \
                             48 89 C7 48 85 C0 74 18 48 89 F9 89 F2 41 B8 90 00 00 00 \
                             48 C7 47 20 00 00 00 00 E8 ?? ?? ?? ?? \
                             48 8B 4C 24 20 48 89 3D ?? ?? ?? ??";
const ROW_POOL_CALL: usize = 0x4b;
const ROW_POOL_ENTRY: &str = "44 89 C5 89 D7 8B 05 ?? ?? ?? ?? 44 89 C3 48 89 CE \
                              0F AF EA";
const ROW_POOL_ENTRY_OFFSET: usize = 0x45;
const ROW_POOL_SLOT_BYTES: u32 = 0x90;
const ROW_POOL_END: u32 = 0x1fffe;
const OWNER_TAB: usize = 0x22c;
const MAX_ROWS: u32 = 96;

type Visit = extern "win64" fn(usize, usize, usize);
type Make = extern "win64" fn(usize) -> usize;
type Finalize = extern "win64" fn(usize, usize) -> u32;
static FINALIZE: OnceLock<Finalize> = OnceLock::new();
type PublishHeader = extern "win64" fn(usize, u32, u32, usize, usize);
static PUBLISH_HEADER: OnceLock<PublishHeader> = OnceLock::new();
type InitRowPool = extern "win64" fn(usize, u32, u32);
static INIT_ROW_POOL: OnceLock<InitRowPool> = OnceLock::new();
static ROW_POOL_EXPANDED: AtomicBool = AtomicBool::new(false);

#[cfg(test)]
static TRACE_INSTALLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(test)]
static HEADER_TRACE_INSTALLED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[cfg(test)]
pub(super) fn group_trace_installed() -> bool {
    TRACE_INSTALLED.load(std::sync::atomic::Ordering::Relaxed)
        && HEADER_TRACE_INSTALLED.load(std::sync::atomic::Ordering::Relaxed)
}

struct Hooks {
    visit: Visit,
    make: Make,
    image_base: usize,
    image_size: usize,
    upscaling: UpscalingSection,
    trace_groups: bool,
    stock_probe: bool,
    combined_probe: bool,
}

static HOOKS: OnceLock<Hooks> = OnceLock::new();

#[derive(Clone, Copy)]
struct VisitState {
    label: u32,
    made: u32,
    last_named: u32,
    unnamed_run: u8,
}

impl VisitState {
    const fn new(label: u32) -> Self {
        Self { label, made: 0, last_named: 0, unnamed_run: 0 }
    }

    fn build_row(&mut self, stock_probe: bool, build_stock: impl FnOnce() -> usize) -> usize {
        if self.label == GRAPHICS_LABEL && !stock_probe {
            self.made += 1;
            // A null result bypasses the title's initialization and append.
            return 0;
        }
        let row = build_stock();
        if row != 0 && matches!(self.label, DISPLAY_LABEL | GRAPHICS_LABEL) {
            self.made += 1;
        }
        row
    }
}

/// Stock rows are included by default; explicit values retain diagnostic modes.
fn stock_probe_mode(probe: Option<&std::ffi::OsStr>) -> (bool, bool) {
    match probe {
        None => (true, true),
        Some(value) if value == std::ffi::OsStr::new("combined") => (true, true),
        Some(value) if value == std::ffi::OsStr::new("1") => (true, false),
        Some(value) if value == std::ffi::OsStr::new("0") => (false, false),
        _ => (false, false),
    }
}

thread_local! {
    static VISIT: Cell<VisitState> = const { Cell::new(VisitState::new(0)) };
}

pub(super) fn install(image: &LoadedImage, trace_groups: bool) -> Result<bool> {
    let Some((visit_site, visit)) = locate_call(
        image,
        "settings row visitor",
        VISIT_SITE,
        VISIT_CALL,
        VISIT_ENTRY,
    ) else {
        return Ok(false);
    };
    let Some((make_site, make)) = locate_call(
        image,
        "settings row factory",
        MAKE_SITE,
        MAKE_CALL,
        MAKE_ENTRY,
    ) else {
        return Ok(false);
    };
    let Some(upscaling) = UpscalingSection::locate(image) else {
        return Ok(false);
    };
    // Stock Graphics rows are included with their text IDs patched by default.
    // "1" is stock-only; "0" is VIctory-only; "combined" is the default.
    let probe = std::env::var_os("VICTORY_MENU_STOCK_PROBE");
    let (stock_probe, combined) = stock_probe_mode(probe.as_deref());
    let combined_probe = combined && install_row_pool(image)?;
    if combined && !combined_probe {
        eprintln!("VIctory: shared stock Graphics row pool could not be expanded; custom rows were not appended");
    }
    let image_base = image.base();
    // SAFETY: both original callees and the argument setup at their call sites
    // were identified above. The loaded image is live for the title's lifetime.
    let hooks = unsafe {
        Hooks {
            visit: std::mem::transmute::<usize, Visit>(image_base + visit),
            make: std::mem::transmute::<usize, Make>(image_base + make),
            image_base,
            image_size: image.info().size_of_image as usize,
            upscaling,
            trace_groups,
            stock_probe,
            combined_probe,
        }
    };
    if HOOKS.set(hooks).is_err() {
        return Ok(false);
    }
    // Install the observer first so a refused visit hook leaves it inactive.
    for (site, handler) in [
        (make_site, make_row as *const () as usize),
        (visit_site, visit_rows as *const () as usize),
    ] {
        // SAFETY: the site is a verified call and no title thread has started.
        if let Redirect::Refused(why) = unsafe { image.redirect_call(site, handler) }? {
            eprintln!("VIctory: menu row trace: call at title+{site:#x}: {why}");
            return Ok(false);
        }
    }
    if trace_groups {
        install_group_trace(image)?;
        install_header_trace(image)?;
    }
    eprintln!("VIctory: native Graphics row guard armed");
    Ok(true)
}

fn install_header_trace(image: &LoadedImage) -> Result<()> {
    let Some((site, target)) = locate_call(
        image,
        "settings header publication",
        HEADER_SITE,
        HEADER_CALL,
        HEADER_ENTRY,
    ) else {
        return Ok(());
    };
    // SAFETY: the checked caller passes the menu owner, logical row, slot,
    // widget path, and item type. The title uses no return value here.
    let original = unsafe { std::mem::transmute::<usize, PublishHeader>(image.base() + target) };
    if PUBLISH_HEADER.set(original).is_ok() {
        // SAFETY: the call and handler ABI are verified before the title runs.
        match unsafe { image.redirect_call(site, publish_header as *const () as usize) }? {
            Redirect::Done { .. } => {
                #[cfg(test)]
                HEADER_TRACE_INSTALLED.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            Redirect::Refused(why) => eprintln!("VIctory: settings header trace not installed: {why}"),
        }
    }
    Ok(())
}

extern "win64" fn publish_header(owner: usize, row: u32, slot: u32, path: usize, kind: usize) {
    let Some(original) = PUBLISH_HEADER.get() else { return };
    if let Some(tab) = read_memory(owner + OWNER_TAB, 4)
        .as_deref()
        .and_then(|bytes| i32_at(bytes, 0))
        .map(|tab| tab as u32)
        && matches!(tab, DISPLAY_LABEL | GRAPHICS_LABEL)
    {
        // The builder supplies a widget path and a fixed header item type.
        // The path has a data pointer and count as its first two words.
        let path = read_memory(path, 16).and_then(|bytes| {
            let keys = usize_at(&bytes, 0)?;
            let count = usize_at(&bytes, 8)?;
            (1..=16)
                .contains(&count)
                .then(|| read_memory(keys, count * 4))
                .flatten()
        });
        let keys = path.as_deref().unwrap_or_default().as_chunks::<4>().0
            .iter().map(|key| u32::from_le_bytes(*key)).collect::<Vec<_>>();
        tracing::debug!(target: "menu_trace", tab = %format_args!("{tab:08x}"), row, slot,
                       path = %format_args!("{keys:08x?}"), "native settings header published");
    }
    original(owner, row, slot, path, kind);
}

fn locate_call(
    image: &LoadedImage,
    name: &str,
    site_pattern: &str,
    call_offset: usize,
    entry_pattern: &str,
) -> Option<(usize, usize)> {
    let call = find_once(image, name, site_pattern)? + call_offset;
    let entry = find_once(image, name, entry_pattern)?;
    let code = read_memory(image.base() + call, 5)?;
    if code[0] != 0xe8 || (call + 5).checked_add_signed(i32_at(&code, 1)? as isize) != Some(entry) {
        eprintln!("VIctory: menu row trace: {name} calls a different function");
        return None;
    }
    Some((call, entry))
}

pub(super) fn install_row_pool(image: &LoadedImage) -> Result<bool> {
    let name = "settings row pool initializer";
    let Some(site) = find_once(image, name, ROW_POOL_SITE).map(|at| at + ROW_POOL_CALL) else {
        return Ok(false);
    };
    let Some(target) = read_memory(image.base() + site, 5)
        .and_then(|code| (site + 5).checked_add_signed(i32_at(&code, 1)? as isize))
        .filter(|&at| at + ROW_POOL_ENTRY_OFFSET < image.info().size_of_image as usize)
    else {
        return Ok(false);
    };
    let pattern = parse_pattern(ROW_POOL_ENTRY);
    let entry = image.base() + target + ROW_POOL_ENTRY_OFFSET;
    if read_memory(entry, pattern.len())
        .is_none_or(|code| pattern_matches(&code, &pattern).as_slice() != [0])
    {
        eprintln!("VIctory: {name} calls an unrecognized constructor");
        return Ok(false);
    }
    // SAFETY: the checked call passes the pool, slot count and slot size.
    let original = unsafe { std::mem::transmute::<usize, InitRowPool>(image.base() + target) };
    if INIT_ROW_POOL.set(original).is_err() {
        return Ok(false);
    }
    // SAFETY: the original call and handler ABI are verified before title code runs.
    match unsafe { image.redirect_call(site, init_row_pool as *const () as usize) }? {
        Redirect::Done { .. } => Ok(true),
        Redirect::Refused(why) => {
            eprintln!("VIctory: {name} not redirected: {why}");
            Ok(false)
        }
    }
}

extern "win64" fn init_row_pool(pool: usize, stock_rows: u32, slot_bytes: u32) {
    let Some(original) = INIT_ROW_POOL.get() else { return };
    let capacity = stock_rows.checked_add(UpscalingSection::combined_row_count())
        .filter(|&rows| stock_rows != 0 && rows <= ROW_POOL_END && slot_bytes == ROW_POOL_SLOT_BYTES)
        .unwrap_or(stock_rows);
    original(pool, capacity, slot_bytes);
    if capacity > stock_rows {
        ROW_POOL_EXPANDED.store(true, Ordering::Release);
        tracing::info!(target: "menu_trace", stock_rows, capacity, slot_bytes, "expanded native settings row pool");
    }
}

fn install_group_trace(image: &LoadedImage) -> Result<()> {
    let Some((site, target)) = locate_call(
        image,
        "settings group finalizer",
        FINALIZE_SITE,
        FINALIZE_CALL,
        FINALIZE_ENTRY,
    ) else {
        return Ok(());
    };
    // SAFETY: the checked call takes the menu owner and a row-count pointer.
    let original = unsafe { std::mem::transmute::<usize, Finalize>(image.base() + target) };
    if FINALIZE.set(original).is_ok() {
        // SAFETY: the call and handler ABI are verified and the title has not run.
        match unsafe { image.redirect_call(site, finalize_groups as *const () as usize) }? {
            Redirect::Done { .. } => {
                #[cfg(test)]
                TRACE_INSTALLED.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            Redirect::Refused(why) => eprintln!("VIctory: menu group trace not installed: {why}"),
        }
    }
    Ok(())
}

extern "win64" fn finalize_groups(owner: usize, row_count: usize) -> u32 {
    let Some(original) = FINALIZE.get() else {
        return 0;
    };
    let total = original(owner, row_count);
    if let Some(label) = read_memory(owner + OWNER_TAB, 4)
        .as_deref()
        .and_then(|bytes| i32_at(bytes, 0))
        .map(|label| label as u32)
        && matches!(label, DISPLAY_LABEL | GRAPHICS_LABEL)
    {
        super::upscaling::trace_groups(owner, label, "after native finalization");
    }
    total
}

extern "win64" fn visit_rows(source: usize, visitor: usize, after: usize) {
    let Some(hooks) = HOOKS.get() else { return };
    if !super::GRAPHICS_SECTION.load(std::sync::atomic::Ordering::Acquire) {
        (hooks.visit)(source, visitor, after);
        return;
    }
    // The visitor descriptor starts with its context pointer. The caller
    // writes the selected tab's ID to the context before calling the visitor.
    let context = read_memory(visitor, 8)
        .and_then(|p| usize_at(&p, 0))
        .and_then(|context| read_memory(context, 0x20));
    let label = context
        .as_deref()
        .and_then(|bytes| i32_at(bytes, 0x10))
        .unwrap_or_default() as u32;
    // The title has released all previous groups before visiting the new tab.
    hooks.upscaling.clear_rows();
    // Insert the missing subsection titles first: failure to fit an unrelated
    // stock caption must never suppress Display and Advanced.
    let has_stock_headings = hooks.stock_probe
        && hooks.upscaling.provide_stock_headings(hooks.image_base);
    if hooks.stock_probe {
        let _ = hooks.upscaling.provide_stock_text(hooks.image_base);
    }
    let has_text = hooks.upscaling.provide_text(hooks.image_base);
    let previous = VISIT.replace(VisitState::new(label));
    (hooks.visit)(source, visitor, after);
    let current = VISIT.replace(previous);
    if let Some(owner) = context.as_deref().and_then(|bytes| usize_at(bytes, 0x18))
        && owner != 0
    {
        if label == GRAPHICS_LABEL && has_stock_headings {
            super::upscaling::name_stock_groups(owner);
        }
        let trace = hooks.trace_groups && matches!(label, DISPLAY_LABEL | GRAPHICS_LABEL);
        if trace {
            super::upscaling::trace_groups(owner, label, "after descriptor visit");
        }
        let combined = hooks.combined_probe && ROW_POOL_EXPANDED.load(Ordering::Acquire);
        if label == GRAPHICS_LABEL && has_text && (!hooks.stock_probe || combined) {
            victory_gpu::graphics_settings::log_graphics_memory("native Graphics opened");
            // SAFETY: this is the live menu owner on its menu thread, after
            // traversal and before the title sorts or publishes the groups.
            unsafe {
                if combined {
                    hooks.upscaling.append_stock_groups(owner);
                } else {
                    hooks.upscaling.append(owner);
                }
            };
            if trace {
                super::upscaling::trace_groups(owner, label, "after VIctory rows");
            }
        }
    }
    if matches!(current.label, DISPLAY_LABEL | GRAPHICS_LABEL) {
        tracing::info!(target: "menu_trace", tab = %format_args!("{:08x}", current.label),
                       descriptors = current.made, "native settings descriptors visited");
    }
}

extern "win64" fn make_row(descriptor: usize) -> usize {
    let Some(hooks) = HOOKS.get() else { return 0 };
    let mut state = VISIT.get();
    let row = state.build_row(hooks.stock_probe, || (hooks.make)(descriptor));
    if row != 0 && state.label == GRAPHICS_LABEL && hooks.stock_probe {
        name_unnamed_row(row, &mut state);
        make_stock_row_read_only(row);
    }
    if matches!(state.label, DISPLAY_LABEL | GRAPHICS_LABEL) {
        VISIT.set(state);
    }
    if row != 0 && matches!(state.label, DISPLAY_LABEL | GRAPHICS_LABEL) && hooks.trace_groups && state.made <= MAX_ROWS {
        record_row(hooks, state, row);
    }
    row
}

fn record_row(hooks: &Hooks, state: VisitState, row: usize) {
    let Some(bytes) = read_memory(row, 0x38) else {
        return;
    };
    let vtable_rva = usize_at(&bytes, 0)
        .and_then(|vtable| vtable.checked_sub(hooks.image_base))
        .filter(|&rva| rva < hooks.image_size);
    let Some(vtable_rva) = vtable_rva else { return };
    let mut fields = [0; 8];
    for (field, bytes) in fields.iter_mut().zip(bytes[0x18..].as_chunks::<4>().0) {
        *field = u32::from_le_bytes(*bytes);
    }
    tracing::info!(target: "menu_trace", tab = %format_args!("{:08x}", state.label),
                   number = state.made, vtable = %format_args!("title+{vtable_rva:#x}"),
                   metadata = %format_args!("{fields:08x?}"), "native settings row metadata");
}

/// Prevents stock Graphics callbacks from reaching the title's unverified
/// save path. The rows remain visible; only VIctory-owned rows are editable.
fn make_stock_row_read_only(row: usize) {
    const EDITABLE: usize = 0x3a;
    // SAFETY: the title's fresh row is on the menu thread. This is the same
    // base-row flag NativeList::adopt sets for VIctory-owned rows.
    unsafe { std::ptr::write_unaligned((row + EDITABLE) as *mut u8, 0) };
}

/// Gives a stock Graphics row that has no name ID (so no text can be found
/// for it) VIctory's IDs, recognised by the named row before it.
fn name_unnamed_row(row: usize, state: &mut VisitState) {
    use victory_core::settings::stock_labels::{unnamed, unnamed_for_locale};
    const NAME: usize = 0x1c;
    const HELP: usize = 0x20;
    let Some(ids) = read_memory(row + NAME, 8) else {
        return;
    };
    let (name, help) = (
        u32::from_le_bytes(ids[..4].try_into().unwrap()),
        u32::from_le_bytes(ids[4..].try_into().unwrap()),
    );
    if name != 0 {
        (state.last_named, state.unnamed_run) = (name, 0);
        if help == 0 {
            give_extra_help(row, name);
        }
        return;
    }
    state.unnamed_run = state.unnamed_run.saturating_add(1);
    let locale = std::env::var("VICTORY_LOCALE").unwrap_or_default();
    let Some(entry) = unnamed(
        unnamed_for_locale(&locale),
        state.last_named,
        state.unnamed_run,
    ) else {
        return;
    };
    // SAFETY: the row the title's factory just returned, on the menu thread,
    // before the caller sees it; the same fields its own init writes.
    unsafe {
        std::ptr::write_unaligned((row + NAME) as *mut u32, entry.name.id());
        if help == 0 {
            std::ptr::write_unaligned((row + HELP) as *mut u32, entry.help.id());
        }
    }
    tracing::debug!(target: "menu_trace", after = %format_args!("{:08x}", state.last_named),
                    nth = state.unnamed_run, name = entry.name.english(), "nameless row named");
}

/// Gives a named stock row without a help ID VIctory's help, if it has one.
fn give_extra_help(row: usize, name: u32) {
    use victory_core::settings::stock_labels::extra_help_for_locale;
    let locale = std::env::var("VICTORY_LOCALE").unwrap_or_default();
    if let Some(extra) = extra_help_for_locale(&locale)
        .iter()
        .find(|e| e.row == name)
    {
        // SAFETY: as in `name_unnamed_row`: the factory's fresh row, its
        // help field, on the menu thread.
        unsafe { std::ptr::write_unaligned((row + 0x20) as *mut u32, extra.help.id()) };
    }
}

fn i32_at(bytes: &[u8], offset: usize) -> Option<i32> {
    Some(i32::from_le_bytes(
        bytes.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

fn usize_at(bytes: &[u8], offset: usize) -> Option<usize> {
    Some(usize::from_le_bytes(
        bytes.get(offset..offset + 8)?.try_into().ok()?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stock_rows_and_custom_rows_are_the_default() {
        assert_eq!(stock_probe_mode(None), (true, true));
        assert_eq!(stock_probe_mode(Some(std::ffi::OsStr::new("combined"))), (true, true));
        assert_eq!(stock_probe_mode(Some(std::ffi::OsStr::new("1"))), (true, false));
        assert_eq!(stock_probe_mode(Some(std::ffi::OsStr::new("0"))), (false, false));
    }

    #[test]
    fn native_graphics_skips_the_stock_factory() {
        let mut visit = VisitState::new(GRAPHICS_LABEL);
        assert_eq!(visit.build_row(false, || panic!("stock factory called")), 0);
        assert_eq!(visit.made, 1);
    }

    #[test]
    fn stock_probe_calls_the_original_graphics_factory() {
        let mut visit = VisitState::new(GRAPHICS_LABEL);
        assert_eq!(visit.build_row(true, || 12), 12);
        assert_eq!(visit.made, 1);
    }

    #[test]
    fn other_tabs_still_call_the_stock_factory() {
        for label in [DISPLAY_LABEL, 0] {
            let mut visit = VisitState::new(label);
            assert_eq!(visit.build_row(false, || 12), 12);
        }
    }
}
