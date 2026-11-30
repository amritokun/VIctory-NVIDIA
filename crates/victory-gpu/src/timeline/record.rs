//! What is recorded, and when. Every event goes into one buffer made ahead:
//! a write takes a place in it (one atomic addition) and nothing else, so it
//! can be done anywhere, the handler of write faults included.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

/// What an event is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Kind {
    /// A span of ours.
    Span,
    /// An instantaneous dependency observation; a is the correlation id.
    Point,
    /// A run of list calls: `a` calls, `b` ticks inside them.
    Calls,
    /// A wait on the object `a` (an address, or a handle's value); `b`: the
    /// value of the host's fence it stands for (0: none, [`COPY_QUEUE`]).
    Wait,
    /// The object `a` is signalled or released.
    Wake,
    /// A call of the kernel's that took long; `a` its bytes.
    Kernel,
    /// Lists went to the card: `a` the value signalled behind them, `b` the
    /// place of their timestamps plus one.
    Sent,
    /// A present came back: a frame ends.
    Frame,
    /// The title is told something: `b` is stored at `a` (a fence, or what
    /// a list writes when it has run).
    Told,
    /// The title asked a fence (`a`) for its value and got `b`, again and
    /// again from the beginning to the end.
    Poll,
    /// Where a thread of the title's was: `a` the instruction, the stack
    /// what on its stack may be return addresses.
    Sample,
    /// `VICTORY_WAKE_DIAG`: a wait of 10 ms or more on the handle `a` (`b`:
    /// last error << 32 | result), with the waiting thread's stack. The
    /// handle's value is not proof of which object it was.
    WaitDetail,
    /// `VICTORY_WAKE_DIAG`: a signal of the handle `a` some thread waited on,
    /// its result and last error as in [`Kind::WaitDetail`].
    SignalDetail,
    /// `VICTORY_SAMPLE_REGISTERS`: two integer registers (`a`, `b`) of a
    /// sampled thread, of the same context as its [`Kind::Sample`].
    RegisterSample,
    /// `VICTORY_FENCE_DIAG`: a step of a console fence's set (the lock, the
    /// store, the wake), `a` the fence, `b` named in the event.
    FenceDetail,
    /// `VICTORY_HOST_FENCE_DIAG`: a step of a host fence's signal or wait,
    /// the two words named in the event.
    HostFenceDetail,
}

/// The `b` of a wait for the card's copy queue.
pub(super) const COPY_QUEUE: u64 = u64::MAX;

#[derive(Clone, Copy, Debug)]
pub(super) struct Event {
    pub(super) t0: u64,
    pub(super) t1: u64,
    pub(super) a: u64,
    pub(super) b: u64,
    pub(super) name: &'static str,
    pub(super) thread: u32,
    /// Its place among the stacks, plus one (0: none).
    pub(super) stack: u32,
    pub(super) cpu: u16,
    pub(super) kind: Kind,
}

struct Slot {
    event: std::cell::UnsafeCell<std::mem::MaybeUninit<Event>>,
    written: AtomicBool,
}

/// Events kept, and stacks.
const EVENTS: usize = 1 << 20;
const STACKS: usize = 1 << 16;
/// Return addresses of a stack.
pub(super) const DEPTH: usize = 14;

static ON: AtomicBool = AtomicBool::new(false);
static SLOTS: AtomicPtr<Slot> = AtomicPtr::new(std::ptr::null_mut());
static NEXT: AtomicUsize = AtomicUsize::new(0);
static STACK: AtomicPtr<[usize; DEPTH]> = AtomicPtr::new(std::ptr::null_mut());
static NEXT_STACK: AtomicUsize = AtomicUsize::new(0);

/// [`ticks`] per second.
pub(super) fn frequency() -> u64 {
    static TICKS: OnceLock<u64> = OnceLock::new();
    *TICKS.get_or_init(|| {
        let mut ticks = 0;
        // SAFETY: a valid out pointer.
        unsafe { windows_sys::Win32::System::Performance::QueryPerformanceFrequency(&mut ticks) };
        ticks.max(1) as u64
    })
}

/// The performance counter: the clock the card's is calibrated against.
pub(crate) fn ticks() -> u64 {
    let mut ticks = 0;
    // SAFETY: a valid out pointer.
    unsafe { windows_sys::Win32::System::Performance::QueryPerformanceCounter(&mut ticks) };
    ticks as u64
}

pub(super) fn micros(ticks: u64) -> u64 {
    ticks.saturating_mul(1_000_000) / frequency()
}

/// Whether events are recorded now.
#[inline(always)]
pub(crate) fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

pub(super) fn thread() -> u32 {
    thread_local!(static ID: Cell<u32> = const { Cell::new(0) });
    ID.with(|id| {
        if id.get() == 0 {
            // SAFETY: a plain query.
            id.set(unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() });
        }
        id.get()
    })
}

/// Records an event of this thread.
pub(super) fn put(kind: Kind, name: &'static str, t: (u64, u64), a: u64, b: u64, stack: u32) {
    put_of(thread(), kind, name, t, a, b, stack);
}

/// Records an event of `thread`.
fn put_of(thread: u32, kind: Kind, name: &'static str, (t0, t1): (u64, u64), a: u64, b: u64, stack: u32) {
    // After `end`, a place would be one of the next recording's.
    if !on() {
        return;
    }
    let slots = SLOTS.load(Ordering::Acquire);
    if slots.is_null() {
        return;
    }
    let at = NEXT.fetch_add(1, Ordering::Relaxed);
    if at >= EVENTS {
        return;
    }
    // SAFETY: a plain query.
    let cpu = unsafe { windows_sys::Win32::System::Threading::GetCurrentProcessorNumber() } as u16;
    let event = Event { t0, t1, a, b, name, thread, stack, cpu, kind };
    // SAFETY: within the buffer, and this place was given to this call alone.
    unsafe {
        let slot = &*slots.add(at);
        (*slot.event.get()).write(event);
        slot.written.store(true, Ordering::Release);
    }
}

