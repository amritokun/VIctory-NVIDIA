//! Diagnostics: where the submission copies of title memory go (which
//! ranges, how often, of what memory) and what limits their rate, logged
//! with the frame-rate line. `VICTORY_COPY_MODE=plain` copies without the
//! mapped-page guard, `none` skips the copies (both for timing only).

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering::Relaxed};

/// Counters since the last line.
pub(crate) enum C {
    Submissions,
    Copies,
    CopyBytes,
    Refreshes,
    RefreshBytes,
    Skipped,
    SkippedBytes,
    Runs,
    RunUs,
    Queries,
    QueryUs,
    MoveUs,
    Unmapped,
    /// Write-watch askings and their time.
    Watches,
    WatchUs,
    /// Bytes of watched ranges checked, and of those found unchanged.
    Checked,
    Unchanged,
    /// Copies that met an unmapped page.
    Fallbacks,
    /// Writes taken by the guard on view memory.
    GuardFaults,
    /// Texture bytes detiled after a watched write; hashed; detiled after a
    /// hash change.
    TexWatched,
    TexHashed,
    TexChanged,
    /// Changes of guarded textures the hash found and the guard did not see.
    TexHot,
    /// Frames presented since the last line (what the line divides by).
    Frames,
    /// Calls of list methods that record into a host list, and the
    /// nanoseconds they took, summed over the title's recording threads.
    RecordCalls,
    RecordNs,
    /// Waiting for host pipelines being made (`pipeline::make`).
    PipelineWaitUs,
    /// Dynamic descriptor slots: tables asked for, refused (no free run),
    /// and the nanoseconds of the searches.
    DynamicAsked,
    DynamicRefused,
    DynamicNs,
    /// Marker texts for device-removed data (`HostList::note`).
    NoteNs,
    /// Ranges given to shaders (steps), their snapshots, and the bytes
    /// compared after the submission.
    GpuWrites,
    SnapshotUs,
    BackCompared,
    /// Reading around unmapped pages after a failed bulk read.
    SparseUs,
    /// Guarding view memory (part of the write-watch askings' time).
    GuardUs,
    /// Bytes copied whole because their memory is neither write-watched
    /// nor a view (`Shadow::update_free`).
    WholeBytes,
    /// Submissions with ranges shaders write (they need the GPU's results
    /// before they return).
    BackSubmissions,
    /// The title's frame waits (`frame::wait`) and the time slept in them,
    /// over all its threads.
    PaceWaits,
    PaceUs,
    /// After a present: until the title's first list call and until its
    /// first submission; and from its last submission to its next present.
    UntilRecordUs,
    UntilSubmitUs,
    TailUs,
    /// Resetting host lists (`HostList::reset`).
    ResetNs,
    /// What shaders wrote: finding the 64 KiB pieces that differ, how many
    /// do, and putting them into title memory.
    BackScanUs,
    BackDiffer,
    BackSyncUs,
    /// Texture uploads recorded, and left out as unchanged.
    TexUploads,
    TexSkipped,
    /// Held submissions a present ran although their waits were not met.
    Forced,
    /// Ranges named through unordered access views by shaders that cannot
    /// store to buffers, not given to shaders as written, and their bytes.
    GpuWritesLeftOut,
    GpuWritesLeftOutBytes,
    /// Waits for memory values looked at (`list::ValueWait::met`) and the
    /// nanoseconds the looks took, on every thread.
    WaitChecks,
    WaitCheckNs,
    /// Host lists made (`Host::new_list`: for the lists a queue holds and
    /// for the parts of lists cut at waits) and the nanoseconds that took.
    HostLists,
    HostListNs,
    /// Parts of held submissions that ran while the part behind them could
    /// have run with them (its waits were met already).
    PartsTogether,
    /// Microseconds of the copies counted in `WholeBytes`.
    WholeUs,
    /// Submissions by how long the card was waited for (under 2 ms, 2-8,
    /// 8-32, longer), and the microseconds waited in each class.
    CardUnder2,
    Card2To8,
    Card8To32,
    CardOver32,
    CardUnder2Us,
    Card2To8Us,
    Card8To32Us,
    CardOver32Us,
    /// Submissions that hand nothing back to the title (no range shaders
    /// write, no value written when done), and the microseconds the card
    /// was waited for them.
    NothingBack,
    NothingBackUs,
    /// Waits for every earlier shader write recorded into host lists: for
    /// the title's barrier groups, for its barriers on buffers, and the
    /// indirect commands bounded (each a dispatch of ours between two such
    /// waits).
    WaitsForGroups,
    WaitsForBuffers,
    IndirectBounded,
    /// The title's barrier group calls by what they say of unordered
    /// access: one ends, one only begins, none named.
    GroupsEndWrites,
    GroupsBeginWrites,
    GroupsOther,
    /// Root views bound as the list bound them before, and looked up
    /// (`draw.rs` `State::root_view`, `VICTORY_ROOT_SAME`).
    RootSameHit,
    RootSameMiss,
    /// Bytes of host copy the root SRV tables asked to be brought up to
    /// date, and of those left out as an earlier tail of the list covered
    /// them (`draw.rs` `refresh_tail`, `VICTORY_ROOT_TAILS`).
    RootTailAsked,
    RootTailCovered,
    /// Windows given their side on the card late (`shadow.rs`
    /// `card_late_windows`, `VICTORY_CARD_WINDOWS_LATE`), and their bytes;
    /// and the times one due found no room.
    CardLateMoved,
    CardLateMovedBytes,
    CardLateRefused,
    /// Entries of tables not made afresh (`draw.rs` table_entry), and those of
    /// them left as they were (`VICTORY_TABLE_SAME=1`).
    TableEntries,
    TableEntriesSame,
    /// Batched clamps ended by a record shaders may have written since
    /// (`VICTORY_INDIRECT_BATCH=3`).
    BatchArgsWritten,
    /// Full waits with nothing written since the last one (`crate::draw::State::wait_needed`).
    WaitsQuiet,
    /// Read-back buffers made, given again from the pool, and the bytes
    /// of those made, after rounding (`Host::read_back_buffer`).
    ReadBacksMade,
    ReadBacksReused,
    ReadBacksMadeBytes,
    /// Constant views that found a copy of their bytes made for another
    /// (`VICTORY_CBV_ONCE`).
    CbvShared,
    /// Tables that found no dynamic slots and read a run another list made
    /// this frame from the same records at another table, and their slots
    /// (`VICTORY_SAME_TABLES`).
    FreshSameUsed,
    FreshSameUsedSlots,
}
// (Raised from 80 when the PR wave took the counters past it.)
const COUNTERS: usize = 128;
/// One of some sets of counters, each in lines of the processor's memory of
/// its own: a set for all threads had them wait for each other's lines at
/// every list call (what counts here is summed up for the log alone).
#[repr(align(64))]
struct Bank<const N: usize>([AtomicU64; N]);

/// The sets.
const BANKS: usize = 32;

static COUNT: [Bank<COUNTERS>; BANKS] = [const { Bank([const { AtomicU64::new(0) }; COUNTERS]) }; BANKS];

/// This thread's set.
#[inline]
fn bank() -> usize {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    thread_local!(static MINE: std::cell::Cell<usize> = const { std::cell::Cell::new(usize::MAX) });
    // (Asked by the allocator too: nothing here allocates.)
    MINE.try_with(|mine| {
        if mine.get() == usize::MAX {
            mine.set(NEXT.fetch_add(1, Relaxed) % BANKS);
        }
        mine.get()
    })
    .unwrap_or(0)
}

pub(crate) fn add(c: C, n: u64) {
    COUNT[bank()].0[c as usize].fetch_add(n, Relaxed);
}

/// The counter, all sets together, as it is now (it goes back to 0 with
/// [`log`]).
pub(crate) fn peek(c: C) -> u64 {
    let i = c as usize;
    COUNT.iter().map(|b| b.0[i].load(Relaxed)).sum()
}

/// Counter `i`, all sets together, from now on 0.
fn taken(i: usize) -> u64 {
    COUNT.iter().map(|b| b.0[i].swap(0, Relaxed)).sum()
}

/// How copies run: 0 guarded (as always), 1 plain, 2 not at all.
pub(crate) fn mode() -> u8 {
    static MODE: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| match std::env::var("VICTORY_COPY_MODE").as_deref() {
        Ok("plain") => 1,
        Ok("none") => 2,
        _ => 0,
    })
}

/// Per source range (start, length): copies, bytes, microseconds, memory type.
type Ranges = HashMap<(usize, usize), (u64, u64, u64, u32)>;
static RANGES: Mutex<Option<Ranges>> = Mutex::new(None);

/// Per range copied whole because its memory is not watched (start,
/// length): copies and microseconds.
static WHOLE: Mutex<Option<HashMap<(usize, usize), (u64, u64)>>> = Mutex::new(None);

/// `len` bytes at `src`, memory that is not watched, were copied whole in
/// `us`.
pub(crate) fn whole(src: usize, len: usize, us: u64) {
    add(C::WholeUs, us);
    let mut map = WHOLE.lock().unwrap_or_else(|e| e.into_inner());
    let e = map.get_or_insert_with(HashMap::new).entry((src, len)).or_insert((0, 0));
    e.0 += 1;
    e.1 += us;
}

/// The longest wait for the card since the last line: microseconds, and
/// what ran (lists and pipelines).
static LONGEST: Mutex<(u64, String)> = Mutex::new((0, String::new()));

/// The waits for the card since the last line by what ran (lists and
/// pipelines): how many, and their microseconds.
static WAITS_BY_WORK: Mutex<Option<HashMap<String, (u64, u64)>>> = Mutex::new(None);

/// With `VICTORY_GPU_TIMING`: the commands' time on the card since the last
/// line by what they ran (a pipeline, or the kind of command): how many,
/// their microseconds, and the longest one's.
static COMMANDS_BY_WORK: Mutex<Option<HashMap<String, (u64, u64, u64)>>> = Mutex::new(None);

/// A command took `ms` on the card (timing run). `op` is its note: the
/// kind and size first, then the pipeline in brackets, then what it binds.
pub(crate) fn command_took(op: &str, ms: f64) {
    let us = (ms * 1e3) as u64;
    let key = command_key(op);
    let mut sizes = COMMAND_SIZES.lock().unwrap_or_else(|e| e.into_inner());
    let e = sizes.get_or_insert_with(HashMap::new).entry(key.clone()).or_default();
    let e = e.entry(command_size(op)).or_insert((0, 0));
    e.0 += 1;
    e.1 += us;
    drop(sizes);
    let mut by = COMMANDS_BY_WORK.lock().unwrap_or_else(|e| e.into_inner());
    let e = by.get_or_insert_with(HashMap::new).entry(key).or_insert((0, 0, 0));
    e.0 += 1;
    e.1 += us;
    e.2 = e.2.max(us);
}

/// The commands of each key of [`COMMANDS_BY_WORK`] by their size (a
/// dispatch's groups, a draw's counts, an indirect command's kind and
/// most records): how many, and their microseconds.
static COMMAND_SIZES: Mutex<Option<HashMap<String, HashMap<String, (u64, u64)>>>> = Mutex::new(None);

