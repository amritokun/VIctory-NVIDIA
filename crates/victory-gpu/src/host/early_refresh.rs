//! Refreshes at the title's submit (`VICTORY_REFRESH_AT_SUBMIT=1` or `=2`; off
//! by default; with `VICTORY_ASYNC_SUBMIT` and `VICTORY_THIN`).
//!
//! A submission waits in the line (`crate::queue::behind`) some ten deep
//! before the submitting thread prepares it, and refreshing the host copies
//! its lists read was the largest part of that preparing: 14.7 ms a frame in
//! the world, 41 ms where a new area streams in (`docs/refresh-ahead-study.md`).
//! From the title's submit on, the bytes those lists read are the ones the
//! console's card would read: the title writes nothing a submitted list reads
//! until a fence behind it is reached (`crate::queue::behind`'s text). So a
//! thread of ours, `victory-refresh-ahead`, takes each submission once its
//! lists are translated and brings their copies up to date, up to the first
//! step that writes title memory. The submission still asks and refreshes as
//! before, and finds those pages taken; what was written after this thread's
//! asking is copied again then. With `VICTORY_REFRESH_THREADS=<n>` (2 to 8;
//! 1 by default) the copies of a submission are spread over `n` threads of
//! this module's own ([`spread`]).
//!
//! What it takes: copies that shaders were never said to write, write-watched
//! by the kernel (not guarded views), with no range shaders may be writing
//! (`Shadow::not_ahead`, `Shadow::update_ahead`); on the CPU's side alone with
//! `=1`, and copies in the card's memory too with `=2`. Of those it brings the
//! CPU's side up to date and notes what goes up, as the submission's refresh
//! does; what goes up still goes up from the submission (`Host::card_before`).
//! The rest is left to the submission. What the submitting thread writes into
//! title memory meanwhile (the title's buffer copies, landings) the kernel's
//! dirty bits see, so the submission copies it again: hence not with
//! `VICTORY_SAFE_COPY=0`, where the kernel's own copy writes it.
//!
//! Why the lists are there to read: a submission's host lists are taken out of
//! our lists when the line unfolds it (`behind::Job::unfold`, `crate::list::detach`).
//! The line claims the submission first ([`claim`]): from then on these threads
//! do not touch it, and if they are working on it the line waits until they
//! have stopped (they stop between copies). Until then the recordings, held
//! here, keep our lists, and nobody else changes their host lists.
//!
//! Why a copy is not written under shaders: a copy becomes one shaders write
//! only in `Shadow::gpu_writes`, and gets ranges shaders may be writing only in
//! `Shadow::writing`; both take the copy's `refreshing` lock, as a refresh
//! does. These threads look at the copy again under that lock.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

use super::{ByCopy, Step};
use crate::list::thin::Recording;
use crate::shadow::{NotAhead, Shadow};

type Recordings = Arc<[Arc<Recording>]>;

/// 0: off; 1: copies on the CPU's side; 2: and in the card's memory.
fn mode() -> u8 {
    static MODE: OnceLock<u8> = OnceLock::new();
    *MODE.get_or_init(|| {
        let asked = match std::env::var("VICTORY_REFRESH_AT_SUBMIT").ok().as_deref().map(str::trim) {
            None | Some("" | "0") => 0,
            Some("2") => 2,
            Some(_) => 1,
        };
        // (Our own copies into title memory made in the CPU, where the kernel's
        // dirty bits see them, not by the kernel's copy: `VICTORY_SAFE_COPY=0`.)
        let mode = if asked > 0 && crate::watch::light() && crate::safecopy::on() { asked } else { 0 };
        if mode > 0 {
            tracing::info!(
                mode,
                threads = threads(),
                "host copies refreshed at the title's submit by threads of ours (VICTORY_REFRESH_AT_SUBMIT: 1 the CPU's side, \
                 2 copies in the card's memory too; VICTORY_REFRESH_THREADS)"
            );
        }
        mode
    })
}

/// Whether submissions are refreshed at the title's submit.
pub(crate) fn on() -> bool {
    mode() > 0
}

/// Whether copies in the card's memory are refreshed too.
fn cards() -> bool {
    mode() == 2
}

