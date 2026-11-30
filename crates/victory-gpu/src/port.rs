//! Renderer port #1: the title's 32-bit graphics heap as the card's own
//! memory (`VICTORY_PORT_CONSTANTS`, off by default).
//!
//! What the title does (game_scarlett_master.exe, the routine at image
//! +0x1e86440, reached at its start): one `XMemVirtualAlloc` of the five
//! sizes it is given together (kind 0x42000: a reservation of 64 KiB
//! pages, flags 7: graphics memory below 4 GiB, 185 MB at 0x34310000 in
//! every run so far), split into five placeholders (`VirtualFree` with
//! `MEM_PRESERVE_PLACEHOLDER`), each turned into graphics memory of its own
//! protection (`XMemVirtualAlloc`, kind 0x20406000, flags 0x27); then ONE
//! `XMemAllocatePhysicalPages` for all their pages and five
//! `XMemMapPhysicalPages`, in order, each from the next page of that one
//! array. `xmem` makes one section of all the pages, so the whole
//! reservation is one stretch of one section: views that follow one
//! another in memory and in the section alike. The title's 174 MB buffer at
//! 0x34e10000 (where its ring of constants lies, and what the skinning
//! passes write through one view of all of it) is in it; it is never
//! tile-mapped (`CopyPageMappings` maps the GPU heap's pages, not these).
//!
//! What the layer did with it: a host copy in the card's memory, the title's
//! writes found and sent up (17 MB a frame in ~600 pieces), what shaders
//! wrote fetched back and merged, and every constant buffer read out of it
//! (~6,000 fills a frame) either waited for flights or done on the card
//! from the copy.
//!
//! What is done here instead: the stretch is mapped once more, at an
//! address of ours (a view of the same section: the same physical pages),
//! and opened as a host heap there (`OpenExistingHeapFromAddress1`); title
//! buffers and windows of title memory in it are buffers placed in that
//! heap ([`crate::shadow::Shadow`]'s in-place form): the card reads and
//! writes the title's bytes where the title wrote them. Nothing is tracked,
//! sent up, fetched back or compared for it, and no compare or hash pass
//! of ours ever runs over it (they are for copies in the card's memory:
//! one such pass over memory shared with the PC removed the device on
//! another tree). No tile mapping is ever made into this heap (that removes
//! the device).
//!
//! Why our own view: a heap opened from an address holds the pages it was
//! opened on: the title could not unmap, decommit or protect them while it
//! stands. Opened on our view, the title's own views stay free to change.
//! When the title maps other pages at such an address, what is in place
//! there is let go (`crate::inplace::title_memory_freeing`) and the region
//! forgotten; the view of ours stays (shortcut: it is never unmapped, a
//! few hundred MB of address space at most).
//!
//! CPU steps of ours that read this memory at submission (fills of constant
//! buffers, the title's buffer copies done on the CPU) are checked against
//! every ported shader-write declaration still in flight. An overlap waits
//! for that flight before the CPU reads the direct heap; the count is on the
//! frame-rate line ([`log`]).

use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use windows::Win32::Graphics::Direct3D12::*;
use windows_sys::Win32::System::Memory as mem;

use crate::inplace::{Placed, cover, native_stretch};

const K64: u64 = 64 << 10;

/// The ported memory lies below this: the title's graphics memory for
/// 32-bit addresses, which only that heap is.
const LOW: u64 = 1 << 32;

/// The most bytes of one region: its pages are locked into the PC's memory
/// while the heap stands.
const MOST: u64 = 512 << 20;

/// `VICTORY_PORT_CONSTANTS`: `1` turns renderer port #1 on (title buffers
/// and windows of title memory in the title's 32-bit graphics memory, view
/// memory that is one stretch of a section, used in place); unset or
/// anything else: off, everything as before.
fn parse_mode(raw: Option<&str>) -> Option<bool> {
    match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("1" | "true" | "on") => Some(true),
        Some("0" | "false" | "off") => Some(false),
        _ => None,
    }
}

fn is_ampere_adapter_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.contains("rtx 30") || lower.contains("cmp ") || lower.contains("a100") || lower.contains("a40") || lower.contains("a6000") || lower.contains("a10") {
        return true;
    }
    if lower.contains("nvidia") {
        for token in ["ga102", "ga103", "ga104", "ga106", "ga107"] {
            if lower.contains(token) {
                return true;
            }
        }
    }
    false
}

fn resolve_port_mode(raw: Option<&str>, adapter_name: Option<&str>) -> bool {
    match parse_mode(raw) {
        Some(explicit) => explicit,
        None => !adapter_name.is_some_and(is_ampere_adapter_name),
    }
}

pub(crate) fn on() -> bool {
    constants() || sections() || pc_windows()
}

/// `VICTORY_PC_WINDOWS_IN_PLACE=1` (off by default; needs
/// `VICTORY_SECTION_COMMIT=1`, and `VICTORY_PORT_MAP=1` for pages scattered
/// over sections): a window outside buffers that found no room on the card,
/// so whose copy would be in the PC's memory, is the title's own memory
/// instead, read and written by the card where the title has it
/// ([`place_pc_window`]). The card reads it over the bus either way; the CPU
/// no longer copies it (19.7 MB a frame in the run of 2026-11-29). As for
/// [`sections`]: what shaders write is declared, so that steps of ours that
/// read it wait; the write watch and textures are told of it when the flight
/// lands (`crate::shadow::Shadow::copy_back_done`); and, as everywhere in
/// place, a step of ours that writes there on the CPU is seen by draws of its
/// own submission recorded before it.
pub(crate) fn pc_windows() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTORY_PC_WINDOWS_IN_PLACE").is_ok_and(|v| v.trim() == "1"))
}

/// The window outside buffers `[start, start + len)`, with no room on the
/// card, in place ([`pc_windows`]): a buffer placed over its section, or
/// shown through [`crate::gpuva`]. `None` leaves the caller to copy it.
pub(crate) fn place_pc_window(start: u64, len: u64) -> Option<Placed> {
    if !pc_windows() || len == 0 {
        return None;
    }
    let began = std::time::Instant::now();
    let host = crate::host::host()?;
    let placed = match place_in_section(&host.device, start, len) {
        Ok(placed) => {
            crate::inplace::counted(true, len);
            let n = TOTAL[2].fetch_add(1, Ordering::Relaxed) + 1;
            if n <= 32 || n.is_power_of_two() {
                tracing::info!(
                    start = format_args!("{start:#x}"),
                    len,
                    placed = n,
                    "VICTORY_PC_WINDOWS_IN_PLACE: a window in place, read and written by the card where the title has it"
                );
            }
            Some(placed)
        }
        Err((reason, why)) => {
            rejected(reason, start, len, true, &why);
            None
        }
    };
    FRAME[14].fetch_add(began.elapsed().as_nanos() as u64, Ordering::Relaxed);
    placed
}

