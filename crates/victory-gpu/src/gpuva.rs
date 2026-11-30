//! `VICTORY_PORT_MAP=1` (off by default; with `VICTORY_PORT_SECTIONS=1` and
//! `VICTORY_SECTION_COMMIT=1`): title memory scattered over its sections is
//! shown to the card as one buffer, as the console's GPU sees it: a reserved
//! buffer of ours whose address range we fill, run by run, with the pages of
//! the sections themselves, through the kernel thunks D3D12 sits on
//! (`D3DKMTMapGpuVirtualAddress` with the section heap's allocation, opened
//! from a shared handle). Nothing is copied.
//!
//! Probed on the RTX 3080, driver 617.42, 2026-11-29
//! (a standalone D3DKMT probe): the card reads pages of a
//! section in the order mapped, by copy and by shader (0 wrong words); 4,096
//! mappings of 64 KiB took 22 ms of calls and 180 ms of paging fence;
//! releasing a reserved buffer still mapped leaves the device sound and the
//! next buffer at that address reads zeros; the card reads such a buffer at
//! 24.4 GB/s, as it reads PC memory (23.9 GB/s); what it writes there the
//! CPU sees through the title's views, without a copy.
//!
//! The allocation of a section heap stays open while the section lives:
//! when the runtime lets the section go ([`section_gone`]) it is closed
//! once the submissions running then have finished (a buffer mapped on it
//! may still be read by one of them, and the pages must stay behind it).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use windows::Wdk::Graphics::Direct3D::*;
use windows::Win32::Foundation::{CloseHandle, GENERIC_ALL, HANDLE, NTSTATUS, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::{Interface, PCWSTR};

const STATUS_PENDING: i32 = 0x103;
/// `D3DDDIGPUVIRTUALADDRESS_PROTECTION_TYPE`: bit 0, Write.
const PROTECTION_WRITE: u64 = 1;
/// `D3DDDI_ALLOCATIONPRIORITY_NORMAL`.
const PRIORITY_NORMAL: u32 = 0x7800_0000;
/// How long a paging fence is waited for.
const WAIT_MS: u32 = 10_000;
const PAGE: u64 = 4096;

pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTORY_PORT_MAP").is_ok_and(|v| v.trim() == "1"))
}

// (The big title buffers, which `crate::shadow::cards` keeps in the card's
// memory, are not shown in place: their shaders write them, and on the
// RTX 3080 a shader writes PC memory at 0.11 GB/s, its own at 633 GB/s
// (probe of 2026-11-29). The card's copies between its memory and a mapped
// buffer go at 22.7 to 26 GB/s both ways.)

/// Since the start, of title buffers given a host copy: all, the big ones,
/// those another buffer or a window covers (left copied).
static ASKED: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// A title buffer is given a host copy (`crate::shadow`): for the log.
pub(crate) fn note_asked(big: bool, shared: bool) {
    if !on() {
        return;
    }
    ASKED[0].fetch_add(1, Ordering::Relaxed);
    if big {
        ASKED[1].fetch_add(1, Ordering::Relaxed);
    }
    if shared {
        ASKED[2].fetch_add(1, Ordering::Relaxed);
    }
}

/// Since the start, of asks to show title memory in place
/// (`crate::port::place_for`): buffers, windows, and those left as they are
/// for being big.
static PLACE: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// `crate::port::place_for` is asked: for the log.
pub(crate) fn note_place(window: bool, big: bool) {
    if !on() {
        return;
    }
    PLACE[usize::from(window)].fetch_add(1, Ordering::Relaxed);
    if big {
        PLACE[2].fetch_add(1, Ordering::Relaxed);
    }
}

/// Since the start: buffers mapped, runs mapped, bytes mapped, failures.
pub(crate) static STATS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

fn ok(s: NTSTATUS) -> bool {
    s.0 >= 0
}

/// Our kernel device on the card D3D12 runs on, and its paging queue.
struct Kmt {
    device: u32,
    queue: u32,
    sync: u32,
    fence: *const u64,
}