/// The size in a command's note: the words after the first, up to the
/// pipeline, without an address.
fn command_size(op: &str) -> String {
    let head = op.split(" | ").next().unwrap_or(op);
    let head = head.split('[').next().unwrap_or(head);
    let head = head.split(" at ").next().unwrap_or(head);
    head.split(' ').skip(1).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// What a command's note is summed under: its pipeline (`[compute ...]`,
/// `[mesh ..., pixel ...]`) with the command's first word, or without a
/// pipeline its first two words.
fn command_key(op: &str) -> String {
    let head = op.split(" | ").next().unwrap_or(op);
    let word = head.split(' ').next().unwrap_or("");
    match (head.find('['), head.find(']')) {
        (Some(a), Some(b)) if a < b => format!("{word} {}", &head[a..=b]),
        _ => head.split(' ').take(2).collect::<Vec<_>>().join(" "),
    }
}

/// The card was waited for `us` for a submission; `what` names it if it is
/// the longest since the last line.
pub(crate) fn card_waited(us: u64, what: impl FnOnce() -> String) {
    let (n, t) = match us {
        0..2_000 => (C::CardUnder2, C::CardUnder2Us),
        2_000..8_000 => (C::Card2To8, C::Card2To8Us),
        8_000..32_000 => (C::Card8To32, C::Card8To32Us),
        _ => (C::CardOver32, C::CardOver32Us),
    };
    add(n, 1);
    add(t, us);
    // Every submission is named (some forty a frame): the same lists run
    // every frame, and the eight longest waits of a line were one list
    // eight times.
    let text = what();
    {
        let mut by = WAITS_BY_WORK.lock().unwrap_or_else(|e| e.into_inner());
        let e = by.get_or_insert_with(HashMap::new).entry(text.clone()).or_insert((0, 0));
        e.0 += 1;
        e.1 += us;
    }
    let mut longest = LONGEST.lock().unwrap_or_else(|e| e.into_inner());
    if us > longest.0 {
        *longest = (us, text);
    }
}

/// The barriers of the title's groups by `(kind, [sync before, sync after,
/// access before, access after])`, counted.
static GROUP_BARRIERS: Mutex<Option<HashMap<(u32, [u32; 4]), u64>>> = Mutex::new(None);

/// A barrier of one of the title's groups.
pub(crate) fn group_barrier(kind: u32, values: [u32; 4]) {
    let mut seen = GROUP_BARRIERS.lock().unwrap_or_else(|e| e.into_inner());
    *seen.get_or_insert_with(HashMap::new).entry((kind, values)).or_default() += 1;
}

/// Whether an experiment on barriers is on (`VICTORY_BARRIER_TEST`): bit 0
/// for `groups` (the title's barrier groups record no wait for earlier
/// shader writes), bit 1 for `indirect` (the pass that bounds an indirect
/// command runs without its two such waits; its state changes stay), both
/// bits for `both`. `cycle` runs off, groups, indirect and both in turn,
/// `VICTORY_BARRIER_TEST_SECS` (90) each, changing only where a counter line
/// is logged, so each line was counted under the one mode it names. For
/// timing only: without the waits a shader may read what another has not
/// finished writing.
pub(crate) fn barrier_test() -> u8 {
    barrier_cycle();
    BARRIER_TEST.load(Relaxed)
}

static BARRIER_TEST: AtomicU8 = AtomicU8::new(0);

/// The seconds each mode of `VICTORY_BARRIER_TEST=cycle` runs, and the
/// fixed mode set otherwise.
fn barrier_cycle() -> Option<u64> {
    static CYCLE: std::sync::OnceLock<Option<u64>> = std::sync::OnceLock::new();
    *CYCLE.get_or_init(|| {
        let mode = match std::env::var("VICTORY_BARRIER_TEST").as_deref() {
            Ok("groups") => 1,
            Ok("indirect") => 2,
            Ok("both") => 3,
            Ok("cycle") => {
                let secs = std::env::var("VICTORY_BARRIER_TEST_SECS").ok().and_then(|v| v.parse().ok());
                return Some(secs.unwrap_or(90).max(1));
            }
            _ => 0,
        };
        BARRIER_TEST.store(mode, Relaxed);
        None
    })
}

/// After a counter line: the mode the next lines run under, for `cycle`.
fn barrier_next() {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let Some(secs) = barrier_cycle() else {
        return;
    };
    let start = *START.get_or_init(std::time::Instant::now);
    let mode = (start.elapsed().as_secs() / secs % 4) as u8;
    if BARRIER_TEST.swap(mode, Relaxed) != mode {
        victory_i18n::log!(tracing::Level::INFO, "log-extra-gpu-copystat-barrier-experiment-mode-from-here-cycle-of",
            {
                "mode" => (mode).to_string(),
                "secs" => (secs).to_string(),
            },
        );
    }
}

/// Per range compared after a submission (start, length): times, and the
/// bytes of it written back to the title.
static COMPARED: Mutex<Option<HashMap<(usize, usize), (u64, u64)>>> = Mutex::new(None);

/// `len` bytes at `src` were compared after a submission and `written` of
/// them put back into title memory.
pub(crate) fn compared(src: usize, len: usize, written: usize) {
    let mut map = COMPARED.lock().unwrap_or_else(|e| e.into_inner());
    let e = map.get_or_insert_with(HashMap::new).entry((src, len)).or_insert((0, 0));
    e.0 += 1;
    e.1 += written as u64;
}

/// A copy of `len` bytes from `src` (memory type `kind`) took `us`.
pub(crate) fn range(src: usize, len: usize, us: u64, kind: u32) {
    let mut map = RANGES.lock().unwrap_or_else(|e| e.into_inner());
    let e = map
        .get_or_insert_with(HashMap::new)
        .entry((src, len))
        .or_insert((0, 0, 0, kind));
    e.0 += 1;
    e.1 += len as u64;
    e.2 += us;
}

/// Our own allocations alive now, by size of block (under 4 KiB, to 64 KiB,
/// to 1 MiB, larger): bytes, then blocks. "Our own" is the Rust code of
/// every crate in the process: in diagnostics builds [`Counting`] stands in
/// front of the system's heap. The memory map's "process heap segments"
/// hold the blocks under about half a megabyte of ours, of the graphics
/// runtime and of the driver alike (3.5 GB in run 60's gameplay, growing by
/// some 2 MB a frame, and nothing said whose): this says which part is
/// ours. Bigger blocks are allocations of their own in the map.
static OWN: [Bank<8>; BANKS] = [const { Bank([const { AtomicU64::new(0) }; 8]) }; BANKS];

/// Count `i` of [`OWN`], all sets together (a block made by one thread and
/// released by another leaves one set below zero: the sum is right).
fn owned(i: usize) -> u64 {
    OWN.iter().fold(0u64, |sum, b| sum.wrapping_add(b.0[i].load(Relaxed)))
}

/// The class of [`OWN`] a block of `size` bytes counts in.
fn block_class(size: usize) -> usize {
    match size {
        0..0x1000 => 0,
        0x1000..0x1_0000 => 1,
        0x1_0000..0x10_0000 => 2,
        _ => 3,
    }
}

fn own(size: usize, made: bool) {
    let class = block_class(size);
    let own = &OWN[bank()].0;
    if made {
        own[class].fetch_add(size as u64, Relaxed);
        own[4 + class].fetch_add(1, Relaxed);
    } else {
        own[class].fetch_sub(size as u64, Relaxed);
        own[4 + class].fetch_sub(1, Relaxed);
    }
}

/// Our own blocks of [`BIG`] bytes and more alive now: where each is (0:
/// none) and its bytes. The memory map lists the process's big allocations
/// by size without saying whose they are (run 65: one of 544 MB, one of
/// 401 MB, two of 174 MB, two of 115 MB); the sizes here say which of them
/// are ours.
static BIG_AT: [std::sync::atomic::AtomicUsize; 64] = [const { std::sync::atomic::AtomicUsize::new(0) }; 64];
static BIG_BYTES: [AtomicU64; 64] = [const { AtomicU64::new(0) }; 64];
const BIG: usize = 32 << 20;

/// A block of [`BIG`] bytes or more was made at `at`, or released there.
fn big(at: *mut u8, size: usize, made: bool) {
    if size < BIG {
        return;
    }
    if made && size >= 64 << 20 {
        name_big(size);
    }
    for (place, bytes) in BIG_AT.iter().zip(&BIG_BYTES) {
        if made {
            if place.compare_exchange(0, at as usize, Relaxed, Relaxed).is_ok() {
                bytes.store(size as u64, Relaxed);
                return;
            }
        } else if place.load(Relaxed) == at as usize {
            bytes.store(0, Relaxed);
            place.store(0, Relaxed);
            return;
        }
    }
}

thread_local! {
    /// Set while [`name_big`] logs: what it allocates is not named again.
    static NAMING_BIG: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Logs where a block of ours of 64 MB or more is made, for the first 24:
/// the memory census lists their sizes alone (one of 401 MB in run leak3).
fn name_big(size: usize) {
    if NAMING_BIG.with(|n| n.replace(true)) {
        return;
    }
    static NAMED: AtomicU64 = AtomicU64::new(0);
    if NAMED.fetch_add(1, Relaxed) < 24 {
        let trace = std::backtrace::Backtrace::force_capture();
        tracing::info!(mb = size >> 20, "a block of ours of 64 MB or more made:
{trace}");
    }
    NAMING_BIG.with(|n| n.set(false));
}

/// The sizes of our own big blocks alive, largest first, in MB.
fn big_blocks() -> String {
    let mut sizes: Vec<u64> = BIG_BYTES.iter().map(|b| b.load(Relaxed)).filter(|&b| b != 0).collect();
    sizes.sort_unstable_by(|a, b| b.cmp(a));
    let text: Vec<String> = sizes.iter().map(|b| format!("{:.2}", *b as f64 / (1 << 20) as f64)).collect();
    if text.is_empty() { "none".into() } else { text.join(", ") }
}

/// The system's allocator with every block counted in [`OWN`] (two atomic
/// additions per allocation and per release: diagnostics builds only).
#[allow(dead_code)]
struct Counting;

// SAFETY: every call goes to the system's allocator unchanged; only
// counters are kept beside it.
unsafe impl std::alloc::GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        // SAFETY: the caller's contract, passed on.
        let at = unsafe { std::alloc::System.alloc(layout) };
        if !at.is_null() {
            own(layout.size(), true);
            big(at, layout.size(), true);
        }
        at
    }

    unsafe fn alloc_zeroed(&self, layout: std::alloc::Layout) -> *mut u8 {
        // SAFETY: the caller's contract, passed on.
        let at = unsafe { std::alloc::System.alloc_zeroed(layout) };
        if !at.is_null() {
            own(layout.size(), true);
            big(at, layout.size(), true);
        }
        at
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: std::alloc::Layout) {
        own(layout.size(), false);
        big(at, layout.size(), false);
        // SAFETY: the caller's contract, passed on.
        unsafe { std::alloc::System.dealloc(at, layout) };
    }

    unsafe fn realloc(&self, at: *mut u8, layout: std::alloc::Layout, size: usize) -> *mut u8 {
        // SAFETY: the caller's contract, passed on.
        let moved = unsafe { std::alloc::System.realloc(at, layout, size) };
        if !moved.is_null() {
            own(layout.size(), false);
            own(size, true);
            big(at, layout.size(), false);
            big(moved, size, true);
        }
        moved
    }
}

// Only in diagnostics builds, as the doc above states: every allocation and
// release in the process otherwise pays for the counters.
#[cfg(feature = "diagnostics")]
#[global_allocator]
static HEAP: Counting = Counting;

#[cfg(test)]
mod command_tests {
    /// Commands are summed by pipeline and first word; those without a
    /// pipeline by their first two words.
    #[test]
    fn commands_are_named_by_their_pipeline() {
        use super::command_key;
        assert_eq!(
            command_key("dispatch 182x1x1 [compute 24f989b98dcb03f0] | 24f989b98dcb03f0: u4=0xa6b080 [heap 341380: x]"),
            "dispatch [compute 24f989b98dcb03f0]"
        );
        assert_eq!(
            command_key("indirect kind 10 max 1 at 0xd9358fce0 [mesh 0750cb2d975c7563, pixel 085d374c5a795549] | t"),
            "indirect [mesh 0750cb2d975c7563, pixel 085d374c5a795549]"
        );
        assert_eq!(command_key("texture upload 0x271b61c28b0 (2048x2048x1 f99 mips 10) sub 0"), "texture upload");
        assert_eq!(command_key("alias copy of 0x26f66aca780 into 0x26fbdc93890"), "alias copy");
    }
}

#[cfg(test)]
mod own_tests {
    use super::{block_class, owned};
    use std::sync::atomic::Ordering::Relaxed;

    #[test]
    fn blocks_count_in_their_size_class() {
        assert_eq!(block_class(0), 0);
        assert_eq!(block_class(4095), 0);
        assert_eq!(block_class(4096), 1);
        assert_eq!(block_class(65535), 1);
        assert_eq!(block_class(65536), 2);
        assert_eq!(block_class((1 << 20) - 1), 2);
        assert_eq!(block_class(1 << 20), 3);
    }

    /// A block of 32 MiB or more is listed by its size while it lives.
    #[test]
    fn big_blocks_are_listed_while_they_live() {
        let size = (48usize << 20) + 4096;
        let listed = |at: usize| {
            super::BIG_AT
                .iter()
                .zip(&super::BIG_BYTES)
                .any(|(place, bytes)| place.load(Relaxed) == at && bytes.load(Relaxed) == size as u64)
        };
        let block = vec![0u8; size];
        let at = block.as_ptr() as usize;
        assert!(listed(at));
        assert!(super::big_blocks().contains("48.00"));
        drop(block);
        assert!(!listed(at));
    }

    /// A big block shows in the counters while it lives (other tests
    /// allocate small blocks meanwhile: only the big class is looked at,
    /// and only for at least this block).
    #[test]
    fn a_block_is_counted_while_it_lives() {
        let block = std::hint::black_box(vec![1u8; 8 << 20]);
        assert!(owned(3) >= 8 << 20);
        assert!(owned(7) >= 1);
        drop(block);
        assert!(owned(7) < u64::MAX / 2, "no count below zero");
    }
}

// The process's and the PC's memory in bytes live in procmem, which the
// always-on process memory: line uses too.
pub(crate) use crate::procmem::process_memory;
use crate::procmem::system_memory;

/// Whether the address space is walked for the memory map line
/// ([`log_memory_map`]). On by default (this module is in diagnostics
/// builds only); `VICTORY_MEMORY_MAP=0` leaves the walk out.
fn memory_map() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_MEMORY_MAP").is_none_or(|v| v != "0"))
}