/// Whether the refreshes at the title's submit take guarded view memory too
/// (`VICTORY_REFRESH_GUARDED=1`; off by default).
///
/// They were left out for a write of ours into title memory there (a title's
/// buffer copy at its preparing, a landing): it opens the block's guards
/// first, and a refresh beside it could guard the block again before the
/// bytes go in. That write is then a fault, which the guards' handler takes
/// first in the process, also inside `crate::safecopy`'s copies (its text):
/// it notes the block written and lets the copy go on, so the submission
/// copies the block again, as for a write of the title's. What is left is the
/// guarded memory's own: some 1,000 of the copies a submission refreshes in
/// play log 20261128-235457, and the two stale copies of play log
/// 20261128-232925 (windows that page mappings changed under).
pub(crate) fn guarded() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| on() && crate::switch::on("VICTORY_REFRESH_GUARDED"))
}

/// Whether the refreshes at the title's submit take windows of title memory
/// outside buffers too (`VICTORY_REFRESH_WINDOWS=1`; off by default).
///
/// The three copies found stale (`VICTORY_REFRESH_CHECK`) in play logs
/// 20261128-232925 and 20261129-103901 were all such windows, 4 MB at
/// 0x98bc00000 and 0x98cc00000, two of them at 0x98beb0000; the last was
/// write-watched by the kernel and refreshed by a thread of this module.
/// Nothing found so far says why. Left to the submission, the warning's
/// `thread` and `copy_moved`/`title_moved` will say whether they are stale
/// there too (a fault of old) or only when refreshed here.
pub(crate) fn windows() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| crate::switch::on("VICTORY_REFRESH_WINDOWS"))
}

/// Whether the walk goes over all of a submission's steps
/// (`VICTORY_REFRESH_WHOLE=1`; off by default: up to the first that writes
/// title memory).
///
/// Its steps run once the line has claimed it, after these refreshes, and
/// what they write into title memory the kernel's dirty bits, the guards'
/// faults or the journal see (`crate::watch::wrote`, a submission's asking
/// that ends at a step of ours): the submission copies those pages again,
/// with the bytes after the step. At 23:56:40 in play log 20261128-235457 the
/// walk saw some 860 of the 10,273 refreshes a submission did (942 ms).
fn whole() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| on() && crate::switch::on("VICTORY_REFRESH_WHOLE"))
}

/// How many threads refresh a submission's copies (`VICTORY_REFRESH_THREADS`).
fn threads() -> usize {
    static N: OnceLock<usize> = OnceLock::new();
    *N.get_or_init(|| {
        std::env::var("VICTORY_REFRESH_THREADS").ok().and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(1).clamp(1, 8)
    })
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum State {
    /// Not begun.
    Waiting,
    /// These threads are refreshing its copies.
    Running,
    /// Claimed by the line, or done: left alone from now on.
    Done,
}

/// A submission posted.
struct Entry {
    recordings: Recordings,
    state: Mutex<State>,
    moved: Condvar,
    /// The line wants it: stop between copies.
    stop: AtomicBool,
}

/// Submissions posted, oldest first, for the thread.
static POSTED: Mutex<VecDeque<Arc<Entry>>> = Mutex::new(VecDeque::new());
static MORE: Condvar = Condvar::new();
/// The same, by their recordings, for [`claim`].
static BY_LISTS: Mutex<Option<HashMap<usize, Arc<Entry>>>> = Mutex::new(None);

/// Since the last frame line: what the counters say ([`line`]).
const POSTS: usize = 0;
const BEGUN: usize = 1;
const LATE: usize = 2;
const STOPPED: usize = 3;
const COPIES: usize = 4;
const BYTES: usize = 5;
/// Microseconds from a submission's start to its end, on the thread that walks it.
const US: usize = 6;
const NOTHING: usize = 7;
const SKIP_WRITTEN: usize = 8;
const SKIP_BUSY: usize = 9;
const SKIP_CARD: usize = 10;
const SKIP_GUARDED: usize = 11;
const SKIP_UNWATCHED: usize = 12;
const SKIP_WINDOW: usize = 18;
/// Of those copied, in the card's memory.
const CARD_COPIES: usize = 13;
/// Microseconds summed over the threads: looking whether anything is new,
/// refreshing, and the longest refresh of one copy.
const US_NOTHING: usize = 14;
const US_UPDATE: usize = 15;
const US_LONGEST: usize = 16;
/// Microseconds walking the lists' steps.
const US_WALK: usize = 17;
static STATS: [AtomicU64; 19] = [const { AtomicU64::new(0) }; 19];

fn held<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn key(recordings: &Recordings) -> usize {
    Arc::as_ptr(recordings).cast::<Arc<Recording>>() as usize
}

/// The title submitted `recordings` (in the line from now on).
pub(crate) fn post(recordings: &Recordings) {
    if !on() || recordings.is_empty() {
        return;
    }
    let entry = Arc::new(Entry {
        recordings: recordings.clone(),
        state: Mutex::new(State::Waiting),
        moved: Condvar::new(),
        stop: AtomicBool::new(false),
    });
    held(&BY_LISTS).get_or_insert_with(HashMap::new).insert(key(recordings), entry.clone());
    held(&POSTED).push_back(entry);
    STATS[POSTS].fetch_add(1, Relaxed);
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let spawned = std::thread::Builder::new().name("victory-refresh-ahead".into()).spawn(serve);
        if let Err(e) = spawned {
            tracing::warn!(error = %e, "no thread to refresh at the title's submit");
        }
        for i in 1..threads() {
            let spawned = std::thread::Builder::new().name(format!("victory-refresh-ahead-{i}")).spawn(help);
            if let Err(e) = spawned {
                tracing::warn!(error = %e, "a thread less to refresh at the title's submit");
            }
        }
    });
    MORE.notify_one();
}

