//! Diagnostics (default-off `VICTORY_SUBMIT_SPLIT=1`): split each submission's
//! time into ExecuteCommandLists / Signal+SetEventOnCompletion / the fence
//! WaitForSingleObject, and keep the longest wait with its fence delta (the
//! submitted value minus the fence's completed value just before the wait, i.e.
//! how many submissions were still in the air). One queue + strict per-submission
//! wait means this delta should be 0 if nothing is backed up.
#![cfg(feature = "diagnostics")]

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// Which phase. Also the index into [`NS`].
#[derive(Clone, Copy)]
pub(crate) enum K { Ecl = 0, Signal = 1, Wait = 2 }

/// Summed nanoseconds per phase: [0]=ExecuteCommandLists [1]=Signal+SetEvent [2]=WaitForSingleObject.
static NS: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
/// Submission count these cover.
static SUBS: AtomicU64 = AtomicU64::new(0);
/// The single longest wait: [0]=wait ns, [1]=submitted value waited on,
/// [2]=fence completed value just before the wait, [3]=delta (in flight).
static LONGEST: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_SUBMIT_SPLIT").is_some_and(|v| v == "1"))
}

pub(crate) fn add_ns(k: K, ns: u64) {
    if on() { NS[k as usize].fetch_add(ns, Relaxed); }
}

pub(crate) fn note_wait(wait_ns: u64, submitted: u64, completed_before: u64) {
    if !on() { return; }
    SUBS.fetch_add(1, Relaxed);
    NS[K::Wait as usize].fetch_add(wait_ns, Relaxed);
    if wait_ns > LONGEST[0].load(Relaxed) {
        let delta = submitted.saturating_sub(completed_before);
        LONGEST[0].store(wait_ns, Relaxed);
        LONGEST[1].store(submitted, Relaxed);
        LONGEST[2].store(completed_before, Relaxed);
        LONGEST[3].store(delta, Relaxed);
    }
}

/// [ecl_ns, signal_ns, wait_ns, subs, longest_wait_ns, longest_submitted, longest_completed_before, longest_delta]
pub(crate) fn take() -> [u64; 8] {
    if !on() { return [0; 8]; }
    [NS[0].swap(0, Relaxed), NS[1].swap(0, Relaxed), NS[2].swap(0, Relaxed), SUBS.swap(0, Relaxed),
     LONGEST[0].swap(0, Relaxed), LONGEST[1].swap(0, Relaxed), LONGEST[2].swap(0, Relaxed), LONGEST[3].swap(0, Relaxed)]
}
