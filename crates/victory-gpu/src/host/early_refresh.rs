//! Refreshes at the title's submit (`VICTORY_REFRESH_AT_SUBMIT=1`; off by
//! default; with `VICTORY_ASYNC_SUBMIT` and `VICTORY_THIN`).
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
//! asking is copied again then.
//!
//! What it takes: copies on the CPU's side alone (not in the card's memory),
//! write-watched by the kernel (not guarded views: `Shadow::ahead_kind`), that
//! shaders were never said to write, with no range shaders may be writing
//! (`Shadow::update_ahead`). The rest is left to the submission. What the
//! submitting thread writes into title memory meanwhile (the title's buffer
//! copies, landings) the kernel's dirty bits see, so the submission copies it
//! again: hence not with `VICTORY_SAFE_COPY=0`, where the kernel's own copy
//! writes it.
//!
//! Why the lists are there to read: a submission's host lists are taken out of
//! our lists when the line unfolds it (`behind::Job::unfold`, `crate::list::detach`).
//! The line claims the submission first ([`claim`]): from then on this thread
//! does not touch it, and if it is working on it the line waits until it has
//! stopped (it stops between copies). Until then the recordings, held here,
//! keep our lists, and nobody else changes their host lists.
//!
//! Why a copy is not written under shaders: a copy becomes one shaders write
//! only in `Shadow::gpu_writes`, which takes the copy's `refreshing` lock, as
//! a refresh does. This thread looks at the copy again under that lock.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

use super::{ByCopy, Step};
use crate::list::thin::Recording;
use crate::shadow::Shadow;

type Recordings = Arc<[Arc<Recording>]>;

/// Whether submissions are refreshed at the title's submit.
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        // (Our own copies into title memory made in the CPU, where the kernel's
        // dirty bits see them, not by the kernel's copy: `VICTORY_SAFE_COPY=0`.)
        let on = crate::switch::on("VICTORY_REFRESH_AT_SUBMIT") && crate::watch::light() && crate::safecopy::on();
        if on {
            tracing::info!("host copies refreshed at the title's submit by a thread of ours (VICTORY_REFRESH_AT_SUBMIT=1)");
        }
        on
    })
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum State {
    /// Not begun.
    Waiting,
    /// This thread is refreshing its copies.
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
const US: usize = 6;
const NOTHING: usize = 7;
const SKIP_KIND: usize = 8;
const SKIP_BUSY: usize = 9;
static STATS: [AtomicU64; 10] = [const { AtomicU64::new(0) }; 10];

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
    });
    MORE.notify_one();
}

/// The line is about to take the host lists out of `recordings`: this thread
/// leaves them alone from here on, and has stopped if it was at them.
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