// SAFETY: kernel handles and the paging fence's CPU address are usable from
// any thread of the process.
unsafe impl Send for Kmt {}
unsafe impl Sync for Kmt {}

static KMT: OnceLock<Option<Kmt>> = OnceLock::new();

fn kmt(device: &ID3D12Device) -> Option<&'static Kmt> {
    KMT.get_or_init(|| {
        // SAFETY: plain thunk calls with structures we own.
        let made = unsafe { open_kmt(device) };
        match made {
            Ok(k) => {
                tracing::info!("VICTORY_PORT_MAP: kernel device and paging queue on the card opened");
                Some(k)
            }
            Err(why) => {
                tracing::warn!(why, "VICTORY_PORT_MAP: no kernel device on the card; scattered title memory stays copied");
                None
            }
        }
    })
    .as_ref()
}

unsafe fn open_kmt(device: &ID3D12Device) -> Result<Kmt, String> {
    let luid = unsafe { device.GetAdapterLuid() };
    let mut oa: D3DKMT_OPENADAPTERFROMLUID = unsafe { std::mem::zeroed() };
    oa.AdapterLuid = luid;
    let s = unsafe { D3DKMTOpenAdapterFromLuid(&mut oa) };
    if !ok(s) {
        return Err(format!("D3DKMTOpenAdapterFromLuid: {:#x}", s.0));
    }
    let mut cd: D3DKMT_CREATEDEVICE = unsafe { std::mem::zeroed() };
    cd.Anonymous.hAdapter = oa.hAdapter;
    let s = unsafe { D3DKMTCreateDevice(&mut cd) };
    if !ok(s) {
        return Err(format!("D3DKMTCreateDevice: {:#x}", s.0));
    }
    let mut pq: D3DKMT_CREATEPAGINGQUEUE = unsafe { std::mem::zeroed() };
    pq.hDevice = cd.hDevice;
    pq.Priority = D3DDDI_PAGINGQUEUE_PRIORITY_NORMAL;
    pq.PhysicalAdapterIndex = 0;
    let s = unsafe { D3DKMTCreatePagingQueue(&mut pq) };
    if !ok(s) {
        return Err(format!("D3DKMTCreatePagingQueue: {:#x}", s.0));
    }
    Ok(Kmt { device: cd.hDevice, queue: pq.hPagingQueue, sync: pq.hSyncObject, fence: pq.FenceValueCPUVirtualAddress as *const u64 })
}

impl Kmt {
    /// Waits on the CPU until the paging fence reaches `value`.
    unsafe fn wait(&self, value: u64) -> Result<(), String> {
        if value == 0 || (!self.fence.is_null() && unsafe { self.fence.read_volatile() } >= value) {
            return Ok(());
        }
        let event = unsafe { CreateEventW(None, true, false, PCWSTR::null()) }.map_err(|e| e.to_string())?;
        let objects = [self.sync];
        let values = [value];
        let mut w: D3DKMT_WAITFORSYNCHRONIZATIONOBJECTFROMCPU = unsafe { std::mem::zeroed() };
        w.hDevice = self.device;
        w.ObjectCount = 1;
        w.ObjectHandleArray = objects.as_ptr();
        w.FenceValueArray = values.as_ptr();
        w.hAsyncEvent = event;
        let s = unsafe { D3DKMTWaitForSynchronizationObjectFromCpu(&w) };
        let done = if !ok(s) {
            Err(format!("D3DKMTWaitForSynchronizationObjectFromCpu: {:#x}", s.0))
        } else if unsafe { WaitForSingleObject(event, WAIT_MS) } != WAIT_OBJECT_0 {
            Err(format!("paging fence {value} not reached in {} s", WAIT_MS / 1000))
        } else {
            Ok(())
        };
        let _ = unsafe { CloseHandle(event) };
        done
    }
}

/// A section heap's resource opened on our device: evicted and destroyed
/// when dropped.
struct Opened {
    resource: u32,
    allocation: u32,
}

