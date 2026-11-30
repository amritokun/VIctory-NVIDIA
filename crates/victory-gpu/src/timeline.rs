//! Diagnostics: a timeline of a few frames. `VICTORY_TIMELINE=<file>` writes
//! one, from the first present after `VICTORY_TIMELINE_AT` seconds (60) on
//! and for `VICTORY_TIMELINE_FRAMES` frames (3);
//! `VICTORY_TIMELINE=<from s>[+<from s>..],<frames>,<file>` one for each of
//! the times (each in a file of its own, numbered: `timeline.001.json`; up to
//! 600 frames each): a Chrome trace (JSON, for
//! `chrome://tracing` or Perfetto) and beside it a text summary (`.txt`)
//! with the chain of work and waits each frame's present came out of.
//! When no present comes for `VICTORY_TIMELINE_STALL` seconds (10; 0: never)
//! while it records, what it has is written, `.stall` in the file's name.
//!
//! What is recorded while it runs, by every thread:
//! - spans of ours ([`span`]): the title's calls, the submitting thread's
//!   stages, the relay's, the pools' jobs, texture and streaming work;
//! - waits and the wake-ups that end them ([`hooks`]): the functions the
//!   title's threads wait with (its imports are bound to wrappers) and those
//!   our own code does (the entries of our own import table: every contended
//!   lock, condition and park of the standard library is a `WaitOnAddress`),
//!   each with the thread that woke it and where it waited;
//! - kernel calls on the address space that took long;
//! - the card: when each submission began and ended on it (timestamps).
//!
//! Without the variable nothing is wrapped and a span is one load of a
//! flag; a build without `diagnostics` has nothing of it.
//!
//! More detail, each off unless exactly `1` and nothing without a timeline
//! (for the 250 ms hangs at a present, where the summary's chain of waits
//! and wakes was a guess; `docs/diagnostics.md`):
//! - `VICTORY_WAKE_DIAG`: long single-handle waits and the signals of a
//!   handle waited on, as calls with their result, last error and stack;
//! - `VICTORY_FENCE_DIAG`: the console fences' sets, step by step;
//! - `VICTORY_HOST_FENCE_DIAG`: the host fence's signals and waits;
//! - `VICTORY_SAMPLE_ALL`, or `VICTORY_SAMPLE_TIDS_FILE=<file>` (with
//!   `VICTORY_SAMPLE_REGISTERS`): samples of every thread, or of the threads
//!   named in the file, instead of the title's submitting threads.

#[cfg(all(windows, feature = "diagnostics"))]
mod hooks;
#[cfg(all(windows, feature = "diagnostics"))]
mod record;
#[cfg(all(windows, feature = "diagnostics"))]
mod report;

#[cfg(all(windows, feature = "diagnostics"))]
pub use hooks::import;
#[cfg(all(windows, feature = "diagnostics"))]
pub use record::{Span, span};
#[cfg(all(windows, feature = "diagnostics"))]
pub(crate) use record::{called, card_wait, on, polled, presented, sent, ticks, title_thread, told};
#[cfg(all(windows, feature = "diagnostics"))]
pub(crate) use record::{FenceObservation, fence_diagnostic_enabled, fence_observation, host_fence_enabled, host_fence_event};

/// A dependency observed at this instant. The id is process-local.
#[inline(always)]
pub(crate) fn point(_name: &'static str, _id: u64) {
    #[cfg(all(windows, feature = "diagnostics"))]
    if record::on() {
        let now = record::ticks();
        record::put(record::Kind::Point, _name, (now, now), _id, 0, 0);
    }
}

/// A span of ours: from where it is made until it is dropped.
#[cfg(not(all(windows, feature = "diagnostics")))]
pub struct Span;

#[cfg(not(all(windows, feature = "diagnostics")))]
impl Span {
    /// The span ends here and another begins.
    #[inline(always)]
    pub fn next(&mut self, _name: &'static str) {}

    /// The span ends here.
    #[inline(always)]
    pub fn end(self) {}
}

/// A span named `name`.
#[cfg(not(all(windows, feature = "diagnostics")))]
#[inline(always)]
pub fn span(_name: &'static str) -> Span {
    Span
}