/// The caller's stack: its place, plus one.
fn stack() -> u32 {
    if !on() {
        return 0;
    }
    let stacks = STACK.load(Ordering::Acquire);
    if stacks.is_null() {
        return 0;
    }
    let at = NEXT_STACK.fetch_add(1, Ordering::Relaxed);
    if at >= STACKS {
        return 0;
    }
    let mut frames = [0usize; DEPTH];
    // SAFETY: room for `DEPTH` return addresses; the place was given to this
    // call alone.
    unsafe {
        windows_sys::Win32::System::Diagnostics::Debug::RtlCaptureStackBackTrace(
            1,
            DEPTH as u32,
            frames.as_mut_ptr().cast(),
            std::ptr::null_mut(),
        );
        stacks.add(at).write(frames);
    }
    at as u32 + 1
}

/// Shorter spans of ours are not kept (microseconds).
const SHORTEST: u64 = 5;
/// The stack of a wait or a list call this long is kept (microseconds).
const DEEP: u64 = 50;

/// A span of ours: from where it is made until it is dropped.
pub struct Span {
    name: &'static str,
    /// When it began (0: nothing is recorded).
    began: u64,
}

/// A span named `name`.
#[inline(always)]
pub fn span(name: &'static str) -> Span {
    Span {
        name,
        began: if on() { ticks() } else { 0 },
    }
}

impl Span {
    /// The span ends here and another begins.
    #[inline(always)]
    pub fn next(&mut self, name: &'static str) {
        self.close();
        (self.name, self.began) = (name, if on() { ticks() } else { 0 });
    }

    /// The span ends here.
    #[inline(always)]
    pub fn end(self) {}

    fn close(&mut self) {
        let began = std::mem::take(&mut self.began);
        if began != 0 {
            let now = ticks();
            if micros(now - began) >= SHORTEST {
                put(Kind::Span, self.name, (began, now), 0, 0, 0);
            }
        }
    }
}

impl Drop for Span {
    #[inline(always)]
    fn drop(&mut self) {
        if self.began != 0 {
            self.close();
        }
    }
}

/// List calls closer than this (microseconds) are one event.
const RUN_GAP: u64 = 10;

/// A list call of the title's that took `took` has returned.
pub(crate) fn called(took: std::time::Duration) {
    if !on() {
        return;
    }
    let inside = (took.as_nanos() as u64).saturating_mul(frequency()) / 1_000_000_000;
    let t1 = ticks();
    let t0 = t1 - inside;
    thread_local! {
        /// The run under way: from, to, calls, ticks inside them.
        static RUN: Cell<(u64, u64, u64, u64)> = const { Cell::new((0, 0, 0, 0)) };
    }
    RUN.with(|run| {
        let (from, to, calls, sum) = run.get();
        if calls > 0 && micros(t0.saturating_sub(to)) < RUN_GAP {
            run.set((from, t1, calls + 1, sum + inside));
            return;
        }
        if calls > 0 {
            put(Kind::Calls, "list calls", (from, to), calls, sum, 0);
        }
        run.set((t0, t1, 1, inside));
    });
    if micros(inside) >= DEEP {
        put(Kind::Span, "a long list call", (t0, t1), 0, 0, stack());
    }
}

thread_local! {
    /// What the wait this thread makes now stands for ([`card_wait`]).
    static CARD: Cell<u64> = const { Cell::new(0) };
}

/// While it lives, this thread's waits are for the card.
pub(crate) struct CardWait(());

/// This thread's waits are for the card to reach `fence` (`None`: for its
/// copy queue) until what comes back is dropped.
pub(crate) fn card_wait(fence: Option<u64>) -> CardWait {
    CARD.with(|c| c.set(fence.unwrap_or(COPY_QUEUE)));
    CardWait(())
}

impl Drop for CardWait {
    fn drop(&mut self) {
        CARD.with(|c| c.set(0));
    }
}

/// This thread waited on `object` with `name` since `t0`.
pub(super) fn waited(name: &'static str, object: u64, t0: u64) {
    let t1 = ticks();
    let us = micros(t1 - t0);
    if us >= 2 {
        let stack = if us >= DEEP { stack() } else { 0 };
        put(Kind::Wait, name, (t0, t1), object, CARD.with(Cell::get), stack);
    }
}

// The detail switches below add events to a timeline (`VICTORY_TIMELINE`)
// and do nothing without one: each is off unless exactly `1`, and is for the
// 250 ms hangs at a present, where the summary's chain of waits and wakes
// was a guess (a wake is matched to a wait by the handle's value alone).

/// `VICTORY_WAKE_DIAG=1`: the waits of 10 ms or more on one handle, and the
/// signals of a handle some thread waited on, as calls of their own: their
/// result, last error and the calling thread's stack ([`detail`]).
pub(super) fn wake_detail_enabled() -> bool {
    crate::asked_for!("VICTORY_WAKE_DIAG")
}

/// A [`Kind::WaitDetail`] (`signal`: [`Kind::SignalDetail`]) of the call
/// `name` on the handle `object`, from `t0` to `t1`. The handle's value is
/// not proof of which object it was: handles are reused.
pub(super) fn detail(signal: bool, name: &'static str, object: u64, t0: u64, t1: u64, result: u32, error: u32) {
    thread_local! { static BUSY: Cell<bool> = const { Cell::new(false) }; }
    BUSY.with(|busy| {
        // The stack walk may wait itself: that wait is not recorded.
        if busy.replace(true) {
            return;
        }
        let frames = stack();
        let kind = if signal { Kind::SignalDetail } else { Kind::WaitDetail };
        put(kind, name, (t0, t1), object, (u64::from(error) << 32) | u64::from(result), frames);
        busy.set(false);
    });
}

/// At most this many host fence events in a recording; later ones are
/// left out (a warning says so).
const MAX_HOST_FENCE_EVENTS: usize = 30_000;
static HOST_FENCE_EVENTS: AtomicUsize = AtomicUsize::new(0);