/// `VICTORY_PORT_CONSTANTS=1`: the title's 32-bit graphics memory in place,
/// big buffers and windows included.
fn constants() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    // Read once, here: the switch of renderer port #1.
    *ON.get_or_init(|| {
        let raw = std::env::var("VICTORY_PORT_CONSTANTS").ok();
        let adapter_name = victory_shader::emit::host::hardware_adapter().map(|(_, name, _)| name);
        resolve_port_mode(raw.as_deref(), adapter_name.as_deref())
    })
}

/// `VICTORY_PORT_SECTIONS=1` (off by default; needs `VICTORY_SECTION_COMMIT=1`,
/// which makes the title's page pools committed sections): title buffers
/// anywhere in the title's memory, when they are one stretch of a section,
/// are the title's own memory: a buffer placed in a heap opened on the whole
/// section (`OpenExistingHeapFromFileMapping`, which locks nothing and
/// outlives the views), at the stretch's offset in it. Nothing is copied,
/// looked for or compared for them.
///
/// Only the buffers whose copy would be in the PC's memory anyway: the big
/// ones `crate::shadow::cards` keeps in the card's memory, and the windows
/// outside buffers (in card memory the CPU maps), stay as they are. Port #1
/// moved a big copy out of the card's memory and the card got slower (busy
/// 46 % to about 80 % of the time, 2026-11-28); a copy in the PC's memory
/// is read over the bus either way, so the card reads what it read, and the
/// CPU no longer copies it there (the probe of 2026-11-28 on the RTX 3080:
/// the card reads such a heap as it reads a shared buffer, 11.2 against
/// 10.5 ms for 64 MB).
pub(crate) fn sections() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTORY_PORT_SECTIONS").is_ok_and(|v| v.trim() == "1"))
}

/// A stretch of title memory opened as a heap through a view of ours.
struct Region {
    start: u64,
    end: u64,
    heap: ID3D12Heap,
    /// Where `start` lies in `heap`: 0 for a heap opened on a view of the
    /// stretch, the stretch's offset in the section for one opened on the
    /// whole section ([`sections`]).
    in_heap: u64,
    section: usize,
    /// Offset in `section` corresponding to `start`.
    offset: u64,
    /// Cleared before a remapping can make a cached placement stale.
    valid: Arc<AtomicBool>,
}

// SAFETY: D3D12 heaps are free-threaded.
unsafe impl Send for Region {}

static REGIONS: Mutex<Vec<Region>> = Mutex::new(Vec::new());

/// The lowest start and highest end of every region (both 0: none), for a
/// quick look on the paths that run thousands of times a frame.
static BOUNDS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

#[derive(Clone, Copy, Debug)]
#[repr(usize)]
pub(crate) enum Reject {
    OutsideLowHeap,
    TileMapped,
    NotContiguous,
    NotCommitted,
    HostRefused,
    HeapRange,
    Placement,
    Remapped,
}

const REJECT_NAMES: [&str; 8] = [
    "outside-or-overflowing-low-heap",
    "registered-tile-page-pool",
    "not-one-contiguous-section-run",
    "not-committed",
    "host-refused",
    "heap-range-mismatch",
    "placed-buffer-invalid",
    "remapped-or-invalidated",
];

/// Since start: opened regions, their bytes, successful placements and
/// invalidated regions. Rejections are kept by stable category.
static TOTAL: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
static REJECTED: [AtomicU64; REJECT_NAMES.len()] = [const { AtomicU64::new(0) }; REJECT_NAMES.len()];

/// Since the last frame-rate line: direct refresh requests/bytes, copied fallback refreshes/bytes,
/// refresh callbacks bypassed (regions/bytes), copy-backs avoided
/// (regions/bytes), fills that still read the direct heap (regions/bytes),
/// CPU copies touching it (regions/bytes), direct-path CPU nanoseconds, and
/// waits imposed because an in-flight shader write overlaps a CPU read.
static FRAME: [AtomicU64; 15] = [const { AtomicU64::new(0) }; 15];

/// Whether `[at, at + len)` may be ported: in the title's 32-bit graphics
/// memory.
pub(crate) fn wanted(at: u64, len: u64) -> bool {
    len > 0 && (constants() && at.checked_add(len).is_some_and(|end| end <= LOW) || sections())
}

/// Title memory `[start, start + len)` in place, if [`wanted`] and the
/// memory is one stretch of a section: a buffer placed in the region's
/// heap. `None` leaves the caller to do what it did before.
/// `big`: a title buffer that `crate::shadow::cards` would keep in the
/// card's memory, which [`sections`] leaves there.
pub(crate) fn place_for(start: u64, len: u64, window: bool, big: bool) -> Option<Placed> {
    if !on() {
        return None;
    }
    let began = std::time::Instant::now();
    let low = constants() && start.checked_add(len).is_some_and(|end| end <= LOW) && len > 0;
    crate::gpuva::note_place(window, big);
    let by_section = !low && sections() && !window && !big && len > 0;
    if !low && !by_section {
        // (Only port #1 says why: what `sections` leaves alone is not a
        // failure of it.)
        if constants() && !sections() {
            rejected(Reject::OutsideLowHeap, start, len, window, "range is not wholly below 4 GiB");
        }
        FRAME[14].fetch_add(began.elapsed().as_nanos() as u64, Ordering::Relaxed);
        return None;
    }
    let host = crate::host::host()?;
    let placed = if by_section { place_in_section(&host.device, start, len) } else { place_in(&host.device, start, len) };
    match placed {
        Ok(placed) => {
            crate::inplace::counted(window, len);
            let n = TOTAL[2].fetch_add(1, Ordering::Relaxed) + 1;
            if n <= 32 || n.is_power_of_two() {
                tracing::info!(
                    start = format_args!("{start:#x}"),
                    len,
                    window,
                    "renderer port 1: title memory in place, read and written by the card where the title has it"
                );
            }
            FRAME[14].fetch_add(began.elapsed().as_nanos() as u64, Ordering::Relaxed);
            Some(placed)
        }
        Err((reason, why)) => {
            rejected(reason, start, len, window, &why);
            FRAME[14].fetch_add(began.elapsed().as_nanos() as u64, Ordering::Relaxed);
            None
        }
    }
}

