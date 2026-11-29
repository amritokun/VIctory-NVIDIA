//! How far reads through root views reach (`VICTORY_VIEW_REACH=1`, a
//! measurement): the buffer `victory_shader`'s translated programs note in
//! (the root UAV `SLOT_VIEW_REACH`), bound for every program that has it, and
//! read back for the card memory line (`crate::cardmem`).
//!
//! A root view is a title address with no size: the console reads from it as
//! far as the program goes (each mesh's vertex block, its streams megabytes
//! apart). The layer copies it as a window from the address to the end of
//! its 4 MiB cell and `VICTORY_WINDOW_REACH_KB` past it (`crate::shadow`),
//! however far the view is read. With this on, every such read notes, per
//! view address, the furthest byte past it that it ended at, so that what the
//! windows hold can be set against what their views need.

use std::sync::Mutex;

use victory_shader::emit::{VIEW_REACH_ENTRIES, view_reach_on};
use windows::Win32::Graphics::Direct3D12::ID3D12Resource;

use crate::host::host;

/// Bytes of the buffer: four dwords an entry.
const BYTES: u64 = VIEW_REACH_ENTRIES as u64 * 16;

struct Reach {
    _buffer: ID3D12Resource,
    data: *mut u32,
    gpu: u64,
}

// SAFETY: the mapping is of a buffer the struct owns; all access is under
// the mutex (the card writes it meanwhile, which the reads allow).
unsafe impl Send for Reach {}

static REACH: Mutex<Option<Reach>> = Mutex::new(None);

fn made(slot: &mut Option<Reach>) -> Option<&mut Reach> {
    if slot.is_none() {
        let (buffer, data) = host()?.shared_buffer_own(BYTES)?;
        crate::host::name(&buffer, || "how far reads through root views reach".to_owned());
        // SAFETY: a fresh mapping of that many bytes.
        unsafe { std::ptr::write_bytes(data, 0, BYTES as usize) };
        // SAFETY: a live buffer.
        let gpu = unsafe { buffer.GetGPUVirtualAddress() };
        *slot = Some(Reach { _buffer: buffer, data: data.cast::<u32>(), gpu });
    }
    slot.as_mut()
}

/// Whether reads through root views note how far they reach.
pub(crate) fn on() -> bool {
    view_reach_on()
}

/// The buffer's GPU address, for a draw or dispatch whose program binds it.
pub(crate) fn address() -> Option<u64> {
    if !on() {
        return None;
    }
    let mut guard = REACH.lock().unwrap_or_else(|e| e.into_inner());
    made(&mut guard).map(|r| r.gpu)
}

/// The views noted since the start: each one's title address and the
/// furthest byte past it a read of it ended at. (An entry the card is
/// writing while this reads may be a step behind: the figures are for a
/// line to read, not exact.)
pub(crate) fn notes() -> Vec<(u64, u64)> {
    let guard = REACH.lock().unwrap_or_else(|e| e.into_inner());
    let Some(r) = guard.as_ref() else { return Vec::new() };
    let mut out = Vec::new();
    for e in 0..VIEW_REACH_ENTRIES as usize {
        // SAFETY: inside the mapping; the card may be writing.
        let [low, high, reach] = [0, 1, 2].map(|k| unsafe { r.data.add(4 * e + k).read_volatile() });
        if low != 0 && reach != 0 {
            out.push((u64::from(high) << 32 | u64::from(low), u64::from(reach)));
        }
    }
    out
}

/// The line's part on what the windows read through root views need
/// ([`crate::shadow::window_needs`]), or `None` when nothing is measured.
pub(crate) fn text() -> Option<String> {
    if !on() {
        return None;
    }
    let notes = notes();
    let n = crate::shadow::window_needs(&notes);
    let mb = |b: u64| b >> 20;
    let share = |part: u64, of: u64| (part * 100).checked_div(of).unwrap_or(0);
    Some(format!(
        "root views measured (VICTORY_VIEW_REACH): {} views noted, {} in a window alive, {} past their window's end; \
         reach past the view's address: {} up to 64 KiB, {} to 256 KiB, {} to 1 MiB, {} to 2 MiB, {} to 4 MiB, {} \
         further, the furthest {} KiB; the {} windows they lie in hold {} MB, of which {} MB ({} %) from each \
         window's start to the furthest byte read, and {} MB ({} %) from the lowest view to it",
        notes.len(),
        n.matched,
        n.past_end,
        n.buckets[0],
        n.buckets[1],
        n.buckets[2],
        n.buckets[3],
        n.buckets[4],
        n.buckets[5],
        n.furthest >> 10,
        n.windows,
        mb(n.held),
        mb(n.from_start),
        share(n.from_start, n.held),
        mb(n.from_lowest),
        share(n.from_lowest, n.held),
    ))
}
