//! Opt-in native Graphics tab for the supported title layout.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use anyhow::Result;
use victory_loader::{LoadedImage, Redirect};

mod menu_text;
mod native_list;
mod option_labels;
mod rows;
mod settings_list;
mod stock_catalogue;
mod upscaling;

use crate::title_pattern::find_once;

/// The section registration function, from its start through its first
/// call that adds a section.
const REGISTER: &str = "56 57 48 83 EC 58 48 89 CE 48 81 C1 D8 0E 00 00 E8 ?? ?? ?? ?? \
                        E8 ?? ?? ?? ?? 48 8D 54 24 54 4C 8D 8E 00 0E 00 00 48 8D 8E 6C 1B 00 00 \
                        49 89 C0 C7 02 65 DA 65 B5 48 89 54 24 20 BA FF FF FF FF E8 ?? ?? ?? ?? \
                        48 8D 54 24 50 48 89 F1 41 B8 0D 3A 68 23 41 B9 53 91 E1 67 \
                        C7 44 24 20 0D 3A 68 23 C7 02 DF 3A 24 1B E8 ?? ?? ?? ??";
/// Bytes of the registration function, through its `ret`.
const REGISTER_SPAN: usize = 0x17b;
/// Where in it the first call that adds a section is.
const FIRST_ADD_CALL: usize = 0x67;
/// How many sections it adds.
const ADD_CALLS: usize = 8;

/// The start of the function that adds one section.
const ADD_SECTION: &str = "41 57 41 56 41 54 56 57 55 53 48 83 EC 40 48 8B 81 D8 0E 00 00 \
                           44 8B A4 24 A0 00 00 00 48 8D B9 D8 0E 00 00 49 89 CF 44 89 CE \
                           44 89 C3 49 89 D6 48 89 F9 FF 50 78 45 8B BF 6C 1B 00 00 B9 48 00 00 00";

/// The Display section (`joaat("display")`), after which Graphics goes.
const DISPLAY: u32 = 0x17d8_2a47;
/// The Graphics section (`joaat("graphics")`), its label and its screen, as
/// the title's own section and screen tables name them.
const GRAPHICS: u32 = 0xbc09_8ed9;
const GRAPHICS_LABEL: u32 = 0x7a62_ca2d;
const GRAPHICS_SCREEN: u32 = 0x9a46_cdb1;

/// The title's function that adds a section: controller, label hash,
/// section hash, screen hash, parent hash.
type AddSection = extern "win64" fn(usize, *const u32, u32, u32, u32) -> u64;

/// The function the redirected calls reached before.
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
/// Whether the Graphics section is added after Display.
static GRAPHICS_SECTION: AtomicBool = AtomicBool::new(false);
/// The title image's base, for the menu text table.
static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);

/// Installs the Graphics tab after locating the stock-row guard.
pub(crate) fn start(image: &LoadedImage) -> Result<()> {
    if enabled("VICTORY_MENU_GRAPHICS") {
        let _ = install(image, enabled("VICTORY_MENU_GROUP_TRACE"))?;
    }
    Ok(())
}

fn install(image: &LoadedImage, trace_groups: bool) -> Result<bool> {
    let Some((calls, callee)) = locate(image) else {
        return Ok(false);
    };
    if !option_labels::redirect(image)? || !rows::install(image, trace_groups)? {
        return Ok(false);
    }
    IMAGE_BASE.store(image.base(), Ordering::Release);
    // Before any call can reach the handler.
    ORIGINAL.store(image.base() + callee, Ordering::Release);
    let mut redirected = 0;
    for rva in calls {
        // SAFETY: a verified call site; no title code has run yet; the
        // handler is a function of this program with the callee's signature.
        match unsafe { image.redirect_call(rva, on_add_section as *const () as usize) }? {
            Redirect::Done { .. } => redirected += 1,
            Redirect::Refused(why) => {
                eprintln!("VIctory: menu trace: call at title+{rva:#x}: {why}")
            }
        }
    }
    eprintln!("VIctory: menu trace: {redirected} of {ADD_CALLS} section calls traced");
    let installed = redirected == ADD_CALLS;
    GRAPHICS_SECTION.store(installed, Ordering::Release);
    Ok(installed)
}