/// Asks which of the pages in `asked` (address, answer) are in physical
/// memory and adds the bytes each stands for (kind, allocation, bytes) to its
/// kind, and those of the kinds the sizes below group to their allocation.
fn in_memory(
    asked: &mut Vec<[usize; 2]>,
    stands: &mut Vec<(usize, usize, u64)>,
    present: &mut [u64; 10],
    present_by_base: &mut HashMap<usize, u64>,
) {
    use windows_sys::Win32::System::ProcessStatus::K32QueryWorkingSetEx;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    // SAFETY: our own process; `asked` holds that many entries of two
    // words each, as the call fills them in.
    let ok = unsafe {
        K32QueryWorkingSetEx(GetCurrentProcess(), asked.as_mut_ptr().cast(), (asked.len() * 16) as u32)
    } != 0;
    if ok {
        for (a, &(kind, base, bytes)) in asked.iter().zip(stands.iter()) {
            // Bit 0 of the answer: the page is in the process's memory.
            if a[1] & 1 != 0 {
                present[kind] += bytes;
                // Only the kinds the sizes below group, so their map stays
                // small.
                if kind == 5 || kind == 6 {
                    *present_by_base.entry(base).or_default() += bytes;
                }
            }
        }
    }
    asked.clear();
    stands.clear();
}

/// Logs what the process has committed by kind, from a walk of its address
/// space, and how much of each kind is in physical memory (one page in
/// sixteen is asked about). The kinds tell the title's own memory from
/// ours: the title's heaps and page views lie at console addresses (below
/// 1 TiB), everything the host allocates lies far above. Run 30, seen
/// from outside at 18.0 GB private: 4.6 GB the title's heaps, 2.6 GB in
/// 162 segments of the process heap, 2.7 GB in 707 allocations of 4 MiB
/// (windows of title memory), 0.46 GB the pipeline library's file; mapped
/// and so not private: 6.2 GB the title's page pool, 2.0 GB the driver's
/// shader cache file.
/// shortcut: the walk takes about 0.6 s on a thread of its own, and a
/// query of a region of gigabytes holds up other threads' memory calls
/// for its length (89 ms for the 6.2 GB pool), so it runs with every
/// sixth memory line only.
fn log_memory_map() {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_FREE, MEM_IMAGE, MEM_MAPPED, MEMORY_BASIC_INFORMATION, PAGE_WRITECOMBINE,
        VirtualQuery,
    };
    const KINDS: [&str; 10] = [
        "the title's heaps (private, console addresses)",
        "views of the title's pages (mapped, console addresses)",
        "the title's page pool (mapped, 1 GB and more)",
        "process heap segments (private, 15.8 MB each)",
        "windows of title memory and other 4 MiB allocations",
        "write-combined (buffers shared with the card)",
        "other private allocations of 1 MB and more",
        "other private allocations under 1 MB",
        "files and other mappings at host addresses",
        "programs and libraries",
    ];
    /// Console addresses lie below this.
    const HOST: usize = 1 << 40;
    /// One page asked about stands for this much.
    const STEP: usize = 64 << 10;
    let started = std::time::Instant::now();
    // Allocation, start, bytes, committed, type, protection.
    type Region = (usize, usize, usize, bool, u32, u32);
    let mut regions: Vec<Region> = Vec::new();
    let mut at = 0usize;
    loop {
        // SAFETY: plain data filled in by the query.
        let mut m: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: a valid out pointer of the right size.
        if unsafe { VirtualQuery(at as *const _, &mut m, size_of_val(&m)) } == 0 {
            break;
        }
        if m.State != MEM_FREE {
            regions.push((
                m.AllocationBase as usize,
                m.BaseAddress as usize,
                m.RegionSize,
                m.State == MEM_COMMIT,
                m.Type,
                m.Protect,
            ));
        }
        let next = (m.BaseAddress as usize).saturating_add(m.RegionSize);
        if next <= at {
            break;
        }
        at = next;
    }
    // Each allocation's whole size, reserved parts included.
    let mut whole: HashMap<usize, usize> = HashMap::new();
    for r in &regions {
        *whole.entry(r.0).or_default() += r.2;
    }
    let kind = |r: &Region| -> usize {
        let size = whole.get(&r.0).copied().unwrap_or(0);
        let console = r.0 < HOST;
        if r.4 == MEM_IMAGE {
            9
        } else if r.4 == MEM_MAPPED {
            match (console, size >= 1 << 30) {
                (false, _) => 8,
                (true, true) => 2,
                (true, false) => 1,
            }
        } else if console {
            0
        } else if size == 0xfd_0000 {
            3
        } else if size == 4 << 20 {
            4
        } else if r.5 & PAGE_WRITECOMBINE != 0 {
            5
        } else if size >= 1 << 20 {
            6
        } else {
            7
        }
    };
    let mut committed = [0u64; 10];
    let mut present = [0u64; 10];
    let mut asked: Vec<[usize; 2]> = Vec::with_capacity(4096);
    let mut stands: Vec<(usize, usize, u64)> = Vec::with_capacity(4096);
    // What lies in the PC's memory, by allocation, for the kinds the sizes
    // below group.
    let mut present_by_base: HashMap<usize, u64> = HashMap::new();
    for r in regions.iter().filter(|r| r.3) {
        let k = kind(r);
        committed[k] += r.2 as u64;
        let mut offset = 0;
        while offset < r.2 {
            asked.push([r.1 + offset, 0]);
            stands.push((k, r.0, STEP.min(r.2 - offset) as u64));
            if asked.len() == 4096 {
                in_memory(&mut asked, &mut stands, &mut present, &mut present_by_base);
            }
            offset += STEP;
        }
    }
    if !asked.is_empty() {
        in_memory(&mut asked, &mut stands, &mut present, &mut present_by_base);
    }
    let text: Vec<String> = (0..KINDS.len())
        .filter(|&k| committed[k] > 0)
        .map(|k| format!("{} {} MB ({} MB in memory)", KINDS[k], committed[k] >> 20, present[k] >> 20))
        .collect();
    victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-memory-map-regions-ms",
        {
            "value1" => (regions.len()).to_string(),
            "value2" => (started.elapsed().as_millis()).to_string(),
            "value3" => (text.join("; ")).to_string(),
        },
    );
    // The private allocations the kinds above leave as "other" (and the
    // write-combined ones), grouped by their size: the sizes name their
    // owners (the pipeline library's file to the byte, a snapshot buffer
    // of a title heap's size, the driver's blocks). Committed bytes by
    // allocation first, then allocations by (kind, whole size), each with
    // what of it is in the PC's memory: the driver's own `DEFAULT` blocks
    // (video memory the card holds, here `PAGE_WRITECOMBINE`) show 0 MB
    // there, the uploads and staging buffers that sit in RAM their own.
    let mut by_allocation: HashMap<usize, (usize, u64)> = HashMap::new();
    for r in regions.iter().filter(|r| r.3) {
        let k = kind(r);
        if k == 5 || k == 6 {
            by_allocation.entry(r.0).or_insert((k, 0)).1 += r.2 as u64;
        }
    }
    let (total, biggest) = format_biggest_groups(&by_allocation, &whole, &present_by_base, 20);
    victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-memory-map-other-private-allocations-by-size",
        {
            "value1" => (biggest.len()).to_string(),
            "total" => (total).to_string(),
            "value2" => (biggest.join("; ")).to_string(),
        },
    );
    log_console_private(&regions, &whole);
}

/// A group of allocations of one kind and one whole size, for the sizes
/// line: how many there are, what they have committed, and how much of it
/// is in the PC's memory.
#[derive(Default)]
struct Group {
    count: u64,
    committed: u64,
    present: u64,
}

/// Groups `by_allocation` by (kind, whole size), sums each group's committed
/// and in-memory bytes, and returns how many groups there are beside the
/// `limit` biggest, as the sizes line prints them: the biggest first, equal
/// sizes by kind and by size, so that the line does not move between runs.
fn format_biggest_groups(
    by_allocation: &HashMap<usize, (usize, u64)>,
    whole: &HashMap<usize, usize>,
    present_by_base: &HashMap<usize, u64>,
    limit: usize,
) -> (usize, Vec<String>) {
    let mut groups: HashMap<(usize, usize), Group> = HashMap::new();
    for (base, &(k, bytes)) in by_allocation {
        let group = groups.entry((k, whole.get(base).copied().unwrap_or(0))).or_default();
        group.count += 1;
        group.committed += bytes;
        group.present += present_by_base.get(base).copied().unwrap_or(0);
    }
    let mut groups: Vec<((usize, usize), Group)> = groups.into_iter().collect();
    groups.sort_by_key(|entry| (std::cmp::Reverse(entry.1.committed), entry.0.0, entry.0.1));
    let total = groups.len();
    let biggest: Vec<String> = groups
        .iter()
        .take(limit)
        .map(|entry| {
            let (k, size) = entry.0;
            let group = &entry.1;
            let n = group.count;
            let mb = group.committed >> 20;
            let present = group.present >> 20;
            let wc = if k == 5 { " write-combined" } else { "" };
            format!(
                "{n} of {:.2} MB{wc}: {mb} MB ({present} MB in memory)",
                size as f64 / (1 << 20) as f64
            )
        })
        .collect();
    (total, biggest)
}