/// The line is about to take the host lists out of `recordings`: these threads
/// leave them alone from here on, and have stopped if they were at them.
pub(crate) fn claim(recordings: &Recordings) {
    if !on() {
        return;
    }
    let Some(entry) = held(&BY_LISTS).as_mut().and_then(|m| m.remove(&key(recordings))) else {
        return;
    };
    entry.stop.store(true, Relaxed);
    let mut state = held(&entry.state);
    if *state == State::Waiting {
        STATS[LATE].fetch_add(1, Relaxed);
    }
    while *state == State::Running {
        state = entry.moved.wait(state).unwrap_or_else(|e| e.into_inner());
    }
    *state = State::Done;
}

/// What the threads of this module do as a refresh holds a copy's lock.
fn as_ours() {
    crate::cores::keep_helper_on_fast_cores("victory-refresh-ahead");
    // Its refreshes hold a copy's lock: never another thread's job meanwhile.
    crate::shadow::alone();
}

fn serve() {
    as_ours();
    loop {
        let entry = {
            let mut posted = held(&POSTED);
            loop {
                match posted.pop_front() {
                    Some(entry) => break entry,
                    None => posted = MORE.wait(posted).unwrap_or_else(|e| e.into_inner()),
                }
            }
        };
        // Translated first (the line unfolds it only then, so it is not held
        // up by this wait).
        for recording in entry.recordings.iter() {
            if entry.stop.load(Relaxed) {
                break;
            }
            recording.wait();
        }
        {
            let mut state = held(&entry.state);
            if *state != State::Waiting || entry.stop.load(Relaxed) {
                continue;
            }
            *state = State::Running;
        }
        STATS[BEGUN].fetch_add(1, Relaxed);
        let began = std::time::Instant::now();
        refresh(&entry);
        STATS[US].fetch_add(began.elapsed().as_micros() as u64, Relaxed);
        *held(&entry.state) = State::Done;
        entry.moved.notify_all();
    }
}