/// The rvas of the calls that add sections and of the function they call,
/// all checked; `None`, said why, otherwise.
fn locate(image: &LoadedImage) -> Option<(Vec<usize>, usize)> {
    let register = find_once(image, "settings section registration", REGISTER)?;
    if register + REGISTER_SPAN > image.info().size_of_image as usize {
        return None;
    }
    // SAFETY: inside the image's executable section the pattern matched
    // in; no title code has run.
    let code = unsafe {
        std::slice::from_raw_parts((image.base() + register) as *const u8, REGISTER_SPAN)
    };
    let Some(sites) = checked_sites(code) else {
        eprintln!("VIctory: menu trace: the section registration has another shape in this build");
        return None;
    };
    let callee = (register + FIRST_ADD_CALL + 5).wrapping_add_signed(rel32(code, FIRST_ADD_CALL));
    let add = find_once(image, "settings section add", ADD_SECTION)?;
    if add != callee {
        eprintln!("VIctory: menu trace: the section registration calls another function");
        return None;
    }
    Some((sites.into_iter().map(|at| register + at).collect(), callee))
}

/// The `rel32` of the call at `at` in `code`.
fn rel32(code: &[u8], at: usize) -> isize {
    i32::from_le_bytes([code[at + 1], code[at + 2], code[at + 3], code[at + 4]]) as isize
}

/// The offsets in `code` of every `call rel32` to the function the call at
/// `first` reaches (none if that is not a call).
fn call_sites(code: &[u8], first: usize) -> Vec<usize> {
    let target = |at: usize| (at + 5).wrapping_add_signed(rel32(code, at));
    if code.get(first) != Some(&0xE8) || first + 5 > code.len() {
        return Vec::new();
    }
    let wanted = target(first);
    (0..code.len().saturating_sub(4))
        .filter(|&at| code[at] == 0xE8 && target(at) == wanted)
        .collect()
}

/// [`call_sites`] of the registration, if there are exactly [`ADD_CALLS`].
fn checked_sites(code: &[u8]) -> Option<Vec<usize>> {
    let sites = call_sites(code, FIRST_ADD_CALL);
    (sites.len() == ADD_CALLS).then_some(sites)
}

/// Stands in for the title's [`AddSection`]: logs the section and adds it,
/// then, after Display and if asked, the Graphics section.
extern "win64" fn on_add_section(
    this: usize,
    label: *const u32,
    section: u32,
    screen: u32,
    parent: u32,
) -> u64 {
    // SAFETY: the title passes a pointer to the label hash (a local).
    let label_hash = (!label.is_null()).then(|| unsafe { label.read_unaligned() });
    tracing::debug!(target: "menu_trace", ?label_hash, section, screen, parent, "native settings section");
    let original = ORIGINAL.load(Ordering::Acquire);
    if original == 0 {
        return 0; // never: set before any call was redirected
    }
    // SAFETY: the title's function these calls reached before, with this
    // signature (checked by its pattern).
    let original: AddSection = unsafe { std::mem::transmute(original) };
    let added = original(this, label, section, screen, parent);
    if section == DISPLAY && GRAPHICS_SECTION.load(Ordering::Acquire) {
        tracing::info!(target: "menu_trace", controller = %format_args!("{this:#x}"), "graphics section added");
        // The tab bar is drawn from the sections, before any row is built:
        // give the tab its text now.
        // Only into a map already found (no scan here: it stalls the menu
        // thread, and the map is not loaded before Settings first opens).
        let tab = upscaling::GRAPHICS_TAB;
        menu_text::provide_known(
            IMAGE_BASE.load(Ordering::Acquire),
            &[(tab.id(), tab.english())],
        );
        // The title passes the label by address too; a local lives long enough.
        let label = GRAPHICS_LABEL;
        original(this, &label, GRAPHICS, GRAPHICS_SCREEN, parent);
    }
    added
}