fn rejected(reason: Reject, start: u64, len: u64, window: bool, why: &str) {
    let n = REJECTED[reason as usize].fetch_add(1, Ordering::Relaxed) + 1;
    if n <= 8 || n.is_power_of_two() {
        tracing::warn!(
            start = format_args!("{start:#x}"),
            len,
            window,
            fallback = REJECT_NAMES[reason as usize],
            why,
            "renderer port 1: invariant not satisfied, using the copied path"
        );
    }
}

/// [`place_for`]'s work: the region holding the pages of `[start, start +
/// len)`, opened if none does, and a buffer placed in it. `Err` with the
/// statistic to count and why.
pub(crate) fn place_in(device: &ID3D12Device, start: u64, len: u64) -> Result<Placed, (Reject, String)> {
    let raw_end = start.checked_add(len).ok_or((Reject::OutsideLowHeap, "range overflows".to_owned()))?;
    if len == 0 || raw_end > LOW {
        return Err((Reject::OutsideLowHeap, "range is empty or reaches 4 GiB".to_owned()));
    }
    if crate::resource::page_pool_touches(start, len) {
        return Err((Reject::TileMapped, "the range belongs to a registered tiled-resource page pool".to_owned()));
    }
    let at = start & !(K64 - 1);
    let end = raw_end
        .checked_add(K64 - 1)
        .map(|n| n & !(K64 - 1))
        .filter(|&n| n <= LOW)
        .ok_or((Reject::OutsideLowHeap, "aligned range reaches 4 GiB".to_owned()))?;
    let mut regions = REGIONS.lock().unwrap_or_else(|e| e.into_inner());
    let i = match regions.iter().position(|r| r.start <= at && end <= r.end) {
        Some(i) if region_still_maps(&regions[i]) => i,
        Some(i) => {
            let stale = regions.remove(i);
            stale.valid.store(false, Ordering::Release);
            TOTAL[3].fetch_add(1, Ordering::Relaxed);
            bounds(&regions);
            return Err((Reject::Remapped, "the section run changed since the heap was opened".to_owned()));
        }
        None => {
            let region = open_region(device, at, end)?;
            regions.push(region);
            let n = regions.len() - 1;
            let r = &regions[n];
            TOTAL[0].fetch_add(1, Ordering::Relaxed);
            TOTAL[1].fetch_add(r.end - r.start, Ordering::Relaxed);
            bounds(&regions);
            n
        }
    };
    place_at(device, &regions[i], start, at, end)
}

/// A buffer placed over `[at, end)` (64 KiB aligned, inside `region`) for
/// title memory from `start` on.
fn place_at(device: &ID3D12Device, region: &Region, start: u64, at: u64, end: u64) -> Result<Placed, (Reject, String)> {
    let offset = region.in_heap + (at - region.start);
    if !offset.is_multiple_of(K64) || !(end - at).is_multiple_of(K64) {
        return Err((Reject::Placement, "placed buffer offset or size is not 64 KiB aligned".to_owned()));
    }
    let buffer = crate::inplace::place(device, &region.heap, offset, end - at)
        .map_err(|e| (Reject::Placement, format!("no buffer placed in the region: {e}")))?;
    let desc = unsafe { buffer.GetDesc() };
    if desc.Width != end - at {
        return Err((Reject::Placement, format!("placed buffer is {:#x} bytes, expected {:#x}", desc.Width, end - at)));
    }
    // SAFETY: a live buffer.
    let gpu = unsafe { buffer.GetGPUVirtualAddress() } + (start - at);
    if gpu == 0 {
        return Err((Reject::Placement, "placed buffer has no GPU virtual address".to_owned()));
    }
    Ok(Placed {
        buffer,
        heap: region.heap.clone(),
        gpu,
        bias: start - at,
        port_valid: Some(region.valid.clone()),
        held: None,
    })
}

fn region_still_maps(region: &Region) -> bool {
    region.valid.load(Ordering::Acquire)
        && matches!(
            cover(region.start as usize, (region.end - region.start) as usize),
            crate::inplace::Cover::Run(section, offset)
                if section == region.section && offset == region.offset
        )
}

/// Opens the stretch around `[at, end)` (64 KiB aligned) as a heap through
/// a view of ours of the same pages.
fn open_region(device: &ID3D12Device, at: u64, end: u64) -> Result<Region, (Reject, String)> {
    let Some(stretch) = native_stretch(at as usize, (end - at) as usize) else {
        return Err((Reject::NotContiguous, format!("not one native-import-eligible stretch of a section: {:?}", cover(at as usize, (end - at) as usize))));
    };
    // The whole stretch, kept to what may be ported: the next buffer in it
    // finds the region made.
    let (mut first, mut bytes, mut offset) = (stretch.first as u64, stretch.bytes as u64, stretch.offset);
    let Some(stretch_end) = first.checked_add(bytes) else {
        return Err((Reject::NotContiguous, "the section run overflows".to_owned()));
    };
    if first < LOW && stretch_end > LOW {
        bytes = LOW.saturating_sub(first);
    }
    if bytes > MOST {
        // Only what was asked for.
        offset += at - first;
        (first, bytes) = (at, end - at);
    }
    if bytes > MOST {
        return Err((Reject::NotContiguous, format!("{bytes:#x} bytes, over the most of a region")));
    }
    if first >= LOW || first > at || first.checked_add(bytes).is_none_or(|last| last < end) || offset % K64 != 0 || bytes % K64 != 0 {
        return Err((Reject::NotContiguous, format!("the aligned low stretch {first:#x}+{bytes:#x} does not hold it")));
    }
    if crate::resource::page_pool_touches(first, bytes) {
        return Err((Reject::TileMapped, "the contiguous section run overlaps a registered tiled-resource page pool".to_owned()));
    }
    // SAFETY: the section of a view the title has; the runtime keeps its
    // handle open while a view of it is there, and the range is inside it.
    let view = unsafe { mem::MapViewOfFile(stretch.section, mem::FILE_MAP_WRITE, (offset >> 32) as u32, offset as u32, bytes as usize) }.Value as usize;
    if view == 0 {
        return Err((Reject::HostRefused, format!("no view of the stretch: {}", std::io::Error::last_os_error())));
    }
    let unmap = || {
        // SAFETY: our own view, nothing opened on it.
        unsafe { mem::UnmapViewOfFile(mem::MEMORY_MAPPED_VIEW_ADDRESS { Value: view as *mut _ }) };
    };
    if !committed(view, bytes as usize) {
        unmap();
        return Err((Reject::NotCommitted, "pages of the stretch are not committed".to_owned()));
    }
    match crate::inplace::open(device, crate::inplace::From::Part(view, bytes as usize)) {
        Ok(heap) => {
            let desc = unsafe { heap.GetDesc() };
            if desc.SizeInBytes != bytes {
                drop(heap);
                unmap();
                return Err((Reject::HeapRange, format!("opened heap is {:#x} bytes, expected exactly {bytes:#x}", desc.SizeInBytes)));
            }
            tracing::info!(
                start = format_args!("{first:#x}"),
                bytes,
                section = format_args!("{:p}", stretch.section),
                offset = format_args!("{offset:#x}"),
                view = format_args!("{view:#x}"),
                "renderer port 1: a stretch of the title's graphics memory opened as a host heap through a view of ours"
            );
            // shortcut: the view stays mapped for good (the heap holds its
            // pages while anything names it).
            Ok(Region {
                start: first,
                end: first + bytes,
                heap,
                in_heap: 0,
                section: stretch.registered,
                offset,
                valid: Arc::new(AtomicBool::new(true)),
            })
        }
        Err(e) => {
            unmap();
            Err((Reject::HostRefused, format!("refused by the host: {e}")))
        }
    }
}

