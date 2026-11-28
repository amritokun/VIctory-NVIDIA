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
//! `VICTORY_TITLE_AFFINITY_SPREAD=1` (off): given to Windows, but one
//! physical core at a time ([`spread_order`]).
//! In diagnostics builds either switch can be named in `VICTORY_AB`: at each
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

/// `VICTORY_TITLE_AFFINITY_SPREAD=1` (off by default; with `..._FREE` off):
/// the title's processor numbers are given to Windows one physical core at
/// a time: its processors 0..cores are the first halves of the host's cores
/// in order, the next ones the second halves ([`spread_order`]). The
/// title's 0xFF (its busy workers) then takes one half of each of eight
/// cores instead of both halves of four. A/B-able as `..._FREE` is.
fn spread() -> bool {
    #[cfg(feature = "diagnostics")]
    if let Some(on) = victory_gpu::switched("VICTORY_TITLE_AFFINITY_SPREAD") {
        return on;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_TITLE_AFFINITY_SPREAD").is_some_and(|v| v == "1"))
}

/// The host's logical processors of group 0, first halves of the physical
/// cores first (in core order), then the second halves, and so on.
fn spread_order(cores: &[usize]) -> Vec<u32> {
    let per_core: Vec<Vec<u32>> = cores.iter().map(|&m| (0..usize::BITS).filter(|b| m >> b & 1 != 0).collect()).collect();
    let most = per_core.iter().map(Vec::len).max().unwrap_or(0);
    (0..most).flat_map(|half| per_core.iter().filter_map(move |lps| lps.get(half).copied())).collect()
}

/// `mask` in the title's numbers, in the host's by [`spread_order`]; bits
/// past the host's processors are left out (all of them gone: as asked).
fn spread_mask(mask: usize, order: &[u32]) -> usize {
    let spread = (0..usize::BITS as usize)
        .filter(|&b| mask >> b & 1 != 0)
        .filter_map(|b| order.get(b))
        .fold(0usize, |m, &lp| m | 1 << lp);
    if spread == 0 { mask } else { spread }
}

/// What Windows is given for what the title asked, now; `None`: nothing.
fn given(asked: GroupAffinity) -> Option<GroupAffinity> {
    if free() {
        return None;
    }
    if spread() && asked.group == 0 {
        static ORDER: std::sync::OnceLock<Vec<u32>> = std::sync::OnceLock::new();
        let order = ORDER.get_or_init(|| spread_order(&host::core_masks()));
        return Some(GroupAffinity { mask: spread_mask(asked.mask, order), ..asked });
    }
    Some(asked)
}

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

    /// The physical cores of group 0, as masks of their logical
    /// processors, in the system's order.
    pub(super) fn core_masks() -> Vec<usize> {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetLogicalProcessorInformationEx(relation: i32, buffer: *mut u8, length: *mut u32) -> i32;
        }
        const RELATION_PROCESSOR_CORE: i32 = 0;
        let mut len = 0u32;
        // SAFETY: a size query, then the call into a buffer of that size.
        unsafe { GetLogicalProcessorInformationEx(RELATION_PROCESSOR_CORE, std::ptr::null_mut(), &mut len) };
        let mut buffer = vec![0u64; (len as usize).div_ceil(8).max(1)];
        let bytes = buffer.as_mut_ptr().cast::<u8>();
        // SAFETY: as above.
        if unsafe { GetLogicalProcessorInformationEx(RELATION_PROCESSOR_CORE, bytes, &mut len) } == 0 {
            return Vec::new();
        }
        let mut cores = Vec::new();
        let mut at = 0usize;
        // A record: relationship (u32), size (u32), then the processor
        // relationship: flags, efficiency class, 20 reserved bytes, the
        // group count (u16, at 30), the group masks (16 bytes each) at 32.
        while at + 48 <= len as usize {
            // SAFETY: inside the buffer, as the record sizes say.
            unsafe {
                let size = std::ptr::read_unaligned(bytes.add(at + 4).cast::<u32>()) as usize;
                let groups = std::ptr::read_unaligned(bytes.add(at + 30).cast::<u16>());
                if size == 0 {
                    break;
                }
                if groups >= 1 {
                    let mask = std::ptr::read_unaligned(bytes.add(at + 32).cast::<usize>());
                    let group = std::ptr::read_unaligned(bytes.add(at + 40).cast::<u16>());
                    if group == 0 {
                        cores.push(mask);
                    }
                }
                at += size;
            }
        }
        cores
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
fn reapply() {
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
            let to = given(a.affinity).unwrap_or(process);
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
    tracing::info!(
        free = free(),
        spread = spread(),
        threads = done,
        forgotten = gone,
        "the title's thread affinities given again (VICTORY_TITLE_AFFINITY_FREE / _SPREAD)"
    );
}

#[cfg(all(windows, feature = "diagnostics"))]
fn hook(switch: &str, _on: bool) {
    if switch == "VICTORY_TITLE_AFFINITY_FREE" || switch == "VICTORY_TITLE_AFFINITY_SPREAD" {
        reapply();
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
    let Some(to) = given(wanted) else {
        if !previous.is_null() {
            let before = told.or_else(|| host::get(thread)).unwrap_or_default();
            // SAFETY: the title passes room for the previous affinity.
            unsafe { *previous = before };
        }
        return 1;
    };
    let done = host::set(thread, &to, previous);
    if done == 0 {
        // Windows refused it (a mask of 0, say): nothing new to remember.
        let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(asked) = asked.as_mut() {
            match told {
                Some(before) => {
                    asked.insert(id, Asked { affinity: before, made });
                }
                None => {
                    asked.remove(&id);
                }
            }
        }
    }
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

    /// Eight cores of two halves each, numbered as Windows does (siblings
    /// side by side): the title's 0xFF becomes one half of each core.
    #[test]
    fn spread_takes_one_half_of_each_core_first() {
        let cores: Vec<usize> = (0..8).map(|c| 0b11 << (2 * c)).collect();
        let order = spread_order(&cores);
        assert_eq!(order, vec![0, 2, 4, 6, 8, 10, 12, 14, 1, 3, 5, 7, 9, 11, 13, 15]);
        assert_eq!(spread_mask(0xff, &order), 0x5555);
        assert_eq!(spread_mask(0x1f00, &order), 0x2aa);
        assert_eq!(spread_mask(0x2000, &order), 1 << 11);
        assert_eq!(spread_mask(0xffff, &order), 0xffff);
        assert_eq!(spread_mask(0, &order), 0);
        // No SMT: as asked.
        let plain: Vec<usize> = (0..8).map(|c| 1 << c).collect();
        assert_eq!(spread_mask(0xff, &spread_order(&plain)), 0xff);
        // This machine's cores, as masks, cover the process's processors.
        let host = host::core_masks();
        assert!(!host.is_empty());
        assert_eq!(host.iter().fold(0, |a, m| a | m) & host::process_mask(), host::process_mask());
    }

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
            if let Some(to) = given(one) {
                assert_eq!(host::get(me).unwrap().mask, to.mask, "given to Windows when not free");
            }
            // Forgotten once the same id is a later thread: here, still the same.
            reapply();
            let now = host::get(me).unwrap().mask;
            assert!(if free() { now == host::process_mask() } else { now == given(one).unwrap().mask });
            let back = GroupAffinity { mask: real.mask, ..one };
            assert_eq!(SetThreadGroupAffinity(me, &back, &mut previous), 1);
            assert_eq!(previous.mask, one.mask);
        })
        .join()
        .unwrap();
    }
}