/// Splits the title's heaps of [`log_memory_map`] (private memory at console
/// addresses) by who made them. The title's allocations from
/// `XMemVirtualAlloc` at an address of our choosing are write-watched, as are
/// the arenas of lists' uploads and of memory read by address; what is not
/// was made by someone else (the driver, a library, a call that went round
/// the runtime). With the card's buffers off this kind grew from 3 to 33 GB
/// in 20 minutes of play, about 265 MB a heavy frame, while the title asked
/// for no memory. Then the others by whole size
/// and protection, the biggest of them, and what came, grew and went since
/// the last map.
fn log_console_private(regions: &[(usize, usize, usize, bool, u32, u32)], whole: &HashMap<usize, usize>) {
    use windows_sys::Win32::System::Memory::{GetWriteWatch, MEM_PRIVATE};
    const HOST: usize = 1 << 40;
    let mb = |v: u64| v >> 20;
    // Committed bytes and the first committed region's protection, by allocation.
    let mut allocations: HashMap<usize, (u64, u32, usize)> = HashMap::new();
    for r in regions.iter().filter(|r| r.3 && r.0 < HOST && r.4 == MEM_PRIVATE) {
        allocations.entry(r.0).or_insert((0, r.5, r.1)).0 += r.2 as u64;
    }
    let watched = |at: usize| {
        let mut address = std::ptr::null_mut();
        let mut count = 1usize;
        let mut granularity = 0u32;
        // SAFETY: a read of one committed page's state, without a reset
        // (flags 0); fails on memory that is not write-watched.
        unsafe { GetWriteWatch(0, at as *const _, 4096, &mut address, &mut count, &mut granularity) == 0 }
    };
    let (mut ours, mut ours_bytes) = (0u64, 0u64);
    let mut others: HashMap<usize, (u64, u32, usize)> = HashMap::new();
    for (&base, &(bytes, protect, first)) in &allocations {
        if watched(first) {
            ours += 1;
            ours_bytes += bytes;
        } else {
            others.insert(base, (bytes, protect, whole.get(&base).copied().unwrap_or(0)));
        }
    }
    let group = |list: &mut dyn Iterator<Item = (usize, u32, u64)>, most: usize| -> (usize, usize, String) {
        let mut groups: HashMap<(usize, u32), (u64, u64)> = HashMap::new();
        for (size, protect, bytes) in list {
            let g = groups.entry((size, protect)).or_default();
            g.0 += 1;
            g.1 += bytes;
        }
        let n = groups.len();
        let mut groups: Vec<_> = groups.into_iter().collect();
        groups.sort_by_key(|g| std::cmp::Reverse(g.1.1));
        let text: Vec<String> = groups
            .iter()
            .take(most)
            .map(|&((size, protect), (n, bytes))| {
                format!("{n} of {:.2} MB protection {protect:#x}: {} MB", size as f64 / (1 << 20) as f64, mb(bytes))
            })
            .collect();
        (n, text.len(), text.join("; "))
    };
    let others_bytes: u64 = others.values().map(|o| o.0).sum();
    let (kinds, shown, by_size) = group(&mut others.values().map(|&(bytes, protect, size)| (size, protect, bytes)), 12);
    let mut biggest: Vec<(&usize, &(u64, u32, usize))> = others.iter().collect();
    biggest.sort_by_key(|(_, o)| std::cmp::Reverse(o.0));
    let biggest: Vec<String> = biggest
        .iter()
        .take(8)
        .map(|&(base, &(bytes, protect, size))| {
            format!("{:#x}: {} of {} MB, protection {protect:#x}", *base, mb(bytes), mb(size as u64))
        })
        .collect();
    victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-memory-map-the-title-s-heaps-by",
        {
            "ours" => (ours).to_string(),
            "value1" => (mb(ours_bytes)).to_string(),
            "value2" => (others.len()).to_string(),
            "value3" => (mb(others_bytes)).to_string(),
            "shown" => (shown).to_string(),
            "kinds" => (kinds).to_string(),
            "by_size" => (by_size).to_string(),
            "value4" => (biggest.join("; ")).to_string(),
        },
    );
    static BEFORE: Mutex<Option<HashMap<usize, (u64, u32, usize)>>> = Mutex::new(None);
    let mut before = BEFORE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(was) = before.as_ref() {
        let came: Vec<(usize, u32, u64)> = others
            .iter()
            .filter(|(base, _)| !was.contains_key(base))
            .map(|(_, &(bytes, protect, size))| (size, protect, bytes))
            .collect();
        let came_bytes: u64 = came.iter().map(|c| c.2).sum();
        let (mut grew, mut grew_bytes) = (0u64, 0u64);
        for (base, o) in &others {
            if let Some(w) = was.get(base)
                && o.0 > w.0
            {
                grew += 1;
                grew_bytes += o.0 - w.0;
            }
        }
        let (mut went, mut went_bytes) = (0u64, 0u64);
        for (base, w) in was {
            if !others.contains_key(base) {
                went += 1;
                went_bytes += w.0;
            }
        }
        let (_, _, came_by_size) = group(&mut came.iter().copied(), 8);
        victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-memory-map-the-title-s-heaps-not",
            {
                "value1" => (came.len()).to_string(),
                "value2" => (mb(came_bytes)).to_string(),
                "came_by_size" => (came_by_size).to_string(),
                "grew" => (grew).to_string(),
                "value3" => (mb(grew_bytes)).to_string(),
                "went" => (went).to_string(),
                "value4" => (mb(went_bytes)).to_string(),
            },
        );
    }
    *before = Some(others);
}

