//! Diagnostics: who touches what the copy-back stored
//! (`VICTORY_BACK_READS`; off unless set; diagnostics builds only).
//!
//! Ported from Dathinel/victory-4gb (`crates/victory-gpu/src/backreads.rs`,
//! commit c36971b and after), adapted to this tree: every store of what
//! shaders wrote goes through `shadow::put_changed` at the title's
//! addresses (no view of our own here), so the copy that stores is told by
//! [`copy_scope`] on the thread, a merge's read of the page ends its last
//! store in `crate::host::read_into` ([`before`] there), looks are taken of
//! those stores too (a trimmed page touched again is a soft fault Windows
//! resolves; no byte or protection changes), and "the title wrote" is the
//! guard's clean bit, and with `VICTORY_BACK_READS_WRITES` the journal and
//! the write faults ([`journal_note`], [`title_fault`]).
//!
//! More to see, each off unless set (`1`), each read once:
//!
//! - `VICTORY_BACK_READS_KIND`: what each buffer of the table is (a title
//!   buffer or a window of memory outside buffers; its copy in the card's
//!   memory, in card memory the CPU maps, write-combined title memory, in
//!   place, written by shaders), so a row says what kind of copy wastes.
//! - `VICTORY_BACK_READS_TIME`: the CPU time of each buffer's merges, its
//!   looks for title bytes under flights and its refreshes; the table is
//!   then ranked by time, not bytes.
//! - `VICTORY_BACK_READS_CSV=<file>`: every summary also as rows of a CSV
//!   file (one per buffer and interval), for charts and comparing runs.
//! - `VICTORY_BACK_READS_WRITES`: the title's writes after a store, also
//!   where no guard tells them: write-watched memory (the first asking that
//!   finds the page written after our store is the store itself; any later
//!   one is a writer since, so this is a lower bound) and guarded memory
//!   (a write fault there is never ours: our stores open the guard first).
//! - `VICTORY_REFRESH_WATCH`: the other way, title memory to its copies:
//!   per buffer, the refreshes that ran, those that copied nothing, the
//!   bytes they copied (and their time with `VICTORY_BACK_READS_TIME`). Works
//!   without `VICTORY_BACK_READS`.
//! - `VICTORY_BACK_READS_SCENE`: the interval's frame rate and draws a frame
//!   in each summary, so a heavy street and a quiet room are told apart.
//! - `VICTORY_BACK_READS_WAITS`: the submissions' waits for the card (for
//!   flights to land), per buffer: the waits `crate::host` already blames on
//!   a range of title memory (read while shaders write it, changed under
//!   shader writes) go to the copy that holds it, others (a synchronous
//!   submission, a present, lists in the air) to no buffer; so a row tells
//!   copying from waiting.
//! - `VICTORY_BACK_READS_SPLIT_MB=<n>`: copies of more than `n` MB are counted
//!   by region of `n` MB, not as one (a title's big pool of GPU memory is one
//!   buffer, and which part of it costs is what is worth knowing).
//!
//! With `VICTORY_BACK_READS_TIME` the time spent preparing submissions
//! (`Host::submit`, the frame line's "the submitting thread", the one frames
//! wait for: `victory-submit` with `VICTORY_ASYNC_SUBMIT=1`, the title's
//! thread without) is also told apart from the helpers'.
//!
//! What shaders wrote is fetched from the card and merged into title
//! memory after every submission (`Shadow::card_merge_relay`,
//! `Shadow::relay_merge`), 41 to 59 MB a frame in the first room, whether
//! or not anything reads those bytes there afterwards. This module counts,
//! per frame and per host copy, what happens to each stored 64 KiB page of
//! title memory between one store and the next: which reader of ours took
//! it, whether the title wrote it, and (for one page in [`SAMPLE`], view
//! memory stored through a view of our own only) whether ANYTHING touched
//! it through the title's addresses.
//!
//! The touch is seen without changing a byte or a protection. After the
//! store the 4 KiB pages of the stored stretch are taken out of the
//! process's working set at every title address that shows them
//! (`VirtualUnlock` of pages that are not locked: the documented way, as
//! `crate::pipeline::library::trim` does for the pipeline file). The bytes
//! stay in physical memory (our own view of the section holds the same
//! pages valid). The next access through a title address, by the title, by
//! a reader of ours or by the kernel on someone's behalf, is a soft fault
//! that Windows resolves by itself and that puts the page back in the
//! working set, where `QueryWorkingSetEx` shows it. Nothing faults into a
//! handler, a kernel call that reads or writes the page succeeds as
//! before, a read-only guard stays read-only and still takes the title's
//! writes. Measured on this PC (a probe outside the game): 5.4
//! us to trim a 64 KiB piece beside six running threads, 2.8 us to ask
//! about its 16 pages, 0.89 us for each 4 KiB page somebody then reads.
//!
//! Values: `1` counts only (stores, readers of ours, title writes; no
//! page leaves the working set); `2` also looks at one page in [`SAMPLE`];
//! `alt` is twenty seconds of `2` and twenty of `1` in turn, each change
//! said in the log, so that the look's own cost shows in the frame log.
//!
//! What a look cannot tell: WHO touched. A reader of ours is told apart by
//! the hooks in `crate::host` (`read_into`, `copy_mapped`, `write_mapped`);
//! a touch with no hook and no write is "something else", which is the
//! title's own reads at most (it also holds readers of ours that read in
//! place with no hook: a texture's refresh in place, the rectangle
//! vertices of `crate::draw`, and host libraries called by the title).

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, OnceLock};

use crate::watch::PAGE;

const KERNEL_PAGE: usize = 4096;
/// One stored page in this many is looked at (`2`, `alt`).
const SAMPLE: u64 = 8;
/// A stored page not stored again within this many frames is closed.
const KEEP: u64 = 8;
/// Frames between two summary lines; the buffers' table follows every
/// eighth of them.
const EVERY: f64 = 256.0;

/// Readers of ours, as bits of `Seen::layer`.
pub(crate) const MERGE: u8 = 0;
pub(crate) const REFRESH: u8 = 1;
const REFRESH_OTHER: u8 = 2;
pub(crate) const UNDER: u8 = 3;
pub(crate) const TITLE_COPY: u8 = 4;
const STORE: u8 = 5;
const OTHER: u8 = 6;
const WHO: usize = 7;