/// Heaps opened on whole sections ([`sections`]), by section handle: one per
/// section, shared by every region of it.
static SECTION_HEAPS: Mutex<Vec<(usize, ID3D12Heap)>> = Mutex::new(Vec::new());

/// [`place_in`] for [`sections`]: the stretch of a section that holds
/// `[start, start + len)`, a region over all of it on the section's heap,
/// and a buffer placed in it. No limit of address or size: nothing is
/// locked.
fn place_in_section(device: &ID3D12Device, start: u64, len: u64) -> Result<Placed, (Reject, String)> {
    let raw_end = start.checked_add(len).ok_or((Reject::NotContiguous, "range overflows".to_owned()))?;
    if crate::resource::page_pool_touches(start, len) {
        return Err((Reject::TileMapped, "the range belongs to a registered tiled-resource page pool".to_owned()));
    }
    let at = start & !(K64 - 1);
    let end = raw_end
        .checked_add(K64 - 1)
        .map(|n| n & !(K64 - 1))
        .ok_or((Reject::NotContiguous, "aligned range overflows".to_owned()))?;
    let mut regions = REGIONS.lock().unwrap_or_else(|e| e.into_inner());
    let i = match regions.iter().position(|r| r.start <= at && end <= r.end) {
        Some(i) if region_still_maps(&regions[i]) => i,
        Some(i) => {
            let stale = regions.remove(i);
            stale.valid.store(false, Ordering::Release);
            TOTAL[3].fetch_add(1, Ordering::Relaxed);
            bounds(&regions);
            return Err((Reject::Remapped, "the section run changed since the heap was opened".to_owned()));
        }
        // Pages scattered over the sections, with `VICTORY_PORT_MAP`: one
        // buffer of ours whose range shows them (`crate::gpuva`).
        None if crate::gpuva::on()
            && matches!(cover(at as usize, (end - at) as usize), crate::inplace::Cover::Scattered) =>
        {
            return place_mapped(device, start, at, end);
        }
        None => {
            let region = open_section_region(device, at, end)?;
            regions.push(region);
            let n = regions.len() - 1;
            let r = &regions[n];
            TOTAL[0].fetch_add(1, Ordering::Relaxed);
            TOTAL[1].fetch_add(r.end - r.start, Ordering::Relaxed);
            bounds(&regions);
            n
        }
    };
    place_at(device, &regions[i], start, at, end)
}

/// Title memory scattered over sections ([`crate::gpuva`]): the buffers of
/// ours whose ranges show it, by extent, with the flag that clears when the
/// title maps other pages there.
struct Mapped {
    start: u64,
    end: u64,
    buffer: ID3D12Resource,
    heap: ID3D12Heap,
    sections: Vec<usize>,
    valid: Arc<AtomicBool>,
    held: Arc<crate::gpuva::Held>,
}

// SAFETY: D3D12 resources and heaps are free-threaded.
unsafe impl Send for Mapped {}

static MAPPED: Mutex<Vec<Mapped>> = Mutex::new(Vec::new());

/// The heap opened on the whole of `section`, opened once, then shared.
fn section_heap(device: &ID3D12Device, section: usize) -> Result<ID3D12Heap, (Reject, String)> {
    let mut heaps = SECTION_HEAPS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, heap)) = heaps.iter().find(|(s, _)| *s == section) {
        return Ok(heap.clone());
    }
    let heap = crate::inplace::open(device, crate::inplace::From::Section(section))
        .map_err(|e| (Reject::NotCommitted, format!("the section's heap was refused (is VICTORY_SECTION_COMMIT=1 set?): {e}")))?;
    heaps.push((section, heap.clone()));
    Ok(heap)
}