fn serve() {
    crate::cores::keep_helper_on_fast_cores("victory-refresh-ahead");
    // Its refreshes hold a copy's lock: never another thread's job meanwhile.
    crate::shadow::alone();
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
fn refresh(entry: &Entry) {
    let mut found = Spans::default();
    for recording in entry.recordings.iter() {
        // (The reference: the line has not unfolded the submission, as
        // `claim` waits for this thread, so our list still holds its host
        // list, and the recording keeps our list.)
        let Some(list) = crate::list::host_list_held(recording.back()) else {
            continue;
        };
        if !found.walk(list.deferred().copies.iter()) {
            break;
        }
    }
    for (shadow, from, to) in found.spans {
        if entry.stop.load(Relaxed) {
            STATS[STOPPED].fetch_add(1, Relaxed);
            return;
        }
        if !shadow.ahead_kind() {
            STATS[SKIP_KIND].fetch_add(1, Relaxed);
            continue;
        }
        if shadow.nothing_new(from, to - from) {
            STATS[NOTHING].fetch_add(1, Relaxed);
            continue;
        }
        match shadow.update_ahead(from, to - from) {
            Some(bytes) => {
                STATS[COPIES].fetch_add(1, Relaxed);
                STATS[BYTES].fetch_add(bytes as u64, Relaxed);
            }
            None => {
                STATS[SKIP_BUSY].fetch_add(1, Relaxed);
            }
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
    /// (a copy into it, work of ours, a copy at its place): whether there was
    /// none, and the walk goes on to the next list.
    fn walk<'a>(&mut self, steps: impl Iterator<Item = &'a Step>) -> bool {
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
                Step::Copy(..) | Step::Run(_) | Step::Placed(_) => return false,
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
    let s: [f64; 10] = std::array::from_fn(|i| STATS[i].swap(0, Relaxed) as f64 / frames);
    tracing::info!(
        "host copies refreshed at the title's submit per frame (VICTORY_REFRESH_AT_SUBMIT=1): {:.1} submissions posted, {:.1} \
         begun, {:.1} reached by the line before they were begun, {:.1} stopped by it midway; {:.0} copies refreshed, {:.1} MB, \
         {:.1} ms on the thread; {:.0} found with nothing new; left to the submission: {:.0} in the card's memory, written by \
         shaders or not write-watched, {:.0} busy or found so under their lock",
        s[POSTS],
        s[BEGUN],
        s[LATE],
        s[STOPPED],
        s[COPIES],
        s[BYTES] / 1048576.0,
        s[US] / 1000.0,
        s[NOTHING],
        s[SKIP_KIND],
        s[SKIP_BUSY],
    );
}

#[cfg(test)]
mod tests {
    use super::{Spans, Step};
    use crate::shadow::Shadow;
    use std::sync::Arc;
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
        assert!(copy.ahead_kind());
        write(title, PAGE + 7, 5);
        assert!(copy.update_ahead(title as usize, len).is_some_and(|n| n > 0));
        assert_eq!(byte(data, PAGE + 7), 5, "taken at the title's submit");
        write(title, PAGE + 7, 6);
        write(title, 3 * PAGE + 9, 8);
        copy.update(title as usize, len);
        assert_eq!(byte(data, PAGE + 7), 6, "written again after it: the submission takes it");
        assert_eq!(byte(data, 3 * PAGE + 9), 8);
    }

    /// A copy shaders may be writing, or one in the card's memory, is left to
    /// the submission.
    #[test]
    fn copies_shaders_write_and_card_copies_are_left_to_the_submission() {
        let (len, title) = (2 * PAGE, memory(2 * PAGE, true));
        let copy = Shadow::unbacked(title as u64, memory(len, false), len as u64, false);
        copy.update(title as usize, len);
        copy.writing(title as usize + 64, 64);
        write(title, 8, 1);
        assert_eq!(copy.update_ahead(title as usize, len), None, "a range shaders may be writing");

        let (len, title) = (2 * PAGE, memory(2 * PAGE, true));
        let card = Shadow::unbacked(title as u64, memory(len, false), len as u64, true);
        card.update(title as usize, len);
        assert!(!card.ahead_kind());
        assert_eq!(card.update_ahead(title as usize, len), None, "in the card's memory");

        let (len, title) = (PAGE, memory(PAGE, false));
        let plain = Shadow::unbacked(title as u64, memory(len, false), len as u64, false);
        plain.update(title as usize, len);
        assert!(!plain.ahead_kind(), "not write-watched");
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
        assert!(!found.walk(steps[..].iter()), "it ends at the copy");
        let spans: Vec<(*const Shadow, usize, usize)> = found.spans.iter().map(|s| (Arc::as_ptr(&s.0), s.1, s.2)).collect();
        assert_eq!(spans, [(Arc::as_ptr(&a), 0x10_0040, 0x10_0110), (Arc::as_ptr(&b), 0x20_0000, 0x20_0040)]);
        let mut all = Spans::default();
        assert!(all.walk(steps[4..].iter()), "nothing that writes");
        assert_eq!(all.spans.len(), 1);
    }
}