/// Logs where the memory is: the process and the PC, then what this crate
/// holds by kind (alive now), then the host buffers made since the start.
fn log_memory() {
    use std::sync::atomic::Ordering::Relaxed;
    crate::memprobe::start();
    let mb = |v: u64| v as f64 / (1 << 20) as f64;
    let (working, private) = process_memory();
    let (free, left) = system_memory();
    let copies = crate::shadow::memory();
    let staged = crate::texture::memory();
    let textures = [0, 1].map(|i| crate::resource::HOST_TEXTURES[i].load(Relaxed));
    let made: Vec<u64> = crate::host::MADE.iter().map(|m| m.load(Relaxed)).collect();
    let windows = crate::shadow::windows();
    let stagings = crate::texture::let_go();
    let census = crate::resource::census();
    let kinds: Vec<u64> = crate::resource::KINDS.iter().map(|k| k.load(Relaxed)).collect();
    let card = crate::host::host()
        .and_then(|h| h.video_memory())
        .unwrap_or_default();
    // Everything the system says of the two memory groups, beside the
    // budget and use the lines below print.
    if let Some(h) = crate::host::host() {
        h.log_video_memory("with the memory line");
    }
    // What else holds memory: the map, on a thread of its own, with every
    // sixth line; and what the shader table and the pipeline library keep.
    static LINES: AtomicU64 = AtomicU64::new(0);
    static WALKING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if memory_map() && LINES.fetch_add(1, Relaxed) % 6 == 5 && !WALKING.swap(true, Relaxed) {
        let walk = std::thread::Builder::new().name("victory-memory-map".into()).spawn(|| {
            log_memory_map();
            WALKING.store(false, Relaxed);
        });
        if walk.is_err() {
            WALKING.store(false, Relaxed);
        }
    }
    let kept = crate::pipeline::kept();
    victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-memory-kept-beside-the-lines-below-shader",
        {
            "value1" => (kept[0]).to_string(),
            "value2" => format!("{:.0}", mb(kept[1])),
            "value3" => (kept[2]).to_string(),
            "value4" => format!("{:.0}", mb(kept[3])),
            "value5" => format!("{:.0}", mb(kept[4])),
            "value6" => format!("{:.0}", mb(kept[5])),
        },
    );
    victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-memory-of-textures-title-textures-have-no",
        {
            "value1" => (census[2]).to_string(),
            "value2" => format!("{:.0}", mb(census[3])),
            "value3" => (census[0]).to_string(),
            "value4" => format!("{:.0}", mb(census[1])),
            "value5" => (census[4]).to_string(),
            "value6" => format!("{:.0}", mb(census[5])),
            "value7" => (census[6]).to_string(),
            "value8" => (kinds[2]).to_string(),
            "value9" => format!("{:.0}", mb(kinds[3])),
            "value10" => (kinds[4]).to_string(),
            "value11" => format!("{:.0}", mb(kinds[5])),
            "value12" => (kinds[6]).to_string(),
            "value13" => (crate::draw::HEAP_TEXTURES_FULL.load(Relaxed)).to_string(),
            "value14" => format!("{:.0}", mb(card[1])),
            "value15" => format!("{:.0}", mb(card[0])),
            "value16" => format!("{:.0}", mb(card[3])),
        },
    );
    {
        let out = crate::resource::STREAMED_OUT.each_ref().map(|n| n.load(Relaxed));
        let gone = crate::descriptor::host::GONE_NEUTRAL.each_ref().map(|n| n.load(Relaxed));
        victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-memory-of-streamed-out-textures-host-copies",
            {
                "value1" => format!("{:.0}", mb(census[8])),
                "value2" => format!("{:.0}", mb(census[9])),
                "value3" => (out[0]).to_string(),
                "value4" => format!("{:.0}", mb(out[1])),
                "value5" => (gone[0]).to_string(),
                "value6" => (gone[1]).to_string(),
            },
        );
        victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-texture-memory-kept-soft-budget-victory-texture",
            {
                "value1" => (crate::resource::soft_budget().map_or("off".to_owned(), |b| format!("{} MB", b >> 20))).to_string(),
                "value2" => (crate::resource::SOFT_SWEEPS.load(Relaxed)).to_string(),
                "value3" => (crate::pool::spares_now()).to_string(),
            },
        );
        let h = crate::resource::unmapped_holders();
        victory_i18n::log!(tracing::Level::INFO, "log-extra-gpu-copystat-what-holds-host-copies-of-placed-textures",
            {
                "value1" => (h[0]).to_string(),
                "value2" => format!("{:.0}", mb(h[1])),
                "value3" => (h[2]).to_string(),
                "value4" => format!("{:.0}", mb(h[3])),
                "value5" => (h[4]).to_string(),
                "value6" => format!("{:.0}", mb(h[5])),
                "value7" => (h[6]).to_string(),
                "value8" => format!("{:.0}", mb(h[7])),
                "value9" => (h[8]).to_string(),
                "value10" => format!("{:.0}", mb(h[9])),
                "value11" => (h[10]).to_string(),
                "value12" => format!("{:.0}", mb(h[11])),
                "value13" => (h[12]).to_string(),
                "value14" => format!("{:.0}", mb(h[13])),
                "value15" => (h[14]).to_string(),
                "value16" => format!("{:.0}", mb(h[15])),
            },
        );
        let s = crate::resource::SWEEP_LIMITED.each_ref().map(|n| n.load(Relaxed));
        victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-sweeps-with-a-limit-since-the-start",
            {
                "value1" => (s[0]).to_string(),
                "value2" => format!("{:.0}", mb(s[1])),
                "value3" => format!("{:.0}", mb(s[2])),
                "value4" => (s[3]).to_string(),
            },
        );
    }
    {
        let [textures, staging] = crate::pool::memory();
        victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-memory-in-blocks-victory-texture-pool-0",
            {
                "textures" => (textures).to_string(),
                "staging" => (staging).to_string(),
            },
        );
        let [q0, q1, q2, q3] = crate::pool::texture_fullness();
        victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-texture-blocks-by-how-full-they-are",
            {
                "q0" => (q0).to_string(),
                "q1" => (q1).to_string(),
                "q2" => (q2).to_string(),
                "q3" => (q3).to_string(),
            },
        );
    {
        let [copies, bytes] = crate::resource::host_pressure_reclaimed();
        let [blocks, block_bytes] = crate::pool::let_go();
        victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-host-memory-reclamation-since-the-start-copies",
            {
                "copies" => (copies).to_string(),
                "value1" => format!("{:.0}", mb(bytes)),
                "blocks" => (blocks).to_string(),
                "value2" => format!("{:.0}", mb(block_bytes)),
            },
        );
    }
    }
    let targets = crate::resource::targets_census();
    let [targets_made, targets_released] = crate::resource::TARGET_TEXTURES.each_ref().map(|n| n.load(Relaxed));
    victory_i18n::log!(tracing::Level::INFO, "log-extra-gpu-copystat-host-copies-the-sweep-never-lets-go",
        {
            "value1" => (targets[0]).to_string(),
            "value2" => format!("{:.0}", mb(targets[1])),
            "value3" => (targets[10]).to_string(),
            "value4" => format!("{:.0}", mb(targets[11])),
            "value5" => (targets[2]).to_string(),
            "value6" => format!("{:.0}", mb(targets[3])),
            "value7" => (targets[4]).to_string(),
            "value8" => format!("{:.0}", mb(targets[5])),
            "value9" => (targets[6]).to_string(),
            "value10" => format!("{:.0}", mb(targets[7])),
            "value11" => (targets[8]).to_string(),
            "value12" => format!("{:.0}", mb(targets[9])),
            "value13" => (targets[12]).to_string(),
            "value14" => format!("{:.0}", mb(targets[13])),
            "value15" => (targets[14]).to_string(),
            "value16" => format!("{:.0}", mb(targets[15])),
            "targets_made" => (targets_made).to_string(),
            "targets_released" => (targets_released).to_string(),
        },
    );
    let w = crate::shadow::windows_by_use();
    victory_i18n::log!(tracing::Level::INFO, "log-extra-gpu-copystat-windows-outside-buffers-by-use-idle-no",
        {
            "value1" => (w[0]).to_string(),
            "value2" => format!("{:.0}", mb(w[1])),
            "value3" => (w[2]).to_string(),
            "value4" => format!("{:.0}", mb(w[3])),
            "value5" => (w[4]).to_string(),
            "value6" => format!("{:.0}", mb(w[5])),
            "value7" => (w[6]).to_string(),
            "value8" => format!("{:.0}", mb(w[7])),
            "value9" => (w[8]).to_string(),
            "value10" => format!("{:.0}", mb(w[9])),
        },
    );
    victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-memory-let-go-since-the-start-windows",
        {
            "value1" => (windows[0]).to_string(),
            "value2" => format!("{:.0}", mb(windows[1])),
            "value3" => (stagings[0]).to_string(),
            "value4" => format!("{:.0}", mb(stagings[1])),
            "value5" => format!("{:.0}", mb(windows[2])),
        },
    );
    victory_i18n::log!(tracing::Level::INFO, "log-extra-gpu-copystat-memory-0-mb-private-0-mb-of",
        {
            "value1" => format!("{:.0}", mb(private)),
            "value2" => format!("{:.0}", mb(working)),
            "value3" => format!("{:.0}", mb(free)),
            "value4" => format!("{:.0}", mb(left)),
            "value5" => (copies[0]).to_string(),
            "value6" => format!("{:.0}", mb(copies[1])),
            "value7" => (copies[2]).to_string(),
            "value8" => format!("{:.0}", mb(copies[3])),
            "value9" => (copies[4]).to_string(),
            "value10" => format!("{:.0}", mb(copies[5])),
            "value11" => (staged[0]).to_string(),
            "value12" => format!("{:.0}", mb(staged[1])),
            "value13" => (staged[2]).to_string(),
            "value14" => (textures[0]).to_string(),
            "value15" => format!("{:.0}", mb(textures[1])),
            "value16" => (crate::resource::placed_textures()).to_string(),
            "value17" => (made[0]).to_string(),
            "value18" => format!("{:.0}", mb(made[1])),
            "value19" => (made[2]).to_string(),
            "value20" => format!("{:.0}", mb(made[3])),
            "value21" => (made[4]).to_string(),
            "value22" => format!("{:.0}", mb(made[5])),
        },
    );
    victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-memory-placed-textures-of-them-were-asked",
        {
            "value1" => (crate::resource::placed_filler_twins()).to_string(),
        },
    );
    // What the line above leaves open: what is alive of the buffers "made
    // so far", what the windows hold and what holds them, and what our own
    // code has allocated.
    let alive: Vec<u64> = crate::host::ALIVE.iter().map(|a| a.load(Relaxed)).collect();
    let window = crate::shadow::window_use();
    let views = crate::descriptor::views_kept();
    let own: Vec<u64> = (0..8).map(owned).collect();
    victory_i18n::log!(tracing::Level::INFO, "log-extra-gpu-copystat-memory-what-holds-it-host-lists-alive",
        {
            "value1" => (alive[0]).to_string(),
            "value2" => (alive[1]).to_string(),
            "value3" => format!("{:.0}", mb(alive[2])),
            "value4" => (alive[3]).to_string(),
            "value5" => format!("{:.0}", mb(alive[4])),
            "value6" => (alive[5]).to_string(),
            "value7" => (alive[6]).to_string(),
            "value8" => format!("{:.0}", mb(alive[7])),
            "value9" => (window[7] >> 10).to_string(),
            "value10" => format!("{:.0}", mb(window[0])),
            "value11" => (window[1]).to_string(),
            "value12" => format!("{:.0}", mb(window[2])),
            "value13" => (window[3]).to_string(),
            "value14" => format!("{:.0}", mb(window[4])),
            "value15" => (window[5]).to_string(),
            "value16" => format!("{:.0}", mb(window[6])),
            "value17" => (crate::draw::HEAP_VIEWS_ELSEWHERE.load(Relaxed)).to_string(),
            "value18" => (views[0]).to_string(),
            "value19" => (views[1]).to_string(),
            "value20" => format!("{:.0}", mb(views[2])),
            "value21" => format!("{:.0}", mb(own[..4].iter().sum())),
            "value22" => (own[4..].iter().sum::<u64>()).to_string(),
            "value23" => format!("{:.0}", mb(own[0])),
            "value24" => (own[4]).to_string(),
            "value25" => format!("{:.0}", mb(own[1])),
            "value26" => (own[5]).to_string(),
            "value27" => format!("{:.0}", mb(own[2])),
            "value28" => (own[6]).to_string(),
            "value29" => format!("{:.0}", mb(own[3])),
            "value30" => (own[7]).to_string(),
        },
    );
    // Round 2: what the view table still holds and what goes around it,
    // what host lists cost, the card's share that is the layer's own or
    // the title's no more, and which big blocks are ours.
    let lists: Vec<u64> = crate::host::LISTS.iter().map(|l| l.load(Relaxed)).collect();
    victory_i18n::log!(tracing::Level::INFO, "log-extra-gpu-copystat-memory-more-views-named-whole-in-their",
        {
            "value1" => (views[6]).to_string(),
            "value2" => (views[7]).to_string(),
            "value3" => (views[3]).to_string(),
            "value4" => (views[4]).to_string(),
            "value5" => (views[5]).to_string(),
            "value6" => (lists[0]).to_string(),
            "value7" => (lists[1]).to_string(),
            "value8" => (crate::host::PRELUDES_ALIVE.load(Relaxed)).to_string(),
            "value9" => format!("{:.0}", lists[2] as i64 as f64 / (1 << 20) as f64),
            "value10" => format!("{:.0}", mb(census[7])),
            "value11" => format!("{:.0}", mb(census[8])),
            "value12" => format!("{:.0}", mb(census[9])),
            "value13" => format!("{:.0}", mb(kept[6])),
            "value14" => (big_blocks()).to_string(),
        },
    );
    // Round 3: whether windows hold the same memory more than once (they
    // can, once they are cut finer than 4 MiB), and how many host lists
    // the title made and never used.
    victory_i18n::log!(tracing::Level::INFO, "log-extra-gpu-copystat-memory-windows-the-0-mb-of-windows",
        {
            "value1" => format!("{:.0}", mb(copies[3])),
            "value2" => format!("{:.0}", mb(crate::shadow::window_cover())),
            "value3" => (lists[3]).to_string(),
            "value4" => (crate::shadow::GROWN[0].load(Relaxed)).to_string(),
            "value5" => (crate::shadow::taken_over_held().0).to_string(),
            "value6" => format!("{:.0}", mb(crate::shadow::taken_over_held().1)),
            "value7" => (crate::shadow::GROWN[1].load(Relaxed)).to_string(),
            "value8" => (crate::shadow::GROWN[2].load(Relaxed)).to_string(),
        },
    );
    if crate::shadow::grow() {
        log_heap_elsewhere();
    }
}

/// The memory line on the slots the pass over the heap found showing another
/// copy than the one it brings up to date (`VICTORY_WINDOW_GROW`).
fn log_heap_elsewhere() {
    use crate::draw::{
        HEAP_ELSEWHERE_OUTSIDE, HEAP_ELSEWHERE_SLOTS, HEAP_ELSEWHERE_WHY, HEAP_LOOKS, HEAP_MADE_AGAIN_NULL,
        HEAP_VIEWS_ELSEWHERE, HEAP_VIEWS_STILL_ELSEWHERE,
    };
    // Shown kind by found kind (`crate::shadow::copy_kind`).
    let w = |shown: usize, found: usize| HEAP_ELSEWHERE_WHY[shown * 5 + found].load(Relaxed);
    let (looks, passes) = (HEAP_LOOKS[0].load(Relaxed), HEAP_LOOKS[1].load(Relaxed));
    let elsewhere = HEAP_VIEWS_ELSEWHERE.load(Relaxed);
    let named = [w(0, 1), w(1, 1), w(2, 1), w(1, 2), w(1, 3), w(3, 1), w(3, 3), (0..5).map(|f| w(4, f)).sum::<u64>()];
    victory_i18n::log!(tracing::Level::INFO, "log-extra-gpu-copystat-memory-heap-slots-elsewhere-elsewhere-in-looks",
        {
            "elsewhere" => (elsewhere).to_string(),
            "looks" => (looks).to_string(),
            "passes" => (passes).to_string(),
            "value1" => format!("{:.3}", elsewhere as f64 / passes.max(1) as f64),
            "value2" => (HEAP_ELSEWHERE_SLOTS.lock().unwrap_or_else(|e| e.into_inner()).len()).to_string(),
            "value3" => (HEAP_VIEWS_STILL_ELSEWHERE.load(Relaxed)).to_string(),
            "value4" => (HEAP_ELSEWHERE_OUTSIDE.load(Relaxed)).to_string(),
            "value5" => (named[0]).to_string(),
            "value6" => (named[1]).to_string(),
            "value7" => (named[2]).to_string(),
            "value8" => (named[3]).to_string(),
            "value9" => (named[4]).to_string(),
            "value10" => (named[5]).to_string(),
            "value11" => (named[6]).to_string(),
            "value12" => (named[7]).to_string(),
            "value13" => (elsewhere.saturating_sub(named.iter().sum())).to_string(),
            "value14" => (HEAP_MADE_AGAIN_NULL.load(Relaxed)).to_string(),
        },
    );
    let [taken, not_made, below, below_unsized, above] = crate::shadow::window_trim();
    let mb = |v: u64| v as f64 / (1 << 20) as f64;
    victory_i18n::log!(tracing::Level::INFO, "log-extra-gpu-copystat-memory-windows-cut-nearer-taken-asks-of",
        {
            "taken" => (taken).to_string(),
            "value1" => format!("{:.0}", mb(not_made)),
            "value2" => format!("{:.0}", mb(below)),
            "value3" => format!("{:.0}", mb(below_unsized)),
            "value4" => format!("{:.0}", mb(above)),
        },
    );
}