/// `VICTORY_HOST_FENCE_DIAG=1`, while a timeline records: the host queue's
/// signals of its fence and the relay's and helper's waits for it, step by
/// step (`host::wait_host_fence`).
pub(crate) fn host_fence_enabled() -> bool {
    on() && HOST_FENCE_EVENTS.load(Ordering::Relaxed) < MAX_HOST_FENCE_EVENTS && crate::asked_for!("VICTORY_HOST_FENCE_DIAG")
}

/// A [`Kind::HostFenceDetail`]; what `first` and `second` are is in `name`.
pub(crate) fn host_fence_event(name: &'static str, time: (u64, u64), first: u64, second: u64) {
    if !on() {
        return;
    }
    let n = HOST_FENCE_EVENTS.fetch_add(1, Ordering::Relaxed);
    if n >= MAX_HOST_FENCE_EVENTS {
        return;
    }
    if n + 1 == MAX_HOST_FENCE_EVENTS {
        tracing::warn!(limit = MAX_HOST_FENCE_EVENTS, "host fence detail limit reached; later events omitted in this window");
    }
    put(Kind::HostFenceDetail, name, time, first, second, 0);
}

/// At most this many console fence sets in a recording.
const MAX_FENCE_OBSERVATIONS: usize = 10_000;
static FENCE_OBSERVATIONS: AtomicUsize = AtomicUsize::new(0);

/// `VICTORY_FENCE_DIAG=1`, while a timeline records: the console fences'
/// sets (`fence::set`), the lock, the store and the wake timed apart.
pub(crate) fn fence_diagnostic_enabled() -> bool {
    on() && FENCE_OBSERVATIONS.load(Ordering::Relaxed) < MAX_FENCE_OBSERVATIONS && crate::asked_for!("VICTORY_FENCE_DIAG")
}

/// One console fence set; times are [`ticks`].
pub(crate) struct FenceObservation {
    pub object: u64,
    pub value_address: u64,
    pub old: u64,
    pub new: u64,
    pub lock: (u64, u64),
    pub store: (u64, u64),
    pub wake: (u64, u64),
}

/// Called after the lock has been dropped and the wake attempted. The old
/// value is an observation, not an atomic exchange or proof against writers
/// which do not take the mutex. All five events share this thread's stack.
pub(crate) fn fence_observation(o: FenceObservation) {
    let number = FENCE_OBSERVATIONS.fetch_add(1, Ordering::Relaxed);
    if number >= MAX_FENCE_OBSERVATIONS {
        return;
    }
    if number + 1 == MAX_FENCE_OBSERVATIONS {
        tracing::warn!(limit = MAX_FENCE_OBSERVATIONS, "fence detail limit reached; later fence sets are not captured in this window");
    }
    let caller = stack();
    put(Kind::FenceDetail, "fence lock / requested", o.lock, o.object, o.new, caller);
    put(Kind::FenceDetail, "fence store / observed old", o.store, o.object, o.old, caller);
    put(Kind::FenceDetail, "fence store / new", o.store, o.object, o.new, caller);
    put(Kind::FenceDetail, "fence value address", o.store, o.object, o.value_address, caller);
    put(Kind::FenceDetail, "fence wake by address", o.wake, o.object, o.value_address, caller);
}

/// `object` is about to be signalled.
pub(super) fn woken(name: &'static str, object: u64) {
    let t = ticks();
    put(Kind::Wake, name, (t, t), object, 0, 0);
}

/// A call of the kernel's on `bytes` began at `t0`.
pub(super) fn kernel(name: &'static str, bytes: u64, t0: u64) {
    let t1 = ticks();
    if micros(t1 - t0) >= 20 {
        put(Kind::Kernel, name, (t0, t1), bytes, 0, 0);
    }
}

/// Lists went to the card between `t0` ([`ticks`]) and now, the value
/// `fence` signalled behind them, with the timestamps at `stamp`;
/// `compute`: a submission of a compute queue of the title's ([`COMPUTE`]).
pub(crate) fn sent(t0: u64, fence: u64, stamp: Option<usize>, compute: bool) {
    if on() {
        let b = stamp.map_or(0, |s| s as u64 + 1) | if compute { COMPUTE } else { 0 };
        put(Kind::Sent, "ExecuteCommandLists", (t0, ticks()), fence, b, 0);
    }
}

/// The bit of a sent event's second word (the timestamps' place plus one)
/// that says it was a submission of a compute queue of the title's.
pub(super) const COMPUTE: u64 = 1 << 63;

/// `value` is being stored at `at`, where the title looks for it.
#[inline(always)]
pub(crate) fn told(name: &'static str, at: usize, value: u64) {
    if on() {
        let t = ticks();
        put(Kind::Told, name, (t, t), at as u64, value, 0);
    }
}

/// The title asked the fence at `at` for its value, which is `value`.
#[inline(always)]
pub(crate) fn polled(at: usize, value: u64) {
    if !on() {
        return;
    }
    thread_local! {
        /// The same answer, again and again: fence, value, from, to.
        static SAME: Cell<(usize, u64, u64, u64)> = const { Cell::new((0, 0, 0, 0)) };
    }
    let t = ticks();
    SAME.with(|same| {
        let (fence, was, from, to) = same.get();
        if (fence, was) == (at, value) && micros(t.saturating_sub(to)) < 1000 {
            same.set((at, value, from, t));
            return;
        }
        if fence != 0 && micros(to.saturating_sub(from)) >= 100 {
            put(Kind::Poll, "asks a fence", (from, to), fence as u64, was, 0);
        }
        same.set((at, value, t, t));
    });
}

/// Threads of the title's that submit or present.
static TITLES: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];