/// 0 off, 1 counted only, 2 with looks, 3 in turn.
fn setting() -> u8 {
    static MODE: OnceLock<u8> = OnceLock::new();
    *MODE.get_or_init(|| match std::env::var("VICTORY_BACK_READS").as_deref().map(str::trim) {
        Ok("1") => 1,
        Ok("2") => 2,
        Ok("alt") => 3,
        _ => 0,
    })
}

/// Whether anything is counted at all.
pub(crate) fn on() -> bool {
    setting() != 0
}

fn kind_on() -> bool {
    crate::asked_for!("VICTORY_BACK_READS_KIND")
}
fn time_on() -> bool {
    crate::asked_for!("VICTORY_BACK_READS_TIME")
}
fn writes_on() -> bool {
    crate::asked_for!("VICTORY_BACK_READS_WRITES")
}
fn waits_on() -> bool {
    crate::asked_for!("VICTORY_BACK_READS_WAITS")
}
fn scene_on() -> bool {
    crate::asked_for!("VICTORY_BACK_READS_SCENE")
}
/// `VICTORY_REFRESH_WATCH`: the refreshes, per buffer ([`CopyScope::refreshed`]).
pub(crate) fn refresh_on() -> bool {
    crate::asked_for!("VICTORY_REFRESH_WATCH")
}
/// `VICTORY_BACK_READS_SPLIT_MB`: copies longer than this many bytes are
/// counted by region of that many bytes (0: not).
fn split_bytes() -> u64 {
    static N: OnceLock<u64> = OnceLock::new();
    *N.get_or_init(|| std::env::var("VICTORY_BACK_READS_SPLIT_MB").ok().and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(0) << 20)
}

/// The key a copy's counts go under: the copy, or with
/// `VICTORY_BACK_READS_SPLIT_MB` the region of it that `at` lies in.
fn key_for(copy: (u64, u64), at: Option<usize>) -> (u64, u64) {
    let split = split_bytes();
    match at {
        Some(at) if split > 0 && copy.1 > split && (at as u64) >= copy.0 => {
            let region = copy.0 + (at as u64 - copy.0) / split * split;
            (region, split.min(copy.0 + copy.1 - region))
        }
        _ => copy,
    }
}

thread_local! {
    /// Inside a submission's preparation ([`in_submission`]).
    static IN_SUBMIT: Cell<bool> = const { Cell::new(false) };
}

/// Whether this thread is preparing a submission now: the work the frame
/// line's "the submitting thread" counts (`Host::submit`), on whichever
/// thread runs it (ours with `VICTORY_ASYNC_SUBMIT=1`, the title's without).
fn on_submit_thread() -> bool {
    IN_SUBMIT.with(|s| s.get())
}

/// Puts back what [`in_submission`] found.
pub(crate) struct SubmitScope(bool);

impl Drop for SubmitScope {
    fn drop(&mut self) {
        IN_SUBMIT.with(|s| s.set(self.0));
    }
}

/// Until what it returns is dropped, this thread's work counts as the
/// submitting thread's (`Host::submit`; `VICTORY_BACK_READS_TIME`).
pub(crate) fn in_submission() -> Option<SubmitScope> {
    if !time_on() {
        return None;
    }
    Some(SubmitScope(IN_SUBMIT.with(|s| s.replace(true))))
}

/// `VICTORY_BACK_READS_CSV`: the file the summaries also go to.
fn csv_path() -> Option<&'static std::path::Path> {
    static PATH: OnceLock<Option<std::path::PathBuf>> = OnceLock::new();
    PATH.get_or_init(|| std::env::var_os("VICTORY_BACK_READS_CSV").filter(|v| !v.is_empty()).map(Into::into)).as_deref()
}
/// Whether a summary is made at all.
fn any_on() -> bool {
    on() || refresh_on() || waits_on()
}

/// Kinds of copy, as bits ([`kind_words`]; `Shadow::back_reads_kind`).
pub(crate) const KIND_WINDOW: u8 = 1;
pub(crate) const KIND_CARD: u8 = 2;
pub(crate) const KIND_MAPPED: u8 = 4;
pub(crate) const KIND_WC: u8 = 8;
pub(crate) const KIND_IN_PLACE: u8 = 16;
pub(crate) const KIND_SHADER_WRITTEN: u8 = 32;

fn kind_words(kind: u8) -> String {
    let mut w = vec![if kind & KIND_WINDOW != 0 { "window" } else { "buffer" }];
    for (bit, word) in [
        (KIND_CARD, "copy in card memory"),
        (KIND_MAPPED, "card memory the CPU maps"),
        (KIND_WC, "write-combined"),
        (KIND_IN_PLACE, "in place"),
        (KIND_SHADER_WRITTEN, "written by shaders"),
    ] {
        if kind & bit != 0 {
            w.push(word);
        }
    }
    w.join(", ")
}

/// Whether stored pages are looked at now.
fn looking() -> bool {
    match setting() {
        2 => true,
        3 => {
            static EPOCH: OnceLock<std::time::Instant> = OnceLock::new();
            let on = (EPOCH.get_or_init(std::time::Instant::now).elapsed().as_secs() / 20) % 2 == 1;
            static LAST: AtomicU8 = AtomicU8::new(2);
            if LAST.swap(u8::from(on), Relaxed) != u8::from(on) {
                tracing::info!(
                    "pages that came back are looked at for a touch from now (VICTORY_BACK_READS=alt): {}",
                    if on { "ON" } else { "off, counted only" }
                );
            }
            on
        }
        _ => false,
    }
}

