//! Mods of `%LOCALAPPDATA%\victory\mods` (`play::load_mods`) and the C functions they may
//! export to be called at the runtime's moments.
//!
//! A mod DLL is loaded before the title runs. One that only needs to be in the process exports
//! nothing and is only loaded. One that works on the title, the picture or the input may export
//! any of these; each is looked up once, at load, and one that is not there is not called:
//!
//! | Export | When |
//! | --- | --- |
//! | `void victory_mod_title_ready(const VictoryTitle *)` | The title's image is mapped, its imports bound and the write sites applied; none of its code has run. A mod that patches title code does it here. |
//! | `void victory_mod_title_exited(uint32_t code)` | The title's main thread returned. |
//! | `void victory_mod_present(const VictoryPresent *)` | Once a frame on the presenting thread: the back buffer is in COPY_DEST, after the F3 panel and under our notices and the F1 menu. |
//! | `void victory_mod_captured(VictoryCaptured *)` | Whenever input is read: the keys, mouse buttons and pad buttons the mod takes for itself (an open mod menu). The title does not see them. |
//!
//! Every struct starts with its `size` in bytes, so fields can be added at the end. A mod reads
//! only the fields its own `size` covers.

use std::ffi::{c_char, c_void};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// The title as `victory_mod_title_ready` sees it.
#[repr(C)]
pub struct Title {
    /// `size_of::<Title>()`.
    pub size: u32,
    /// The mapped image: `base..base + image_size`.
    pub base: usize,
    pub image_size: usize,
    /// The BLAKE3 of the original executable, 64 hex digits and a NUL (the hash the
    /// console prints on the `build` line).
    pub blake3: *const c_char,
}

/// One present as `victory_mod_present` sees it. The pointers are borrowed for the call.
#[repr(C)]
pub struct Present {
    /// `size_of::<Present>()`.
    pub size: u32,
    pub width: u32,
    pub height: u32,
    /// The back buffer's `DXGI_FORMAT`.
    pub format: u32,
    /// The `D3D12_RESOURCE_STATES` the back buffer is in, and must be left in.
    pub state: u32,
    /// `ID3D12Device*`.
    pub device: *mut c_void,
    /// `ID3D12GraphicsCommandList*`, open; it runs before the present.
    pub list: *mut c_void,
    /// `ID3D12Resource*`: the back buffer.
    pub back: *mut c_void,
    /// For the three functions below.
    pub host: *const c_void,
    /// Keeps a COM object (`IUnknown*`, borrowed) alive until `list` has run.
    pub keep: unsafe extern "C" fn(host: *const c_void, object: *mut c_void),
    /// A render target view of `resource` (`ID3D12Resource*`), valid until `list` is recorded:
    /// a `D3D12_CPU_DESCRIPTOR_HANDLE`'s `ptr`.
    pub rtv: unsafe extern "C" fn(host: *const c_void, resource: *mut c_void) -> usize,
    /// Mapped upload memory of at least `bytes`, kept alive until `list` has run: its
    /// `ID3D12Resource*` (borrowed) and its CPU address. `false`: none to be had.
    pub upload: unsafe extern "C" fn(host: *const c_void, bytes: u64, resource: *mut *mut c_void, data: *mut *mut u8) -> bool,
}

/// What `victory_mod_captured` fills in. It starts empty for each mod.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Captured {
    /// `size_of::<Captured>()`.
    pub size: u32,
    /// `XINPUT_GAMEPAD_*` buttons.
    pub pad_buttons: u16,
    /// Keyboard keys and mouse buttons, by virtual-key code: bit `vk % 8` of byte `vk / 8`.
    pub keys: [u8; 32],
}

impl Captured {
    fn empty() -> Captured {
        Captured { size: size_of::<Captured>() as u32, ..Default::default() }
    }

    /// Whether the key or mouse button `vk` is taken.
    pub fn key(&self, vk: u8) -> bool {
        self.keys[usize::from(vk / 8)] & (1 << (vk % 8)) != 0
    }
}

type TitleReady = unsafe extern "C" fn(*const Title);
type TitleExited = unsafe extern "C" fn(u32);
type PresentFn = unsafe extern "C" fn(*const Present);
type CapturedFn = unsafe extern "C" fn(*mut Captured);

#[derive(Clone, Copy, Default)]
struct Hooks {
    title_ready: Option<TitleReady>,
    title_exited: Option<TitleExited>,
    present: Option<PresentFn>,
    captured: Option<CapturedFn>,
}

static HOOKS: RwLock<Vec<Hooks>> = RwLock::new(Vec::new());
/// Some mod has `victory_mod_present`: without one a present only loads this.
static PRESENTS: AtomicBool = AtomicBool::new(false);
/// Some mod has `victory_mod_captured`: without one an input read only loads this.
static CAPTURES: AtomicBool = AtomicBool::new(false);

fn add(hooks: Hooks) {
    PRESENTS.fetch_or(hooks.present.is_some(), Relaxed);
    CAPTURES.fetch_or(hooks.captured.is_some(), Relaxed);
    HOOKS.write().unwrap_or_else(|e| e.into_inner()).push(hooks);
}