/// Refreshes what the submission's lists refresh ahead of their first step
/// that writes title memory.
fn refresh(entry: &Arc<Entry>) {
    let walked = std::time::Instant::now();
    let mut found = Spans::default();
    for recording in entry.recordings.iter() {
        // (The reference: the line has not unfolded the submission, as
        // `claim` waits for these threads, so our list still holds its host
        // list, and the recording keeps our list.)
        let Some(list) = crate::list::host_list_held(recording.back()) else {
            continue;
        };
        if !found.walk(list.deferred().copies.iter(), whole()) {
            break;
        }
    }
    STATS[US_WALK].fetch_add(walked.elapsed().as_micros() as u64, Relaxed);
    let (cards, stop) = (cards(), &entry.stop);
    // (The host lists are not looked at from here on: the spans hold the copies.)
    spread(found.spans.len(), |i| {
        if stop.load(Relaxed) {
            STATS[STOPPED].fetch_add(1, Relaxed);
            return false;
        }
        let (shadow, from, to) = &found.spans[i];
        one(shadow, *from, *to, cards);
        true
    });
}

/// One copy's refresh at the title's submit, counted.
fn one(shadow: &Shadow, from: usize, to: usize, cards: bool) {
    if let Some(why) = shadow.not_ahead(cards) {
        STATS[match why {
            NotAhead::Written => SKIP_WRITTEN,
            NotAhead::Card => SKIP_CARD,
            NotAhead::Guarded => SKIP_GUARDED,
            NotAhead::Unwatched => SKIP_UNWATCHED,
            NotAhead::Window => SKIP_WINDOW,
        }]
        .fetch_add(1, Relaxed);
        return;
    }
    let looked = std::time::Instant::now();
    let same = shadow.nothing_new(from, to - from);
    STATS[US_NOTHING].fetch_add(looked.elapsed().as_micros() as u64, Relaxed);
    if same {
        STATS[NOTHING].fetch_add(1, Relaxed);
        return;
    }
    let began = std::time::Instant::now();
    let done = shadow.update_ahead(from, to - from, cards);
    let us = began.elapsed().as_micros() as u64;
    STATS[US_UPDATE].fetch_add(us, Relaxed);
    STATS[US_LONGEST].fetch_max(us, Relaxed);
    match done {
        Some(bytes) => {
            STATS[COPIES].fetch_add(1, Relaxed);
            STATS[BYTES].fetch_add(bytes as u64, Relaxed);
            if shadow.carded() {
                STATS[CARD_COPIES].fetch_add(1, Relaxed);
            }
        }
        None => {
            STATS[SKIP_BUSY].fetch_add(1, Relaxed);
        }
    }
}

/// Work for the helpers ([`spread`]): numbers below `n` not taken yet.
struct Shares {
    n: usize,
    next: AtomicUsize,
    /// Helpers at it (the caller waits for none to be).
    at: Mutex<usize>,
    left: Condvar,
    /// The caller's: called only by a helper counted in `at`, and the
    /// caller returns when none is ([`spread_with`]).
    work: *const (dyn Fn(usize) -> bool + Sync + 'static),
}

// SAFETY: `work` is `Sync` and lives until no helper may call it.
unsafe impl Send for Shares {}
unsafe impl Sync for Shares {}

impl Shares {
    /// Takes numbers until there are none, or `work` says to stop.
    fn take(&self) {
        loop {
            let i = self.next.fetch_add(1, Relaxed);
            // SAFETY: see `work`.
            if i >= self.n || !unsafe { (*self.work)(i) } {
                // (Nobody takes another after a stop.)
                self.next.fetch_max(self.n, Relaxed);
                return;
            }
        }
    }
}

/// The shares the helpers are given, and its number (a helper takes each
/// once).
static GIVEN: Mutex<(u64, Option<Arc<Shares>>)> = Mutex::new((0, None));
static GIVEN_MOVED: Condvar = Condvar::new();

/// Runs `work` for each number below `n` on this thread and the helpers
/// (`VICTORY_REFRESH_THREADS`), and returns when all of it is done: none of
/// them is at it any more. `work` says whether to go on.
fn spread(n: usize, work: impl Fn(usize) -> bool + Sync) {
    spread_with(threads(), n, work);
}

/// [`spread`] with `threads` threads in all.
fn spread_with(threads: usize, n: usize, work: impl Fn(usize) -> bool + Sync) {
    if threads < 2 || n < 2 {
        (0..n).take_while(|&i| work(i)).for_each(drop);
        return;
    }
    let work: &(dyn Fn(usize) -> bool + Sync) = &work;
    // SAFETY (of the lifetime): the helpers call `work` only while counted in
    // `at`, and this call returns when none is and none can take a number.
    let work: *const (dyn Fn(usize) -> bool + Sync + 'static) = unsafe { std::mem::transmute(work as *const (dyn Fn(usize) -> bool + Sync + '_)) };
    let shares = Arc::new(Shares {
        n,
        next: AtomicUsize::new(0),
        at: Mutex::new(0),
        left: Condvar::new(),
        work,
    });
    {
        let mut given = held(&GIVEN);
        given.0 += 1;
        given.1 = Some(shares.clone());
    }
    GIVEN_MOVED.notify_all();
    shares.take();
    // No helper takes these shares from here on; then wait for those at them.
    held(&GIVEN).1 = None;
    let mut at = held(&shares.at);
    while *at > 0 {
        at = shares.left.wait(at).unwrap_or_else(|e| e.into_inner());
    }
}