/// This thread is one of the title's that submit: what it does is sampled.
#[inline(always)]
pub(crate) fn title_thread() {
    if !on() {
        return;
    }
    let id = thread();
    for place in &TITLES {
        match place.load(Ordering::Relaxed) {
            there if there == id => return,
            0 if place.compare_exchange(0, id, Ordering::Relaxed, Ordering::Relaxed).is_ok() => return,
            _ => {}
        }
    }
}

/// Looks every quarter of a millisecond where the title's submitting threads
/// are, while the recording goes on: what they do outside our calls (a loop
/// on a value in memory has no event of its own). With
/// `VICTORY_SAMPLE_ALL=1` or `VICTORY_SAMPLE_TIDS_FILE` the other threads
/// are looked at instead ([`sample_all`]).
fn sample() {
    let targets = std::env::var_os("VICTORY_SAMPLE_TIDS_FILE").filter(|v| !v.is_empty());
    if targets.is_some() || crate::asked_for!("VICTORY_SAMPLE_ALL") {
        let registers = targets.is_some() && crate::asked_for!("VICTORY_SAMPLE_REGISTERS");
        sample_all(targets, registers);
        return;
    }
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Diagnostics::Debug::{CONTEXT, CONTEXT_CONTROL_AMD64, GetThreadContext};
    use windows_sys::Win32::System::Threading::{
        OpenThread, ResumeThread, SuspendThread, THREAD_GET_CONTEXT, THREAD_SUSPEND_RESUME,
    };
    /// `GetThreadContext` wants a 16-byte aligned context.
    #[repr(C, align(16))]
    struct Aligned(CONTEXT);
    let mut open: Vec<(u32, *mut std::ffi::c_void)> = Vec::new();
    while on() {
        for place in &TITLES {
            let id = place.load(Ordering::Relaxed);
            if id == 0 {
                continue;
            }
            let thread = match open.iter().find(|o| o.0 == id) {
                Some(o) => o.1,
                None => {
                    // SAFETY: a thread of our own process.
                    let handle = unsafe { OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT, 0, id) };
                    open.push((id, handle));
                    handle
                }
            };
            if thread.is_null() {
                continue;
            }
            let mut words = [0usize; 64];
            // SAFETY: zeroed is a valid CONTEXT; the thread is another one of
            // this process and runs on before anything here allocates or
            // locks; its stack is read from its pointer to the end of that
            // page alone.
            let at = unsafe {
                let mut context = Aligned(std::mem::zeroed());
                context.0.ContextFlags = CONTEXT_CONTROL_AMD64;
                if SuspendThread(thread) == u32::MAX {
                    continue;
                }
                let known = GetThreadContext(thread, &mut context.0) != 0;
                if known {
                    let sp = context.0.Rsp as usize & !7;
                    let n = ((sp | 0xfff) + 1 - sp) / 8;
                    for (i, word) in words.iter_mut().enumerate().take(n) {
                        *word = (sp as *const usize).add(i).read_volatile();
                    }
                }
                ResumeThread(thread);
                if known { context.0.Rip as usize } else { 0 }
            };
            let t = ticks();
            // What lies near the instruction may be a return address; where
            // the instruction is the system's, all of it may tell something.
            let mut frames = [0usize; DEPTH];
            let near = words.iter().copied().filter(|w| *w != 0 && (at >> 40 == 0x7f || w.abs_diff(at) < 0x1000_0000));
            for (frame, word) in frames.iter_mut().zip(near) {
                *frame = word;
            }
            put_of(id, Kind::Sample, "a sample", (t, t), at as u64, 0, keep(frames));
        }
        let until = ticks() + frequency() / 4000;
        while ticks() < until {
            std::hint::spin_loop();
        }
    }
    for (_, handle) in open {
        // SAFETY: opened above.
        unsafe { CloseHandle(handle) };
    }
}

/// Parse decimal thread IDs; duplicate IDs are harmless, invalid input fails closed.
fn target_ids(text: &str) -> Result<Vec<u32>, &'static str> {
    let mut ids = Vec::new();
    for token in text.trim_start_matches('\u{feff}').split(|c: char| c == ',' || c.is_whitespace()).filter(|s| !s.is_empty()) {
        let id = token.parse::<u32>().map_err(|_| "invalid thread id")?;
        if id == 0 {
            return Err("zero thread id");
        }
        if !ids.contains(&id) {
            if ids.len() == 16 {
                return Err("more than 16 thread ids");
            }
            ids.push(id);
        }
    }
    Ok(ids)
}

/// The thread list of `VICTORY_SAMPLE_TIDS_FILE`: at most 4 KiB of text.
fn read_target_ids(path: &std::ffi::OsStr) -> Option<Vec<u32>> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path).ok()?.take(4097).read_to_end(&mut bytes).ok()?;
    if bytes.len() > 4096 {
        return None;
    }
    target_ids(std::str::from_utf8(&bytes).ok()?).ok()
}

/// The threads of this process but `self_id`, at most `most`; and whether
/// there were more.
fn process_threads(self_id: u32, most: usize) -> Option<(Vec<u32>, bool)> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    // SAFETY: plain calls.
    let (pid, snapshot) = unsafe { (GetCurrentProcessId(), CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0)) };
    if snapshot == INVALID_HANDLE_VALUE {
        return None;
    }
    // SAFETY: zeroed is a valid THREADENTRY32.
    let mut entry: THREADENTRY32 = unsafe { std::mem::zeroed() };
    entry.dwSize = size_of::<THREADENTRY32>() as u32;
    let (mut found, mut truncated) = (Vec::with_capacity(most), false);
    // SAFETY: our snapshot and entry, its size set.
    let mut more = unsafe { Thread32First(snapshot, &mut entry) } != 0;
    while more {
        if entry.th32OwnerProcessID == pid && entry.th32ThreadID != self_id {
            if found.len() < most {
                found.push(entry.th32ThreadID);
            } else {
                truncated = true;
            }
        }
        // SAFETY: as above.
        more = unsafe { Thread32Next(snapshot, &mut entry) } != 0;
    }
    // SAFETY: opened above.
    unsafe { CloseHandle(snapshot) };
    Some((found, truncated))
}

