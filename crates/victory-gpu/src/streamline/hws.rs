//! `VICTORY_STREAMLINE_FAKE_HWS=1`: Streamline is told that GPU hardware
//! scheduling is on.
//!
//! `sl.common.dll` asks `D3DKMTQueryAdapterInfo` (from `gdi32.dll`, found
//! with `GetProcAddress`) for `KMTQAITYPE_WDDM_2_7_CAPS` and turns DLSS Frame
//! Generation down when `HwSchEnabled` is not set. Wine's D3DKMT does not set
//! it. So `sl.common.dll` is loaded before `slInit` (the interposer then gets
//! this same module), its import of `GetProcAddress` is pointed at ours, and
//! ours hands back a `D3DKMTQueryAdapterInfo` that sets the two bits. Nothing
//! else in the process sees a difference.

use std::ffi::{CStr, c_void};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::*};

use windows_sys::Win32::Foundation::{FARPROC, HMODULE};

const COMMON: &str = "sl.common.dll";
/// `KMTQAITYPE_WDDM_2_7_CAPS`.
const WDDM_2_7_CAPS: u32 = 70;
/// `HwSchSupported | HwSchEnabled` of `D3DKMT_WDDM_2_7_CAPS`.
const HWS_ON: u32 = 0b11;

/// The `GetProcAddress` `sl.common.dll` imported, before the patch.
static REAL_GET_PROC: AtomicUsize = AtomicUsize::new(0);
/// The real `D3DKMTQueryAdapterInfo`, once asked for.
static REAL_QUERY: AtomicUsize = AtomicUsize::new(0);

/// `D3DKMT_QUERYADAPTERINFO` (x64).
#[repr(C)]
struct QueryAdapterInfo {
    adapter: u32,
    kind: u32,
    private_data: *mut c_void,
    private_data_size: u32,
}

type GetProcFn = unsafe extern "system" fn(HMODULE, *const u8) -> FARPROC;
type QueryFn = unsafe extern "system" fn(*mut QueryAdapterInfo) -> i32;

/// Loads `sl.common.dll` from `dir` and patches it; on any failure, a
/// warning and nothing else.
pub(super) fn install(dir: &Path) {
    match patch(dir) {
        Ok(()) => tracing::info!(
            "Streamline: {COMMON}'s GetProcAddress is ours: GPU hardware scheduling will be reported as on (VICTORY_STREAMLINE_FAKE_HWS=1)"
        ),
        Err(why) => tracing::warn!("VICTORY_STREAMLINE_FAKE_HWS=1 not applied: {why}"),
    }
}

