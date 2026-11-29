//! The process's allocator: the system's, with an allocation it refuses
//! written to the crash log before the null goes back.
//!
//! Rust ends the process on such a null (`handle_alloc_error`): it prints
//! "memory allocation of N bytes failed" to the console and fails fast
//! (0xc0000409), which no exception handler or filter sees, so neither the
//! crash log nor the play log said anything of it (#1956). [`Heap`] writes
//! an entry first: the size and alignment asked for, and what the PC had
//! left of commit and of physical memory. It allocates nothing to do it:
//! the text is made on the stack and written through a handle opened at
//! start ([`log_failures_to`]). What happens after is as before. A caller
//! that takes the null itself (`try_reserve`) and goes on gets an entry too.
//!
//! `victory-gpu` makes it the process's allocator; in diagnostics builds
//! its counting allocator stands in front of it.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::ffi::c_void;
use std::fmt::Write as _;
use std::ptr::null_mut;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::atomic::{AtomicPtr, AtomicU32};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

/// The system's allocator, with a refused allocation written to the crash
/// log (see the module's comment).
pub struct Heap;

// SAFETY: every call goes to the system's allocator unchanged; a null it
// gives is only written down before it goes back.
unsafe impl GlobalAlloc for Heap {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's contract, passed on.
        let at = unsafe { System.alloc(layout) };
        if at.is_null() {
            refused(layout.size(), layout.align());
        }
        at
    }

    #[inline]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's contract, passed on.
        let at = unsafe { System.alloc_zeroed(layout) };
        if at.is_null() {
            refused(layout.size(), layout.align());
        }
        at
    }

    #[inline]
    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        // SAFETY: the caller's contract, passed on.
        unsafe { System.dealloc(at, layout) };
    }

    #[inline]
    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        // SAFETY: the caller's contract, passed on.
        let moved = unsafe { System.realloc(at, layout, size) };
        if moved.is_null() {
            refused(size, layout.align());
        }
        moved
    }
}

/// The crash log, open for appending, that refusals are written to (null:
/// none yet).
static LOG: AtomicPtr<c_void> = AtomicPtr::new(null_mut());

/// Entries written so far: after [`MOST`], refusals are no longer written
/// (a caller that takes the null and goes on could fill the log).
static WRITTEN: AtomicU32 = AtomicU32::new(0);
const MOST: u32 = 16;

/// The room for an entry: the longest, with every number at its largest,
/// takes some 250 bytes.
const ROOM: usize = 320;

thread_local! {
    /// Set while this thread writes an entry: a refusal on the way (there
    /// should be none) is not written again.
    static WRITING: Cell<bool> = const { Cell::new(false) };
}

/// From now on, writes each refused allocation to `file`, which is open
/// for appending, and keeps it open. Only the first file given is kept.
pub fn log_failures_to(file: std::fs::File) {
    use std::os::windows::io::{FromRawHandle, IntoRawHandle};
    let handle = file.into_raw_handle();
    if LOG
        .compare_exchange(null_mut(), handle, Relaxed, Relaxed)
        .is_err()
    {
        // SAFETY: the handle was just taken from a file of ours.
        drop(unsafe { std::fs::File::from_raw_handle(handle) });
    }
}

/// Writes the entry for a refused allocation of `size` bytes aligned to
/// `align` to the crash log, if there is one, without allocating. Kept out
/// of line, so the allocator's own calls stay as small as `System`'s.
#[cold]
fn refused(size: usize, align: usize) {
    let log = LOG.load(Relaxed);
    if log.is_null() {
        return;
    }
    let Ok(false) = WRITING.try_with(|w| w.replace(true)) else {
        return;
    };
    if WRITTEN.fetch_add(1, Relaxed) < MOST {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let mut text = Text::<ROOM>::new();
        entry(&mut text, now, std::process::id(), size, align, memory());
        let mut wrote = 0;
        // SAFETY: a handle kept open for the rest of the process and bytes
        // of our own.
        unsafe {
            WriteFile(
                log,
                text.bytes().as_ptr(),
                text.len as u32,
                &mut wrote,
                null_mut(),
            )
        };
    }
    let _ = WRITING.try_with(|w| w.set(false));
}

