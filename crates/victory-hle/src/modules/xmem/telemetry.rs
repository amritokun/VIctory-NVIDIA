//! Opt-in XMem request totals. Successful commit requests can overlap.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Instant;

use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_DECOMMIT, MEM_RELEASE, MEM_RESERVE};
use windows_sys::Win32::System::ProcessStatus::{
    K32GetPerformanceInfo, K32GetProcessMemoryInfo, PERFORMANCE_INFORMATION,
    PROCESS_MEMORY_COUNTERS,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

#[derive(Clone, Copy)]
pub(super) enum Counter {
    VirtualReserve,
    VirtualCommitRequests,
    SectionBytes,
    SectionCommitRequests,
    HeapAllocated,
    HeapFreed,
    VirtualDecommitRequests,
    VirtualReleases,
}

const COUNT: usize = Counter::VirtualReleases as usize + 1;
static TOTALS: [AtomicU64; COUNT] = [const { AtomicU64::new(0) }; COUNT];

fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| tracing::enabled!(tracing::Level::INFO)
        && std::env::var_os("VICTORY_XMEM_TELEMETRY").is_some_and(|v| v == "1"))
}

fn add(counter: Counter, value: usize) {
    TOTALS[counter as usize].fetch_add(value as u64, Relaxed);
}

pub(super) fn note(counter: Counter, value: usize) {
    if enabled() {
        add(counter, value);
        sample();
    }
}

pub(super) fn virtual_allocation(kind: u32, size: usize) {
    if !enabled() {
        return;
    }
    if kind & MEM_RESERVE != 0 {
        add(Counter::VirtualReserve, size);
    }
    if kind & MEM_COMMIT != 0 {
        add(Counter::VirtualCommitRequests, size);
    }
    sample();
}

pub(super) fn virtual_free(kind: u32, size: usize) {
    match kind {
        MEM_RELEASE => note(Counter::VirtualReleases, 1),
        MEM_DECOMMIT => note(Counter::VirtualDecommitRequests, size),
        _ => {}
    }
}

fn sample() {
    static START: OnceLock<Instant> = OnceLock::new();
    static NEXT_MS: AtomicU64 = AtomicU64::new(0);
    let elapsed_ms = START.get_or_init(Instant::now).elapsed().as_millis() as u64;
    let next = NEXT_MS.load(Relaxed);
    if elapsed_ms < next
        || NEXT_MS.compare_exchange(next, elapsed_ms + 500, Relaxed, Relaxed).is_err()
    {
        return;
    }

    let mut process = PROCESS_MEMORY_COUNTERS {
        cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    let mut system = PERFORMANCE_INFORMATION {
        cb: size_of::<PERFORMANCE_INFORMATION>() as u32,
        ..Default::default()
    };
    // SAFETY: both structures are sized, writable, and describe this process or the system.
    let have_process = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut process, process.cb) } != 0;
    let have_system = unsafe { K32GetPerformanceInfo(&mut system, system.cb) } != 0;
    let total_mib = |counter: Counter| TOTALS[counter as usize].load(Relaxed) >> 20;
    tracing::info!(
        elapsed_ms,
        process_private_mib = ?have_process.then(|| process.PagefileUsage >> 20),
        process_resident_mib = ?have_process.then(|| process.WorkingSetSize >> 20),
        system_commit_free_mib = ?have_system.then(|| {
            (system.CommitLimit.saturating_sub(system.CommitTotal) * system.PageSize) >> 20
        }),
        virtual_reserved_requested_mib = total_mib(Counter::VirtualReserve),
        virtual_committed_requested_mib = total_mib(Counter::VirtualCommitRequests),
        virtual_decommitted_requested_mib = total_mib(Counter::VirtualDecommitRequests),
        virtual_releases = TOTALS[Counter::VirtualReleases as usize].load(Relaxed),
        physical_section_created_mib = total_mib(Counter::SectionBytes),
        physical_committed_requested_mib = total_mib(Counter::SectionCommitRequests),
        default_heap_allocated_mib = total_mib(Counter::HeapAllocated),
        default_heap_freed_mib = total_mib(Counter::HeapFreed),
        "XMem request telemetry"
    );
}
