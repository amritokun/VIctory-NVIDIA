//! DirectGpuAllocator (default-off `VICTORY_DIRECT_GPU_ALLOC=1`, feature=diagnostics).
//!
//! A GENUINE two-layer direct-VRAM backing: the GPU_UPLOAD D3D12 resource, its
//! CPU-mapped pointer (what the title writes), its native GPU virtual address
//! (what descriptors bind), size, offset, and lifetime — owned by ONE place, so
//! the title's CPU stores and the GPU's reads are the SAME backing. Unlike the
//! legacy `window_mapped`/`wc_mapped`/`WINDOWS_BAR` paths (which put only the
//! COPY TARGET in BAR and still copy title RAM in), here the title's own
//! `Resource::data()`/`map()` returns this mapped VRAM pointer and the Shadow
//! resolves to this same D3D12 resource — no RAM-to-VRAM copy, no
//! ReadProcessMemory, no replica refresh for the allocation.
//!
//! This module only holds the data structures, the guest-token -> native GPU VA
//! registry, ownership/lifetime handles, and the diagnostic counters. Nothing
//! here changes the active allocation path until the two-layer wiring is
//! enabled (see the design review). Everything is gated so that with the switch
//! off, none of it runs.
#![cfg(all(windows, feature = "diagnostics"))]

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::ID3D12Resource;

/// The backing of one directly-allocated buffer: a GPU_UPLOAD resource the CPU
/// maps. `cpu` is what the title writes (returned by `map()`/`data()`); `gpu` is
/// the native D3D12 GPU virtual address descriptors must bind (`BufferLocation`,
/// never the CPU pointer). `size`/`offset` locate a sub-range inside the resource.
pub(crate) struct DirectGpuBacking {
    /// The GPU_UPLOAD D3D12 resource. Held so it outlives any in-flight Shadow
    /// or GPU submission (the title's console memory outlives the object).
    resource: ID3D12Resource,
    /// The CPU-mapped pointer the title writes into (VRAM through the bus).
    cpu: *mut u8,
    /// The native D3D12 GPU virtual address (`GetGPUVirtualAddress`), the token a
    /// descriptor binds. NEVER the CPU pointer.
    gpu: u64,
    /// Bytes of the whole resource.
    size: u64,
    /// Offset of this backing inside `resource`.
    offset: u64,
    /// The guest token (the address the title's descriptor named, i.e. the
    /// `resource.data()` we returned) — the key the Shadow resolves through.
    guest: u64,
}

// SAFETY: the resource is a COM object; the pointers are the driver's and are
// only dereferenced by the title per its own ordering (as Shadow.data is today).
unsafe impl Send for DirectGpuBacking {}
unsafe impl Sync for DirectGpuBacking {}

impl DirectGpuBacking {
    /// Make a GPU_UPLOAD backing the CPU maps. `None` if GPU upload heaps are not
    /// supported or memory is short (the caller falls back to today's path).
    pub(crate) fn new(size: u64) -> Option<DirectGpuBacking> {
        let host = crate::host::host()?;
        // written=false: shaders do not write it (GPU-read); the CPU does.
        let (resource, cpu) = host.mapped_card_buffer(size, false)?;
        if cpu.is_null() {
            return None;
        }
        // SAFETY: a live resource.
        let gpu = unsafe { resource.GetGPUVirtualAddress() };
        Some(DirectGpuBacking { resource, cpu, gpu, size, offset: 0, guest: 0 })
    }

    pub(crate) fn cpu(&self) -> *mut u8 { self.cpu }
    pub(crate) fn gpu(&self, address: u64) -> u64 { self.gpu + (address - self.guest) + self.offset }
    pub(crate) fn resource(&self) -> &ID3D12Resource { &self.resource }
    pub(crate) fn size(&self) -> u64 { self.size }
}

/// The guest-token -> native GPU VA registry: the guest address a title
/// descriptor names maps to the one DirectGpuBacking that owns it. The Shadow
/// looks up here and resolves to the SAME D3D12 resource, never a new
/// shared_buffer.
static REGISTRY: OnceLock<Mutex<HashMap<u64, std::sync::Arc<DirectGpuBacking>>>> = OnceLock::new();

fn registry() -> &'static Mutex<HashMap<u64, std::sync::Arc<DirectGpuBacking>>> {
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Whether the switch is on.
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_DIRECT_GPU_ALLOC").is_some_and(|v| v == "1"))
}

/// Register a backing under its guest token. The Shadow resolves through this.
pub(crate) fn register(mut b: DirectGpuBacking) -> std::sync::Arc<DirectGpuBacking> {
    let b = std::sync::Arc::new(b);
    registry().lock().unwrap_or_else(|e| e.into_inner()).insert(b.guest, b.clone());
    b
}

/// A backing for a guest token, if one is directly allocated.
pub(crate) fn lookup(guest: u64) -> Option<std::sync::Arc<DirectGpuBacking>> {
    registry().lock().unwrap_or_else(|e| e.into_inner()).get(&guest).cloned()
}

/// Forget a guest token (the resource was released).
pub(crate) fn unregister(guest: u64) {
    registry().lock().unwrap_or_else(|e| e.into_inner()).remove(&guest);
}