/// [`place_in_section`] for title memory `[at, end)` (64 KiB aligned) whose
/// pages are scattered over sections: a buffer of ours over the whole range
/// that shows each run of a section where the title has it, or the one made
/// already. Called under `REGIONS`, which [`forget`] takes before `MAPPED`.
fn place_mapped(device: &ID3D12Device, start: u64, at: u64, end: u64) -> Result<Placed, (Reject, String)> {
    let mut mapped = MAPPED.lock().unwrap_or_else(|e| e.into_inner());
    let found = mapped.iter().position(|m| m.start <= at && end <= m.end && m.valid.load(Ordering::Acquire));
    let i = match found {
        Some(i) => i,
        None => {
            let runs = crate::inplace::runs(at as usize, (end - at) as usize)
                .ok_or((Reject::NotContiguous, "a page of the range is not shown".to_owned()))?;
            let mut parts = Vec::with_capacity(runs.len());
            for (run, bytes) in runs {
                let crate::inplace::Cover::Run(section, offset) = cover(run, bytes) else {
                    return Err((Reject::NotContiguous, format!("{run:#x}+{bytes:#x} is not one run of a section")));
                };
                let heap = section_heap(device, section)?;
                // SAFETY: a live heap.
                let size = unsafe { heap.GetDesc() }.SizeInBytes;
                if offset.checked_add(bytes as u64).is_none_or(|last| last > size) {
                    return Err((Reject::HeapRange, format!("the run ends at {:#x} in a section heap of {size:#x} bytes", offset + bytes as u64)));
                }
                parts.push(crate::gpuva::Run { at: run as u64 - at, bytes: bytes as u64, section, heap, offset });
            }
            let (buffer, held) = crate::gpuva::map(device, end - at, &parts).map_err(|why| (Reject::Placement, why))?;
            let mut sections: Vec<usize> = parts.iter().map(|p| p.section).collect();
            sections.sort_unstable();
            sections.dedup();
            let heap = parts[0].heap.clone();
            let n = crate::gpuva::STATS[0].load(Ordering::Relaxed);
            if n <= 16 || n.is_power_of_two() {
                tracing::info!(
                    start = format_args!("{at:#x}"),
                    len = end - at,
                    runs = parts.len(),
                    "VICTORY_PORT_MAP: scattered title memory shown to the card in place"
                );
            }
            mapped.push(Mapped { start: at, end, buffer, heap, sections, valid: Arc::new(AtomicBool::new(true)), held });
            mapped.len() - 1
        }
    };
    let m = &mapped[i];
    // SAFETY: a live buffer.
    let gpu = unsafe { m.buffer.GetGPUVirtualAddress() } + (start - m.start);
    Ok(Placed { buffer: m.buffer.clone(), heap: m.heap.clone(), gpu, bias: start - m.start, port_valid: Some(m.valid.clone()), held: Some(m.held.clone()) })
}

/// The region of the whole stretch of a section around `[at, end)`, on that
/// section's heap (opened once, then shared).
fn open_section_region(device: &ID3D12Device, at: u64, end: u64) -> Result<Region, (Reject, String)> {
    let Some((first, bytes, section, offset)) = crate::inplace::section_stretch(at as usize, (end - at) as usize) else {
        return Err((Reject::NotContiguous, format!("not one stretch of a section: {:?}", cover(at as usize, (end - at) as usize))));
    };
    let (first, bytes) = (first as u64, bytes as u64);
    if first > at || first.checked_add(bytes).is_none_or(|last| last < end) || offset % K64 != 0 || bytes % K64 != 0 {
        return Err((Reject::NotContiguous, format!("the stretch {first:#x}+{bytes:#x} does not hold it")));
    }
    if crate::resource::page_pool_touches(first, bytes) {
        return Err((Reject::TileMapped, "the section run overlaps a registered tiled-resource page pool".to_owned()));
    }
    let heap = {
        let mut heaps = SECTION_HEAPS.lock().unwrap_or_else(|e| e.into_inner());
        match heaps.iter().find(|(s, _)| *s == section) {
            Some((_, heap)) => heap.clone(),
            None => {
                // A reserved section is refused here (E_INVALIDARG): the
                // pools are committed only with `VICTORY_SECTION_COMMIT=1`.
                let heap = crate::inplace::open(device, crate::inplace::From::Section(section))
                    .map_err(|e| (Reject::NotCommitted, format!("the section's heap was refused (is VICTORY_SECTION_COMMIT=1 set?): {e}")))?;
                // SAFETY: a live heap.
                let size = unsafe { heap.GetDesc() }.SizeInBytes;
                tracing::info!(
                    section = format_args!("{section:#x}"),
                    bytes = size,
                    "renderer port (VICTORY_PORT_SECTIONS): a section of the title's page pool opened as a host heap"
                );
                heaps.push((section, heap.clone()));
                heap
            }
        }
    };
    // SAFETY: a live heap.
    let size = unsafe { heap.GetDesc() }.SizeInBytes;
    if offset.checked_add(bytes).is_none_or(|last| last > size) {
        return Err((Reject::HeapRange, format!("the stretch ends at {:#x} in a section heap of {size:#x} bytes", offset + bytes)));
    }
    Ok(Region {
        start: first,
        end: first + bytes,
        heap,
        in_heap: offset,
        section,
        offset,
        valid: Arc::new(AtomicBool::new(true)),
    })
}

/// For `crate::shadow::card_from_title`: a buffer placed over title memory
/// `[start, start + len)` in its section's heap, the offset of `start` in
/// it, and the flag that clears when the title maps other pages there.
/// `None` if the memory is not one stretch of a committed section.
pub(crate) fn title_source(start: u64, len: u64) -> Option<(ID3D12Resource, u64, Arc<AtomicBool>)> {
    let host = crate::host::host()?;
    match place_in_section(&host.device, start, len) {
        Ok(placed) => Some((placed.buffer, placed.bias, placed.port_valid?)),
        Err((reason, why)) => {
            rejected(reason, start, len, false, &why);
            None
        }
    }
}

/// [`title_source`] for title memory scattered over its sections: the
/// range cut into runs of a section ([`crate::inplace::runs`]), each with a
/// buffer placed over it in its section's heap. Per part: its first address,
/// its bytes, the buffer, the offset of its first byte in the buffer, and
/// the flag that clears when the title maps other pages there. `None` if a
/// part has no placement, or past `most` parts.
#[allow(clippy::type_complexity)]
pub(crate) fn title_pieces(start: u64, len: u64, most: usize) -> Option<Vec<(u64, u64, ID3D12Resource, u64, Arc<AtomicBool>)>> {
    let host = crate::host::host()?;
    let runs = crate::inplace::runs(start as usize, len as usize)?;
    if runs.is_empty() || runs.len() > most {
        return None;
    }
    let mut out = Vec::with_capacity(runs.len());
    for (at, bytes) in runs {
        match place_in_section(&host.device, at as u64, bytes as u64) {
            Ok(placed) => out.push((at as u64, bytes as u64, placed.buffer, placed.bias, placed.port_valid?)),
            Err((reason, why)) => {
                rejected(reason, at as u64, bytes as u64, false, &why);
                return None;
            }
        }
    }
    Some(out)
}