fn each(mut f: impl FnMut(&Hooks)) {
    // A copy, so a mod's call never runs under the lock.
    let hooks = HOOKS.read().unwrap_or_else(|e| e.into_inner()).clone();
    hooks.iter().for_each(&mut f);
}

/// Loads a mod's DLL into this process for good and notes the functions it exports. `Ok`: the
/// names of those it has, for the log. `Err`: Windows' error code.
pub fn load(path: &Path) -> Result<Vec<&'static str>, u32> {
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    // SAFETY: a NUL-terminated path; the module stays loaded for the life of the process. (Not
    // through `streamline::load_mod`: that one is MFG Unlocker's and notes it as loaded.)
    let module = unsafe { LoadLibraryW(wide.as_ptr()) };
    if module.is_null() {
        // SAFETY: a plain query, right after the failed call.
        let code = unsafe { GetLastError() };
        tracing::warn!(dll = %path.display(), code, "mod: did not load");
        return Err(code);
    }
    // SAFETY: a loaded module and NUL-terminated names; each export has the type this module
    // documents for its name.
    let hooks = unsafe {
        let find = |name: &std::ffi::CStr| GetProcAddress(module, name.as_ptr().cast());
        Hooks {
            title_ready: find(c"victory_mod_title_ready").map(|f| std::mem::transmute::<_, TitleReady>(f)),
            title_exited: find(c"victory_mod_title_exited").map(|f| std::mem::transmute::<_, TitleExited>(f)),
            present: find(c"victory_mod_present").map(|f| std::mem::transmute::<_, PresentFn>(f)),
            captured: find(c"victory_mod_captured").map(|f| std::mem::transmute::<_, CapturedFn>(f)),
        }
    };
    let names = [
        ("title_ready", hooks.title_ready.is_some()),
        ("title_exited", hooks.title_exited.is_some()),
        ("present", hooks.present.is_some()),
        ("captured", hooks.captured.is_some()),
    ]
    .into_iter()
    .filter_map(|(name, has)| has.then_some(name))
    .collect::<Vec<_>>();
    tracing::info!(dll = %path.display(), called_at = ?names, "mod: loaded");
    add(hooks);
    Ok(names)
}

/// Calls every mod's `victory_mod_title_ready`.
///
/// # Safety
/// `base..base + size` is the mapped title, imports bound, and none of its code has run.
pub unsafe fn title_ready(base: usize, size: usize, blake3_hex: &str) {
    let blake3 = std::ffi::CString::new(blake3_hex).unwrap_or_default();
    let title = Title { size: size_of::<Title>() as u32, base, image_size: size, blake3: blake3.as_ptr() };
    // SAFETY: the mod's export, with a title that outlives the call.
    each(|h| h.title_ready.into_iter().for_each(|f| unsafe { f(&title) }));
}

/// Calls every mod's `victory_mod_title_exited`.
pub fn title_exited(code: u32) {
    // SAFETY: the mod's export.
    each(|h| h.title_exited.into_iter().for_each(|f| unsafe { f(code) }));
}

/// Whether a present has mods to call ([`present`]).
pub(crate) fn presents() -> bool {
    PRESENTS.load(Relaxed)
}

/// Calls every mod's `victory_mod_present` with `present`.
pub(crate) fn present(present: &Present) {
    // SAFETY: the mod's export, with a present that outlives the call.
    each(|h| h.present.into_iter().for_each(|f| unsafe { f(present) }));
}

/// What the mods take of the input now; empty, at the cost of one load, when no mod takes any.
pub fn captured() -> Captured {
    let mut all = Captured::empty();
    if !CAPTURES.load(Relaxed) {
        return all;
    }
    each(|h| {
        if let Some(f) = h.captured {
            let mut one = Captured::empty();
            // SAFETY: the mod's export, with a struct it may fill.
            unsafe { f(&mut one) };
            all.pad_buttons |= one.pad_buttons;
            all.keys.iter_mut().zip(one.keys).for_each(|(a, b)| *a |= b);
        }
    });
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe extern "C" fn takes_f4_and_a(out: *mut Captured) {
        let out = unsafe { &mut *out };
        assert_eq!(out.size as usize, size_of::<Captured>());
        out.keys[0x73 / 8] |= 1 << (0x73 % 8);
        out.pad_buttons |= 0x1000;
    }

    unsafe extern "C" fn takes_left_mouse(out: *mut Captured) {
        unsafe { (*out).keys[0] |= 1 << 1 };
    }

    #[test]
    fn captured_input_is_every_mods_together() {
        assert!(!captured().key(0x73));
        add(Hooks { captured: Some(takes_f4_and_a), ..Default::default() });
        add(Hooks { captured: Some(takes_left_mouse), ..Default::default() });
        add(Hooks::default());
        let taken = captured();
        assert!(taken.key(0x73) && taken.key(0x01));
        assert!(!taken.key(0x74) && !taken.key(0x02));
        assert_eq!(taken.pad_buttons, 0x1000);
    }
}