/// Diagnostic counters: [0]=direct allocations made, [1]=lookups hit, [2]=lookups
/// missed, [3]=fallbacks (no GPU_UPLOAD / short memory), [4]=bytes directly
/// allocated, [5]=ReadProcessMemory calls SAVED for direct backings (proxy: the
/// copies that would have happened), [6]=refresh ops skipped for direct backings.
pub(crate) static DIAG: [AtomicU64; 7] = [const { AtomicU64::new(0) }; 7];

pub(crate) fn count(which: usize, by: u64) { DIAG[which].fetch_add(by, Relaxed); }

pub(crate) fn take_diag() -> [u64; 7] { std::array::from_fn(|i| DIAG[i].swap(0, Relaxed)) }

/// Candidate census (default-off `VICTORY_DIRECT_GPU_ALLOC_CENSUS=1`): every
/// buffer that reaches the shared-buffer creation path is tallied by size class
/// so we can see which real allocations exist before choosing one. Read-only; no
/// path change. [size<=4K, <=64K, <=1M, >1M, total, total bytes].
pub(crate) fn census_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_DIRECT_GPU_ALLOC_CENSUS").is_some_and(|v| v == "1"))
}

pub(crate) static CENSUS: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];

pub(crate) fn census(size: u64) {
    if !census_on() { return; }
    let i = if size <= 4096 { 0 } else if size <= 65536 { 1 } else if size <= (1 << 20) { 2 } else { 3 };
    CENSUS[i].fetch_add(1, Relaxed);
    CENSUS[4].fetch_add(1, Relaxed);
    CENSUS[5].fetch_add(size, Relaxed);
}

/// [<=4K, <=64K, <=1M, >1M, total count, total bytes].
pub(crate) fn take_census() -> [u64; 6] { std::array::from_fn(|i| CENSUS[i].swap(0, Relaxed)) }

/// Resource census (default-off `VICTORY_DIRECT_GPU_ALLOC_CENSUS=1`): classify
/// every committed resource by dimension (buffer/texture), UAV write
/// (`ALLOW_UNORDERED_ACCESS`), size, and heap kind — the real allocation
/// population, to see CPU-write/GPU-read candidate coverage. Read-only.
/// [0]=buffer non-UAV [1]=buffer UAV [2]=texture non-UAV [3]=texture UAV
/// [4]=buffer non-UAV bytes [5]=total resources [6]=buffer non-UAV DEFAULT-heap.
pub(crate) fn resource_census(dimension: u32, flags: u32, size: u64, heap_kind: u32) {
    if !census_on() { return; }
    let buffer = dimension == 1; // BUFFER
    let uav = flags & 4 != 0; // ALLOW_UNORDERED_ACCESS
    let i = match (buffer, uav) { (true,false)=>0, (true,true)=>1, (false,false)=>2, (false,true)=>3 };
    CENSUS_R[i].fetch_add(1, Relaxed);
    if i == 0 {
        CENSUS_R[4].fetch_add(size, Relaxed);
        if heap_kind == 1 { CENSUS_R[6].fetch_add(1, Relaxed); } // DEFAULT heap
    }
    CENSUS_R[5].fetch_add(1, Relaxed);
}
pub(crate) static CENSUS_R: [AtomicU64; 7] = [const { AtomicU64::new(0) }; 7];
pub(crate) fn take_resource_census() -> [u64; 7] { std::array::from_fn(|i| CENSUS_R[i].swap(0, Relaxed)) }

/// Register a guest address (the mapped ptr handed to the title) -> the GPU_UPLOAD
/// resource + its native VA, so Shadow::loose binds the SAME resource instead of a
/// shared_buffer. Keyed by guest address; size for the Shadow range.
pub(crate) fn register_guest(guest: u64, resource: ID3D12Resource, size: u64) {
    if !on() { return; }
    let gpu = unsafe { resource.GetGPUVirtualAddress() };
    let b = std::sync::Arc::new(DirectGpuBacking { resource, cpu: guest as *mut u8, gpu, size, offset: 0, guest });
    registry().lock().unwrap_or_else(|e| e.into_inner()).insert(guest, b);
}

/// Heap census (default-off `VICTORY_DIRECT_GPU_ALLOC_CENSUS=1`): every title
/// heap by kind (DEFAULT=1 / others) and size class, to see whether dedicated
/// CPU-write/GPU-read heaps exist that a whole-heap GPU_UPLOAD backing could
/// represent. [created count, total bytes, DEFAULT-heap count, DEFAULT bytes,
/// >1MiB count, >64MiB count].
pub(crate) fn heap_census(kind: u32, size: u64) {
    if !census_on() { return; }
    CENSUS_H[0].fetch_add(1, Relaxed);
    CENSUS_H[1].fetch_add(size, Relaxed);
    if kind == 1 { CENSUS_H[2].fetch_add(1, Relaxed); CENSUS_H[3].fetch_add(size, Relaxed); }
    if size > (1 << 20) { CENSUS_H[4].fetch_add(1, Relaxed); }
    if size > (64 << 20) { CENSUS_H[5].fetch_add(1, Relaxed); }
}
pub(crate) static CENSUS_H: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];
pub(crate) fn take_heap_census() -> [u64; 6] { std::array::from_fn(|i| CENSUS_H[i].swap(0, Relaxed)) }