fn patch(dir: &Path) -> Result<(), String> {
    use windows_sys::Win32::System::LibraryLoader::{
        LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
    };
    let path = std::path::absolute(dir.join(COMMON)).map_err(|e| e.to_string())?;
    if !path.is_file() {
        return Err(format!("no {COMMON} in the Streamline folder"));
    }
    let file = super::wide(&path);
    // The same flags as the interposer. The module is never freed: the
    // interposer's later load of it must find this one, patched.
    // SAFETY: a NUL-terminated full path.
    let module =
        unsafe { LoadLibraryExW(file.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if module.is_null() {
        return Err(format!("{COMMON} did not load ({})", std::io::Error::last_os_error()));
    }
    // SAFETY: a loaded image, mapped as the loader maps it.
    let slot = unsafe { import_slot(module.cast(), c"GetProcAddress") }
        .ok_or_else(|| format!("{COMMON} does not import GetProcAddress by name"))?;
    // SAFETY: an IAT slot of a loaded image, made writable for the write.
    unsafe { write_slot(slot, get_proc_address as GetProcFn as usize) }
}

/// The IAT slot of the function imported under `name`, from any DLL
/// (kernel32 or an api-set name).
///
/// # Safety
/// `base` is a loaded PE32+ image.
unsafe fn import_slot(base: *const u8, name: &CStr) -> Option<*mut usize> {
    // SAFETY: the caller's; every offset is from the image's own headers.
    unsafe {
        let at = |offset: usize| base.add(offset);
        let u16_at = |offset: usize| at(offset).cast::<u16>().read_unaligned();
        let u32_at = |offset: usize| at(offset).cast::<u32>().read_unaligned();
        if u16_at(0) != 0x5a4d {
            return None; // "MZ"
        }
        let nt = u32_at(0x3c) as usize;
        if u32_at(nt) != 0x4550 || u16_at(nt + 24) != 0x20b {
            return None; // "PE\0\0", PE32+
        }
        // The optional header's data directories start at 112; imports are the second.
        let imports = u32_at(nt + 24 + 112 + 8) as usize;
        if imports == 0 {
            return None;
        }
        let mut descriptor = imports;
        loop {
            let names = u32_at(descriptor) as usize; // OriginalFirstThunk
            let dll = u32_at(descriptor + 12);
            let iat = u32_at(descriptor + 16) as usize; // FirstThunk
            if dll == 0 && iat == 0 {
                return None;
            }
            // Without the names table the IAT has no names left to match.
            if names != 0 {
                let mut i = 0;
                loop {
                    let thunk = at(names + i * 8).cast::<u64>().read_unaligned();
                    if thunk == 0 {
                        break;
                    }
                    // High bit: imported by ordinal. Otherwise IMAGE_IMPORT_BY_NAME (hint, name).
                    if thunk >> 63 == 0 && CStr::from_ptr(at(thunk as usize + 2).cast()) == name {
                        return Some(at(iat + i * 8).cast_mut().cast());
                    }
                    i += 1;
                }
            }
            descriptor += 20;
        }
    }
}

/// Puts `value` in `slot`, keeping what was there in [`REAL_GET_PROC`].
///
/// # Safety
/// `slot` is an IAT slot of a loaded image.
unsafe fn write_slot(slot: *mut usize, value: usize) -> Result<(), String> {
    use windows_sys::Win32::System::Memory::{PAGE_READWRITE, VirtualProtect};
    let mut old = 0;
    // SAFETY: the caller's slot, 8 bytes of a mapped image.
    if unsafe { VirtualProtect(slot.cast(), size_of::<usize>(), PAGE_READWRITE, &mut old) } == 0 {
        return Err(format!("VirtualProtect failed ({})", std::io::Error::last_os_error()));
    }
    // SAFETY: the slot is writable now; no other thread uses sl.common.dll yet.
    unsafe {
        REAL_GET_PROC.store(slot.read(), SeqCst);
        slot.write(value);
    }
    let mut ignored = 0;
    // SAFETY: as above, back to the protection it had.
    unsafe { VirtualProtect(slot.cast(), size_of::<usize>(), old, &mut ignored) };
    Ok(())
}

/// `sl.common.dll`'s `GetProcAddress`: ours for `D3DKMTQueryAdapterInfo`, the
/// real one's answer for everything else.
unsafe extern "system" fn get_proc_address(module: HMODULE, name: *const u8) -> FARPROC {
    // SAFETY: the slot held this function's real version before the patch.
    let real = unsafe { std::mem::transmute::<usize, GetProcFn>(REAL_GET_PROC.load(SeqCst)) };
    // SAFETY: the caller's arguments, passed on unchanged.
    let found = unsafe { real(module, name) };
    // An ordinal is a small integer in place of a name pointer.
    // SAFETY: a name pointer above 0xFFFF is a NUL-terminated string.
    if name as usize > 0xffff && found.is_some() && unsafe { CStr::from_ptr(name.cast()) } == c"D3DKMTQueryAdapterInfo" {
        REAL_QUERY.store(found.map_or(0, |f| f as usize), SeqCst);
        // SAFETY: both are function pointers of the same size.
        return unsafe { std::mem::transmute::<QueryFn, FARPROC>(query_adapter_info) };
    }
    found
}

/// `D3DKMTQueryAdapterInfo` with `HwSchSupported` and `HwSchEnabled` set in
/// `KMTQAITYPE_WDDM_2_7_CAPS`.
unsafe extern "system" fn query_adapter_info(info: *mut QueryAdapterInfo) -> i32 {
    // SAFETY: set before this function is handed out.
    let real = unsafe { std::mem::transmute::<usize, QueryFn>(REAL_QUERY.load(SeqCst)) };
    // SAFETY: the caller's argument, passed on unchanged.
    let status = unsafe { real(info) };
    // SAFETY: the caller's structure, read only when non-null.
    let Some(info) = (unsafe { info.as_mut() }) else { return status };
    if info.kind != WDDM_2_7_CAPS || info.private_data_size < 4 || info.private_data.is_null() {
        return status;
    }
    // SAFETY: at least 4 bytes of the caller's D3DKMT_WDDM_2_7_CAPS.
    unsafe {
        let caps = info.private_data.cast::<u32>();
        // A failed call leaves the bits undefined: only ours then.
        let before = if status >= 0 { caps.read_unaligned() } else { 0 };
        caps.write_unaligned(before | HWS_ON);
    }
    once!(info, "Streamline: GPU hardware scheduling reported as on (VICTORY_STREAMLINE_FAKE_HWS=1)");
    0
}