/// The sampler of `VICTORY_SAMPLE_ALL=1` and `VICTORY_SAMPLE_TIDS_FILE`:
/// where [`sample`] looks at the title's threads alone, this looks at every
/// thread of the process (re-listed each second), or at the threads named
/// in a file (decimal ids, read again every 250 ms, so they can be written
/// in while the title runs), one thread per step of 2 ms.
///
/// The thread is suspended only for `GetThreadContext`; its stack is read
/// after it runs on (with `ReadProcessMemory`, which fails rather than
/// faults on a page gone), so the words are a guess, not an unwind, and the
/// events say so. `registers` (`VICTORY_SAMPLE_REGISTERS=1`, with a file
/// only) adds the integer registers of the same snapshot.
fn sample_all(targets: Option<std::ffi::OsString>, registers: bool) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Diagnostics::Debug::{
        CONTEXT, CONTEXT_CONTROL_AMD64, CONTEXT_INTEGER_AMD64, GetThreadContext, ReadProcessMemory,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId, GetProcessIdOfThread, OpenThread, ResumeThread,
        SuspendThread, THREAD_GET_CONTEXT, THREAD_QUERY_LIMITED_INFORMATION, THREAD_SUSPEND_RESUME,
    };
    /// `GetThreadContext` wants a 16-byte aligned context.
    #[repr(C, align(16))]
    struct Aligned(CONTEXT);
    const MAX_THREADS: usize = 512;
    // SAFETY: plain calls.
    let (pid, self_id) = unsafe { (GetCurrentProcessId(), GetCurrentThreadId()) };
    let interval = match targets {
        Some(_) => std::time::Duration::from_millis(250),
        None => std::time::Duration::from_secs(1),
    };
    let mut ids: Vec<u32> = Vec::new();
    let mut cursor = 0usize;
    let mut refreshed: Option<std::time::Instant> = None;
    let mut last_bad = false;
    while on() {
        if refreshed.is_none_or(|at| at.elapsed() >= interval) {
            refreshed = Some(std::time::Instant::now());
            if let Some(path) = &targets {
                match read_target_ids(path) {
                    Some(found) => {
                        last_bad = false;
                        let found: Vec<u32> = found.into_iter().filter(|id| *id != self_id).collect();
                        if found != ids {
                            tracing::info!(threads = ?found, "target sampler: selected thread ids changed");
                        }
                        ids = found;
                    }
                    None => {
                        ids.clear();
                        if !last_bad {
                            tracing::warn!("target sampler: thread list unavailable or invalid; no thread sampled");
                        }
                        last_bad = true;
                    }
                }
            } else {
                match process_threads(self_id, MAX_THREADS) {
                    Some((found, truncated)) => {
                        if truncated {
                            tracing::warn!(limit = MAX_THREADS, "all-thread sampler: snapshot truncated");
                        }
                        ids = found;
                    }
                    None => tracing::warn!("all-thread sampler: thread snapshot failed; retrying"),
                }
            }
        }
        if !ids.is_empty() {
            let id = ids[cursor % ids.len()];
            cursor = cursor.wrapping_add(1);
            // SAFETY: a plain call; the handle is checked and closed below.
            let handle =
                unsafe { OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_LIMITED_INFORMATION, 0, id) };
            // SAFETY: an open thread handle (a thread id from a file may name
            // another process's thread: it is let alone).
            if !handle.is_null() && unsafe { GetProcessIdOfThread(handle) } == pid {
                // SAFETY: zeroed is a valid CONTEXT.
                let mut ctx = Aligned(unsafe { std::mem::zeroed() });
                ctx.0.ContextFlags = CONTEXT_CONTROL_AMD64 | if registers { CONTEXT_INTEGER_AMD64 } else { 0 };
                // SAFETY: another thread of this process, held only for its
                // context; nothing here allocates or locks while it is.
                let taken = unsafe {
                    if SuspendThread(handle) == u32::MAX {
                        None
                    } else {
                        let known = GetThreadContext(handle, &mut ctx.0) != 0;
                        let at = ticks();
                        Some((known, at, ResumeThread(handle) != u32::MAX))
                    }
                };
                if let Some((_, _, false)) = taken {
                    tracing::warn!(thread = id, "all-thread sampler: ResumeThread failed");
                }
                if let Some((true, at, true)) = taken {
                    // Read after resume: this is not an unwind and may be stale.
                    let mut words = [0usize; 64];
                    let sp = ctx.0.Rsp as usize & !7;
                    let bytes = ((sp | 0xfff).saturating_add(1).saturating_sub(sp)).min(size_of_val(&words));
                    let mut read = 0usize;
                    // SAFETY: our own process; the call checks the pages and
                    // writes at most `bytes` into `words`.
                    let _ = unsafe {
                        ReadProcessMemory(GetCurrentProcess(), sp as *const _, words.as_mut_ptr().cast(), bytes, &mut read)
                    };
                    let ip = ctx.0.Rip as usize;
                    let mut frames = [0usize; DEPTH];
                    let near = words
                        .iter()
                        .take(read / size_of::<usize>())
                        .copied()
                        .filter(|w| *w != 0 && (ip >> 40 == 0x7f || w.abs_diff(ip) < 0x1000_0000));
                    for (frame, word) in frames.iter_mut().zip(near) {
                        *frame = word;
                    }
                    let label = match targets {
                        Some(_) => "target-thread sample: heuristic stack read after resume",
                        None => "all-thread sample: heuristic stack read after resume",
                    };
                    put_of(id, Kind::Sample, label, (at, at), ip as u64, 0, keep(frames));
                    if registers {
                        // These are one GetThreadContext snapshot, not a memory read.
                        put_of(id, Kind::RegisterSample, "RAX / RBX", (at, at), ctx.0.Rax, ctx.0.Rbx, 0);
                        put_of(id, Kind::RegisterSample, "RCX / RDX", (at, at), ctx.0.Rcx, ctx.0.Rdx, 0);
                        put_of(id, Kind::RegisterSample, "RSP / RFLAGS", (at, at), ctx.0.Rsp, ctx.0.EFlags as u64, 0);
                    }
                }
            }
            if !handle.is_null() {
                // SAFETY: opened above.
                unsafe { CloseHandle(handle) };
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

/// `frames` among the stacks: its place, plus one.
fn keep(frames: [usize; DEPTH]) -> u32 {
    let stacks = STACK.load(Ordering::Acquire);
    let at = NEXT_STACK.fetch_add(1, Ordering::Relaxed);
    if stacks.is_null() || at >= STACKS {
        return 0;
    }
    // SAFETY: the place was given to this call alone.
    unsafe { stacks.add(at).write(frames) };
    at as u32 + 1
}

/// What was asked for.
struct Asked {
    file: std::path::PathBuf,
    /// Seconds after which a recording begins, for each.
    after: Vec<f64>,
    frames: u64,
    /// Seconds without a present after which what was recorded is written
    /// all the same (0: never).
    stall: f64,
    started: std::time::Instant,
}

/// `<from s>[+<from s>..],<frames>,<file>`, or a file alone.
fn parse(text: &str) -> (Option<(Vec<f64>, u64)>, &str) {
    let mut parts = text.splitn(3, ',');
    let three = (parts.next(), parts.next(), parts.next());
    if let (Some(from), Some(frames), Some(file)) = three
        && let Ok(from) = from.split('+').map(|f| f.trim().parse::<f64>()).collect::<Result<Vec<f64>, _>>()
        && let Ok(frames) = frames.trim().parse::<u64>()
    {
        return (Some((from, frames)), file);
    }
    (None, text)
}

/// The variables, read once (before the title runs: its imports are bound
/// by them).
fn asked() -> Option<&'static Asked> {
    static ASKED: OnceLock<Option<Asked>> = OnceLock::new();
    ASKED
        .get_or_init(|| {
            let file = std::env::var_os("VICTORY_TIMELINE").filter(|v| !v.is_empty())?;
            let number = |name: &str| std::env::var(name).ok().and_then(|v| v.trim().parse::<f64>().ok());
            let text = file.to_string_lossy();
            let (when, file) = parse(&text);
            let (after, frames) = when.unwrap_or_else(|| {
                (
                    vec![number("VICTORY_TIMELINE_AT").unwrap_or(60.0)],
                    number("VICTORY_TIMELINE_FRAMES").map_or(3, |n| n as u64),
                )
            });
            Some(Asked {
                file: file.into(),
                after,
                frames: frames.clamp(1, 600),
                stall: number("VICTORY_TIMELINE_STALL").unwrap_or(10.0).max(0.0),
                started: std::time::Instant::now(),
            })
        })
        .as_ref()
}

/// The file of capture `index` of `total`: the file asked for when it is the
/// only one, else numbered (`timeline.001.json`), so that two times that
/// round alike (`60+60.4`) do not write over each other; `mark` (`stall.`)
/// goes ahead of the extension.
fn capture_file(file: &std::path::Path, index: usize, total: usize, mark: &str) -> std::path::PathBuf {
    let kind = file.extension().map_or("json".into(), |e| e.to_string_lossy().into_owned());
    match (total, mark) {
        (1, "") => file.to_path_buf(),
        (1, _) => file.with_extension(format!("{mark}{kind}")),
        _ => file.with_extension(format!("{:03}.{mark}{kind}", index + 1)),
    }
}

/// Whether a timeline was asked for.
pub(super) fn wanted() -> bool {
    asked().is_some()
}

/// Where the recording is.
struct Stage {
    ready: bool,
    began: bool,
    frames: u64,
    /// Recordings made, and whether one is being written.
    made: usize,
    writing: bool,
    before: Option<super::report::Threads>,
}

static STAGE: Mutex<Stage> = Mutex::new(Stage {
    ready: false,
    began: false,
    frames: 0,
    made: 0,
    writing: false,
    before: None,
});

/// When the last present came back ([`ticks`]).
static LAST_PRESENT: AtomicU64 = AtomicU64::new(0);

/// The title's present came back.
pub(crate) fn presented() {
    let Some(asked) = asked() else {
        return;
    };
    LAST_PRESENT.store(ticks(), Ordering::Relaxed);
    let mut stage = STAGE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(&after) = asked.after.get(stage.made) else {
        return;
    };
    if stage.writing || asked.started.elapsed().as_secs_f64() < after {
        return;
    }
    if !stage.ready {
        // The buffers, the card's lists and the threads' clocks take a
        // while: the recording begins two frames later.
        stage.ready = true;
        make_room();
        crate::host::timeline_ready();
        return;
    }
    if !stage.began {
        stage.began = true;
        stage.before = Some(super::report::Threads::now());
        tracing::info!(file = %asked.file.display(), frames = asked.frames, "the timeline begins (VICTORY_TIMELINE)");
        begin();
        if std::thread::Builder::new().name("victory-sample".into()).spawn(sample).is_err() {
            tracing::warn!("the timeline is without samples of the title's threads");
        }
        if asked.stall > 0.0 && std::thread::Builder::new().name("victory-stall".into()).spawn(watch).is_err() {
            tracing::warn!("a hang will not write the timeline");
        }
        frame();
        return;
    }
    frame();
    stage.frames += 1;
    if stage.frames < asked.frames {
        return;
    }
    write(asked, stage, "");
}

/// While a recording goes on: if no present comes for `VICTORY_TIMELINE_STALL`
/// seconds, what was recorded so far is written (a hang would never write it).
fn watch() {
    let Some(asked) = asked() else {
        return;
    };
    let most = (asked.stall * frequency() as f64) as u64;
    loop {
        std::thread::sleep(std::time::Duration::from_millis(250));
        let stage = STAGE.lock().unwrap_or_else(|e| e.into_inner());
        if !stage.began || stage.writing {
            return;
        }
        let waited = ticks().saturating_sub(LAST_PRESENT.load(Ordering::Relaxed));
        if waited < most {
            continue;
        }
        if stage.made >= asked.after.len() {
            return;
        }
        tracing::warn!(seconds = asked.stall, frames = stage.frames, "no present: the timeline is written as it stands");
        write(asked, stage, "stall.");
        return;
    }
}

/// The recording ends and is written, on a thread of its own; `mark` goes
/// ahead of the file's extension.
fn write(asked: &Asked, mut stage: std::sync::MutexGuard<'_, Stage>, mark: &str) {
    stage.writing = true;
    let before = stage.before.take().unwrap_or_default();
    // Several recordings: a distinct file per capture, even when times coincide.
    let file = capture_file(&asked.file, stage.made, asked.after.len(), mark);
    drop(stage);
    let write = move || {
        let after = super::report::Threads::now();
        // The spans under way at the last present end first.
        std::thread::sleep(std::time::Duration::from_millis(250));
        let data = end();
        super::report::write(&file, data, &before, &after, crate::host::timeline_stamps());
        crate::host::timeline_restart();
        let mut stage = STAGE.lock().unwrap_or_else(|e| e.into_inner());
        (stage.began, stage.frames, stage.writing) = (false, 0, false);
        stage.made += 1;
    };
    if std::thread::Builder::new().name("victory-timeline".into()).spawn(write).is_err() {
        tracing::warn!("no thread to write the timeline; this capture is discarded");
        let _ = end();
        crate::host::timeline_restart();
        let mut stage = STAGE.lock().unwrap_or_else(|e| e.into_inner());
        (stage.began, stage.frames, stage.writing) = (false, 0, false);
        stage.made += 1;
    }
}

/// A frame ends now.
pub(super) fn frame() {
    let t = ticks();
    put(Kind::Frame, "present", (t, t), 0, 0, 0);
}

/// Makes the buffers (kept for good: a thread may be about to write).
pub(super) fn make_room() {
    if !SLOTS.load(Ordering::Acquire).is_null() {
        return;
    }
    fn zeroed<T>(n: usize) -> *mut T {
        let layout = std::alloc::Layout::array::<T>(n).expect("a small number");
        // SAFETY: not of no size.
        unsafe { std::alloc::alloc_zeroed(layout) }.cast()
    }
    STACK.store(zeroed(STACKS), Ordering::Release);
    SLOTS.store(zeroed(EVENTS), Ordering::Release);
}

/// Recording starts.
pub(super) fn begin() {
    FENCE_OBSERVATIONS.store(0, Ordering::Relaxed);
    HOST_FENCE_EVENTS.store(0, Ordering::Relaxed);
    ON.store(true, Ordering::SeqCst);
}

/// What was recorded, in no order.
pub(super) struct Data {
    pub(super) events: Vec<Event>,
    pub(super) stacks: Vec<[usize; DEPTH]>,
    /// Events there was no room for.
    pub(super) lost: usize,
}

/// Recording ends.
pub(super) fn end() -> Data {
    ON.store(false, Ordering::SeqCst);
    // Those about to write do.
    std::thread::sleep(std::time::Duration::from_millis(20));
    let taken = NEXT.load(Ordering::SeqCst);
    TITLES.iter().for_each(|t| t.store(0, Ordering::SeqCst));
    let slots = SLOTS.load(Ordering::Acquire);
    let mut events = Vec::with_capacity(taken.min(EVENTS));
    for at in 0..taken.min(EVENTS) {
        // SAFETY: within the buffer; a written place is never written again.
        unsafe {
            let slot = &*slots.add(at);
            if slot.written.load(Ordering::Acquire) {
                events.push((*slot.event.get()).assume_init());
                slot.written.store(false, Ordering::Release);
            }
        }
    }
    NEXT.store(0, Ordering::SeqCst);
    let count = NEXT_STACK.swap(0, Ordering::SeqCst).min(STACKS);
    // SAFETY: that many were given out; each was written before the event
    // that names it.
    let stacks = unsafe { std::slice::from_raw_parts(STACK.load(Ordering::Acquire), count) }.to_vec();
    Data {
        events,
        stacks,
        lost: taken.saturating_sub(EVENTS),
    }
}

/// Objects threads stand at now, by a hash of theirs: releases of a lock
/// nobody waits for are not recorded.
static STOOD_AT: [AtomicU32; 4096] = [const { AtomicU32::new(0) }; 4096];

fn place(object: u64) -> &'static AtomicU32 {
    &STOOD_AT[(object.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 52) as usize]
}