/// Whether `page` is one of the pages looked at in `frame`: one in
/// [`SAMPLE`] by its number, another set every 512 frames.
fn sampled(page: usize, frame: u64) -> bool {
    ((page as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40) % SAMPLE == (frame / 512) % SAMPLE
}

/// Sums, of one host copy or of all.
#[derive(Default, Clone, Copy)]
struct Tally {
    /// Stretches stored, their bytes, those stored through a view of our
    /// own and their bytes, pages stored for the first time in their
    /// frame, and stores of a page stored a frame before or in the same.
    stores: u64,
    bytes: u64,
    own: u64,
    own_bytes: u64,
    pages: u64,
    again: u64,
    /// Stores followed to their end, by which reader of ours took them
    /// meanwhile ([`MERGE`]..), those whose guard was clean right after
    /// the store, and of those the ones the title wrote.
    ended: u64,
    who: [u64; WHO],
    clean: u64,
    written: u64,
    /// Stores whose pages were taken out of the working set, and those
    /// looked at afterwards.
    trimmed: u64,
    looked: u64,
    /// Of the looked at: nothing touched them (and their bytes); the
    /// title wrote; readers of ours and no write; something else (and
    /// their bytes).
    untouched: u64,
    untouched_bytes: u64,
    wrote: u64,
    ours: u64,
    other: u64,
    other_bytes: u64,
    /// Their 4 KiB pages: touched, asked about.
    small: [u64; 2],
    /// Ends: no store of the page again within [`KEEP`] frames; the
    /// runtime remapped the page; no look because a mapping was changing.
    late: u64,
    remapped: u64,
    busy: u64,
    /// CPU time (ns) of readers of ours working for this copy, by reader
    /// ([`MERGE`]..; `VICTORY_BACK_READS_TIME`).
    ns: [u64; WHO],
    /// Of it, on the thread that sends submissions (`victory-submit`).
    ns_submit: [u64; WHO],
    /// Waits for the card blamed on this copy (`VICTORY_BACK_READS_WAITS`):
    /// how many, their time by reason (title memory read while shaders
    /// write it, changed under shader writes, another reason), and of it the
    /// submitting thread's.
    waits: u64,
    wait_ns: [u64; 3],
    wait_ns_submit: u64,
    /// Refreshes that ran, those that copied nothing, bytes copied
    /// (`VICTORY_REFRESH_WATCH`).
    refreshes: u64,
    refreshed_nothing: u64,
    refreshed_bytes: u64,
    /// Stores the title was found to write after: by the journal (a second
    /// asking that found the page written), by a write fault
    /// (`VICTORY_BACK_READS_WRITES`).
    wrote_journal: u64,
    wrote_fault: u64,
}

/// A stored page, from its store to the next one.
struct Seen {
    /// The copy that stored: its number, and its title buffer's start and
    /// bytes.
    id: u64,
    copy: (u64, u64),
    /// The page's number at the address stored at.
    page: usize,
    frame: u64,
    bytes: u64,
    /// The stretch as whole 4 KiB pages: offsets in the 64 KiB page.
    from: usize,
    to: usize,
    /// The page's address in every title view that shows it.
    shown: Vec<usize>,
    /// Not ended yet.
    open: bool,
    /// Stored through a view of our own.
    own: bool,
    trimmed: bool,
    /// The guard of the page was clean right after the store.
    clean: bool,
    /// Readers of ours since the store.
    layer: u8,
}

/// What an ended store was found to be.
struct Judged {
    written: bool,
    /// By the journal, by a fault (`VICTORY_BACK_READS_WRITES`).
    noted: (bool, bool),
    /// 4 KiB pages touched, asked about.
    looked: Option<(u32, u32)>,
    busy: bool,
}

#[derive(Default)]
struct State {
    /// By page number (the address of the last store).
    seen: HashMap<usize, Seen>,
    /// Every title page number of a seen page: its key in `seen`.
    names: HashMap<usize, usize>,
    /// By copy (start, bytes), since the start, and over the interval of
    /// the summary being made (`VICTORY_BACK_READS_CSV`).
    buffers: HashMap<(u64, u64), Tally>,
    interval: HashMap<(u64, u64), Tally>,
    /// What each copy is ([`KIND_WINDOW`]..).
    kinds: HashMap<(u64, u64), u8>,
    /// The copies seen (start: bytes), to find the one a wait's address lies in.
    ranges: std::collections::BTreeMap<u64, u64>,
    /// Summed frame lines of the interval: frames a second, draws a frame,
    /// lines (`VICTORY_BACK_READS_SCENE`).
    scene: (f64, f64, f64),
    csv_rows: u64,
    since: Tally,
    all: Tally,
    frames: f64,
    lines: u64,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn state() -> MutexGuard<'static, Option<State>> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// A bit per title page number (its low 18 bits): set while the page may
/// be a seen one. What the hooks look at first, without a lock.
const BITS: usize = 1 << 18;
static TRACKED: [AtomicU64; BITS / 64] = [const { AtomicU64::new(0) }; BITS / 64];

fn bit(page: usize) -> (usize, u64) {
    let b = page & (BITS - 1);
    (b / 64, 1u64 << (b % 64))
}

fn mark(page: usize) {
    let (word, b) = bit(page);
    TRACKED[word].fetch_or(b, Relaxed);
}

fn marked(page: usize) -> bool {
    let (word, b) = bit(page);
    TRACKED[word].load(Relaxed) & b != 0
}

thread_local! {
    /// Which reader of ours this thread is now, and for which copy.
    static AS: Cell<(u8, u64)> = const { Cell::new((OTHER, 0)) };
    /// The copy whose merge or refresh runs on this thread: number, title start, bytes.
    static COPY: Cell<(u64, u64, u64)> = const { Cell::new((0, 0, 0)) };
}

/// Puts back what the thread was reading as.
pub(crate) struct Scope((u8, u64));

impl Drop for Scope {
    fn drop(&mut self) {
        AS.with(|a| a.set(self.0));
    }
}

/// Until what it returns is dropped, this thread's reads of title memory
/// count as `who`'s, for copy number `copy`.
pub(crate) fn reading_as(who: u8, copy: u64) -> Option<Scope> {
    if !any_on() {
        return None;
    }
    Some(Scope(AS.with(|a| a.replace((who, copy)))))
}

/// Puts back the copy the thread was working for; with
/// `VICTORY_BACK_READS_TIME` or `VICTORY_REFRESH_WATCH`, counts the work.
pub(crate) struct CopyScope {
    _as: Scope,
    was: (u64, u64, u64),
    who: u8,
    copy: (u64, u64),
    started: Option<std::time::Instant>,
    /// Bytes a refresh copied ([`CopyScope::refreshed`]).
    refreshed: Cell<Option<usize>>,
    /// Where in the copy the work is ([`CopyScope::at`]), for
    /// `VICTORY_BACK_READS_SPLIT_MB`.
    at: Cell<Option<usize>>,
}

impl CopyScope {
    /// The refresh this scope stands for copied `bytes` (`Shadow::update`).
    pub(crate) fn refreshed(&self, bytes: usize) {
        self.refreshed.set(Some(bytes));
    }

    /// The work is at title address `at` (`VICTORY_BACK_READS_SPLIT_MB`).
    pub(crate) fn at(&self, at: usize) {
        self.at.set(Some(at));
    }
}

impl Drop for CopyScope {
    fn drop(&mut self) {
        COPY.with(|c| c.set(self.was));
        let refreshed = self.refreshed.get().filter(|_| refresh_on());
        if self.started.is_none() && refreshed.is_none() {
            return;
        }
        let ns = self.started.map_or(0, |t| t.elapsed().as_nanos() as u64);
        let submit = on_submit_thread();
        let who = usize::from(self.who).min(WHO - 1);
        let key = key_for(self.copy, self.at.get());
        let mut guard = state();
        let s = guard.get_or_insert_with(State::default);
        if key != self.copy
            && let Some(&kind) = s.kinds.get(&self.copy)
        {
            s.kinds.insert(key, kind);
        }
        each(s, key, |t| {
            t.ns[who] += ns;
            if submit {
                t.ns_submit[who] += ns;
            }
            if let Some(bytes) = refreshed {
                t.refreshes += 1;
                t.refreshed_bytes += bytes as u64;
                if bytes == 0 {
                    t.refreshed_nothing += 1;
                }
            }
        });
    }
}

/// Until what it returns is dropped, this thread reads as `who` for copy
/// number `id` (title buffer `start`, `bytes`, of kind `kind`), and what it
/// stores through `shadow::put_changed` counts as that copy's.
pub(crate) fn copy_scope(who: u8, id: u64, start: u64, bytes: u64, kind: u8) -> Option<CopyScope> {
    let scope = reading_as(who, id)?;
    if kind_on() || waits_on() {
        let mut guard = state();
        let s = guard.get_or_insert_with(State::default);
        if kind_on() {
            s.kinds.insert((start, bytes), kind);
        }
        if waits_on() {
            s.ranges.insert(start, bytes);
        }
    }
    Some(CopyScope {
        _as: scope,
        was: COPY.with(|c| c.replace((id, start, bytes))),
        who,
        copy: (start, bytes),
        started: time_on().then(std::time::Instant::now),
        refreshed: Cell::new(None),
        at: Cell::new(None),
    })
}

/// A submission waited `us` for the card, for `reason` (0: title memory read
/// while shaders write it, 1: changed under shader writes, 2: another),
/// blamed on title address `at` (0: on no range): `crate::host`'s blame of
/// the wait, given to the copy seen that holds it
/// (`VICTORY_BACK_READS_WAITS`).
pub(crate) fn waited(at: usize, reason: usize, us: u64) {
    if !waits_on() {
        return;
    }
    let submit = on_submit_thread();
    let ns = us * 1000;
    let mut guard = state();
    let s = guard.get_or_insert_with(State::default);
    let key = match s.ranges.range(..=at as u64).next_back() {
        Some((&start, &bytes)) if at != 0 && (at as u64) < start + bytes => key_for((start, bytes), Some(at)),
        _ => (0, 0),
    };
    if key.1 != 0
        && let Some(&kind) = s.ranges.range(..=at as u64).next_back().and_then(|(&st, &b)| s.kinds.get(&(st, b)))
    {
        s.kinds.insert(key, kind);
    }
    each(s, key, |t| {
        t.waits += 1;
        t.wait_ns[reason.min(2)] += ns;
        if submit {
            t.wait_ns_submit += ns;
        }
    });
}

/// Pages' notes since their last store, by the low bits of the page number
/// (`VICTORY_BACK_READS_WRITES`): askings of the journal that found the page
/// written ([`journal_note`]) and write faults ([`title_fault`]). Two pages
/// may share a slot; it is a diagnostic.
static NOTES: [AtomicU8; BITS] = [const { AtomicU8::new(0) }; BITS];
static FAULTS: [AtomicU64; BITS / 64] = [const { AtomicU64::new(0) }; BITS / 64];

fn clear_notes(page: usize) {
    NOTES[page & (BITS - 1)].store(0, Relaxed);
    let (word, b) = bit(page);
    FAULTS[word].fetch_and(!b, Relaxed);
}

/// The journal found title page `page` written (`watch::Journal::note`,
/// with the journal held: atomics only here).
pub(crate) fn journal_note(page: usize) {
    if !on() || !writes_on() || !marked(page) {
        return;
    }
    let n = &NOTES[page & (BITS - 1)];
    if n.load(Relaxed) < u8::MAX {
        n.fetch_add(1, Relaxed);
    }
}

/// The title wrote title memory at `at` and faulted on a guard
/// (`watch::on_write`, in the handler: atomics only here).
pub(crate) fn title_fault(at: usize) {
    if !on() || !writes_on() {
        return;
    }
    let page = at / PAGE;
    if marked(page) {
        let (word, b) = bit(page);
        FAULTS[word].fetch_or(b, Relaxed);
    }
}

/// What the notes say of a seen page: (written by the journal's account,
/// written by a fault).
fn notes_of(seen: &Seen) -> (bool, bool) {
    if !writes_on() {
        return (false, false);
    }
    let journal = seen.shown.iter().any(|a| NOTES[(a / PAGE) & (BITS - 1)].load(Relaxed) >= 2);
    let fault = seen.shown.iter().any(|a| {
        let (word, b) = bit(a / PAGE);
        FAULTS[word].load(Relaxed) & b != 0
    });
    (journal, fault)
}

/// A store through `shadow::put_changed` of `[at, at + n)`, by the copy
/// of the thread's [`copy_scope`] (none known: copy 0).
pub(crate) fn stored_here(at: usize, n: usize) {
    if !on() || n == 0 {
        return;
    }
    let (id, start, bytes) = COPY.with(|c| c.get());
    // Inside one 64 KiB page at a time, as the stores here may span more.
    let mut from = at;
    let end = at + n;
    while from < end {
        let piece = (PAGE - from % PAGE).min(end - from);
        stored(id, (start, bytes), from, piece, true);
        from += piece;
    }
}

/// The landing of what shaders wrote into copy `copy` (`crate::land`): it
/// reads and stores for that copy until what this returns is dropped.
pub(crate) fn landing_scope(copy: *const crate::shadow::Shadow) -> Option<CopyScope> {
    if !any_on() || copy.is_null() {
        return None;
    }
    // SAFETY: the landing's caller holds the copy for the landing.
    let (id, start, bytes, kind) = unsafe { (*copy).back_reads_id() };
    copy_scope(MERGE, id, start, bytes, kind)
}

/// A landing is about to read and store `[at, at + len)`: the last stores of
/// its 64 KiB pages end here ([`before`]), ahead of its own touch.
pub(crate) fn before_range(at: usize, len: usize) {
    if !on() || len == 0 {
        return;
    }
    let mut page = at / PAGE;
    while page * PAGE < at + len {
        before(page * PAGE);
        page += 1;
    }
}

/// A landing stored `runs` (address, bytes), through a view of our own if
/// `own`: one store a 64 KiB page, from the first byte stored there to the
/// last, for the copy of the thread's [`landing_scope`].
pub(crate) fn stored_runs(runs: &[(usize, usize)], own: bool) {
    if !on() || runs.is_empty() {
        return;
    }
    let (id, start, bytes) = COPY.with(|c| c.get());
    let mut by_page: std::collections::BTreeMap<usize, (usize, usize)> = std::collections::BTreeMap::new();
    for &(at, n) in runs {
        if n == 0 {
            continue;
        }
        let stretch = by_page.entry(at / PAGE).or_insert((at, at + n));
        stretch.0 = stretch.0.min(at);
        stretch.1 = stretch.1.max(at + n);
    }
    for (a, b) in by_page.into_values() {
        stored(id, (start, bytes), a, b - a, own);
    }
}

/// A read of title memory `[at, at + len)` by a reader of ours: a merge's
/// read first ends the page's last store ([`before`]).
pub(crate) fn read(at: usize, len: usize) {
    if !on() || len == 0 {
        return;
    }
    if AS.with(|a| a.get().0) == MERGE {
        let mut page = at / PAGE;
        while page * PAGE < at + len {
            before(page * PAGE);
            page += 1;
        }
    }
    touched(at, len, false);
}

fn each(s: &mut State, copy: (u64, u64), f: impl Fn(&mut Tally)) {
    f(&mut s.since);
    f(&mut s.all);
    f(s.buffers.entry(copy).or_default());
    if csv_path().is_some() {
        f(s.interval.entry(copy).or_default());
    }
}

/// The 4 KiB pages of the stretch found in the working set at any of the
/// page's title addresses, and how many there are; `None` if Windows did
/// not answer.
fn valid(seen: &Seen) -> Option<(u32, u32)> {
    use windows_sys::Win32::System::ProcessStatus::{K32QueryWorkingSetEx, PSAPI_WORKING_SET_EX_INFORMATION};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let pages = ((seen.to - seen.from) / KERNEL_PAGE).min(16);
    let mut touched = [false; 16];
    for &base in &seen.shown {
        // SAFETY: plain data.
        let mut info: [PSAPI_WORKING_SET_EX_INFORMATION; 16] = unsafe { std::mem::zeroed() };
        for (i, entry) in info[..pages].iter_mut().enumerate() {
            entry.VirtualAddress = (base + seen.from + i * KERNEL_PAGE) as *mut _;
        }
        // SAFETY: `pages` entries of the size given; our own process. The
        // call reads page table state and touches no page.
        let asked = unsafe {
            K32QueryWorkingSetEx(
                GetCurrentProcess(),
                info.as_mut_ptr().cast(),
                (pages * size_of::<PSAPI_WORKING_SET_EX_INFORMATION>()) as u32,
            )
        } != 0;
        if !asked {
            return None;
        }
        for (i, entry) in info[..pages].iter().enumerate() {
            // Bit 0 of the answer: the page is in the working set.
            // SAFETY: plain data the query filled in.
            if unsafe { entry.VirtualAttributes.Flags } & 1 != 0 {
                touched[i] = true;
            }
        }
    }
    Some((touched[..pages].iter().filter(|&&t| t).count() as u32, pages as u32))
}

/// Takes the stretch's 4 KiB pages out of the working set at every title
/// address of the page; false, with nothing done, while the runtime
/// changes a mapping.
fn trim(shown: &[usize], from: usize, to: usize) -> bool {
    use windows_sys::Win32::System::Memory::VirtualUnlock;
    // No mapping changes until the addresses have been used.
    let Some(_still) = crate::watch::title_memory_reading_now() else {
        return false;
    };
    for &base in shown {
        // SAFETY: only the working set changes. Unlocking pages that are
        // not locked fails, as expected, and takes them out of it; an
        // address with nothing mapped fails and does nothing. Each range
        // lies inside one 64 KiB page, so inside one view.
        unsafe { VirtualUnlock((base + from) as *const _, to - from) };
    }
    true
}

/// Looks at an ended store, with no lock of ours held: whether the title
/// wrote the page (a store through our own view that left the guard
/// clean: the guard is open now, or the journal found the page written
/// since), and which of its trimmed pages are back in the working set.
fn judge(seen: &Seen) -> Judged {
    let written = seen.own && seen.clean && !crate::watch::guard_clean(seen.page);
    let looked = if seen.trimmed {
        match crate::watch::title_memory_reading_now() {
            Some(_still) => valid(seen),
            None => None,
        }
    } else {
        None
    };
    let noted = notes_of(seen);
    Judged { written: written || noted.0 || noted.1, noted, looked, busy: seen.trimmed && looked.is_none() }
}

/// Counts an ended store. `how`: 0 the page's next store, 1 none within
/// [`KEEP`] frames, 2 a remapping.
fn tally(s: &mut State, seen: &Seen, judged: &Judged, how: u8) {
    let (layer, bytes, guarded) = (seen.layer, seen.bytes, seen.own && seen.clean);
    let (written, looked, busy) = (judged.written, judged.looked, judged.busy);
    let noted = judged.noted;
    each(s, seen.copy, |t| {
        t.ended += 1;
        if noted.0 {
            t.wrote_journal += 1;
        }
        if noted.1 {
            t.wrote_fault += 1;
        }
        for (who, count) in t.who.iter_mut().enumerate() {
            if layer & (1 << who) != 0 {
                *count += 1;
            }
        }
        if guarded {
            t.clean += 1;
        }
        if written {
            t.written += 1;
        }
        match how {
            1 => t.late += 1,
            2 => t.remapped += 1,
            _ => {}
        }
        if busy {
            t.busy += 1;
        }
        if let Some((touched, asked)) = looked {
            t.looked += 1;
            t.small[0] += u64::from(touched);
            t.small[1] += u64::from(asked);
            if touched == 0 {
                t.untouched += 1;
                t.untouched_bytes += bytes;
            } else if written {
                t.wrote += 1;
            } else if layer != 0 {
                t.ours += 1;
            } else {
                t.other += 1;
                t.other_bytes += bytes;
            }
        }
    });
}

/// A merge is about to read title memory at `at` and may store there: the
/// page's last store ends here, before our own read touches the page.
/// Called by the thread that copies back, ahead of the merge's read.
pub(crate) fn before(at: usize) {
    if !on() {
        return;
    }
    let page = at / PAGE;
    if !marked(page) {
        return;
    }
    let (key, mut seen) = {
        let mut guard = state();
        let Some(s) = guard.as_mut() else {
            return;
        };
        let Some(&key) = s.names.get(&page) else {
            return;
        };
        if !s.seen.get(&key).is_some_and(|seen| seen.open) {
            return;
        }
        let Some(seen) = s.seen.remove(&key) else {
            return;
        };
        (key, seen)
    };
    let judged = judge(&seen);
    let mut guard = state();
    let Some(s) = guard.as_mut() else {
        return;
    };
    tally(s, &seen, &judged, 0);
    seen.open = false;
    // Kept, closed, for "stored again within a frame".
    s.seen.entry(key).or_insert(seen);
}

/// A merge of copy `id` (title buffer `copy`: start, bytes) stored
/// `[at, at + n)` of title memory, inside one 64 KiB page; `own`: through
/// a view of our own (`Shadow::put_back_own`), else through the kernel at
/// the title's address.
pub(crate) fn stored(id: u64, copy: (u64, u64), at: usize, n: usize, own: bool) {
    if !on() || n == 0 {
        return;
    }
    let page = at / PAGE;
    let base = page * PAGE;
    let from = (at - base) & !(KERNEL_PAGE - 1);
    let to = (at - base + n).min(PAGE).next_multiple_of(KERNEL_PAGE);
    let frame = crate::frame::current();
    // Asked with no lock of ours held.
    let mut shown = crate::inplace::pages_of(base);
    let many = shown.len() > crate::watch::MANY_VIEWS;
    if shown.is_empty() || many {
        shown = vec![base];
    }
    let clean = own && crate::watch::guard_clean(page);
    // Only what went through our own view: its pages stay in physical
    // memory whatever happens to the title's addresses (our view holds
    // them), and the guard tells the title's writes there.
    let trimmed = own && !many && looking() && sampled(page, frame) && trim(&shown, from, to);
    let whole = copy;
    let copy = key_for(copy, Some(at));
    let mut guard = state();
    let s = guard.get_or_insert_with(State::default);
    if copy != whole
        && let Some(&kind) = s.kinds.get(&whole)
    {
        s.kinds.insert(copy, kind);
    }
    let key = s.names.get(&page).copied().unwrap_or(page);
    let old = s.seen.remove(&key);
    let (again, first) = match &old {
        Some(old) => (old.frame + 1 >= frame, old.frame != frame),
        None => (false, true),
    };
    if let Some(old) = old {
        if old.open {
            // A store with no `before` ahead of it: ended unlooked.
            tally(s, &old, &Judged { written: false, noted: (false, false), looked: None, busy: old.trimmed }, 0);
        }
        for a in &old.shown {
            s.names.remove(&(a / PAGE));
        }
    }
    each(s, copy, |t| {
        t.stores += 1;
        t.bytes += n as u64;
        if own {
            t.own += 1;
            t.own_bytes += n as u64;
        }
        if first {
            t.pages += 1;
        }
        if again {
            t.again += 1;
        }
        if trimmed {
            t.trimmed += 1;
        }
    });
    for a in &shown {
        s.names.insert(a / PAGE, page);
        mark(a / PAGE);
        clear_notes(a / PAGE);
    }
    s.seen.insert(
        page,
        Seen { id, copy, page, frame, bytes: n as u64, from, to, shown, open: true, own, trimmed, clean, layer: 0 },
    );
}

/// A reader of ours reads title memory `[at, at + len)` (`store`: it
/// writes there through the kernel, as a merge does the old way). The
/// seen pages whose stored stretch it meets are noted read by it.
pub(crate) fn touched(at: usize, len: usize, store: bool) {
    if !on() || len == 0 {
        return;
    }
    let end = at.saturating_add(len);
    let (first, last) = (at / PAGE, (end - 1) / PAGE);
    if last - first > 1 << 16 || !(first..=last).any(marked) {
        return;
    }
    let (who, copy) = AS.with(|a| a.get());
    let mut guard = state();
    let Some(s) = guard.as_mut() else {
        return;
    };
    for page in first..=last {
        let Some(&key) = s.names.get(&page) else {
            continue;
        };
        let Some(seen) = s.seen.get_mut(&key) else {
            continue;
        };
        if !seen.open {
            continue;
        }
        let base = page * PAGE;
        let (a, b) = (at.max(base) - base, end.min(base + PAGE) - base);
        if a >= seen.to || b <= seen.from {
            continue;
        }
        let who = if store {
            STORE
        } else if who == REFRESH && copy != seen.id {
            REFRESH_OTHER
        } else {
            who
        };
        seen.layer |= 1 << who;
    }
}

/// The runtime mapped or unmapped title memory `[at, at + len)`
/// (`crate::watch::title_memory_remapped`): the seen pages there end,
/// unlooked (their addresses show something else from now on).
pub(crate) fn remapped(at: usize, len: usize) {
    if !on() || len == 0 {
        return;
    }
    let (first, last) = (at / PAGE, (at.saturating_add(len) - 1) / PAGE);
    let mut guard = state();
    let Some(s) = guard.as_mut() else {
        return;
    };
    if s.names.is_empty() {
        return;
    }
    let keys: Vec<usize> = if last - first < s.names.len() {
        (first..=last).filter_map(|page| s.names.get(&page).copied()).collect()
    } else {
        s.names.iter().filter(|(page, _)| (first..=last).contains(*page)).map(|(_, key)| *key).collect()
    };
    for key in keys {
        // (A key may be named twice: two addresses of one page.)
        let Some(seen) = s.seen.remove(&key) else {
            continue;
        };
        if seen.open {
            tally(s, &seen, &Judged { written: false, noted: (false, false), looked: None, busy: false }, 2);
        }
        for a in &seen.shown {
            s.names.remove(&(a / PAGE));
        }
    }
}

/// The sums as text, each divided by `per` (frames, or 1 for totals).
fn words(t: &Tally, per: f64) -> String {
    let n = |v: u64| v as f64 / per;
    let mb = |v: u64| v as f64 / per / (1 << 20) as f64;
    let stores = format!(
        "{:.1} stretches {:.2} MB stored in {:.1} pages ({:.1} stretches {:.2} MB through views of our own; the rest the \
         old way, counted and never looked at); {:.1} were of a page stored a frame before or in the same frame",
        n(t.stores),
        mb(t.bytes),
        n(t.pages),
        n(t.own),
        mb(t.own_bytes),
        n(t.again),
    );
    let readers = format!(
        "{:.1} stores followed to their end, taken meanwhile by: a refresh of the copy that stored {:.1}, a refresh of \
         another copy {:.1}, another merge {:.1}, the look for title bytes under flights {:.1}, a title copy or a fill \
         {:.1}, a store the old way {:.1}, another reader of ours {:.1}; the guard was clean after {:.1} stores and the \
         title wrote {:.1} of those",
        n(t.ended),
        n(t.who[REFRESH as usize]),
        n(t.who[REFRESH_OTHER as usize]),
        n(t.who[MERGE as usize]),
        n(t.who[UNDER as usize]),
        n(t.who[TITLE_COPY as usize]),
        n(t.who[STORE as usize]),
        n(t.who[OTHER as usize]),
        n(t.clean),
        n(t.written),
    );
    let looks = format!(
        "looked at {:.1} of {:.1} taken out of the working set (one page in {SAMPLE}): untouched {:.1} ({:.2} MB), \
         written by the title {:.1}, touched with readers of ours and no write {:.1}, touched by something else (the \
         title's reads at most) {:.1} ({:.2} MB); of their 4 KiB pages {:.1} of {:.1} were touched; ended with no store \
         of the page again in {KEEP} frames {:.1}, by a remapping {:.1}, with no look because a mapping was changing {:.1}",
        n(t.looked),
        n(t.trimmed),
        n(t.untouched),
        mb(t.untouched_bytes),
        n(t.wrote),
        n(t.ours),
        n(t.other),
        mb(t.other_bytes),
        n(t.small[0]),
        n(t.small[1]),
        n(t.late),
        n(t.remapped),
        n(t.busy),
    );
    let mut out = format!("{stores}; {readers}; {looks}");
    if writes_on() {
        out += &format!(
            "; the title wrote after (VICTORY_BACK_READS_WRITES): by the journal {:.1}, by a write fault {:.1}",
            n(t.wrote_journal),
            n(t.wrote_fault)
        );
    }
    if time_on() {
        let ms = |v: u64| v as f64 / per / 1e6;
        out += &format!(
            "; CPU time (VICTORY_BACK_READS_TIME): merges {:.2} ms, refreshes {:.2} ms, title bytes under flights {:.2} ms; \
             of it on the thread that sends submissions: merges {:.2} ms, refreshes {:.2} ms, under flights {:.2} ms",
            ms(t.ns[MERGE as usize]),
            ms(t.ns[REFRESH as usize]),
            ms(t.ns[UNDER as usize]),
            ms(t.ns_submit[MERGE as usize]),
            ms(t.ns_submit[REFRESH as usize]),
            ms(t.ns_submit[UNDER as usize])
        );
    }
    if waits_on() {
        let ms = |v: u64| v as f64 / per / 1e6;
        out += &format!(
            "; waits for the card (VICTORY_BACK_READS_WAITS): {:.2} waits, {:.2} ms for title memory read while shaders write it, \
             {:.2} ms for title memory changed under shader writes, {:.2} ms another reason; {:.2} ms of it on the submitting thread",
            n(t.waits),
            ms(t.wait_ns[0]),
            ms(t.wait_ns[1]),
            ms(t.wait_ns[2]),
            ms(t.wait_ns_submit)
        );
    }
    if refresh_on() {
        out += &format!(
            "; refreshes (VICTORY_REFRESH_WATCH): {:.1} ran, {:.1} of them copied nothing, {:.2} MB copied",
            n(t.refreshes),
            n(t.refreshed_nothing),
            mb(t.refreshed_bytes)
        );
    }
    out
}

/// The ten copies with the most bytes stored, and everything, since the
/// start.
fn table(s: &State) {
    let mut rows: Vec<(&(u64, u64), &Tally)> = s.buffers.iter().collect();
    if time_on() {
        rows.sort_by_key(|(_, t)| {
            std::cmp::Reverse((t.ns_submit.iter().sum::<u64>() + t.wait_ns_submit, t.ns.iter().sum::<u64>() + t.wait_ns.iter().sum::<u64>()))
        });
    } else {
        rows.sort_by_key(|(_, t)| std::cmp::Reverse(t.bytes + t.refreshed_bytes));
    }
    tracing::info!(
        "what came back from the card and who touched it, since the start (VICTORY_BACK_READS), totals not per frame: {} \
         buffers; all of them: {}",
        rows.len(),
        words(&s.all, 1.0)
    );
    for ((start, len), t) in rows.into_iter().take(10) {
        let kind = match s.kinds.get(&(*start, *len)) {
            Some(&k) if kind_on() => format!(" [{}]", kind_words(k)),
            _ => String::new(),
        };
        if (*start, *len) == (0, 0) {
            tracing::info!("  no one copy (waits blamed on no range): {}", words(t, 1.0));
            continue;
        }
        tracing::info!("  copy of {start:#x}+{len:#x}{kind}: {}", words(t, 1.0));
    }
}

/// Appends the interval's rows to the CSV file (`VICTORY_BACK_READS_CSV`):
/// one per buffer, sums over the interval (not per frame), and one row
/// `all` for every buffer together.
fn csv(s: &mut State, path: &std::path::Path, interval: &HashMap<(u64, u64), Tally>, frames: f64, fps: f64, draws: f64) {
    use std::io::Write;
    let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) else {
        return;
    };
    if s.csv_rows == 0 {
        let _ = writeln!(
            file,
            "interval,frame,frames,fps,draws_per_frame,copy_start,copy_bytes,kind,stores,stored_bytes,stores_ended,\
             taken_by_refresh,taken_by_other_refresh,taken_by_merge,taken_by_under,taken_by_other_reader,looked,untouched,\
             untouched_bytes,title_wrote,ours_only,other,other_bytes,wrote_journal,wrote_fault,merge_ms,refresh_ms,under_ms,\
             refreshes,refreshed_nothing,refreshed_bytes,merge_submit_ms,refresh_submit_ms,under_submit_ms,\
             waits,wait_read_ms,wait_stale_ms,wait_other_ms,wait_submit_ms"
        );
    }
    s.csv_rows += 1;
    let (interval_no, frame) = (s.csv_rows, crate::frame::current());
    let row = |copy: String, kind: String, t: &Tally| {
        format!(
            "{interval_no},{frame},{frames:.0},{fps:.2},{draws:.0},{copy},{kind},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{:.3},{:.3},{:.3},{},{},{},{:.3},{:.3},{:.3},{},{:.3},{:.3},{:.3},{:.3}",
            t.stores,
            t.bytes,
            t.ended,
            t.who[REFRESH as usize],
            t.who[REFRESH_OTHER as usize],
            t.who[MERGE as usize],
            t.who[UNDER as usize],
            t.who[OTHER as usize],
            t.looked,
            t.untouched,
            t.untouched_bytes,
            t.wrote,
            t.ours,
            t.other,
            t.other_bytes,
            t.wrote_journal,
            t.wrote_fault,
            t.ns[MERGE as usize] as f64 / 1e6,
            t.ns[REFRESH as usize] as f64 / 1e6,
            t.ns[UNDER as usize] as f64 / 1e6,
            t.refreshes,
            t.refreshed_nothing,
            t.refreshed_bytes,
            t.ns_submit[MERGE as usize] as f64 / 1e6,
            t.ns_submit[REFRESH as usize] as f64 / 1e6,
            t.ns_submit[UNDER as usize] as f64 / 1e6,
            t.waits,
            t.wait_ns[0] as f64 / 1e6,
            t.wait_ns[1] as f64 / 1e6,
            t.wait_ns[2] as f64 / 1e6,
            t.wait_ns_submit as f64 / 1e6,
        )
    };
    let mut all = Tally::default();
    for ((start, len), t) in interval {
        let kind = s.kinds.get(&(*start, *len)).map_or(String::new(), |&k| kind_words(k).replace(", ", "+"));
        let _ = writeln!(file, "{}", row(format!("{start:#x},{len}"), kind, t));
        add(&mut all, t);
    }
    let _ = writeln!(file, "{}", row("all,".into(), String::new(), &all));
}

/// `into` += `t`, field by field.
fn add(into: &mut Tally, t: &Tally) {
    for (a, b) in [
        (&mut into.stores, t.stores),
        (&mut into.bytes, t.bytes),
        (&mut into.ended, t.ended),
        (&mut into.looked, t.looked),
        (&mut into.untouched, t.untouched),
        (&mut into.untouched_bytes, t.untouched_bytes),
        (&mut into.wrote, t.wrote),
        (&mut into.ours, t.ours),
        (&mut into.other, t.other),
        (&mut into.other_bytes, t.other_bytes),
        (&mut into.wrote_journal, t.wrote_journal),
        (&mut into.wrote_fault, t.wrote_fault),
        (&mut into.refreshes, t.refreshes),
        (&mut into.refreshed_nothing, t.refreshed_nothing),
        (&mut into.refreshed_bytes, t.refreshed_bytes),
        (&mut into.waits, t.waits),
        (&mut into.wait_ns_submit, t.wait_ns_submit),
    ] {
        *a += b;
    }
    for i in 0..WHO {
        into.who[i] += t.who[i];
        into.ns[i] += t.ns[i];
        into.ns_submit[i] += t.ns_submit[i];
    }
    for i in 0..3 {
        into.wait_ns[i] += t.wait_ns[i];
    }
}

unsafe extern "C" {
    fn atexit(f: extern "C" fn()) -> i32;
}

/// At process exit (not reached when the process is ended from outside:
/// the table is also logged with every eighth line).
extern "C" fn at_exit() {
    if let Ok(guard) = STATE.try_lock()
        && let Some(s) = guard.as_ref()
    {
        table(s);
    }
}

/// With the frame-rate line, over `frames` more frames: stores not
/// followed by another within [`KEEP`] frames end here, and every
/// [`EVERY`] frames the sums are said.
pub(crate) fn line(frames: f64, fps: f64, draws: f64) {
    if !any_on() {
        return;
    }
    static AT_EXIT: std::sync::Once = std::sync::Once::new();
    // SAFETY: registers a function with the host CRT's exit table.
    AT_EXIT.call_once(|| unsafe {
        atexit(at_exit);
    });
    let frame = crate::frame::current();
    let old: Vec<Seen> = {
        let mut guard = state();
        let s = guard.get_or_insert_with(State::default);
        let keys: Vec<usize> = s.seen.iter().filter(|(_, seen)| seen.frame + KEEP < frame).map(|(key, _)| *key).collect();
        let old: Vec<Seen> = keys.into_iter().filter_map(|key| s.seen.remove(&key)).collect();
        old
    };
    // Looked at with no lock of ours held.
    let judged: Vec<Option<Judged>> = old.iter().map(|seen| seen.open.then(|| judge(seen))).collect();
    let mut guard = state();
    let s = guard.get_or_insert_with(State::default);
    for (seen, judged) in old.iter().zip(&judged) {
        if let Some(judged) = judged {
            tally(s, seen, judged, 1);
        }
    }
    // The names of what is gone, and the hooks' filter anew (a hook that
    // looks while it is rebuilt may miss one read).
    let seen = &s.seen;
    s.names.retain(|_, key| seen.contains_key(key));
    for word in &TRACKED {
        word.store(0, Relaxed);
    }
    for page in s.names.keys() {
        mark(*page);
    }
    s.frames += frames;
    s.scene.0 += fps;
    s.scene.1 += draws;
    s.scene.2 += 1.0;
    if s.frames < EVERY {
        return;
    }
    let (since, over) = (std::mem::take(&mut s.since), std::mem::replace(&mut s.frames, 0.0));
    let scene = std::mem::take(&mut s.scene);
    let (fps, draws) = if scene.2 > 0.0 { (scene.0 / scene.2, scene.1 / scene.2) } else { (0.0, 0.0) };
    let scene_words =
        if scene_on() { format!(" at {fps:.1} fps and {draws:.0} draws a frame (VICTORY_BACK_READS_SCENE)") } else { String::new() };
    tracing::info!(
        "what came back from the card and who touched it, per frame over {over:.0} frames{scene_words} (VICTORY_BACK_READS={}): {}",
        std::env::var("VICTORY_BACK_READS").unwrap_or_default(),
        words(&since, over)
    );
    if let Some(path) = csv_path() {
        let interval = std::mem::take(&mut s.interval);
        csv(s, path, &interval, over, fps, draws);
    }
    s.lines += 1;
    if s.lines.is_multiple_of(8) {
        table(s);
    }
}