/// A helper of [`spread`].
fn help() {
    as_ours();
    let mut seen = 0;
    loop {
        let shares = {
            let mut given = held(&GIVEN);
            loop {
                if given.0 != seen
                    && let Some(shares) = given.1.clone()
                {
                    seen = given.0;
                    // Counted at under `GIVEN`'s lock, which `spread` takes to
                    // give it back: it then waits for this helper.
                    *held(&shares.at) += 1;
                    break shares;
                }
                given = GIVEN_MOVED.wait(given).unwrap_or_else(|e| e.into_inner());
            }
        };
        shares.take();
        let mut at = held(&shares.at);
        *at -= 1;
        if *at == 0 {
            shares.left.notify_all();
        }
    }
}

/// The refreshes of a submission's steps, per copy the span of them (as
/// `Batch::add` merges them), in the order the copies first come.
#[derive(Default)]
struct Spans {
    spans: Vec<(Arc<Shadow>, usize, usize)>,
    at: ByCopy<usize>,
}

impl Spans {
    /// Adds the refreshes of `steps` up to the first that writes title memory
    /// (a copy into it, work of ours, a copy at its place), or all of them
    /// with `whole` ([`whole`]): whether the walk goes on to the next list.
    fn walk<'a>(&mut self, steps: impl Iterator<Item = &'a Step>, whole: bool) -> bool {
        for step in steps {
            match step {
                Step::Refresh(shadow, address, len) => {
                    let (from, to) = (*address, address + len);
                    match self.at.get(&(Arc::as_ptr(shadow) as usize)) {
                        Some(&i) => {
                            let span = &mut self.spans[i];
                            (span.1, span.2) = (span.1.min(from), span.2.max(to));
                        }
                        None => {
                            self.at.insert(Arc::as_ptr(shadow) as usize, self.spans.len());
                            self.spans.push((shadow.clone(), from, to));
                        }
                    }
                }
                Step::Copy(..) | Step::Run(_) | Step::Placed(_) if !whole => return false,
                _ => {}
            }
        }
        true
    }
}

/// For the frame-rate line.
pub(crate) fn line(frames: f64) {
    if !on() {
        return;
    }
    let longest = STATS[US_LONGEST].swap(0, Relaxed) as f64 / 1000.0;
    let s: [f64; 19] = std::array::from_fn(|i| STATS[i].swap(0, Relaxed) as f64 / frames);
    tracing::info!(
        "host copies refreshed at the title's submit per frame (VICTORY_REFRESH_AT_SUBMIT={}, {} threads): {:.1} submissions \
         posted, {:.1} begun, {:.1} reached by the line before they were begun, {:.1} stopped by it midway; {:.0} copies \
         refreshed ({:.0} of them in the card's memory), {:.1} MB, {:.1} ms from a submission's start to its end ({:.1} walking \
         its steps; on all threads {:.1} looking whether anything is new, {:.1} refreshing, the longest refresh {:.1} ms); {:.0} \
         found with nothing new; left to the submission: {:.0} written by shaders, {:.0} in the card's memory, {:.0} guarded \
         views, {:.0} not write-watched, {:.0} windows outside buffers (VICTORY_REFRESH_WINDOWS=1 takes them), {:.0} busy or          found so under their lock",
        mode(),
        threads(),
        s[POSTS],
        s[BEGUN],
        s[LATE],
        s[STOPPED],
        s[COPIES],
        s[CARD_COPIES],
        s[BYTES] / 1048576.0,
        s[US] / 1000.0,
        s[US_WALK] / 1000.0,
        s[US_NOTHING] / 1000.0,
        s[US_UPDATE] / 1000.0,
        longest,
        s[NOTHING],
        s[SKIP_WRITTEN],
        s[SKIP_CARD],
        s[SKIP_GUARDED],
        s[SKIP_UNWATCHED],
        s[SKIP_WINDOW],
        s[SKIP_BUSY],
    );
}