/// [`title_pieces`] of the stretches of `[start, start + len)` the title has
/// mapped, holes left out ([`crate::inplace::mapped_runs`]). `None` if none
/// is mapped, a stretch has no placement, or past `most` parts.
#[allow(clippy::type_complexity)]
pub(crate) fn title_pieces_mapped(start: u64, len: u64, most: usize) -> Option<Vec<(u64, u64, ID3D12Resource, u64, Arc<AtomicBool>)>> {
    let host = crate::host::host()?;
    let runs = crate::inplace::mapped_runs(start as usize, len as usize);
    if runs.is_empty() || runs.len() > most {
        return None;
    }
    let mut out = Vec::with_capacity(runs.len());
    for (at, bytes) in runs {
        match place_in_section(&host.device, at as u64, bytes as u64) {
            Ok(placed) => out.push((at as u64, bytes as u64, placed.buffer, placed.bias, placed.port_valid?)),
            Err((reason, why)) => {
                rejected(reason, at as u64, bytes as u64, false, &why);
                return None;
            }
        }
    }
    Some(out)
}

/// The runtime let go of `section`: its heap is no longer kept here (lists
/// and copies that hold it keep it alive), and its regions are forgotten.
/// Their extents, for the caller to let go of the copies placed in them.
pub(crate) fn section_gone(section: usize) -> Vec<(usize, usize)> {
    let mut regions = REGIONS.lock().unwrap_or_else(|e| e.into_inner());
    // (Under `REGIONS`, which a region being opened holds: none puts the
    // heap back after this.)
    SECTION_HEAPS.lock().unwrap_or_else(|e| e.into_inner()).retain(|(s, _)| *s != section);
    // (The view its heap was opened from goes after the submissions sent until now.)
    crate::inplace::section_view_gone(section);
    let mut extents = Vec::new();
    crate::gpuva::section_gone(section);
    MAPPED.lock().unwrap_or_else(|e| e.into_inner()).retain(|m| {
        if !m.sections.contains(&section) {
            return true;
        }
        m.valid.store(false, Ordering::Release);
        TOTAL[3].fetch_add(1, Ordering::Relaxed);
        extents.push((m.start as usize, (m.end - m.start) as usize));
        false
    });
    regions.retain(|r| {
        if r.section != section {
            return true;
        }
        r.valid.store(false, Ordering::Release);
        TOTAL[3].fetch_add(1, Ordering::Relaxed);
        extents.push((r.start as usize, (r.end - r.start) as usize));
        false
    });
    bounds(&regions);
    extents
}

/// Whether every page of `[at, at + len)` is committed.
fn committed(at: usize, len: usize) -> bool {
    let mut here = at;
    while here < at + len {
        // SAFETY: plain data filled in by the query.
        let mut info: mem::MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: a valid out pointer of the right size.
        if unsafe { mem::VirtualQuery(here as *const _, &mut info, size_of_val(&info)) } == 0 || info.State != mem::MEM_COMMIT {
            return false;
        }
        here = (info.BaseAddress as usize).saturating_add(info.RegionSize);
    }
    true
}

fn bounds(regions: &[Region]) {
    let lo = regions.iter().map(|r| r.start).min().unwrap_or(0);
    let hi = regions.iter().map(|r| r.end).max().unwrap_or(0);
    BOUNDS[0].store(lo, Ordering::Relaxed);
    BOUNDS[1].store(hi, Ordering::Relaxed);
}

/// The title maps other pages at `[at, at + len)`: the regions over it are
/// forgotten. Returns their complete extents so the caller can retire every
/// placed Shadow backed by those heaps, including ones outside the changed
/// subrange.
pub(crate) fn forget(at: usize, len: usize) -> Vec<(usize, usize)> {
    let (at, end) = (at as u64, (at as u64).saturating_add(len as u64));
    // Do not use BOUNDS as a correctness shortcut here: a concurrent region
    // creation must meet this lock before the remapping is allowed to proceed.
    let mut regions = REGIONS.lock().unwrap_or_else(|e| e.into_inner());
    let mut extents = Vec::new();
    let mut invalidated = 0u64;
    regions.retain(|r| {
        let keep = r.end <= at || r.start >= end;
        if !keep {
            r.valid.store(false, Ordering::Release);
            extents.push((r.start as usize, (r.end - r.start) as usize));
            invalidated += 1;
        }
        keep
    });
    MAPPED.lock().unwrap_or_else(|e| e.into_inner()).retain(|m| {
        let keep = m.end <= at || m.start >= end;
        if !keep {
            m.valid.store(false, Ordering::Release);
            extents.push((m.start as usize, (m.end - m.start) as usize));
            invalidated += 1;
        }
        keep
    });
    TOTAL[3].fetch_add(invalidated, Ordering::Relaxed);
    if invalidated > 0 {
        REJECTED[Reject::Remapped as usize].fetch_add(invalidated, Ordering::Relaxed);
        tracing::warn!(
            start = format_args!("{at:#x}"),
            len,
            regions = invalidated,
            fallback = REJECT_NAMES[Reject::Remapped as usize],
            "renderer port 1: XMem mapping changed; placements invalidated and future asks use a fresh placement or copied fallback"
        );
    }
    bounds(&regions);
    extents
}

/// Whether any region is ported at all (a quick look).
pub(crate) fn holds_any() -> bool {
    BOUNDS[1].load(Ordering::Relaxed) != 0
}

/// Whether `[at, at + len)` touches ported memory (a quick look).
pub(crate) fn touches(at: usize, len: usize) -> bool {
    let hi = BOUNDS[1].load(Ordering::Relaxed);
    hi != 0 && (at as u64) < hi && (at as u64).saturating_add(len as u64) > BOUNDS[0].load(Ordering::Relaxed)
}

/// A fill of upload memory read `len` bytes at `src` on the CPU.
pub(crate) fn filled(src: usize, len: usize) {
    if touches(src, len) {
        FRAME[8].fetch_add(1, Ordering::Relaxed);
        FRAME[9].fetch_add(len as u64, Ordering::Relaxed);
    }
}

/// A title buffer copy was done on the CPU.
pub(crate) fn copied(dst: usize, src: usize, len: usize) {
    if touches(dst, len) || touches(src, len) {
        FRAME[10].fetch_add(1, Ordering::Relaxed);
        FRAME[11].fetch_add(len as u64, Ordering::Relaxed);
    }
}

