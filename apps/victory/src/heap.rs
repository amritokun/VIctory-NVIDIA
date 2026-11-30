//! Where the program's own (Rust) memory comes from: Windows' heap, as
//! before, or mimalloc with `VICTORY_MIMALLOC=1` (off by default; in the
//! environment, or `--set VICTORY_MIMALLOC=1` on the command line).
//!
//! The layer allocates and releases all frame long on many threads: in a trace
//! of 2026-11-29 they spent about 51 ms of processor time a frame inside
//! Windows' heap, about 12 of them on the thread that prepares the title's
//! submissions. The host driver's memory does not come through here, and the
//! memory the layer gives the title to write in (XMem's default allocator, the
//! audio and codec memory, RPC strings) asks Windows' heap by name (`System`):
//! a stray write of the title's there lands where it always did.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU8, Ordering};

use mimalloc::MiMalloc;

/// 0: not asked yet; 1: Windows' heap; 2: mimalloc. Set once, at the first
/// allocation, and never changed: a block is released where it was made.
static WHICH: AtomicU8 = AtomicU8::new(0);

pub struct Chosen;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetEnvironmentVariableW(name: *const u16, value: *mut u16, size: u32) -> u32;
    fn GetCommandLineW() -> *const u16;
}

#[inline]
fn mimalloc() -> bool {
    match WHICH.load(Ordering::Relaxed) {
        0 => ask(),
        which => which == 2,
    }
}

/// Asks the environment, with no allocation of ours (we are the allocator).
#[cold]
fn ask() -> bool {
    const NAME: &[u8] = b"VICTORY_MIMALLOC\0";
    let mut name = [0u16; NAME.len()];
    for (wide, &byte) in name.iter_mut().zip(NAME) {
        *wide = u16::from(byte);
    }
    let mut value = [0u16; 4];
    // SAFETY: a name ending in a zero, and room for `value.len()` characters.
    let n = unsafe { GetEnvironmentVariableW(name.as_ptr(), value.as_mut_ptr(), value.len() as u32) };
    // (`victory play --set` writes the environment only later.)
    let which = if (n == 1 && value[0] == u16::from(b'1')) || on_command_line() { 2 } else { 1 };
    // Whoever is first decides, for every thread.
    match WHICH.compare_exchange(0, which, Ordering::Relaxed, Ordering::Relaxed) {
        Ok(_) => which == 2,
        Err(first) => first == 2,
    }
}

/// Whether the command line holds `VICTORY_MIMALLOC=1`, read where Windows
/// keeps it.
fn on_command_line() -> bool {
    const WANTED: &[u8] = b"VICTORY_MIMALLOC=1";
    // SAFETY: the process's command line, ending in a zero.
    let mut at = unsafe { GetCommandLineW() };
    let mut matched = 0;
    loop {
        // SAFETY: not past the zero: left at it.
        let wide = unsafe { at.read() };
        if wide == 0 {
            return false;
        }
        // (No end of the wanted text is also its beginning, but its first letter.)
        matched = if wide == u16::from(WANTED[matched]) { matched + 1 } else { usize::from(wide == u16::from(WANTED[0])) };
        // SAFETY: as above (a letter that matched is not the zero).
        at = unsafe { at.add(1) };
        if matched == WANTED.len() {
            // The whole value: not `=10`.
            // SAFETY: as above.
            let next = unsafe { at.read() };
            if [0, u16::from(b' '), u16::from(b'\t'), u16::from(b'"'), u16::from(b'\'')].contains(&next) {
                return true;
            }
            matched = 0;
        }
    }
}

/// Whether the layer's blocks come from mimalloc (said at the start of a run).
pub fn on() -> bool {
    mimalloc()
}

// SAFETY: every call goes to one of two allocators, the same one for the
// program's whole run (`WHICH`), with the caller's arguments unchanged.
unsafe impl GlobalAlloc for Chosen {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's contract, passed on.
        unsafe { if mimalloc() { MiMalloc.alloc(layout) } else { System.alloc(layout) } }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: as above.
        unsafe { if mimalloc() { MiMalloc.alloc_zeroed(layout) } else { System.alloc_zeroed(layout) } }
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        // SAFETY: as above.
        unsafe { if mimalloc() { MiMalloc.dealloc(at, layout) } else { System.dealloc(at, layout) } }
    }

    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        // SAFETY: as above.
        unsafe { if mimalloc() { MiMalloc.realloc(at, layout, size) } else { System.realloc(at, layout, size) } }
    }
}