/// The allocations a buffer of [`map`] shows: kept for as long as anything
/// may have the card read that buffer. A section that goes lets go of the
/// table's own hold only ([`section_gone`]): a list recorded before, and
/// sent much later, still finds them open.
pub(crate) struct Held(#[allow(dead_code)] Vec<Arc<Opened>>);

impl Drop for Opened {
    fn drop(&mut self) {
        let Some(k) = KMT.get().and_then(Option::as_ref) else {
            return;
        };
        let allocations = [self.allocation];
        let mut e: D3DKMT_EVICT = unsafe { std::mem::zeroed() };
        e.hDevice = k.device;
        e.NumAllocations = 1;
        e.AllocationList = allocations.as_ptr();
        let mut d: D3DKMT_DESTROYALLOCATION = unsafe { std::mem::zeroed() };
        d.hDevice = k.device;
        d.hResource = self.resource;
        // SAFETY: our own handles, used by nothing in flight (dropped by
        // `crate::host::retire` after the submissions that could).
        unsafe {
            let _ = D3DKMTEvict(&mut e);
            let _ = D3DKMTDestroyAllocation(&d);
        }
    }
}

/// By section handle and heap (a handle number comes back for a new
/// section, `crate::inplace`): the allocation of the heap, opened on our
/// device and made resident.
static ALLOCATIONS: Mutex<Vec<(usize, usize, Arc<Opened>)>> = Mutex::new(Vec::new());

/// Sections whose heap could not be opened here: not tried again until let go.
static REFUSED: Mutex<Vec<usize>> = Mutex::new(Vec::new());

fn allocation(device: &ID3D12Device, k: &Kmt, section: usize, heap: &ID3D12Heap) -> Result<Arc<Opened>, String> {
    let raw = heap.as_raw() as usize;
    let mut all = ALLOCATIONS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, _, o)) = all.iter().find(|(s, h, _)| *s == section && *h == raw) {
        return Ok(o.clone());
    }
    // Another heap under a handle seen before: the old one went.
    if let Some(i) = all.iter().position(|(s, _, _)| *s == section) {
        let (_, _, old) = all.remove(i);
        crate::host::retire(old);
    }
    if REFUSED.lock().unwrap_or_else(|e| e.into_inner()).contains(&section) {
        return Err("the section's heap was refused before".to_owned());
    }
    // SAFETY: a live heap; the shared handle is closed once opened.
    let opened = unsafe { device.CreateSharedHandle(heap, None, GENERIC_ALL.0, PCWSTR::null()) }
        .map_err(|e| format!("CreateSharedHandle on the section heap: {e}"))
        .and_then(|shared: HANDLE| {
            // SAFETY: thunk calls with buffers that outlive them.
            let opened = unsafe { open_allocation(k, shared) };
            let _ = unsafe { CloseHandle(shared) };
            opened
        });
    match opened {
        Ok(o) => {
            let o = Arc::new(o);
            all.push((section, raw, o.clone()));
            Ok(o)
        }
        Err(why) => {
            REFUSED.lock().unwrap_or_else(|e| e.into_inner()).push(section);
            Err(why)
        }
    }
}

/// The runtime let go of `section` (`crate::port::section_gone`): its
/// allocation is closed once the submissions running now have finished.
pub(crate) fn section_gone(section: usize) {
    REFUSED.lock().unwrap_or_else(|e| e.into_inner()).retain(|&s| s != section);
    let gone: Vec<Arc<Opened>> = {
        let mut all = ALLOCATIONS.lock().unwrap_or_else(|e| e.into_inner());
        let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut *all).into_iter().partition(|(s, _, _)| *s == section);
        *all = kept;
        gone.into_iter().map(|(_, _, o)| o).collect()
    };
    for o in gone {
        crate::host::retire(o);
    }
}