/// This thread is about to wait for `object`, until what comes back is
/// dropped.
pub(super) fn standing(object: u64) -> Standing {
    place(object).fetch_add(1, Ordering::SeqCst);
    Standing(object)
}

/// See [`standing`].
pub(super) struct Standing(u64);

impl Drop for Standing {
    fn drop(&mut self) {
        place(self.0).fetch_sub(1, Ordering::SeqCst);
    }
}

/// Whether a thread may wait for `object`.
pub(super) fn stood_at(object: u64) -> bool {
    place(object).load(Ordering::SeqCst) != 0
}

#[cfg(test)]
mod tests {
    use super::{capture_file, parse};

    #[test]
    #[ignore = "process-wide sampler test: run alone"]
    fn all_thread_sampler_observes_a_dynamic_worker() {
        use std::sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc};
        use std::time::Duration;
        let running = Arc::new(AtomicBool::new(true));
        let work = running.clone();
        let (tx, rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            tx.send(super::thread()).unwrap();
            while work.load(Ordering::Relaxed) { std::thread::sleep(Duration::from_millis(1)); }
        });
        let id = rx.recv().unwrap();
        super::make_room();
        super::begin();
        let sampler = std::thread::spawn(|| super::sample_all(None, false));
        std::thread::sleep(Duration::from_millis(500));
        let data = super::end();
        sampler.join().unwrap();
        running.store(false, Ordering::Relaxed);
        worker.join().unwrap();
        assert!(data.events.iter().any(|e| e.kind == super::Kind::Sample && e.thread == id && e.name.contains("heuristic")), "dynamic worker was not sampled");
    }

    #[test]
    #[ignore = "target-thread sampler test: run alone"]
    fn target_sampler_reloads_thread_ids_during_recording() {
        use std::io::Write;
        use std::sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc};
        use std::time::Duration;
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target").join(format!("target-sampler-test-{}.txt", std::process::id()));
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&path).unwrap();
        let running = Arc::new(AtomicBool::new(true));
        let (tx, rx) = mpsc::channel();
        let mut workers = Vec::new();
        for _ in 0..2 {
            let work = running.clone();
            let tx = tx.clone();
            workers.push(std::thread::spawn(move || { tx.send(super::thread()).unwrap(); while work.load(Ordering::Relaxed) { std::thread::sleep(Duration::from_millis(1)); } }));
        }
        let first = rx.recv().unwrap();
        let second = rx.recv().unwrap();
        write!(file, "{first}").unwrap(); file.flush().unwrap();
        super::make_room(); super::begin();
        let name = path.clone().into_os_string();
        let sampler = std::thread::spawn(move || super::sample_all(Some(name), true));
        std::thread::sleep(Duration::from_millis(600));
        file.set_len(0).unwrap();
        use std::io::Seek;
        file.rewind().unwrap(); write!(file, "{second}").unwrap(); file.flush().unwrap();
        std::thread::sleep(Duration::from_millis(600));
        let data = super::end(); sampler.join().unwrap();
        running.store(false, Ordering::Relaxed);
        for worker in workers { worker.join().unwrap(); }
        drop(file); std::fs::remove_file(path).unwrap();
        for id in [first, second] {
            assert!(data.events.iter().any(|e| e.kind == super::Kind::Sample && e.thread == id && e.name.starts_with("target-thread")), "missing target {id}");
            let reg = data.events.iter().find(|e| e.kind == super::Kind::RegisterSample && e.thread == id && e.name == "RSP / RFLAGS").expect("missing register snapshot");
            assert_ne!(reg.a, 0, "RSP must come from a real context");
            assert!(data.events.iter().any(|e| e.kind == super::Kind::Sample && e.thread == id && e.t0 == reg.t0));
        }
    }

    #[test]
    #[ignore = "requires VICTORY_FENCE_DIAG=1; run alone"]
    fn fence_detail_records_real_set_without_changing_value() {
        use crate::object::{slot, This, S_OK};
        let mut f = std::ptr::null();
        assert_eq!(crate::fence::create(std::ptr::null(), 3, 0, &crate::fence::FENCE_IIDS[0], &mut f), S_OK);
        let value_address = slot::<extern "system" fn(This) -> u64>(f, 0x60)(f);
        super::make_room(); super::begin();
        assert!(super::fence_diagnostic_enabled());
        crate::fence::set(f, 7);
        let data = super::end();
        assert_eq!(crate::fence::completed(f), 7);
        let events: Vec<_> = data.events.iter().filter(|e| e.kind == super::Kind::FenceDetail && e.a == f as u64).collect();
        assert_eq!(events.len(), 5);
        assert!(events.iter().any(|e| e.name == "fence store / observed old" && e.b == 3));
        assert!(events.iter().any(|e| e.name == "fence store / new" && e.b == 7));
        assert!(events.iter().any(|e| e.name == "fence value address" && e.b == value_address));
        assert!(events.iter().all(|e| e.t0 <= e.t1 && e.thread != 0));
        assert_eq!(slot::<extern "system" fn(This) -> u32>(f, 0x10)(f), 0);
    }

    #[test]
    fn target_list_is_bounded_deduplicated_and_fails_closed() {
        assert_eq!(super::target_ids("7084, 19928\n7084").unwrap(), vec![7084, 19928]);
        assert_eq!(super::target_ids("\u{feff}7084").unwrap(), vec![7084]);
        assert!(super::target_ids("7084,broken").is_err());
        assert!(super::target_ids("0").is_err());
        assert!(super::target_ids(&(1..=17).map(|n| n.to_string()).collect::<Vec<_>>().join(",")).is_err());
        assert!(super::target_ids("").unwrap().is_empty());
    }

    #[test]
    fn capture_names_are_unique_even_for_colliding_times() {
        use std::path::Path;
        assert_eq!(capture_file(Path::new("D:/x/timeline.json"), 0, 2, ""), Path::new("D:/x/timeline.001.json"));
        assert_eq!(capture_file(Path::new("D:/x/timeline.json"), 1, 2, ""), Path::new("D:/x/timeline.002.json"));
        assert_eq!(capture_file(Path::new("D:/x/timeline.json"), 0, 1, ""), Path::new("D:/x/timeline.json"));
        // A stall's mark goes ahead of the extension, numbered or not.
        assert_eq!(capture_file(Path::new("D:/x/timeline.json"), 0, 1, "stall."), Path::new("D:/x/timeline.stall.json"));
        assert_eq!(capture_file(Path::new("D:/x/timeline.json"), 1, 3, "stall."), Path::new("D:/x/timeline.002.stall.json"));
    }

    #[test]
    fn a_timeline_is_asked_for_by_seconds_frames_and_a_file() {
        assert_eq!(parse("120,20,D:/a.json"), (Some((vec![120.0], 20)), "D:/a.json"));
        assert_eq!(parse("120+130.5,20,D:/a,b.json"), (Some((vec![120.0, 130.5], 20)), "D:/a,b.json"));
        assert_eq!(parse("60+70+80,600,D:/run/timeline.json"), (Some((vec![60.0, 70.0, 80.0], 600)), "D:/run/timeline.json"));
        assert_eq!(parse("D:/a,1,2.json"), (None, "D:/a,1,2.json"));
        assert_eq!(parse("D:/a.json"), (None, "D:/a.json"));
    }
}