/// Microseconds since the first call.
fn now_us() -> u64 {
    static EPOCH: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    EPOCH.get_or_init(std::time::Instant::now).elapsed().as_micros() as u64
}

/// When the last frame was presented and when the last submission returned
/// ([`now_us`]), and whether a list call and a submission followed that
/// present yet.
static PRESENTED_AT: AtomicU64 = AtomicU64::new(0);
static SUBMITTED_AT: AtomicU64 = AtomicU64::new(0);
static RECORDED_SINCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
static SUBMITTED_SINCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// What a thread that submits did between its submissions and in them
/// (microseconds; list calls in nanoseconds).
#[derive(Default, Clone, Copy)]
struct Submitter {
    submissions: u64,
    /// From a submission's return to the next one's call: wall time, of it
    /// the thread running (user, kernel), and inside our list calls.
    between: u64,
    between_user: u64,
    between_kernel: u64,
    between_ours: u64,
    /// Waiting for the submission lock; running inside submissions.
    lock: u64,
    inside_user: u64,
    inside_kernel: u64,
}

/// By thread: the submitting threads, and list-call time (nanoseconds,
/// calls) of every recording thread.
static SUBMITTERS: Mutex<Vec<(u32, Submitter)>> = Mutex::new(Vec::new());
static RECORDERS: Mutex<Vec<(u32, u64, u64)>> = Mutex::new(Vec::new());

thread_local! {
    /// This thread's last submission: when it returned ([`now_us`]) and the
    /// thread's processor time then (user, kernel).
    static LEFT: std::cell::Cell<Option<(u64, u64, u64)>> = const { std::cell::Cell::new(None) };
    /// The thread's processor time when its running submission was called.
    static ENTERED: std::cell::Cell<(u64, u64)> = const { std::cell::Cell::new((0, 0)) };
    /// List-call nanoseconds of this thread since its last submission.
    static OURS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// List-call time not yet added to `RECORDERS` (nanoseconds, calls).
    static UNSENT: std::cell::Cell<(u64, u64)> = const { std::cell::Cell::new((0, 0)) };
}

fn thread_id() -> u32 {
    // SAFETY: a plain query.
    unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() }
}

fn micros(t: windows_sys::Win32::Foundation::FILETIME) -> u64 {
    (u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime)) / 10
}

/// This thread's processor time so far (user, kernel), in microseconds.
fn thread_times() -> (u64, u64) {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};
    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: our own thread and four valid out pointers.
    unsafe { GetThreadTimes(GetCurrentThread(), &mut created, &mut exited, &mut kernel, &mut user) };
    (micros(user), micros(kernel))
}

/// The process's processor time so far (user, kernel), in microseconds.
fn process_times() -> (u64, u64) {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: our own process and four valid out pointers.
    unsafe { GetProcessTimes(GetCurrentProcess(), &mut created, &mut exited, &mut kernel, &mut user) };
    (micros(user), micros(kernel))
}

fn submitter(all: &mut Vec<(u32, Submitter)>, id: u32) -> &mut Submitter {
    let at = match all.iter().position(|s| s.0 == id) {
        Some(at) => at,
        None => {
            all.push((id, Submitter::default()));
            all.len() - 1
        }
    };
    &mut all[at].1
}

/// Whether list calls are counted by the method that made them
/// (`VICTORY_CALL_STATS=1`; off by default): in the open world the title's
/// recording threads spend ~100 ms a frame each in some 79,000 list calls
/// (~10 us each, run f-dl1), and which methods those are was not known.
fn call_stats_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_CALL_STATS").is_some_and(|v| v == "1"))
}