/// The PC's commit left, its commit limit and its physical memory free, in
/// bytes, from `GlobalMemoryStatusEx` (which allocates nothing of ours).
fn memory() -> Option<[u64; 3]> {
    // SAFETY: plain data the call fills in.
    let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
    // SAFETY: a sized structure.
    let ok = unsafe { GlobalMemoryStatusEx(&mut m) } != 0;
    ok.then_some([m.ullAvailPageFile, m.ullTotalPageFile, m.ullAvailPhys])
}

/// The crash log's entry for a refusal of `size` bytes aligned to `align`
/// at unix time `now`, in the form of the log's other entries; `memory` is
/// [`memory`]'s answer.
fn entry<const N: usize>(
    text: &mut Text<N>,
    now: u64,
    process: u32,
    size: usize,
    align: usize,
    memory: Option<[u64; 3]>,
) {
    let _ = write!(
        text,
        "unix time {now}, process {process}\nVIctory: an allocation of {size} bytes (alignment {align}) failed"
    );
    let _ = match memory {
        Some([left, limit, free]) => write!(
            text,
            ": {} MiB of {} MiB of commit left, {} MiB of physical memory free.\n\n",
            left >> 20,
            limit >> 20,
            free >> 20
        ),
        None => write!(text, "; the PC's memory could not be read.\n\n"),
    };
}

/// Text made on the stack, in `N` bytes: what does not fit is left out.
struct Text<const N: usize> {
    bytes: [u8; N],
    len: usize,
}

impl<const N: usize> Text<N> {
    const fn new() -> Self {
        Self {
            bytes: [0; N],
            len: 0,
        }
    }

    fn bytes(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}

impl<const N: usize> std::fmt::Write for Text<N> {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        let n = s.len().min(N - self.len);
        self.bytes[self.len..self.len + n].copy_from_slice(&s.as_bytes()[..n]);
        self.len += n;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        static MADE: Cell<usize> = const { Cell::new(0) };
    }

    /// The tests' allocator: [`Heap`], with the allocations of each thread
    /// counted.
    struct Counted;

    // SAFETY: every call goes to `Heap` unchanged.
    unsafe impl GlobalAlloc for Counted {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            let _ = MADE.try_with(|m| m.set(m.get() + 1));
            // SAFETY: the caller's contract, passed on.
            unsafe { Heap.alloc(layout) }
        }

        unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
            // SAFETY: the caller's contract, passed on.
            unsafe { Heap.dealloc(at, layout) };
        }

        unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
            let _ = MADE.try_with(|m| m.set(m.get() + 1));
            // SAFETY: the caller's contract, passed on.
            unsafe { Heap.realloc(at, layout, size) }
        }
    }

    #[global_allocator]
    static COUNTED: Counted = Counted;

    /// Allocations this thread has made.
    fn made() -> usize {
        MADE.with(Cell::get)
    }

    #[test]
    fn allocations_are_counted() {
        let before = made();
        drop(std::hint::black_box(vec![0u8; 64]));
        assert_eq!(made(), before + 1);
    }

    /// An entry made in `N` bytes, and the allocations made for it.
    fn made_in<const N: usize>(
        size: usize,
        align: usize,
        memory: Option<[u64; 3]>,
    ) -> (Text<N>, usize) {
        let mut text = Text::<N>::new();
        let before = made();
        entry(&mut text, 1_764_400_000, 4321, size, align, memory);
        (text, made() - before)
    }

    #[test]
    fn an_entry_names_the_size_the_alignment_and_the_memory_left() {
        let memory = Some([2613 << 20, 49_000 << 20, (7619 << 20) + 12345]);
        let (text, allocations) = made_in::<ROOM>(1_073_741_824, 16, memory);
        assert_eq!(allocations, 0, "made without allocating");
        assert_eq!(
            std::str::from_utf8(text.bytes()).unwrap(),
            "unix time 1764400000, process 4321\nVIctory: an allocation of 1073741824 bytes \
             (alignment 16) failed: 2613 MiB of 49000 MiB of commit left, 7619 MiB of physical \
             memory free.\n\n"
        );
        let (text, _) = made_in::<ROOM>(0, 1, None);
        assert!(
            text.bytes()
                .ends_with(b"failed; the PC's memory could not be read.\n\n")
        );
    }

    #[test]
    fn the_largest_numbers_fit() {
        let mut text = Text::<ROOM>::new();
        let before = made();
        let memory = Some([u64::MAX; 3]);
        entry(&mut text, u64::MAX, u32::MAX, usize::MAX, 1 << 63, memory);
        assert_eq!(made(), before, "made without allocating");
        let line = std::str::from_utf8(text.bytes()).unwrap();
        assert!(line.starts_with("unix time 18446744073709551615, process 4294967295\n"));
        assert!(line.contains("of 18446744073709551615 bytes (alignment 9223372036854775808)"));
        assert!(line.contains(": 17592186044415 MiB of 17592186044415 MiB of commit left"));
        assert!(
            line.ends_with(" MiB of physical memory free.\n\n"),
            "{line:?}"
        );
    }

    /// An entry made in `N` bytes is the start of `whole`, made without
    /// allocating.
    fn cut_to<const N: usize>(whole: &[u8]) {
        let (cut, allocations) = made_in::<N>(4096, 8, Some([1 << 30; 3]));
        assert_eq!(allocations, 0, "made without allocating");
        assert_eq!(cut.bytes(), &whole[..N.min(whole.len())]);
    }

    #[test]
    fn what_does_not_fit_is_left_out() {
        let (whole, _) = made_in::<ROOM>(4096, 8, Some([1 << 30; 3]));
        assert!(whole.bytes().ends_with(b"\n\n"));
        cut_to::<0>(whole.bytes());
        cut_to::<1>(whole.bytes());
        cut_to::<9>(whole.bytes());
        cut_to::<40>(whole.bytes());
        cut_to::<100>(whole.bytes());
    }

    /// In a child process of the next test: asks for more than any PC has,
    /// with the crash log where `VICTORY_HEAP_LOG` says. Rust ends the
    /// process on the null, as it would a run of the title.
    #[test]
    fn refusal_child() {
        let Some(log) = std::env::var_os("VICTORY_HEAP_LOG") else {
            return;
        };
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
            .unwrap();
        log_failures_to(file);
        // A direct call first: the null comes back, and nothing is
        // allocated on the way.
        let before = made();
        // SAFETY: a layout of non-zero size.
        let at = unsafe { Heap.alloc(Layout::from_size_align(1 << 62, 8).unwrap()) };
        assert!(at.is_null());
        assert_eq!(made(), before, "written without allocating");
        let held: Vec<u8> = Vec::with_capacity(1 << 61);
        std::hint::black_box(held);
    }

    #[test]
    fn a_refused_allocation_is_in_the_crash_log() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("crashes.log");
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "heap::tests::refusal_child", "--nocapture"])
            .env("VICTORY_HEAP_LOG", &log)
            .output()
            .unwrap();
        // 0xc0000409: the fail-fast of `handle_alloc_error`, as before.
        assert_eq!(out.status.code(), Some(0xc000_0409_u32 as i32), "{out:?}");
        let text = std::fs::read_to_string(&log).unwrap_or_default();
        let first = "VIctory: an allocation of 4611686018427387904 bytes (alignment 8) failed: ";
        let second = "VIctory: an allocation of 2305843009213693952 bytes (alignment 1) failed: ";
        assert!(
            text.contains(first) && text.contains(second),
            "crash log: {text:?}"
        );
        assert!(
            text.contains(" MiB of commit left, "),
            "crash log: {text:?}"
        );
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(
            said.contains("memory allocation of 2305843009213693952 bytes failed"),
            "{said}"
        );
    }
}