unsafe fn open_allocation(k: &Kmt, shared: HANDLE) -> Result<Opened, String> {
    let mut runtime = vec![0u8; 64 * 1024];
    let mut q: D3DKMT_QUERYRESOURCEINFOFROMNTHANDLE = unsafe { std::mem::zeroed() };
    q.hDevice = k.device;
    q.hNtHandle = shared;
    q.pPrivateRuntimeData = runtime.as_mut_ptr().cast();
    q.PrivateRuntimeDataSize = runtime.len() as u32;
    let mut s = unsafe { D3DKMTQueryResourceInfoFromNtHandle(&mut q) };
    if !ok(s) {
        q = unsafe { std::mem::zeroed() };
        q.hDevice = k.device;
        q.hNtHandle = shared;
        s = unsafe { D3DKMTQueryResourceInfoFromNtHandle(&mut q) };
    }
    if !ok(s) {
        return Err(format!("D3DKMTQueryResourceInfoFromNtHandle: {:#x}", s.0));
    }
    if q.NumAllocations != 1 {
        return Err(format!("the section heap has {} allocations, not one", q.NumAllocations));
    }
    let mut infos: Vec<D3DDDI_OPENALLOCATIONINFO2> = vec![unsafe { std::mem::zeroed() }; 1];
    let mut rt = vec![0u8; (q.PrivateRuntimeDataSize as usize).max(16)];
    let mut rpd = vec![0u8; (q.ResourcePrivateDriverDataSize as usize).max(16)];
    let mut tot = vec![0u8; (q.TotalPrivateDriverDataSize as usize).max(16)];
    let mut o: D3DKMT_OPENRESOURCEFROMNTHANDLE = unsafe { std::mem::zeroed() };
    o.hDevice = k.device;
    o.hNtHandle = shared;
    o.NumAllocations = 1;
    o.pOpenAllocationInfo2 = infos.as_mut_ptr();
    o.PrivateRuntimeDataSize = q.PrivateRuntimeDataSize;
    o.pPrivateRuntimeData = rt.as_mut_ptr().cast();
    o.ResourcePrivateDriverDataSize = q.ResourcePrivateDriverDataSize;
    o.pResourcePrivateDriverData = rpd.as_mut_ptr().cast();
    o.TotalPrivateDriverDataBufferSize = q.TotalPrivateDriverDataSize;
    o.pTotalPrivateDriverDataBuffer = tot.as_mut_ptr().cast();
    let s = unsafe { D3DKMTOpenResourceFromNtHandle(&mut o) };
    if !ok(s) {
        return Err(format!("D3DKMTOpenResourceFromNtHandle: {:#x}", s.0));
    }
    // From here on, dropped on failure: evicted and destroyed.
    let opened = Opened { resource: o.hResource, allocation: infos[0].hAllocation };
    let a = opened.allocation;
    let allocations = [a];
    let priorities = [PRIORITY_NORMAL];
    let mut m: D3DDDI_MAKERESIDENT = unsafe { std::mem::zeroed() };
    m.hPagingQueue = k.queue;
    m.NumAllocations = 1;
    m.AllocationList = allocations.as_ptr();
    m.PriorityList = priorities.as_ptr();
    let s = unsafe { D3DKMTMakeResident(&mut m) };
    if !ok(s) {
        return Err(format!("D3DKMTMakeResident: {:#x}", s.0));
    }
    if s.0 == STATUS_PENDING || m.PagingFenceValue != 0 {
        unsafe { k.wait(m.PagingFenceValue) }?;
    }
    Ok(opened)
}

/// One run of title memory to show: its offset in the buffer, its bytes,
/// its section and heap, and its offset in the section (all 4 KiB aligned).
pub(crate) struct Run {
    pub(crate) at: u64,
    pub(crate) bytes: u64,
    pub(crate) section: usize,
    pub(crate) heap: ID3D12Heap,
    pub(crate) offset: u64,
}

/// A reserved buffer of `size` bytes whose range shows `runs`, mapped and
/// ready (the paging fence was waited for).
pub(crate) fn map(device: &ID3D12Device, size: u64, runs: &[Run]) -> Result<(ID3D12Resource, Arc<Held>), String> {
    let made = map_inner(device, size, runs);
    match &made {
        Ok(_) => {
            STATS[0].fetch_add(1, Ordering::Relaxed);
            STATS[1].fetch_add(runs.len() as u64, Ordering::Relaxed);
            STATS[2].fetch_add(size, Ordering::Relaxed);
        }
        Err(_) => {
            STATS[3].fetch_add(1, Ordering::Relaxed);
        }
    }
    made
}