#[cfg(test)]
mod tests {
    use super::{Spans, Step};
    use crate::shadow::{NotAhead, Shadow};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc};

    const PAGE: usize = 64 << 10;
    const MEM_WRITE_WATCH: u32 = 0x20_0000;

    /// Memory of the test's own (never given back: copies of it stay in the
    /// journal), write-watched or not.
    fn memory(len: usize, watched: bool) -> *mut u8 {
        let flags = MEM_RESERVE | MEM_COMMIT | if watched { MEM_WRITE_WATCH } else { 0 };
        // SAFETY: a plain allocation.
        let at: *mut u8 = unsafe { VirtualAlloc(std::ptr::null(), len, flags, PAGE_READWRITE).cast() };
        assert!(!at.is_null());
        at
    }

    fn byte(at: *mut u8, i: usize) -> u8 {
        // SAFETY: the test's own memory.
        unsafe { at.add(i).read_volatile() }
    }

    fn write(at: *mut u8, i: usize, v: u8) {
        // SAFETY: the test's own memory.
        unsafe { at.add(i).write_volatile(v) };
    }

    /// What the title writes after a refresh at its submit is still copied by
    /// the submission's own refresh.
    #[test]
    fn what_is_written_after_a_refresh_at_submit_is_copied_at_the_submission() {
        let (len, title) = (4 * PAGE, memory(4 * PAGE, true));
        let copy = Shadow::unbacked(title as u64, memory(len, false), len as u64, false);
        let data = copy.card_data().cast_mut();
        // Once by the submission: the copy is known write-watched from then on.
        copy.update(title as usize, len);
        assert_eq!(copy.not_ahead(false), None);
        write(title, PAGE + 7, 5);
        assert!(copy.update_ahead(title as usize, len, false).is_some_and(|n| n > 0));
        assert_eq!(byte(data, PAGE + 7), 5, "taken at the title's submit");
        write(title, PAGE + 7, 6);
        write(title, 3 * PAGE + 9, 8);
        copy.update(title as usize, len);
        assert_eq!(byte(data, PAGE + 7), 6, "written again after it: the submission takes it");
        assert_eq!(byte(data, 3 * PAGE + 9), 8);
    }

    /// A copy shaders may be writing, one in the card's memory (but with
    /// `=2`), or one not write-watched is left to the submission.
    #[test]
    fn copies_shaders_write_and_card_copies_are_left_to_the_submission() {
        let (len, title) = (2 * PAGE, memory(2 * PAGE, true));
        let copy = Shadow::unbacked(title as u64, memory(len, false), len as u64, false);
        copy.update(title as usize, len);
        copy.writing(title as usize + 64, 64);
        write(title, 8, 1);
        assert_eq!(copy.update_ahead(title as usize, len, true), None, "a range shaders may be writing");

        let (len, title) = (2 * PAGE, memory(2 * PAGE, true));
        let card = Shadow::unbacked(title as u64, memory(len, false), len as u64, true);
        card.update(title as usize, len);
        assert_eq!(card.not_ahead(false), Some(NotAhead::Card));
        assert_eq!(card.update_ahead(title as usize, len, false), None, "in the card's memory");

        let (len, title) = (PAGE, memory(PAGE, false));
        let plain = Shadow::unbacked(title as u64, memory(len, false), len as u64, false);
        plain.update(title as usize, len);
        assert_eq!(plain.not_ahead(true), Some(NotAhead::Unwatched));
    }

    /// With `=2` a copy in the card's memory is brought up to date on its CPU
    /// side, and what changed is noted to go up from the submission.
    #[test]
    fn a_card_copy_refreshed_at_submit_notes_what_goes_up() {
        let (len, title) = (2 * PAGE, memory(2 * PAGE, true));
        let card = Shadow::unbacked(title as u64, memory(len, false), len as u64, true);
        let data = card.card_data().cast_mut();
        card.update(title as usize, len);
        card.take_dirty();
        assert_eq!(card.not_ahead(true), None);
        write(title, PAGE + 3, 9);
        assert!(card.update_ahead(title as usize, len, true).is_some_and(|n| n > 0));
        assert_eq!(byte(data, PAGE + 3), 9);
        let dirty = card.take_dirty();
        assert!(dirty.iter().any(|&(a, b)| a <= PAGE + 3 && PAGE + 3 < b), "{dirty:?}");
    }

    /// A snapshot taken for shader writes counts as memory that only serves
    /// to compare (other tests may take theirs meanwhile: at least ours).
    #[test]
    fn a_snapshot_counts_in_the_live_bytes() {
        let (len, title) = (3 * PAGE, memory(3 * PAGE, true));
        let copy = Shadow::unbacked(title as u64, memory(len, false), len as u64, false);
        copy.update(title as usize, len);
        copy.writing(title as usize + 64, 64);
        let live = crate::shadow::live_bytes();
        assert!(live.ram_compare >= len as u64, "{live:?}");
        assert!(live.ram >= live.ram_compare && live.copies >= 1, "{live:?}");
    }

    /// The walk takes the refreshes before the first step that writes title
    /// memory, merged per copy, and none after it.
    #[test]
    fn the_walk_ends_at_the_first_step_that_writes_title_memory() {
        let copy = |at: usize| Shadow::unbacked(at as u64, memory(PAGE, false), PAGE as u64, false);
        let (a, b, c) = (copy(0x10_0000), copy(0x20_0000), copy(0x30_0000));
        let steps = [
            Step::Refresh(a.clone(), 0x10_0100, 16),
            Step::Refresh(b.clone(), 0x20_0000, 64),
            Step::Refresh(a.clone(), 0x10_0040, 8),
            Step::Copy(0x40_0000, 0x50_0000, 4),
            Step::Refresh(c.clone(), 0x30_0000, 64),
        ];
        let mut found = Spans::default();
        assert!(!found.walk(steps[..].iter(), false), "it ends at the copy");
        let spans: Vec<(*const Shadow, usize, usize)> = found.spans.iter().map(|s| (Arc::as_ptr(&s.0), s.1, s.2)).collect();
        assert_eq!(spans, [(Arc::as_ptr(&a), 0x10_0040, 0x10_0110), (Arc::as_ptr(&b), 0x20_0000, 0x20_0040)]);
        let mut all = Spans::default();
        assert!(all.walk(steps[4..].iter(), false), "nothing that writes");
        assert_eq!(all.spans.len(), 1);
        // Whole: past the copy, and on to the next list.
        let mut whole = Spans::default();
        assert!(whole.walk(steps[..].iter(), true));
        let spans: Vec<*const Shadow> = whole.spans.iter().map(|s| Arc::as_ptr(&s.0)).collect();
        assert_eq!(spans, [Arc::as_ptr(&a), Arc::as_ptr(&b), Arc::as_ptr(&c)]);
    }

    /// The helpers and the caller take each number once, none after a stop,
    /// and the call returns when all of them are done.
    #[test]
    fn spread_takes_each_number_once_and_stops() {
        for _ in 0..3 {
            std::thread::spawn(super::help);
        }
        for n in [0, 1, 2, 7, 500] {
            let seen: Vec<AtomicUsize> = (0..n).map(|_| AtomicUsize::new(0)).collect();
            super::spread_with(4, n, |i| {
                seen[i].fetch_add(1, Relaxed);
                true
            });
            assert!(seen.iter().all(|s| s.load(Relaxed) == 1), "{n}");
        }
        let done = AtomicUsize::new(0);
        super::spread_with(4, 1000, |i| {
            done.fetch_add(1, Relaxed);
            i < 10
        });
        // A stop is seen by each thread at its next number at the latest.
        assert!(done.load(Relaxed) <= 11 + 4, "{}", done.load(Relaxed));
    }
}