/// [`by_method`]'s counts of all threads: method, calls, nanoseconds.
static BY_METHOD: Mutex<Vec<(&'static str, u64, u64)>> = Mutex::new(Vec::new());

thread_local! {
    /// This thread's counts since it last gave them to [`BY_METHOD`], and
    /// how many calls that is.
    static MINE: std::cell::RefCell<(u32, Vec<(&'static str, u64, u64)>)> = const { std::cell::RefCell::new((0, Vec::new())) };
}

/// A list call of `method` that began at `started` has returned
/// ([`call_stats_on`]). Counted on the thread and given to the others' every
/// 1,024 calls, so the count adds no lock of its own to each call.
pub(crate) fn by_method(method: &'static str, started: std::time::Instant) {
    if !call_stats_on() {
        return;
    }
    let ns = started.elapsed().as_nanos() as u64;
    MINE.with(|mine| {
        let mut mine = mine.borrow_mut();
        let (calls, counts) = &mut *mine;
        match counts.iter_mut().find(|c| std::ptr::eq(c.0, method)) {
            Some(c) => {
                c.1 += 1;
                c.2 += ns;
            }
            None => counts.push((method, 1, ns)),
        }
        *calls += 1;
        if *calls >= 1024 {
            *calls = 0;
            let mut all = BY_METHOD.lock().unwrap_or_else(|e| e.into_inner());
            for (m, n, t) in counts.drain(..) {
                match all.iter_mut().find(|c| c.0 == m) {
                    Some(c) => {
                        c.1 += n;
                        c.2 += t;
                    }
                    None => all.push((m, n, t)),
                }
            }
        }
    });
}

/// With [`call_stats_on`]: now, the start of a call's first stage
/// ([`stage`]).
pub(crate) fn stage_mark() -> Option<std::time::Instant> {
    call_stats_on().then(std::time::Instant::now)
}

/// With [`call_stats_on`]: the time since `mark` is counted as `stage` (as a
/// method of [`by_method`]), and the next stage begins now.
pub(crate) fn stage(stage: &'static str, mark: &mut Option<std::time::Instant>) {
    if let Some(at) = *mark {
        by_method(stage, at);
        *mark = Some(std::time::Instant::now());
    }
}

/// `victory_gpu::list::state::draw_indexed::{{closure}}` as `draw_indexed`.
fn method_name(full: &str) -> &str {
    let full = full.split('<').next().unwrap_or(full);
    let full = full.trim_end_matches("::{{closure}}");
    full.rsplit("::").next().unwrap_or(full)
}

#[cfg(test)]
mod method_name_tests {
    #[test]
    fn a_closure_type_name_is_cut_to_its_method() {
        assert_eq!(super::method_name("victory_gpu::list::state::draw_indexed::{{closure}}"), "draw_indexed");
        assert_eq!(super::method_name("victory_gpu::list::with_binding<victory_gpu::list::state::topology::{{closure}}>::{{closure}}"), "with_binding");
        assert_eq!(super::method_name("execute_indirect"), "execute_indirect");
    }
}

/// A list call on this thread that began at `started` has returned.
pub(crate) fn recorded(started: std::time::Instant) {
    let took = started.elapsed();
    let ns = took.as_nanos() as u64;
    crate::timeline::called(took);
    add(C::RecordCalls, 1);
    add(C::RecordNs, ns);
    if !RECORDED_SINCE.load(Relaxed) && !RECORDED_SINCE.swap(true, Relaxed) {
        let began = now_us().saturating_sub(ns / 1000);
        add(C::UntilRecordUs, began.saturating_sub(PRESENTED_AT.load(Relaxed)));
    }
    OURS.with(|o| o.set(o.get() + ns));
    let (unsent, calls) = UNSENT.with(|u| u.get());
    let (unsent, calls) = (unsent + ns, calls + 1);
    // By thread, a couple of milliseconds at a time.
    if unsent < 2_000_000 {
        UNSENT.with(|u| u.set((unsent, calls)));
        return;
    }
    UNSENT.with(|u| u.set((0, 0)));
    let id = thread_id();
    let mut all = RECORDERS.lock().unwrap_or_else(|e| e.into_inner());
    match all.iter_mut().find(|r| r.0 == id) {
        Some(r) => (r.1, r.2) = (r.1 + unsent, r.2 + calls),
        None => all.push((id, unsent, calls)),
    }
}

/// A submission is called on this thread (before it waits for the
/// submission lock).
pub(crate) fn submission_begins() {
    let now = now_us();
    INSIDE.fetch_add(1, Relaxed);
    if !SUBMITTED_SINCE.load(Relaxed) && !SUBMITTED_SINCE.swap(true, Relaxed) {
        add(C::UntilSubmitUs, now.saturating_sub(PRESENTED_AT.load(Relaxed)));
    }
    let (user, kernel) = thread_times();
    ENTERED.with(|e| e.set((user, kernel)));
    let ours = OURS.with(|o| o.replace(0));
    if let Some((left, u, k)) = LEFT.with(|l| l.get()) {
        let mut all = SUBMITTERS.lock().unwrap_or_else(|e| e.into_inner());
        let s = submitter(&mut all, thread_id());
        s.between += now.saturating_sub(left);
        s.between_user += user.saturating_sub(u);
        s.between_kernel += kernel.saturating_sub(k);
        s.between_ours += ours;
    }
}

/// The submission returns; it waited `lock` microseconds for the
/// submission lock.
pub(crate) fn submission_ends(lock: u64) {
    let now = now_us();
    INSIDE.fetch_sub(1, Relaxed);
    SUBMITTED_AT.store(now, Relaxed);
    let (user, kernel) = thread_times();
    let (u, k) = ENTERED.with(|e| e.get());
    LEFT.with(|l| l.set(Some((now, user, kernel))));
    OURS.with(|o| o.set(0));
    let mut all = SUBMITTERS.lock().unwrap_or_else(|e| e.into_inner());
    let s = submitter(&mut all, thread_id());
    s.submissions += 1;
    s.lock += lock;
    s.inside_user += user.saturating_sub(u);
    s.inside_kernel += kernel.saturating_sub(k);
}

/// The submissions being prepared now.
static INSIDE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// What the frame is at, for the sampling profiler (`VICTORY_PROFILE`): 3
/// in a submission, else 0 after a present until the first list call, 1 until
/// the first submission, 2 behind it.
pub(crate) fn phase() -> u32 {
    if INSIDE.load(Relaxed) > 0 {
        3
    } else if SUBMITTED_SINCE.load(Relaxed) {
        2
    } else {
        u32::from(RECORDED_SINCE.load(Relaxed))
    }
}

/// The title calls its present (before our own copy to the window runs).
pub(crate) fn present_begins() {
    add(C::TailUs, now_us().saturating_sub(SUBMITTED_AT.load(Relaxed)));
}

/// A frame was presented.
pub(crate) fn presented() {
    add(C::Frames, 1);
    PRESENTED_AT.store(now_us(), Relaxed);
    RECORDED_SINCE.store(false, Relaxed);
    SUBMITTED_SINCE.store(false, Relaxed);
}

fn page_faults() -> u64 {
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut c = PROCESS_MEMORY_COUNTERS {
        cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    // SAFETY: our own process and a sized structure.
    unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
    u64::from(c.PageFaultCount)
}

/// Logs the counters per frame, and the ranges that took most bytes. The
/// counters run from line to line, so they are divided by the frames
/// presented since the last line, not by `frames` (the frames of the last
/// second or more: a 4 s frame after an unlogged 4 s frame showed two
/// frames' counts as one's).
pub(crate) fn log(frames: f64) {
    let counted = taken(C::Frames as usize);
    let frames = if counted > 0 { counted as f64 } else { frames };
    static FAULTS: AtomicU64 = AtomicU64::new(0);
    let faults = page_faults();
    let faults = faults - FAULTS.swap(faults, Relaxed).min(faults);
    let c: Vec<f64> = (0..COUNTERS).map(|i| taken(i) as f64 / frames).collect();
    let mb = |v: f64| v / 1e6;
    let ms = |v: f64| v / 1e3;
    victory_i18n::log!(tracing::Level::INFO, "log-extra-gpu-copystat-copies-per-frame-1-submissions-0-title",
        {
            "value1" => format!("{:.1}", c[C::Submissions as usize]),
            "value2" => format!("{:.0}", c[C::Copies as usize]),
            "value3" => format!("{:.1}", mb(c[C::CopyBytes as usize])),
            "value4" => format!("{:.0}", c[C::Refreshes as usize]),
            "value5" => format!("{:.1}", mb(c[C::RefreshBytes as usize])),
            "value6" => format!("{:.0}", c[C::Skipped as usize]),
            "value7" => format!("{:.1}", mb(c[C::SkippedBytes as usize])),
            "value8" => format!("{:.0}", c[C::Runs as usize]),
            "value9" => format!("{:.1}", ms(c[C::RunUs as usize])),
            "value10" => format!("{:.0}", c[C::Queries as usize]),
            "value11" => format!("{:.2}", ms(c[C::QueryUs as usize])),
            "value12" => format!("{:.2}", ms(c[C::MoveUs as usize])),
            "value13" => format!("{:.2}", mb(c[C::Unmapped as usize])),
            "value14" => format!("{:.0}", faults as f64 / frames),
            "value15" => format!("{:.0}", c[C::Watches as usize]),
            "value16" => format!("{:.2}", ms(c[C::WatchUs as usize])),
            "value17" => format!("{:.1}", mb(c[C::Checked as usize])),
            "value18" => format!("{:.1}", mb(c[C::Unchanged as usize])),
            "value19" => format!("{:.1}", c[C::Fallbacks as usize]),
            "value20" => format!("{:.0}", c[C::GuardFaults as usize]),
            "value21" => format!("{:.1}", mb(c[C::TexWatched as usize])),
            "value22" => format!("{:.1}", mb(c[C::TexHashed as usize])),
            "value23" => format!("{:.1}", mb(c[C::TexChanged as usize])),
            "value24" => format!("{:.1}", c[C::TexHot as usize]),
        },
    );
    victory_i18n::log!(tracing::Level::INFO, "log-extra-gpu-copystat-recording-per-frame-frames-0-frames-0",
        {
            "frames" => format!("{:.0}", frames),
            "value1" => format!("{:.0}", c[C::RecordCalls as usize]),
            "value2" => format!("{:.1}", c[C::RecordNs as usize] / 1e6),
            "value3" => format!("{:.1}", ms(c[C::PipelineWaitUs as usize])),
            "value4" => format!("{:.0}", c[C::DynamicAsked as usize]),
            "value5" => format!("{:.0}", c[C::DynamicRefused as usize]),
            "value6" => format!("{:.1}", c[C::DynamicNs as usize] / 1e6),
            "value7" => format!("{:.1}", c[C::NoteNs as usize] / 1e6),
            "value8" => format!("{:.0}", c[C::GpuWrites as usize]),
            "value9" => format!("{:.1}", c[C::BackSubmissions as usize]),
            "value10" => format!("{:.1}", ms(c[C::SnapshotUs as usize])),
            "value11" => format!("{:.1}", mb(c[C::BackCompared as usize])),
            "value12" => format!("{:.1}", ms(c[C::SparseUs as usize])),
            "value13" => format!("{:.1}", ms(c[C::GuardUs as usize])),
            "value14" => format!("{:.1}", mb(c[C::WholeBytes as usize])),
            "value15" => format!("{:.1}", c[C::PaceWaits as usize]),
            "value16" => format!("{:.1}", ms(c[C::PaceUs as usize])),
            "value17" => format!("{:.0}", c[C::GpuWritesLeftOut as usize]),
            "value18" => format!("{:.1}", mb(c[C::GpuWritesLeftOutBytes as usize])),
        },
    );
    let [together, written, mapped] =
        [0, 1, 2].map(|n| crate::watch::ALIASES[n].load(std::sync::atomic::Ordering::Relaxed));
    victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-guards-over-several-views-of-a-page",
        {
            "together" => (together).to_string(),
            "written" => (written).to_string(),
            "mapped" => (mapped).to_string(),
        },
    );
    victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-waits-for-the-write-trackers-locks-per", {"value1" => (crate::watch::lock_waits(frames)).to_string()});
    let [copies, blocks, opened, stores, unknown, full, stayed, copied_same, records] =
        [0, 1, 2, 3, 4, 5, 6, 7, 8].map(|n| crate::titlewrite::DONE[n].load(std::sync::atomic::Ordering::Relaxed));
    victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-the-title-s-writes-beside-the-guards",
        {
            "copies" => (copies).to_string(),
            "blocks" => (blocks).to_string(),
            "opened" => (opened).to_string(),
            "stores" => (stores).to_string(),
            "unknown" => (unknown).to_string(),
            "full" => (full).to_string(),
            "stayed" => (stayed).to_string(),
            "copied_same" => (copied_same).to_string(),
            "records" => (records).to_string(),
            "value1" => (crate::titlewrite::busiest()).to_string(),
        },
    );
    // Where the wall clock of a frame goes: the phases of a frame, the
    // processor time of the whole process, and what each submitting and
    // recording thread did.
    static CPU: Mutex<(u64, u64)> = Mutex::new((0, 0));
    let (user, kernel) = process_times();
    let (user, kernel) = {
        let mut last = CPU.lock().unwrap_or_else(|e| e.into_inner());
        let spent = (user.saturating_sub(last.0), kernel.saturating_sub(last.1));
        *last = (user, kernel);
        (spent.0 as f64 / 1e3 / frames, spent.1 as f64 / 1e3 / frames)
    };
    victory_i18n::log!(tracing::Level::INFO, "log-extra-gpu-copystat-frame-account-per-frame-after-a-present",
        {
            "value1" => format!("{:.1}", ms(c[C::UntilRecordUs as usize])),
            "value2" => format!("{:.1}", ms(c[C::UntilSubmitUs as usize])),
            "value3" => format!("{:.1}", ms(c[C::TailUs as usize])),
            "value4" => format!("{:.1}", c[C::ResetNs as usize] / 1e6),
            "user" => format!("{:.0}", user),
            "kernel" => format!("{:.0}", kernel),
            "value5" => format!("{:.1}", ms(c[C::BackScanUs as usize])),
            "value6" => format!("{:.0}", c[C::BackDiffer as usize]),
            "value7" => format!("{:.1}", ms(c[C::BackSyncUs as usize])),
            "value8" => format!("{:.0}", c[C::TexUploads as usize]),
            "value9" => format!("{:.0}", c[C::TexSkipped as usize]),
            "value10" => format!("{:.1}", c[C::Forced as usize]),
            "value11" => format!("{:.0}", c[C::WaitChecks as usize]),
            "value12" => format!("{:.1}", c[C::WaitCheckNs as usize] / 1e6),
            "value13" => format!("{:.0}", c[C::HostLists as usize]),
            "value14" => format!("{:.1}", c[C::HostListNs as usize] / 1e6),
            "value15" => format!("{:.0}", c[C::PartsTogether as usize]),
        },
    );
    // What is copied whole, largest first: memory nobody tells us about.
    let whole = WHOLE.lock().unwrap_or_else(|e| e.into_inner()).take();
    let mut whole: Vec<_> = whole.into_iter().flatten().collect();
    whole.sort_by_key(|&((_, len), (n, _))| std::cmp::Reverse(len as u64 * n));
    victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-copied-whole-memory-not-watched-1-ms",
        {
            "value1" => format!("{:.1}", ms(c[C::WholeUs as usize])),
            "value2" => (whole.len()).to_string(),
        },
    );
    for ((src, len), (n, us)) in whole.into_iter().take(6) {
        victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-copied-whole-from-src-x-len-x",
            {
                "src" => format!("{:#x}", src),
                "len" => format!("{:#x}", len),
                "value1" => format!("{:.1}", n as f64 / frames),
                "value2" => format!("{:.2}", (len as u64 * n) as f64 / 1e6 / frames),
                "value3" => format!("{:.2}", us as f64 / 1e3 / frames),
            },
        );
    }
    // The waiting for the card: many short waits or a few long ones, how
    // much of it is for submissions the title gets nothing back from, and
    // the longest one.
    let longest = std::mem::take(&mut *LONGEST.lock().unwrap_or_else(|e| e.into_inner()));
    victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-waiting-for-the-card-per-frame-1",
        {
            "value1" => format!("{:.1}", c[C::CardUnder2 as usize]),
            "value2" => format!("{:.1}", ms(c[C::CardUnder2Us as usize])),
            "value3" => format!("{:.1}", c[C::Card2To8 as usize]),
            "value4" => format!("{:.1}", ms(c[C::Card2To8Us as usize])),
            "value5" => format!("{:.1}", c[C::Card8To32 as usize]),
            "value6" => format!("{:.1}", ms(c[C::Card8To32Us as usize])),
            "value7" => format!("{:.1}", c[C::CardOver32 as usize]),
            "value8" => format!("{:.1}", ms(c[C::CardOver32Us as usize])),
            "value9" => format!("{:.1}", c[C::NothingBack as usize]),
            "value10" => format!("{:.1}", ms(c[C::NothingBackUs as usize])),
            "value11" => format!("{:.1}", longest.0 as f64 / 1e3),
            "value12" => (longest.1).to_string(),
        },
    );
    let by = WAITS_BY_WORK.lock().unwrap_or_else(|e| e.into_inner()).take();
    let mut by: Vec<_> = by.into_iter().flatten().collect();
    by.sort_by_key(|&(_, (_, us))| std::cmp::Reverse(us));
    for (what, (n, us)) in by.into_iter().take(12) {
        victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-the-card-s-time-by-what-ran",
            {
                "value1" => format!("{:.1}", us as f64 / 1e3 / frames),
                "value2" => format!("{:.1}", n as f64 / frames),
                "value3" => (what.chars().take(700).collect::<String>()).to_string(),
            },
        );
    }
    let by = COMMANDS_BY_WORK.lock().unwrap_or_else(|e| e.into_inner()).take();
    let mut by: Vec<_> = by.into_iter().flatten().collect();
    by.sort_by_key(|&(_, (_, us, _))| std::cmp::Reverse(us));
    // All of them together, and by their first word: the forty lines below
    // are the heaviest only (100 of 226 ms waited in run 102), and what the
    // commands do not account for is the layer's own lists (the card
    // copies' passes, preludes) and the waits themselves.
    if !by.is_empty() {
        let mut kinds: Vec<(String, u64, u64)> = Vec::new();
        for (what, (n, us, _)) in &by {
            let word = what.split(' ').next().unwrap_or("").to_owned();
            match kinds.iter_mut().find(|k| k.0 == word) {
                Some(k) => (k.1, k.2) = (k.1 + n, k.2 + us),
                None => kinds.push((word, *n, *us)),
            }
        }
        kinds.sort_by_key(|k| std::cmp::Reverse(k.2));
        let all: u64 = kinds.iter().map(|k| k.2).sum();
        let text: Vec<String> =
            kinds.iter().map(|(word, n, us)| format!("{word} {:.1} ms in {:.0}", *us as f64 / 1e3 / frames, *n as f64 / frames)).collect();
        victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-the-card-s-time-by-command-timing",
            {
                "value1" => (by.len()).to_string(),
                "value2" => format!("{:.1}", all as f64 / 1e3 / frames),
                "value3" => (text.join(", ")).to_string(),
            },
        );
    }
    let mut sizes = COMMAND_SIZES.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default();
    for (i, (what, (n, us, longest))) in by.into_iter().take(40).enumerate() {
        victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-the-card-s-time-by-command-timing-2",
            {
                "value1" => format!("{:.2}", us as f64 / 1e3 / frames),
                "value2" => format!("{:.1}", n as f64 / frames),
                "value3" => format!("{:.2}", longest as f64 / 1e3),
                "what" => (what).to_string(),
            },
        );
        // The sizes of the ten heaviest: is one pass heavy for its size, or
        // asked for more groups than the others?
        let Some(by_size) = sizes.remove(&what).filter(|_| i < 10) else {
            continue;
        };
        let mut by_size: Vec<_> = by_size.into_iter().collect();
        by_size.sort_by_key(|&(_, (_, us))| std::cmp::Reverse(us));
        let text: Vec<String> = by_size
            .iter()
            .take(6)
            .map(|(size, (n, us))| {
                format!("{size}: {:.1}x {:.2} ms", *n as f64 / frames, *us as f64 / 1e3 / frames)
            })
            .collect();
        victory_i18n::log!(tracing::Level::INFO, "log-extra-gpu-copystat-by-size-sizes",
            {
                "value1" => (by_size.len()).to_string(),
                "value2" => (text.join(", ")).to_string(),
            },
        );
    }
    victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-waits-for-every-earlier-shader-write-per",
        {
            "value1" => format!("{:.0}", c[C::WaitsForGroups as usize]),
            "value2" => format!("{:.0}", c[C::WaitsForBuffers as usize]),
            "value3" => format!("{:.0}", c[C::IndirectBounded as usize]),
            "value4" => format!("{:.0}", c[C::BatchArgsWritten as usize]),
            "value5" => format!("{:.0}", c[C::WaitsQuiet as usize]),
            "value6" => (barrier_test()).to_string(),
        },
    );
    victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-the-title-s-barrier-group-calls-per",
        {
            "value1" => format!("{:.0}", c[C::GroupsEndWrites as usize]),
            "value2" => format!("{:.0}", c[C::GroupsBeginWrites as usize]),
            "value3" => format!("{:.0}", c[C::GroupsOther as usize]),
        },
    );
    victory_i18n::log!(tracing::Level::INFO, "log-extra-gpu-copystat-root-views-per-frame-0-bound-as",
        {
            "value1" => format!("{:.0}", c[C::RootSameHit as usize]),
            "value2" => format!("{:.0}", c[C::RootSameMiss as usize]),
        },
    );
    victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-root-srv-tables-per-frame-0-bytes",
        {
            "value1" => format!("{:.0}", c[C::RootTailAsked as usize]),
            "value2" => format!("{:.0}", c[C::RootTailCovered as usize]),
        },
    );
    victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-table-entries-not-made-afresh-per-frame",
        {
            "value1" => format!("{:.0}", c[C::TableEntries as usize]),
            "value2" => format!("{:.0}", c[C::TableEntriesSame as usize]),
        },
    );
    victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-tables-with-no-room-that-read-the",
        {
            "value1" => format!("{:.0}", c[C::FreshSameUsed as usize]),
            "value2" => format!("{:.0}", c[C::FreshSameUsedSlots as usize]),
        },
    );
    let barriers = GROUP_BARRIERS.lock().unwrap_or_else(|e| e.into_inner()).take();
    let mut barriers: Vec<_> = barriers.into_iter().flatten().collect();
    barriers.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
    for ((kind, [sync_before, sync_after, before, after]), n) in barriers.into_iter().take(24) {
        victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-barriers-in-groups-1-a-frame-of",
            {
                "value1" => format!("{:.1}", n as f64 / frames),
                "kind" => (kind).to_string(),
                "sync_before" => format!("{:#x}", sync_before),
                "sync_after" => format!("{:#x}", sync_after),
                "before" => format!("{:#x}", before),
                "after" => format!("{:#x}", after),
            },
        );
    }
    barrier_next();
    // What is compared after submissions, largest first, and how much of
    // it shaders had written.
    let compared = COMPARED.lock().unwrap_or_else(|e| e.into_inner()).take();
    let mut compared: Vec<_> = compared.into_iter().flatten().collect();
    compared.sort_by_key(|&((_, len), (n, _))| std::cmp::Reverse(len as u64 * n));
    victory_i18n::log!(tracing::Level::INFO, "log-extra-gpu-copystat-compared-after-submissions-ranges-the-largest-follow", {"value1" => (compared.len()).to_string()});
    for ((src, len), (n, written)) in compared.into_iter().take(8) {
        victory_i18n::log!(tracing::Level::INFO, "log-extra-gpu-copystat-compared-src-x-len-x-1-x",
            {
                "src" => format!("{:#x}", src),
                "len" => format!("{:#x}", len),
                "value1" => format!("{:.1}", n as f64 / frames),
                "value2" => format!("{:.2}", (len as u64 * n) as f64 / 1e6 / frames),
                "value3" => format!("{:.3}", written as f64 / 1e6 / frames),
            },
        );
    }
    let mut submitters = std::mem::take(&mut *SUBMITTERS.lock().unwrap_or_else(|e| e.into_inner()));
    submitters.sort_by_key(|s| std::cmp::Reverse(s.1.submissions));
    for (id, s) in submitters.into_iter().take(4) {
        let per = |v: u64| v as f64 / 1e3 / frames;
        victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-thread-id-submitted-1-x-frame-between",
            {
                "id" => (id).to_string(),
                "value1" => format!("{:.1}", s.submissions as f64 / frames),
                "value2" => format!("{:.1}", per(s.between)),
                "value3" => format!("{:.1}", per(s.between_user)),
                "value4" => format!("{:.1}", per(s.between_kernel)),
                "value5" => format!("{:.1}", s.between_ours as f64 / 1e6 / frames),
                "value6" => format!("{:.1}", per(s.inside_user)),
                "value7" => format!("{:.1}", per(s.inside_kernel)),
                "value8" => format!("{:.1}", per(s.lock)),
            },
        );
    }
    let mut recorders = std::mem::take(&mut *RECORDERS.lock().unwrap_or_else(|e| e.into_inner()));
    recorders.sort_by_key(|r| std::cmp::Reverse(r.1));
    let busiest: Vec<String> = recorders
        .iter()
        .take(6)
        .map(|r| format!("thread {} {:.0} ms in {:.0} calls", r.0, r.1 as f64 / 1e6 / frames, r.2 as f64 / frames))
        .collect();
    victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-list-calls-by-thread-threads",
        {
            "value1" => (recorders.len()).to_string(),
            "value2" => (busiest.join(", ")).to_string(),
        },
    );
    if call_stats_on() {
        let mut all = std::mem::take(&mut *BY_METHOD.lock().unwrap_or_else(|e| e.into_inner()));
        all.sort_by_key(|c| std::cmp::Reverse(c.2));
        let top: Vec<String> = all
            .iter()
            .take(26)
            .map(|&(m, n, t)| {
                format!(
                    "{} {:.0}/frame {:.1} us {:.1} ms",
                    method_name(m),
                    n as f64 / frames,
                    t as f64 / 1e3 / n.max(1) as f64,
                    t as f64 / 1e6 / frames
                )
            })
            .collect();
        victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-list-calls-by-method-all-threads-victory", {"value1" => (top.join(", ")).to_string()});
    }
    log_memory();
    let ranges = RANGES.lock().unwrap_or_else(|e| e.into_inner()).take();
    let mut ranges: Vec<_> = ranges.into_iter().flatten().collect();
    ranges.sort_by_key(|&(_, (_, bytes, _, _))| std::cmp::Reverse(bytes));
    for ((src, len), (n, bytes, us, _)) in ranges.into_iter().take(10) {
        use windows_sys::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, VirtualQuery};
        // SAFETY: plain data filled in by the query.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: a valid out pointer of the right size.
        unsafe { VirtualQuery(src as *const _, &mut info, size_of_val(&info)) };
        let kind = info.Type;
        victory_i18n::log!(tracing::Level::INFO, "log-gpu-copystat-copied-from-src-x-len-x-memory",
            {
                "src" => format!("{:#x}", src),
                "len" => format!("{:#x}", len),
                "kind" => format!("{:#x}", kind),
                "value1" => format!("{:.1}", n as f64 / frames),
                "value2" => format!("{:.2}", bytes as f64 / 1e6 / frames),
                "value3" => format!("{:.2}", us as f64 / 1e3 / frames),
            },
        );
    }
}