fn map_inner(device: &ID3D12Device, size: u64, runs: &[Run]) -> Result<(ID3D12Resource, Arc<Held>), String> {
    let k = kmt(device).ok_or("no kernel device")?;
    if runs.iter().any(|r| r.at % PAGE != 0 || r.bytes % PAGE != 0 || r.offset % PAGE != 0 || r.at + r.bytes > size) {
        return Err("a run is not 4 KiB aligned or leaves the buffer".to_owned());
    }
    let allocations: Vec<Arc<Opened>> =
        runs.iter().map(|r| allocation(device, k, r.section, &r.heap)).collect::<Result<_, _>>()?;
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: size,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        ..Default::default()
    };
    let mut reserved: Option<ID3D12Resource> = None;
    // SAFETY: plain creation.
    unsafe { device.CreateReservedResource(&desc, D3D12_RESOURCE_STATE_COMMON, None, &mut reserved) }
        .map_err(|e| format!("CreateReservedResource: {e}"))?;
    let reserved = reserved.ok_or("CreateReservedResource gave nothing")?;
    // SAFETY: a live buffer.
    let base = unsafe { reserved.GetGPUVirtualAddress() };
    let mut fence = 0u64;
    for (r, a) in runs.iter().zip(&allocations) {
        let mut m: D3DDDI_MAPGPUVIRTUALADDRESS = unsafe { std::mem::zeroed() };
        m.hPagingQueue = k.queue;
        m.BaseAddress = base + r.at;
        m.hAllocation = a.allocation;
        m.OffsetInPages = r.offset / PAGE;
        m.SizeInPages = r.bytes / PAGE;
        m.Protection.Anonymous.Value = PROTECTION_WRITE;
        // SAFETY: the range lies in our reserved buffer; the allocation is open.
        let s = unsafe { D3DKMTMapGpuVirtualAddress(&mut m) };
        let wrong = if !ok(s) {
            Some(format!("D3DKMTMapGpuVirtualAddress at +{:#x}: {:#x}", r.at, s.0))
        } else if m.VirtualAddress != base + r.at {
            Some(format!("mapped at {:#x}, not {:#x}", m.VirtualAddress, base + r.at))
        } else {
            None
        };
        fence = fence.max(m.PagingFenceValue);
        if let Some(why) = wrong {
            // The mappings queued so far are done before the buffer goes
            // (it is released with what was mapped: probed sound).
            let _ = unsafe { k.wait(fence) };
            return Err(why);
        }
    }
    // SAFETY: our paging queue's fence.
    unsafe { k.wait(fence) }?;
    Ok((reserved, Arc::new(Held(allocations))))
}

/// For the frame-rate line.
pub(crate) fn log() {
    if !on() {
        return;
    }
    tracing::info!(
        "VICTORY_PORT_MAP since the start: {} scattered title buffers shown to the card in place ({} runs, {:.1} MB), {} refused; \
         of {} title buffers given a host copy, {} big (left in the card's memory), {} covered by another buffer or a window (left copied); \
         asked in place: {} buffers, {} windows (left copied), {} left for being big",
        STATS[0].load(Ordering::Relaxed),
        STATS[1].load(Ordering::Relaxed),
        STATS[2].load(Ordering::Relaxed) as f64 / 1e6,
        STATS[3].load(Ordering::Relaxed),
        ASKED[0].load(Ordering::Relaxed),
        ASKED[1].load(Ordering::Relaxed),
        ASKED[2].load(Ordering::Relaxed),
        PLACE[0].load(Ordering::Relaxed),
        PLACE[1].load(Ordering::Relaxed),
        PLACE[2].load(Ordering::Relaxed),
    );
}
