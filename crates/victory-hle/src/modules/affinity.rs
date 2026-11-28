//! The title's thread affinities.
//!
//! The title ties its threads to console processor numbers with
//! `SetThreadGroupAffinity` (public reports, trustno1-coder/VIctory-NVIDIA
//! PR #419 on a Core Ultra 7 265K: about nine busy workers at "highest" on
//! `0xFF`, about eight on `0x1F00`, a time-critical thread alone on
//! `0x2000`). Passed to Windows as they are, on an eight-core processor
//! with two logical processors a core that is nine busy workers on four
//! cores (both halves of each), while the last core never runs title code
//! and our own threads compete for the rest.
//!
//! `VICTORY_TITLE_AFFINITY_FREE=1` (off by default): what the title asks is
//! remembered and told back (`GetThreadGroupAffinity`, the previous
//! affinity), and not given to Windows: the scheduler places the threads.
//! The idea and the switch's shape follow Marvisak/VIctory PR #3635
//! (TG0000, after maren-halv/VIctory-Fast eb37550c) and PR #419
//! (justrealyme), GPL-3.0; this file is written anew for this tree.
//! In diagnostics builds the switch can be named in `VICTORY_AB`: at each
//! phase change every remembered thread gets its own mask back, or the
//! process's.
#![allow(non_snake_case)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Mutex;

use crate::{HleModule, hle_export};

/// `GROUP_AFFINITY`, as Windows takes it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GroupAffinity {
    pub mask: usize,
    pub group: u16,
    pub reserved: [u16; 3],
}

/// What a title thread asked: its affinity, and when the thread was made
/// (so that a later thread with the same id is not taken for it).
#[derive(Clone, Copy)]
struct Asked {
    affinity: GroupAffinity,
    made: u64,
}

/// By thread id.
static ASKED: Mutex<Option<HashMap<u32, Asked>>> = Mutex::new(None);

/// Masks asked so far, and how often (for the log line).
static MASKS: Mutex<Option<HashMap<usize, u32>>> = Mutex::new(None);

/// Whether the title's affinities are left out now.
fn free() -> bool {
    #[cfg(feature = "diagnostics")]
    if let Some(on) = victory_gpu::switched("VICTORY_TITLE_AFFINITY_FREE") {
        return on;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_TITLE_AFFINITY_FREE").is_some_and(|v| v == "1"))
}

#[cfg(windows)]
mod host {
    use super::GroupAffinity;
    use std::ffi::c_void;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetThreadGroupAffinity(thread: *mut c_void, affinity: *const GroupAffinity, previous: *mut GroupAffinity) -> i32;
        fn GetThreadGroupAffinity(thread: *mut c_void, affinity: *mut GroupAffinity) -> i32;
    }

    pub(super) fn set(thread: *mut c_void, affinity: &GroupAffinity, previous: *mut GroupAffinity) -> i32 {
        // SAFETY: a thread handle and pointers the caller vouches for.
        unsafe { SetThreadGroupAffinity(thread, affinity, previous) }
    }

    pub(super) fn get(thread: *mut c_void) -> Option<GroupAffinity> {
        let mut affinity = GroupAffinity::default();
        // SAFETY: a thread handle; the struct is written.
        (unsafe { GetThreadGroupAffinity(thread, &mut affinity) } != 0).then_some(affinity)
    }

    pub(super) fn thread_id(thread: *mut c_void) -> u32 {
        // SAFETY: a thread handle (pseudo-handles work).
        unsafe { windows_sys::Win32::System::Threading::GetThreadId(thread) }
    }

    /// When the thread was made (100 ns units), 0 if unknown.
    pub(super) fn made(thread: *mut c_void) -> u64 {
        use windows_sys::Win32::Foundation::FILETIME;
        let mut t = [FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 }; 4];
        // SAFETY: a thread handle; four FILETIMEs written.
        let ok = unsafe {
            windows_sys::Win32::System::Threading::GetThreadTimes(thread, &mut t[0], &mut t[1], &mut t[2], &mut t[3])
        };
        if ok == 0 { 0 } else { (u64::from(t[0].dwHighDateTime) << 32) | u64::from(t[0].dwLowDateTime) }
    }

    /// The process's processors of group 0.
    #[cfg(any(test, feature = "diagnostics"))]
    pub(super) fn process_mask() -> usize {
        let (mut process, mut system) = (0usize, 0usize);
        // SAFETY: the current process; two words written.
        let ok = unsafe {
            windows_sys::Win32::System::Threading::GetProcessAffinityMask(
                windows_sys::Win32::System::Threading::GetCurrentProcess(),
                &mut process,
                &mut system,
            )
        };
        if ok == 0 || process == 0 { usize::MAX } else { process }
    }

    /// Opens a thread by id for [`set`], [`made`]; closes it after `f`.
    #[cfg(any(test, feature = "diagnostics"))]
    pub(super) fn with_thread<R>(id: u32, f: impl FnOnce(*mut c_void) -> R) -> Option<R> {
        use windows_sys::Win32::System::Threading::{OpenThread, THREAD_QUERY_INFORMATION, THREAD_SET_INFORMATION};
        // SAFETY: plain open of a thread of this process by id.
        let handle = unsafe { OpenThread(THREAD_SET_INFORMATION | THREAD_QUERY_INFORMATION, 0, id) };
        if handle.is_null() {
            return None;
        }
        let r = f(handle);
        // SAFETY: the handle opened above.
        unsafe { windows_sys::Win32::Foundation::CloseHandle(handle) };
        Some(r)
    }
}