/// A refresh request for renderer-port memory was eliminated before interval
/// fusion. This counts requests and their named bytes, not unique physical
/// bytes and not copies proved necessary: repeated bindings may name the same
/// interval many times in one frame. The ordinary copied-byte counters are
/// the authority for the measured reduction in actual uploads.
pub(crate) fn refresh_avoided(len: usize, valid: bool, same_pages: impl FnOnce() -> bool) {
    if valid {
        FRAME[0].fetch_add(1, Ordering::Relaxed);
        FRAME[1].fetch_add(len as u64, Ordering::Relaxed);
        FRAME[4].fetch_add(1, Ordering::Relaxed);
        FRAME[5].fetch_add(len as u64, Ordering::Relaxed);
    } else {
        REJECTED[Reject::Remapped as usize].fetch_add(1, Ordering::Relaxed);
        stale_use("reads", len, same_pages());
    }
}

/// A list uses a placement whose token a remap took down. The token covers a
/// whole region: what tells is whether the pages the list uses are still what
/// the title shows there. Uses so far: [unchanged, shown otherwise].
static STALE_USES: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

fn stale_use(what: &str, len: usize, same_pages: bool) {
    let n = STALE_USES[usize::from(!same_pages)].fetch_add(1, Ordering::Relaxed) + 1;
    if n > 8 && !n.is_power_of_two() {
        return;
    }
    if same_pages {
        tracing::info!(
            len,
            n,
            "renderer port 1: a list {what} through a placement a remap invalidated; the pages it uses are still the title's"
        );
    } else {
        tracing::error!(
            len,
            n,
            "renderer port 1: a list {what} through a placement a remap invalidated, and the title shows OTHER pages there now"
        );
    }
}

/// The card's copies from title memory (`VICTORY_CARD_FROM_TITLE`) recorded
/// after a remap invalidated their placement: how many, and of how many the
/// title shows other pages there.
pub(crate) fn title_copy_remapped(invalid: u64, otherwise: u64) {
    static SEEN: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
    let all = SEEN[0].fetch_add(invalid, Ordering::Relaxed) + invalid;
    let other = SEEN[1].fetch_add(otherwise, Ordering::Relaxed) + otherwise;
    if all <= 8 || otherwise > 0 && (other <= 8 || other.is_power_of_two()) || all.is_power_of_two() {
        tracing::warn!(
            all,
            otherwise = other,
            "copies the card makes from title memory, recorded after a remap invalidated their placement (since the start; \"otherwise\": the title shows other pages there)"
        );
    }
}

/// A refresh that could have been ported instead used the ordinary copy.
/// `copied` is what [`crate::shadow::Shadow::update`] actually moved after
/// its version check, not merely the requested interval.
pub(crate) fn refresh_copied(address: usize, requested: usize, copied: usize) {
    if copied > 0 && wanted(address as u64, requested as u64) {
        FRAME[2].fetch_add(1, Ordering::Relaxed);
        FRAME[3].fetch_add(copied as u64, Ordering::Relaxed);
    }
}

/// A shader write needs no snapshot, compare, fetch or CPU copy-back when
/// it targets title memory directly. Its deferred declaration remains so an
/// overlapping CPU read waits for the flight.
pub(crate) fn copy_back_avoided(len: usize, valid: bool, same_pages: impl FnOnce() -> bool) {
    if valid {
        FRAME[6].fetch_add(1, Ordering::Relaxed);
        FRAME[7].fetch_add(len as u64, Ordering::Relaxed);
    } else {
        REJECTED[Reject::Remapped as usize].fetch_add(1, Ordering::Relaxed);
        stale_use("has shaders write", len, same_pages());
    }
}

/// A CPU operation had to wait because a flight could still be writing the
/// direct heap. The ordinary late-wait line carries the corresponding time.
pub(crate) fn wait_imposed() {
    FRAME[12].fetch_add(1, Ordering::Relaxed);
}

