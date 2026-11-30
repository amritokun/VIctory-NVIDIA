//! Partition the fence observer's empty time using the last observed lane state.
//! With VICTORY_QUEUE_GAPS=1, the submit bins also partition `submit_work`.
//! They time the submission owner at phase boundaries. An auxiliary ask only
//! counts while the owner waits for it. Refresh includes batched front/ahead
//! and flush work (including clean checks and time waiting for helpers).
//! List walking, individual refreshes outside those batches, ask cleanup,
//! and copy-back remain in the rest bin. These are observed wall times.
#[cfg(windows)]
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lane {
    Unknown,
    NoEntries,
    Recording,
    Fence,
    Value,
    Mixed,
    Notified,
}

impl Lane {
    pub(crate) fn heads(mut reasons: impl Iterator<Item = Lane>) -> Self {
        let Some(first) = reasons.next() else {
            return Self::Unknown;
        };
        if reasons.all(|r| r == first) {
            first
        } else {
            Self::Mixed
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Change {
    Empty(bool),
    Work(bool),
    Park(Lane),
    Notify,
    Resume,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SubmitPhase {
    Rest,
    AskInline,
    AskAuxWait,
    Refresh,
}

struct Clock {
    last: u64,
    empty: bool,
    working: bool,
    parked: bool,
    lane: Lane,
    // The first seven indices are Lane, the last is marked submit work.
    bins: [u64; 8],
    submit_phase: SubmitPhase,
    submit_bins: [u64; 4],
    #[cfg(windows)]
    owner: Option<std::thread::ThreadId>,
}

impl Clock {
    const fn new() -> Self {
        Self {
            last: 0,
            empty: false,
            working: false,
            parked: false,
            lane: Lane::Unknown,
            bins: [0; 8],
            submit_phase: SubmitPhase::Rest,
            submit_bins: [0; 4],
            #[cfg(windows)]
            owner: None,
        }
    }
    fn advance(&mut self, now: u64) {
        if self.empty {
            let elapsed = now - self.last;
            if self.working {
                self.bins[7] += elapsed;
                self.submit_bins[self.submit_phase as usize] += elapsed;
            } else {
                self.bins[self.lane as usize] += elapsed;
            }
        }
        self.last = now;
    }

    fn phase(&mut self, now: u64, phase: SubmitPhase) -> SubmitPhase {
        self.advance(now);
        std::mem::replace(&mut self.submit_phase, phase)
    }

    fn take_bins(&mut self, now: u64) -> ([u64; 8], [u64; 4]) {
        self.advance(now);
        (std::mem::take(&mut self.bins), std::mem::take(&mut self.submit_bins))
    }
    fn change(&mut self, now: u64, change: Change) {
        self.advance(now);
        match change {
            Change::Empty(on) => self.empty = on,
            Change::Work(on) => self.working = on,
            Change::Park(reason) => {
                self.parked = true;
                self.lane = reason;
            }
            Change::Notify if self.parked => self.lane = Lane::Notified,
            Change::Notify => (),
            Change::Resume => {
                self.parked = false;
                self.lane = Lane::Unknown;
            }
        }
    }
}

#[cfg(windows)]
pub(crate) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_QUEUE_GAPS").is_some_and(|v| v == "1"))
}

#[cfg(windows)]
static CLOCK: Mutex<Clock> = Mutex::new(Clock::new());

#[cfg(windows)]
pub(crate) fn change(change: Change) {
    if enabled() {
        let mut clock = CLOCK.lock().unwrap_or_else(|e| e.into_inner());
        match change {
            Change::Work(on) if on != clock.working => crate::timeline::point("submit work", u64::from(on)),
            Change::Park(reason) => crate::timeline::point("lane parked", reason as u64),
            Change::Notify if clock.parked && clock.lane != Lane::Notified => crate::timeline::point("parked lane notified", 0),
            Change::Resume if clock.parked => crate::timeline::point("lane resumed", 0),
            _ => (),
        }
        let now = super::now_us();
        if let Change::Work(true) = change {
            let owner = std::thread::current().id();
            if clock.owner != Some(owner) {
                clock.phase(now, SubmitPhase::Rest);
                clock.owner = Some(owner);
            }
        }
        clock.change(now, change);
    }
}

#[cfg(windows)]
pub(crate) struct PhaseGuard(Option<SubmitPhase>);

#[cfg(windows)]
impl Drop for PhaseGuard {
    fn drop(&mut self) {
        if let Some(previous) = self.0 {
            let _ = phase_on_owner(previous);
        }
    }
}

#[cfg(windows)]
fn phase_on_owner(phase: SubmitPhase) -> Option<SubmitPhase> {
    let mut clock = CLOCK.lock().unwrap_or_else(|e| e.into_inner());
    if clock.owner != Some(std::thread::current().id()) || clock.submit_phase == phase {
        return None;
    }
    Some(clock.phase(super::now_us(), phase))
}

#[cfg(windows)]
pub(crate) fn submit_phase(phase: SubmitPhase) -> PhaseGuard {
    PhaseGuard(if enabled() { phase_on_owner(phase) } else { None })
}

#[cfg(windows)]
pub(super) fn report() {
    if enabled() {
        let (bins, submit_bins) = {
            let mut clock = CLOCK.lock().unwrap_or_else(|e| e.into_inner());
            clock.take_bins(super::now_us())
        };
        let [
            unknown,
            no_entries,
            recording,
            fence,
            value,
            mixed,
            notified,
            submit_work,
        ] = bins;
        let [submit_rest, submit_ask_inline, submit_ask_aux_wait, submit_refresh] = submit_bins;
        tracing::info!(
            unknown,
            no_entries,
            recording,
            fence,
            value,
            mixed,
            notified,
            submit_work,
            submit_rest,
            submit_ask_inline,
            submit_ask_aux_wait,
            submit_refresh,
            observed_empty = bins.iter().sum::<u64>(),
            "graphics queue gap window (microseconds)"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn submit_phases_partition_empty_work_across_reports() {
        use SubmitPhase::*;
        let mut c = Clock::new();
        c.change(5, Change::Work(true));
        c.phase(7, AskInline);
        c.change(10, Change::Empty(true));
        c.phase(14, Rest);
        c.phase(18, AskAuxWait);
        let (bins, parts) = c.take_bins(20);
        assert_eq!(bins, [0, 0, 0, 0, 0, 0, 0, 10]);
        assert_eq!(parts, [4, 4, 2, 0]);
        c.phase(22, Rest);
        let prior = c.phase(24, Refresh);
        c.change(26, Change::Work(false));
        c.change(28, Change::Work(true));
        c.phase(30, prior);
        c.change(31, Change::Empty(false));
        c.phase(33, AskInline);
        let (bins, parts) = c.take_bins(35);
        assert_eq!(bins, [2, 0, 0, 0, 0, 0, 0, 9]);
        assert_eq!(parts, [3, 0, 2, 4]);
    }
    #[test]
    fn delayed_recording_wake_and_submit_overlap_partition_two_windows() {
        let mut c = Clock::new();
        for (t, event) in [
            (10, Change::Park(Lane::NoEntries)),
            (20, Change::Empty(true)),
            (30, Change::Notify),
            (32, Change::Resume),
            (35, Change::Park(Lane::Recording)),
            (40, Change::Work(true)),
            (42, Change::Notify),
        ] {
            c.change(t, event);
        }
        c.advance(45);
        assert_eq!(std::mem::take(&mut c.bins), [3, 10, 5, 0, 0, 0, 2, 5]);
        for (t, event) in [
            (48, Change::Work(false)),
            (50, Change::Resume),
            (60, Change::Empty(false)),
            (100, Change::Notify),
        ] {
            c.change(t, event);
        }
        assert_eq!(c.bins, [10, 0, 0, 0, 0, 0, 2, 3]);
    }
    #[test]
    fn distinct_blockers_are_ambiguous() {
        assert_eq!(
            Lane::heads([Lane::Fence, Lane::Fence].into_iter()),
            Lane::Fence
        );
        assert_eq!(
            Lane::heads([Lane::Recording, Lane::Value].into_iter()),
            Lane::Mixed
        );
        assert_eq!(Lane::heads([].into_iter()), Lane::Unknown);
    }
}