#[cfg(test)]
mod memory_map_tests {
    use super::format_biggest_groups;
    use std::collections::HashMap;

    /// One allocation of `kind`, `whole` bytes wide, holding `committed`
    /// bytes of which `in_memory` are in the PC's memory: `by_allocation`,
    /// `whole` and `present_by_base` as `log_memory_map` builds them.
    type World = (
        HashMap<usize, (usize, u64)>,
        HashMap<usize, usize>,
        HashMap<usize, u64>,
    );

    fn add(
        world: &mut World,
        base: usize,
        (kind, whole, committed, in_memory): (usize, usize, u64, u64),
    ) {
        world.0.insert(base, (kind, committed));
        world.1.insert(base, whole);
        world.2.insert(base, in_memory);
    }

    /// The card's own blocks: `DEFAULT`, 64 MB whole and committed, and
    /// nothing of them in the PC's memory.
    #[test]
    fn vram_blocks_show_nothing_in_memory() {
        let mut world = World::default();
        add(&mut world, 0x1000, (5, 64 << 20, 64 << 20, 0));
        let (total, biggest) = format_biggest_groups(&world.0, &world.1, &world.2, 20);
        assert_eq!(total, 1);
        assert_eq!(biggest.join("; "), "1 of 64.00 MB write-combined: 64 MB (0 MB in memory)");
    }

    /// A group made of card memory and of a staging buffer in RAM says how
    /// much of it is really here.
    #[test]
    fn a_group_says_what_of_it_is_in_memory() {
        let mut world = World::default();
        add(&mut world, 0x1000, (5, 64 << 20, 64 << 20, 0));
        add(&mut world, 0x2000, (5, 64 << 20, 64 << 20, 64 << 20));
        let (total, biggest) = format_biggest_groups(&world.0, &world.1, &world.2, 20);
        assert_eq!(total, 1);
        assert_eq!(biggest.join("; "), "2 of 64.00 MB write-combined: 128 MB (64 MB in memory)");
    }

    /// A 32 MB arena with holes, groups of the other private kind, and the
    /// order and the limit the line prints them in.
    #[test]
    fn biggest_are_first_and_equal_sizes_keep_the_same_order() {
        let mut world = World::default();
        // An arena the driver keeps with 4 MB of it uncommitted.
        add(&mut world, 0x3000, (5, 32 << 20, 28 << 20, 28 << 20));
        // Other private allocations: the same 32 MB, and a bigger one.
        add(&mut world, 0x4000, (6, 32 << 20, 20 << 20, 20 << 20));
        add(&mut world, 0x5000, (6, 1 << 30, 40 << 20, 40 << 20));
        // A staging block made and not written yet.
        add(&mut world, 0x6000, (5, 64 << 20, 20 << 20, 0));
        let (total, biggest) = format_biggest_groups(&world.0, &world.1, &world.2, 2);
        assert_eq!(total, 4);
        assert_eq!(
            biggest.join("; "),
            "1 of 1024.00 MB: 40 MB (40 MB in memory); \
             1 of 32.00 MB write-combined: 28 MB (28 MB in memory)"
        );
        // Equal committed bytes: the write-combined kind comes first, then
        // the sizes, so the same walk prints the same line.
        let (_, all) = format_biggest_groups(&world.0, &world.1, &world.2, 20);
        assert_eq!(
            all.join("; "),
            "1 of 1024.00 MB: 40 MB (40 MB in memory); \
             1 of 32.00 MB write-combined: 28 MB (28 MB in memory); \
             1 of 64.00 MB write-combined: 20 MB (0 MB in memory); \
             1 of 32.00 MB: 20 MB (20 MB in memory)"
        );
    }
}