/// For the frame-rate line: what is in place, and what of ours read or
/// wrote it on the CPU per frame.
pub(crate) fn log(frames: f64) {
    if !on() {
        return;
    }
    crate::gpuva::log();
    let total: Vec<u64> = TOTAL.iter().map(|s| s.load(Ordering::Relaxed)).collect();
    let per: Vec<f64> = FRAME.iter().map(|s| s.swap(0, Ordering::Relaxed) as f64 / frames).collect();
    tracing::info!(
        "renderer port 1 per frame: direct {:.1} refresh requests / {:.2} MB named, copied fallback {:.2} / {:.2} MB; bypassed {:.0} refresh callbacks / {:.2} MB named, \
         {:.1} copy-backs / {:.2} MB; fills avoided 0 (fills still reading it {:.0} / {:.1} KB), CPU buffer copies touching it {:.1} / {:.1} KB; \
         {:.2} direct-overlap waits (time is in the late-wait line), {:.3} ms CPU in direct placement; since start: {} opened regions / {} MB, \
         {} placements, {} invalidated regions",
        per[0],
        per[1] / (1 << 20) as f64,
        per[2],
        per[3] / (1 << 20) as f64,
        per[4],
        per[5] / (1 << 20) as f64,
        per[6],
        per[7] / (1 << 20) as f64,
        per[8],
        per[9] / 1024.0,
        per[10],
        per[11] / 1024.0,
        per[12],
        per[14] / 1e6,
        total[0],
        total[1] >> 20,
        total[2],
        total[3],
    );
    let rejected: Vec<u64> = REJECTED.iter().map(|s| s.load(Ordering::Relaxed)).collect();
    tracing::info!(
        "renderer port 1 fallbacks since start: outside/overflow {}, tile page pool {}, non-contiguous {}, not committed {}, host refused {}, heap range mismatch {}, placed buffer invalid {}, remapped/invalidated {}",
        rejected[0], rejected[1], rejected[2], rejected[3], rejected[4], rejected[5], rejected[6], rejected[7]
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only the title's 32-bit memory is asked for.
    #[test]
    fn only_memory_below_4_gib_is_wanted_with_the_switch() {
        // The switch is read once from the environment; tests do not set
        // it, so nothing is wanted.
        if !on() {
            assert!(!wanted(0x3431_0000, 0x1000));
        }
        let low = |at: u64, len: u64| at.checked_add(len).is_some_and(|end| end <= LOW && len > 0);
        assert!(low(0x34e1_0000, 0xae0_0000));
        assert!(!low(0xffff_0000, 0x2_0000));
        assert!(!low(0x000e_1c80_0000, 0x1000));
        assert!(!low(u64::MAX, 2));
    }

    /// A stretch of a reserved section, mapped as `xmem` maps physical
    /// pages (views of consecutive pages in turn, committed), is opened
    /// through a view of ours: the card reads the bytes the title's views
    /// show, at the buffer's offset, and its writes show in them; a second
    /// buffer in the stretch is placed in the same region.
    #[test]
    fn warp_a_stretch_of_a_reserved_section_is_used_in_place_through_a_view_of_ours() {
        let _turn = crate::indirect::tests::warp_turn();
        let Some(device) = crate::inplace::tests::warp() else { return };
        if windows::core::Interface::cast::<ID3D12Device13>(&device).is_err() {
            return;
        }
        const K: usize = 64 << 10;
        // SAFETY (the whole test): the section, placeholder and views made
        // here.
        unsafe {
            let process = windows_sys::Win32::System::Threading::GetCurrentProcess();
            let section = mem::CreateFileMappingW(
                windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE,
                std::ptr::null(),
                mem::PAGE_READWRITE | mem::SEC_RESERVE,
                0,
                8 * K as u32,
                std::ptr::null(),
            );
            assert!(!section.is_null());
            crate::inplace::title_memory_section(section as usize, (8 * K) as u64, true);
            let hole = [0x2800_0000usize, 0x3800_0000, 0x4800_0000, 0x5800_0000]
                .into_iter()
                .find_map(|at| {
                    let hole = mem::VirtualAlloc2(
                        process,
                        at as *const std::ffi::c_void,
                        8 * K,
                        mem::MEM_RESERVE | mem::MEM_RESERVE_PLACEHOLDER,
                        mem::PAGE_NOACCESS,
                        std::ptr::null_mut(),
                        0,
                    )
                    .cast::<u8>();
                    (!hole.is_null()).then_some(hole)
                })
                .unwrap_or(std::ptr::null_mut());
            assert!(!hole.is_null());
            // Two views, pages 0..3 and 3..8 of the section, in turn.
            mem::VirtualFree(hole.cast(), 3 * K, mem::MEM_RELEASE | mem::MEM_PRESERVE_PLACEHOLDER);
            let mut views = Vec::new();
            for (page, n) in [(0usize, 3usize), (3, 5)] {
                let view = mem::MapViewOfFile3(section, process, hole.add(page * K).cast(), (page * K) as u64, n * K, mem::MEM_REPLACE_PLACEHOLDER, mem::PAGE_READWRITE, std::ptr::null_mut(), 0);
                assert!(!view.Value.is_null(), "{}", std::io::Error::last_os_error());
                assert!(!mem::VirtualAlloc(view.Value, n * K, mem::MEM_COMMIT, mem::PAGE_READWRITE).is_null());
                crate::inplace::title_memory_view(view.Value as usize, n * K, section as usize, (page * K) as u64);
                views.push(view);
            }
            let base = hole as u64;
            let (start, len) = (base + K as u64 + 0x40, 5 * K as u64);
            let placed = place_in(&device, start, len).unwrap_or_else(|e| panic!("not placed: {e:?}"));
            let valid = placed.port_valid.as_ref().unwrap().clone();
            assert_eq!(placed.bias, 0x40);
            let mut rig = crate::inplace::Rig::new(&device).unwrap();
            for (i, b) in std::slice::from_raw_parts_mut(start as *mut u8, len as usize).iter_mut().enumerate() {
                *b = (i * 7 + 3) as u8;
            }
            let got = rig.fetch(&placed.buffer, placed.bias, len as usize).unwrap();
            assert!(got == std::slice::from_raw_parts(start as *const u8, len as usize), "the card reads the title's bytes, across both views");
            rig.store(&placed.buffer, placed.bias + 3 * K as u64, &[0x5a; 256]).unwrap();
            assert!(std::slice::from_raw_parts((start + 3 * K as u64) as *const u8, 256).iter().all(|&b| b == 0x5a), "the card's write shows in the title's view");
            // Another buffer in the same stretch: the same region.
            let regions = REGIONS.lock().unwrap().len();
            let second = place_in(&device, base + 6 * K as u64, 100).unwrap_or_else(|e| panic!("not placed: {e:?}"));
            assert_eq!(REGIONS.lock().unwrap().len(), regions, "one region for the stretch");
            assert_eq!(second.bias, 0);
            // The title's views may change under the heap.
            drop((placed, second));
            let invalidated = forget(base as usize + 2 * K, K);
            assert_eq!(invalidated, [(base as usize, 8 * K)], "a subrange invalidates the complete regional heap");
            assert!(!valid.load(Ordering::Acquire), "the remapping invalidates every placement from the region");
            for view in views {
                assert!(mem::UnmapViewOfFile2(process, view, mem::MEM_PRESERVE_PLACEHOLDER) != 0, "the title's own view can be unmapped");
            }
            crate::inplace::views_gone(base as usize, 8 * K);
            mem::VirtualFree(hole.cast(), 0, mem::MEM_RELEASE);
            mem::VirtualFree(hole.add(3 * K).cast(), 0, mem::MEM_RELEASE);
            crate::inplace::title_memory_section_gone(section as usize);
            windows_sys::Win32::Foundation::CloseHandle(section);
        }
    }

    #[test]
    fn parse_mode_handles_explicit_values_and_defaults_to_none() {
        assert_eq!(parse_mode(Some("1")), Some(true));
        assert_eq!(parse_mode(Some(" true ")), Some(true));
        assert_eq!(parse_mode(Some("ON")), Some(true));
        assert_eq!(parse_mode(Some("0")), Some(false));
        assert_eq!(parse_mode(Some("off")), Some(false));
        assert_eq!(parse_mode(Some("auto")), None);
        assert_eq!(parse_mode(None), None);
    }

    #[test]
    fn resolve_port_mode_disables_default_on_ampere_but_honors_explicit_override() {
        assert!(!resolve_port_mode(None, Some("NVIDIA GeForce RTX 3090")));
        assert!(!resolve_port_mode(Some("auto"), Some("NVIDIA GeForce RTX 3060 Ti")));
        assert!(resolve_port_mode(Some("1"), Some("NVIDIA GeForce RTX 3090")));
        assert!(!resolve_port_mode(Some("0"), Some("NVIDIA GeForce RTX 4090")));
        assert!(resolve_port_mode(None, Some("NVIDIA GeForce RTX 4090")));
    }
}