fn enabled(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|value| value == "1")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::title_pattern::parse_pattern;
    use std::sync::Mutex;

    const SITES: [usize; 8] = [0x67, 0x8f, 0xb2, 0xd5, 0xf8, 0x11b, 0x13e, 0x16e];

    /// A registration-sized buffer with calls to one target at `sites` and
    /// one call elsewhere to another.
    fn registration(sites: &[usize]) -> Vec<u8> {
        let mut code = vec![0x90; REGISTER_SPAN];
        let mut call = |at: usize, target: usize| {
            let rel = (target as i64 - (at as i64 + 5)) as i32;
            code[at] = 0xE8;
            code[at + 1..at + 5].copy_from_slice(&rel.to_le_bytes());
        };
        for &at in sites {
            call(at, 0x400);
        }
        call(0x20, 0x900);
        code
    }

    #[test]
    fn the_patterns_parse_to_their_lengths() {
        assert_eq!(parse_pattern(REGISTER).len(), 108);
        assert_eq!(parse_pattern(ADD_SECTION).len(), 66);
        // The registration pattern ends with the first section call.
        assert_eq!(parse_pattern(REGISTER).len(), FIRST_ADD_CALL + 5);
    }

    #[test]
    fn eight_calls_to_one_callee_are_found() {
        assert_eq!(call_sites(&registration(&SITES), FIRST_ADD_CALL), SITES);
        assert_eq!(
            checked_sites(&registration(&SITES)).as_deref(),
            Some(&SITES[..])
        );
    }

    #[test]
    fn sites_other_than_eight_are_refused() {
        assert_eq!(checked_sites(&registration(&SITES[..7])), None);
        assert!(call_sites(&[0x90; 0x80], FIRST_ADD_CALL).is_empty());
    }

    /// The arguments of a call to [`AddSection`], label read.
    type Call = (usize, u32, u32, u32, u32);

    static SEEN: Mutex<Vec<Call>> = Mutex::new(Vec::new());
    static INSTALL_TEST: Mutex<()> = Mutex::new(());

    /// Maps the user's local fixture without running its code or binding imports.
    #[test]
    fn the_local_title_accepts_native_graphics_hooks() {
        let Some(path) = std::env::var_os("VICTORY_DISPLAY_PROFILE_TEST_IMAGE") else {
            return;
        };
        let _test = INSTALL_TEST.lock().unwrap_or_else(|e| e.into_inner());
        let original = std::fs::read(path).unwrap();
        let prepared = victory_loader::prepare(&original).unwrap();
        let cache = tempfile::tempdir().unwrap();
        let image = victory_loader::load(&prepared, cache.path()).unwrap();
        assert!(
            install(&image, true).unwrap(),
            "native Graphics hooks refused"
        );
        assert!(rows::group_trace_installed());
        assert!(native_list::change_notifier_located());
        assert!(
            std::env::var_os("VICTORY_MENU_STOCK_PROBE").is_some_and(|value| value == "combined")
                || rows::install_row_pool(&image).unwrap(),
            "settings row pool hook refused"
        );
        GRAPHICS_SECTION.store(false, Ordering::Release);
    }

    extern "win64" fn recorded(this: usize, label: *const u32, a: u32, b: u32, c: u32) -> u64 {
        // SAFETY: the handler passes a valid pointer.
        let label = unsafe { label.read() };
        SEEN.lock().unwrap().push((this, label, a, b, c));
        0xabc
    }

    fn calls() -> Vec<Call> {
        std::mem::take(&mut *SEEN.lock().unwrap())
    }

    /// One test: the handler's statics are shared.
    #[test]
    fn the_handler_forwards_and_adds_graphics_after_display() {
        let _test = INSTALL_TEST.lock().unwrap_or_else(|e| e.into_inner());
        ORIGINAL.store(recorded as *const () as usize, Ordering::Release);
        let label = 7u32;
        // Without the switch: passed on unchanged, result returned.
        GRAPHICS_SECTION.store(false, Ordering::Release);
        assert_eq!(on_add_section(1, &label, DISPLAY, 3, 4), 0xabc);
        assert_eq!(calls(), [(1, 7, DISPLAY, 3, 4)]);
        // With it: Graphics follows Display, under the same parent...
        GRAPHICS_SECTION.store(true, Ordering::Release);
        assert_eq!(on_add_section(1, &label, DISPLAY, 3, 4), 0xabc);
        assert_eq!(
            calls(),
            [
                (1, 7, DISPLAY, 3, 4),
                (1, GRAPHICS_LABEL, GRAPHICS, GRAPHICS_SCREEN, 4)
            ]
        );
        // ...and no other section.
        assert_eq!(on_add_section(1, &label, 2, 3, 4), 0xabc);
        assert_eq!(calls(), [(1, 7, 2, 3, 4)]);
        GRAPHICS_SECTION.store(false, Ordering::Release);
    }

    /// The section hashes are `joaat` of the names, as the title's are.
    #[test]
    fn section_hashes_are_joaat_of_their_names() {
        let joaat = |s: &str| {
            let mut h = 0u32;
            for b in s.bytes() {
                h = h.wrapping_add(u32::from(b.to_ascii_lowercase()));
                h = h.wrapping_add(h << 10);
                h ^= h >> 6;
            }
            h = h.wrapping_add(h << 3);
            h ^= h >> 11;
            h.wrapping_add(h << 15)
        };
        assert_eq!(joaat("display"), DISPLAY);
        assert_eq!(joaat("graphics"), GRAPHICS);
    }
}
