//! Process and adapter counters for replay. Read them outside GPU timing.

use std::ffi::c_void;

use windows::Win32::Graphics::Dxgi::*;
use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::System::ProcessStatus::{
    ENUM_PAGE_FILE_INFORMATION, K32EnumPageFilesW, K32GetProcessMemoryInfo,
    PROCESS_MEMORY_COUNTERS_EX,
};
use windows_sys::Win32::System::SystemInformation::{GetSystemInfo, SYSTEM_INFO};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

pub(super) fn cpu_ticks() -> Option<[u64; 2]> {
    let mut created = FILETIME::default();
    let mut exited = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: a current-process pseudo-handle and four writable outputs.
    let ok = unsafe {
        GetProcessTimes(GetCurrentProcess(), &mut created, &mut exited, &mut kernel, &mut user)
    };
    let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    (ok != 0).then(|| [ticks(user), ticks(kernel)])
}

pub(super) fn process_memory() -> Option<PROCESS_MEMORY_COUNTERS_EX> {
    let mut counters = PROCESS_MEMORY_COUNTERS_EX {
        cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        ..Default::default()
    };
    // SAFETY: a writable extended counter buffer and its exact size.
    let ok = unsafe {
        K32GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut counters).cast(), counters.cb)
    };
    (ok != 0).then_some(counters)
}

fn system_pagefile() -> Option<(u64, u64)> {
    unsafe extern "system" fn count(
        context: *mut c_void,
        info: *mut ENUM_PAGE_FILE_INFORMATION,
        _name: *const u16,
    ) -> i32 {
        // SAFETY: enumeration is synchronous; the context is our output, and
        // Windows supplies a pagefile information record for this callback.
        let (counts, info) = unsafe { (&mut *context.cast::<(u64, u64)>(), &*info) };
        counts.0 = counts.0.saturating_add(info.TotalInUse as u64);
        counts.1 = counts.1.saturating_add(info.TotalSize as u64);
        1
    }

    let mut pages = (0u64, 0u64);
    let mut system = SYSTEM_INFO::default();
    // SAFETY: writable storage for the system information and a context that
    // remains live until enumeration returns.
    unsafe {
        GetSystemInfo(&mut system);
        if K32EnumPageFilesW(Some(count), (&raw mut pages).cast()) == 0 {
            return None;
        }
    }
    let page_size = u64::from(system.dwPageSize);
    Some((pages.0.saturating_mul(page_size), pages.1.saturating_mul(page_size)))
}

pub(super) fn memory_note(
    stage: &str,
    adapter: Option<&IDXGIAdapter3>,
    initial: Option<&PROCESS_MEMORY_COUNTERS_EX>,
) -> String {
    let mib = |bytes: u64| bytes as f64 / (1 << 20) as f64;
    let mut parts = Vec::new();
    if let Some(p) = process_memory() {
        parts.push(format!(
            "RAM resident {:.1} MiB (process peak {:.1}), private commit {:.1} MiB (process peak {:.1})",
            mib(p.WorkingSetSize as u64), mib(p.PeakWorkingSetSize as u64),
            mib(p.PrivateUsage as u64), mib(p.PeakPagefileUsage as u64),
        ));
        if let Some(initial) = initial {
            parts.push(format!("{} process page faults since loaded",
                p.PageFaultCount.wrapping_sub(initial.PageFaultCount)));
        }
    }
    if let Some(adapter) = adapter {
        for (group, name) in [
            (DXGI_MEMORY_SEGMENT_GROUP_LOCAL, "DXGI local VRAM"),
            (DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL, "DXGI non-local GPU memory"),
        ] {
            let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
            // SAFETY: a live adapter and a writable query result.
            if unsafe { adapter.QueryVideoMemoryInfo(0, group, &mut info) }.is_ok() {
                parts.push(format!("{name} {:.1}/{:.1} MiB used/budget", mib(info.CurrentUsage), mib(info.Budget)));
            }
        }
    }
    if let Some((used, capacity)) = system_pagefile() {
        parts.push(format!("system pagefiles {:.1}/{:.1} MiB used/capacity", mib(used), mib(capacity)));
    }
    if parts.is_empty() {
        parts.push("counters unavailable".to_owned());
    }
    format!("{stage}: {}", parts.join(", "))
}