/// Notes `mask` for the log line: each new mask once, with the count of
/// threads that asked so far.
fn note_mask(mask: usize, threads: usize) {
    let mut masks = MASKS.lock().unwrap_or_else(|e| e.into_inner());
    let n = masks.get_or_insert_with(HashMap::new).entry(mask).or_insert(0);
    *n += 1;
    if *n == 1 {
        tracing::info!(
            mask = format_args!("{mask:#x}"),
            threads,
            free = free(),
            "the title ties a thread to processors (VICTORY_TITLE_AFFINITY_FREE=1: remembered, not given to Windows)"
        );
    }
}

/// Every remembered title thread gets its own mask (`free` false) or the
/// process's (`free` true). Threads gone, or a later thread with the same
/// id, are forgotten.
#[cfg(all(windows, any(test, feature = "diagnostics")))]
fn reapply(free: bool) {
    let process = GroupAffinity { mask: host::process_mask(), ..Default::default() };
    let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
    let Some(asked) = asked.as_mut() else {
        return;
    };
    let (mut done, mut gone) = (0, 0);
    asked.retain(|&id, a| {
        let kept = host::with_thread(id, |thread| {
            if host::made(thread) != a.made {
                return false;
            }
            let to = if free { process } else { a.affinity };
            host::set(thread, &to, std::ptr::null_mut()) != 0
        });
        if kept == Some(true) {
            done += 1;
            true
        } else {
            gone += 1;
            false
        }
    });
    tracing::info!(free, threads = done, forgotten = gone, "the title's thread affinities given again (VICTORY_TITLE_AFFINITY_FREE)");
}

#[cfg(all(windows, feature = "diagnostics"))]
fn hook(switch: &str, on: bool) {
    if switch == "VICTORY_TITLE_AFFINITY_FREE" {
        reapply(on);
    }
}

/// See the module's documentation.
#[cfg(windows)]
pub extern "system" fn SetThreadGroupAffinity(
    thread: *mut c_void,
    affinity: *const GroupAffinity,
    previous: *mut GroupAffinity,
) -> i32 {
    #[cfg(feature = "diagnostics")]
    {
        static HOOKED: std::sync::Once = std::sync::Once::new();
        HOOKED.call_once(|| victory_gpu::on_switch_change(hook));
    }
    if affinity.is_null() {
        // As Windows: no affinity, no call.
        return 0;
    }
    // SAFETY: the title passes its affinity.
    let wanted = unsafe { *affinity };
    let id = host::thread_id(thread);
    if id == 0 {
        return host::set(thread, &wanted, previous);
    }
    let made = host::made(thread);
    let (told, threads) = {
        let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
        let asked = asked.get_or_insert_with(HashMap::new);
        let told = asked.get(&id).filter(|a| a.made == made).map(|a| a.affinity);
        asked.insert(id, Asked { affinity: wanted, made });
        (told, asked.len())
    };
    note_mask(wanted.mask, threads);
    if free() {
        if !previous.is_null() {
            let before = told.or_else(|| host::get(thread)).unwrap_or_default();
            // SAFETY: the title passes room for the previous affinity.
            unsafe { *previous = before };
        }
        return 1;
    }
    let done = host::set(thread, &wanted, previous);
    if done != 0
        && !previous.is_null()
        && let Some(before) = told
    {
        // SAFETY: as above: what the title was told before.
        unsafe { *previous = before };
    }
    done
}

/// What the title asked for the thread, if it did; else Windows' answer.
#[cfg(windows)]
pub extern "system" fn GetThreadGroupAffinity(thread: *mut c_void, affinity: *mut GroupAffinity) -> i32 {
    if affinity.is_null() {
        return 0;
    }
    let id = host::thread_id(thread);
    let told = (id != 0)
        .then(|| {
            let asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
            asked.as_ref().and_then(|a| a.get(&id).copied())
        })
        .flatten()
        .filter(|a| a.made == host::made(thread));
    match told.map(|a| a.affinity).or_else(|| host::get(thread)) {
        Some(a) => {
            // SAFETY: the title passes room for it.
            unsafe { *affinity = a };
            1
        }
        None => 0,
    }
}

#[cfg(windows)]
pub(crate) fn module() -> HleModule {
    HleModule {
        name: "affinity",
        dlls: &["kernel32.dll", "kernelbase.dll", "api-ms-win-core-processtopology-*"],
        exports: vec![hle_export!(SetThreadGroupAffinity), hle_export!(GetThreadGroupAffinity)],
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// Free or not, the title is told back what it asked, and with the
    /// switch off Windows is given it.
    #[test]
    fn the_title_is_told_what_it_asked() {
        std::thread::spawn(|| {
            // SAFETY: the current thread's pseudo-handle.
            let me = unsafe { windows_sys::Win32::System::Threading::GetCurrentThread() };
            let real = host::get(me).unwrap();
            let one = GroupAffinity { mask: real.mask & real.mask.wrapping_neg(), group: real.group, reserved: [0; 3] };
            let mut previous = GroupAffinity::default();
            assert_eq!(SetThreadGroupAffinity(me, &one, &mut previous), 1);
            assert_eq!(previous.mask, real.mask, "the first previous is Windows' own");
            let mut told = GroupAffinity::default();
            assert_eq!(GetThreadGroupAffinity(me, &mut told), 1);
            assert_eq!(told.mask, one.mask);
            if !free() {
                assert_eq!(host::get(me).unwrap().mask, one.mask, "given to Windows when not free");
            }
            // Forgotten once the same id is a later thread: here, still the same.
            reapply(true);
            assert_eq!(host::get(me).unwrap().mask, host::process_mask());
            reapply(false);
            assert_eq!(host::get(me).unwrap().mask, one.mask);
            let back = GroupAffinity { mask: real.mask, ..one };
            assert_eq!(SetThreadGroupAffinity(me, &back, &mut previous), 1);
            assert_eq!(previous.mask, one.mask);
        })
        .join()
        .unwrap();
    }
}
