//! What the driver's shader compiler takes while the title loads, and the
//! number of compiles allowed at once, which follows from it.
//!
//! It sits on the make path (`pipeline::make`, `pipeline::library`) and reads
//! the pressure state of `crate::residency`.
//!
//! The driver compiles inside our process, on the pipeline workers' threads,
//! and a large program takes gigabytes. With a dozen workers compiling
//! together the NVIDIA compiler once found no memory and ended the process
//! (`ptxas fatal: Memory allocation failure`). A compile in a driver library
//! cannot be caught, so it must not *start* unless the memory is there: it
//! starts only when the commit the PC can still promise, less what the
//! compiles already running are expected to take, stays above the commit
//! floor (`crate::memguard`, 4096 MB, the hard limit).
//!
//! The expected cost of a compile is learned. Each compile is measured by the
//! process's private bytes (sampled four times a second while any compile
//! runs, so the peak is seen, not the figure after the compiler has freed its
//! scratch memory) from its start to its end, shared among the compiles that
//! overlapped it. Until a few are measured the guess is 1 GB. The floor of
//! free physical memory (1024 MB) is soft: under it compiles go one at a
//! time and none is refused for that; at least one always runs, so loading
//! progresses. The residency state is read the same way at one point: an
//! allocation that just failed with out-of-memory
//! ([`crate::residency::upload_refused`]) lets no second compile start for
//! its half second.
//!
//! A compile that is not let start is put off, not refused for good: a
//! pipeline worker waits for the ones running (up to 10 s), any other thread
//! at most a second, then the pipeline is made again a second later
//! (`pipeline::make`, `RETRY_AFTER_MS`), and is never recorded as refused.
//!
//! `VICTORY_COMPILE_MEMORY=0` leaves the admission out (compiles are still
//! measured and logged).
//!
//! shortcut: the private bytes of the process are the process's, not the
//! compile's: what a thread allocates for the title while a compile runs is
//! counted in it. That errs towards a dearer compile, the safe side.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, Once, OnceLock};
use std::time::{Duration, Instant};

use crate::memguard::{Figures, Floors, Verdict};

const MB: u64 = 1 << 20;

/// What a compile is expected to take before any is measured.
pub(crate) const FIRST_GUESS: u64 = 1 << 30;
/// The learned figure stays between these.
const LEAST: u64 = 256 * MB;
const MOST: u64 = 6 << 30;
/// Compiles measured before the guess gives way to the measured figure.
const TRUSTED_AFTER: u64 = 4;
/// How often the process's memory is looked at (milliseconds).
const SAMPLE_MS: u64 = 250;
/// The log line comes this often while compiles run or have started.
const LINE_MS: u64 = 5_000;
/// How long a pipeline worker waits to be let start before the compile is
/// put off (the pipeline is made again a second later); any other thread (a
/// draw that cannot wait) waits less.
const WAIT_WORKER: Duration = Duration::from_secs(10);
const WAIT_OTHER: Duration = Duration::from_millis(1000);

/// Whether compiles are admitted by memory (`VICTORY_COMPILE_MEMORY`, on).
fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var_os("VICTORY_COMPILE_MEMORY").is_none_or(|v| v != "0");
        tracing::info!(
            on,
            "compile memory: a driver compile starts only while the PC's commit, less what the compiles running are expected to take (first guess {} MB each, then learned), stays over the commit floor; under the soft floor of free memory they go one at a time (VICTORY_COMPILE_MEMORY=0 turns it off)",
            FIRST_GUESS >> 20
        );
        on
    })
}

/// What compiles are expected to take, from what they took.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Estimator {
    samples: u64,
    /// Running average of the measured figures.
    mean: f64,
    /// The biggest lately: it falls by a twentieth with each new sample.
    peak: f64,
}

impl Estimator {
    pub(crate) fn record(&mut self, bytes: u64) {
        let b = bytes as f64;
        self.samples += 1;
        self.mean = if self.samples == 1 { b } else { self.mean * 0.8 + b * 0.2 };
        self.peak = (self.peak * 0.95).max(b);
    }

    /// Bytes one compile is expected to take.
    pub(crate) fn expected(&self) -> u64 {
        if self.samples < TRUSTED_AFTER {
            // Not trusted yet: the guess, or a bigger one already seen.
            return FIRST_GUESS.max(self.peak as u64).min(MOST);
        }
        ((self.mean * 1.5).max(self.peak * 0.5) as u64).clamp(LEAST, MOST)
    }
}

/// Whether one more compile may start. `running` compiles are in progress,
/// each expected to take `expected` bytes that the system's free figures may
/// not show yet: they are taken off before the floors are applied. With none
/// running only the floors are asked, so a compile always goes ahead where
/// the PC itself has room. `just_failed`: an allocation failed a moment ago
/// (`residency::upload_refused`): while others run, wait.
pub(crate) fn admit(figures: Option<Figures>, floors: Floors, running: usize, expected: u64, just_failed: bool) -> Verdict {
    let verdict = crate::memguard::decide((running as u64).saturating_mul(expected), figures, floors);
    if verdict == Verdict::Allow && just_failed && running > 0 { Verdict::Throttle } else { verdict }
}

/// Under the commit floor, with no compile running, one compile still starts
/// while the commit left is over this (`VICTORY_COMMIT_SINGLE_FLOOR_MB`, 1024;
/// a figure at or over the commit floor turns it off: put off, as before).
///
/// Why: with a page file Windows manages, the commit limit grows only once
/// the commit comes near it. A gate that keeps every compile from starting
/// while the commit left is under 4 GB kept the commit away from the limit,
/// so the page file never grew and the gate never opened: on 32 GB PCs the
/// commit left sat at 2.0 to 2.9 GB, 4,096 to 16,384 compiles were put off,
/// 1,250 to 2,551 pipelines never made, and every frame waited 10 s for a
/// pass over the screen (0.1 to 0.7 fps). One compile at a time takes a few
/// hundred MB (256 MB measured), far from the commit left.
fn single_floor() -> u64 {
    static FLOOR: OnceLock<u64> = OnceLock::new();
    *FLOOR.get_or_init(|| single_floor_of(std::env::var("VICTORY_COMMIT_SINGLE_FLOOR_MB").ok().as_deref()))
}

/// [`single_floor`]'s figure from the switch's text, in bytes.
fn single_floor_of(v: Option<&str>) -> u64 {
    v.and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(1024).saturating_mul(MB)
}

/// Whether one compile may start alone under the commit floor: the commit
/// left stays over `single` with the least a compile takes on top.
pub(crate) fn single_fits(figures: Option<Figures>, floors: Floors, single: u64) -> bool {
    let Some(f) = figures else { return false };
    single > 0 && single < floors.commit && f.free_commit >= single.saturating_add(LEAST)
}

/// When a compile was last put off ([`crate::host::now_ms`], 0: never).
static LAST_PUT_OFF: AtomicU64 = AtomicU64::new(0);

/// Whether a compile was put off for memory in the last two seconds: the
/// PC is short of commit, and a draw that waits for a pipeline not made
/// yet may wait for nothing (`pipeline::make`'s screen waits).
pub(crate) fn starved() -> bool {
    let at = put_off_at().load(Ordering::Relaxed);
    at != 0 && crate::host::now_ms().saturating_sub(at) < 2_000
}

/// A compile was put off for memory, by the gate or because the driver
/// refused it (`memguard::put_off_for_driver`): see [`starved`].
pub(crate) fn note_put_off() {
    put_off_at().store(crate::host::now_ms().max(1), Ordering::Relaxed);
}

/// [`LAST_PUT_OFF`]; in tests one of each thread's own, so a test that puts
/// a compile off does not shorten the waits of the tests beside it.
#[cfg(not(test))]
fn put_off_at() -> &'static AtomicU64 {
    &LAST_PUT_OFF
}

#[cfg(test)]
fn put_off_at() -> &'static AtomicU64 {
    thread_local! {
        static AT: &'static AtomicU64 = Box::leak(Box::new(AtomicU64::new(0)));
    }
    let _ = &LAST_PUT_OFF;
    AT.with(|a| *a)
}

/// The gate's counts, for `procmem`'s line.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Stats {
    pub(crate) running: u64,
    pub(crate) most_at_once: u64,
    pub(crate) deferred: u64,
    pub(crate) single: u64,
}

/// See [`Stats`].
pub(crate) fn stats() -> Stats {
    let s = gate().state.lock().unwrap_or_else(|e| e.into_inner());
    Stats { running: s.running.len() as u64, most_at_once: s.most_at_once, deferred: s.deferred, single: s.single }
}

/// One compile in progress.
struct Running {
    id: u64,
    name: String,
    private_at_start: u64,
    peak_private: u64,
    /// The most compiles that ran with this one (itself included).
    overlap: u64,
}

#[derive(Default)]
struct State {
    running: Vec<Running>,
    next_id: u64,
    estimator: Estimator,
    started: u64,
    finished: u64,
    most_at_once: u64,
    /// Compiles that had to wait to be let start, and for how long.
    waited: u64,
    waited_ms: u64,
    /// Compiles put off after waiting (made again later by `pipeline::make`).
    deferred: u64,
    /// The biggest compiles measured: (bytes, program name).
    biggest: Vec<(u64, String)>,
    started_since_line: u64,
    /// [`single_floor`] (0: off, as in the tests unless they set it).
    single_floor: u64,
    /// Compiles let start alone under the commit floor ([`single_floor`]).
    single: u64,
}

impl State {
    /// Admits a compile if the rule says so; the figures are the system's now.
    /// Returns the verdict and, if admitted, the compile's id.
    fn try_start(
        &mut self,
        name: &str,
        figures: Option<Figures>,
        floors: Floors,
        private: u64,
        gated: bool,
        just_failed: bool,
    ) -> (Verdict, u64) {
        let mut verdict = if gated {
            admit(figures, floors, self.running.len(), self.estimator.expected(), just_failed)
        } else {
            Verdict::Allow
        };
        // Short of free physical memory (a soft floor): compiles go one at a
        // time, never refused for that alone.
        if verdict == Verdict::Throttle && self.running.is_empty() {
            verdict = Verdict::Allow;
        }
        // Short of commit with none running: one at a time while the commit
        // left is over the single floor, so the commit can reach the limit
        // a managed page file grows at ([`single_floor`]).
        if verdict == Verdict::Commit && self.running.is_empty() && single_fits(figures, floors, self.single_floor) {
            verdict = Verdict::Allow;
            self.single += 1;
        }
        let id = self.next_id;
        if verdict == Verdict::Allow {
            self.next_id += 1;
            self.started += 1;
            self.started_since_line += 1;
            self.running.push(Running { id, name: name.to_owned(), private_at_start: private, peak_private: private, overlap: 1 });
            let n = self.running.len() as u64;
            self.most_at_once = self.most_at_once.max(n);
            for r in &mut self.running {
                r.overlap = r.overlap.max(n);
            }
        }
        (verdict, id)
    }

    /// A compile ended: what it took is measured and learned. Returns it.
    fn finish(&mut self, id: u64, private_now: u64) -> Option<u64> {
        let at = self.running.iter().position(|r| r.id == id)?;
        let r = self.running.swap_remove(at);
        self.finished += 1;
        let peak = r.peak_private.max(private_now);
        let took = peak.saturating_sub(r.private_at_start) / r.overlap.max(1);
        self.estimator.record(took);
        self.biggest.push((took, r.name));
        self.biggest.sort_by_key(|b| std::cmp::Reverse(b.0));
        self.biggest.truncate(3);
        Some(took)
    }

    fn sample(&mut self, private: u64) {
        for r in &mut self.running {
            r.peak_private = r.peak_private.max(private);
        }
    }
}

struct Gate {
    state: Mutex<State>,
    changed: Condvar,
}

fn gate() -> &'static Gate {
    static GATE: OnceLock<Gate> = OnceLock::new();
    static SAMPLER: Once = Once::new();
    let g = GATE.get_or_init(|| Gate {
        state: Mutex::new(State { single_floor: single_floor(), ..State::default() }),
        changed: Condvar::new(),
    });
    SAMPLER.call_once(|| {
        if let Err(e) = std::thread::Builder::new().name("victory-compile-memory".into()).spawn(sampler) {
            tracing::warn!(error = %e, "no compile memory sampler");
        }
    });
    g
}

/// A compile that may run; dropping it (the compile is over, made or not)
/// measures it and lets a waiting one start.
pub(crate) struct Permit {
    id: u64,
}

impl Drop for Permit {
    fn drop(&mut self) {
        let g = gate();
        let private = compile_private();
        g.state.lock().unwrap_or_else(|e| e.into_inner()).finish(self.id, private);
        g.changed.notify_all();
    }
}

/// Asks to start a driver compile of the program `name` (its hash). `None`:
/// not now, for the PC's memory (the maker is told through `crate::memguard`
/// and makes the pipeline again later). `Some`: go ahead, and hold the
/// permit for the compile's length.
pub(crate) fn begin(name: &str) -> Option<Permit> {
    let g = gate();
    let floors = crate::memguard::floors();
    let gated = on();
    let worker = std::thread::current().name().is_some_and(|n| n.starts_with("victory-pipelines-"));
    let patience = if worker { WAIT_WORKER } else { WAIT_OTHER };
    let began = Instant::now();
    let mut waited = false;
    let mut state = g.state.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        let figures = crate::memguard::figures_now();
        let private = compile_private();
        let (verdict, id) = state.try_start(name, figures, floors, private, gated, crate::residency::upload_refused());
        if verdict == Verdict::Allow {
            if waited {
                state.waited += 1;
                state.waited_ms += began.elapsed().as_millis() as u64;
            }
            return Some(Permit { id });
        }
        // Under the soft floor of free physical memory a compile waits for
        // the ones running (there is one: with none it is let start) and is
        // not put off, if on a pipeline worker. Over the commit floor, with
        // none running there is nothing whose end would free memory: the PC
        // is short of it for other reasons, and the compile is put off.
        // A thread other than the pipeline workers (one the title may be
        // waiting on) does not wait past its patience under the soft floor
        // either: its compile is put off and made again later instead of
        // holding that thread.
        let impatient = !worker && began.elapsed() >= patience;
        if (verdict.refuses() && (state.running.is_empty() || began.elapsed() >= patience)) || impatient {
            if waited {
                state.waited += 1;
                state.waited_ms += began.elapsed().as_millis() as u64;
            }
            state.deferred += 1;
            drop(state);
            note_put_off();
            crate::memguard::refuse_compile(name, verdict, figures);
            return None;
        }
        waited = true;
        // Woken when a compile ends; looked at again after a short while in
        // any case (other programs on the PC come and go).
        state = g.changed.wait_timeout(state, Duration::from_millis(200)).unwrap_or_else(|e| e.into_inner()).0;
    }
}

/// The private bytes a compile is measured by: the process's, less the
/// card's own memory in use and the memory it shares with the PC
/// ([`crate::host::video_now`]), which WDDM backs by the process's commit
/// and which grow with what the title loads, not with a compile.
///
/// Why: at world entry the card's memory and the shared memory grew 6.8 GB
/// in five seconds while 21 compiles ran; counted as theirs it raised a
/// compile's expected cost from 256 to 1,272 MB, and with it what the gate
/// held back for the compiles running.
fn compile_private() -> u64 {
    own_private(process_memory().private, crate::host::video_now())
}

/// `private` less the card's memory (`video`: its own in use, shared in use).
fn own_private(private: u64, video: [u64; 2]) -> u64 {
    private.saturating_sub(video[0].saturating_add(video[1]))
}

/// The process's memory: private bytes (committed, ours alone) and the
/// working set.
#[derive(Clone, Copy, Default)]
pub(crate) struct Process {
    pub(crate) private: u64,
    pub(crate) working: u64,
}

pub(crate) fn process_memory() -> Process {
    use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut c = PROCESS_MEMORY_COUNTERS_EX { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32, ..Default::default() };
    // SAFETY: our own process and a sized structure (the extended one starts
    // with the plain one, which the call takes by pointer and size).
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut c).cast(), c.cb) } != 0;
    if ok { Process { private: c.PrivateUsage as u64, working: c.WorkingSetSize as u64 } } else { Process::default() }
}

/// Looks at the process's memory while compiles run, and says in the log what
/// the compiles take.
fn sampler() {
    let mut last_line = Instant::now();
    loop {
        std::thread::sleep(Duration::from_millis(SAMPLE_MS));
        let g = gate();
        let private = compile_private();
        g.state.lock().unwrap_or_else(|e| e.into_inner()).sample(private);
        if last_line.elapsed() >= Duration::from_millis(LINE_MS) {
            last_line = Instant::now();
            line(g);
        }
    }
}

static LINES: AtomicU64 = AtomicU64::new(0);

fn line(g: &Gate) {
    let p = process_memory();
    let sys = crate::memguard::figures_now();
    let text = {
        let mut s = g.state.lock().unwrap_or_else(|e| e.into_inner());
        if s.running.is_empty() && s.started_since_line == 0 {
            return;
        }
        s.started_since_line = 0;
        let biggest: Vec<String> = s.biggest.iter().map(|(b, n)| format!("{n} {} MB", b >> 20)).collect();
        format!(
            "{} running (most at once {}), {} started, {} finished, {} waited to start ({} ms in all), {} put off after waiting; \
             one is expected to take {} MB (first guess {} MB; learned from {}: the mean {} MB, the biggest lately {} MB); \
             biggest measured: {}",
            s.running.len(),
            s.most_at_once,
            s.started,
            s.finished,
            s.waited,
            s.waited_ms,
            s.deferred,
            s.estimator.expected() >> 20,
            FIRST_GUESS >> 20,
            s.estimator.samples,
            (s.estimator.mean as u64) >> 20,
            (s.estimator.peak as u64) >> 20,
            if biggest.is_empty() { "none yet".to_owned() } else { biggest.join(", ") },
        )
    };
    let mb = |b: u64| b >> 20;
    let n = LINES.fetch_add(1, Ordering::Relaxed) + 1;
    tracing::info!(
        n,
        pressured = crate::residency::pressured(),
        "compile memory: process {} MB private, {} MB in memory; the PC has {} MB free and {} MB left to commit; buffer mirror span {} MB, texture staging {} MB; compiles: {text}",
        mb(p.private),
        mb(p.working),
        sys.map_or(0, |f| mb(f.free_physical)),
        sys.map_or(0, |f| mb(f.free_commit)),
        mb(crate::shadow::live_span_bytes()),
        mb(crate::texture::live_staging_bytes()),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1 << 30;

    fn figures(free_physical: u64, free_commit: u64) -> Option<Figures> {
        Some(Figures { physical: 31 * GB, free_physical, free_commit })
    }

    fn floors() -> Floors {
        crate::memguard::floors_of(None, None)
    }

    fn start(s: &mut State, name: &str, f: Option<Figures>, private: u64) -> Verdict {
        s.try_start(name, f, floors(), private, true, false).0
    }

    #[test]
    fn the_first_guess_is_one_gb_until_four_are_measured() {
        let mut e = Estimator::default();
        assert_eq!(e.expected(), GB);
        for _ in 0..3 {
            e.record(100 * MB);
        }
        assert_eq!(e.expected(), GB, "three small ones do not lower a guess");
        e.record(100 * MB);
        assert_eq!(e.expected(), LEAST, "measured, and not under the least");
        let mut big = Estimator::default();
        for _ in 0..4 {
            big.record(2 * GB);
        }
        assert_eq!(big.expected(), 3 * GB, "the mean and a half");
    }

    #[test]
    fn a_big_compile_raises_the_expectation_at_once() {
        let mut e = Estimator::default();
        e.record(3 * GB);
        assert_eq!(e.expected(), 3 * GB);
        for _ in 0..10 {
            e.record(200 * MB);
        }
        let after = e.expected();
        assert!((256 * MB..3 * GB).contains(&after), "it falls as small ones are measured: {after}");
        let mut huge = Estimator::default();
        huge.record(100 * GB);
        assert_eq!(huge.expected(), 6 * GB, "and has a ceiling");
    }

    #[test]
    fn none_running_asks_only_the_floors() {
        assert_eq!(admit(figures(GB, 40 * GB), floors(), 0, GB, false), Verdict::Allow);
        assert_eq!(admit(figures(GB - 1, 40 * GB), floors(), 0, GB, false), Verdict::Throttle);
        // Commit is the hard limit.
        assert_eq!(admit(figures(40 * GB, 4 * GB - 1), floors(), 0, GB, false), Verdict::Commit);
    }

    #[test]
    fn the_cost_of_the_running_ones_is_taken_off_the_free_memory() {
        // 8 GB free, floor 1: seven compiles of 1 GB may be running, not eight.
        assert_eq!(admit(figures(8 * GB, 40 * GB), floors(), 7, GB, false), Verdict::Allow);
        assert_eq!(admit(figures(8 * GB, 40 * GB), floors(), 8, GB, false), Verdict::Throttle);
        // Dearer compiles, fewer at once.
        assert_eq!(admit(figures(8 * GB, 40 * GB), floors(), 3, 3 * GB, false), Verdict::Throttle);
        assert_eq!(admit(figures(8 * GB, 40 * GB), floors(), 2, 3 * GB, false), Verdict::Allow);
        // Commit is held to its floor the same way: 7 GB over a 4 GB floor
        // leaves room for three of 1 GB, not four.
        assert_eq!(admit(figures(30 * GB, 7 * GB), floors(), 3, GB, false), Verdict::Allow);
        assert_eq!(admit(figures(30 * GB, 7 * GB), floors(), 4, GB, false), Verdict::Commit);
    }

    #[test]
    fn unknown_figures_and_off_floors_admit() {
        assert_eq!(admit(None, floors(), 12, 6 * GB, false), Verdict::Allow);
        let off = crate::memguard::floors_of(Some("0"), Some("0"));
        assert_eq!(admit(figures(0, 0), off, 12, 6 * GB, false), Verdict::Allow);
    }

    #[test]
    fn an_allocation_that_just_failed_lets_no_second_compile_start() {
        // Plenty of room, but the system just said out of memory: one goes on
        // alone, the next waits for it (a wait, not a refusal).
        let f = figures(20 * GB, 40 * GB);
        assert_eq!(admit(f, floors(), 0, GB, true), Verdict::Allow, "one always runs");
        let second = admit(f, floors(), 1, GB, true);
        assert_eq!(second, Verdict::Throttle);
        assert!(!second.refuses());
        assert_eq!(admit(f, floors(), 1, GB, false), Verdict::Allow);
        // The state does the same: the first starts, the second is not let.
        let mut s = State::default();
        assert_eq!(s.try_start("a", f, floors(), 0, true, true).0, Verdict::Allow);
        assert_eq!(s.try_start("b", f, floors(), 0, true, true).0, Verdict::Throttle);
        // Off: it makes no difference.
        assert_eq!(s.try_start("c", f, floors(), 0, false, true).0, Verdict::Allow);
    }

    #[test]
    fn the_state_starts_compiles_until_the_rule_says_wait_and_one_always_runs() {
        let mut s = State::default();
        let f = figures(8 * GB, 40 * GB);
        let mut started = 0;
        while start(&mut s, "p", f, 0) == Verdict::Allow {
            started += 1;
            assert!(started < 100);
        }
        assert_eq!(started, 8, "the eighth sees seven running, 7 GB over the floor");
        assert_eq!(s.running.len(), 8);
        // Short of free memory (half a GB, under the soft floor): one runs,
        // and the next waits (Throttle), none is refused.
        let mut low = State::default();
        let short = figures(GB / 2, 40 * GB);
        assert_eq!(start(&mut low, "a", short, 0), Verdict::Allow);
        let second = start(&mut low, "b", short, 0);
        assert_eq!(second, Verdict::Throttle);
        assert!(!second.refuses());
        // Out of commit it is refused.
        assert!(start(&mut State::default(), "c", figures(40 * GB, GB), 0).refuses());
        // With nothing running and room over the floor, one goes ahead
        // however dear the compiles are expected to be.
        let mut dear = State::default();
        dear.estimator.record(6 * GB);
        assert_eq!(start(&mut dear, "q", figures(3 * GB, 40 * GB), 0), Verdict::Allow);
        // Off: everything goes ahead.
        let mut off = State::default();
        for _ in 0..20 {
            assert_eq!(off.try_start("p", figures(GB, GB), floors(), 0, false, false).0, Verdict::Allow);
        }
    }

    #[test]
    fn under_the_commit_floor_one_compile_still_runs_alone() {
        // The 32 GB PC of the freeze: 2.5 GB of commit left, 4.4 GB free.
        let short = figures(4 * GB + 400 * MB, 2 * GB + 512 * MB);
        let mut s = State { single_floor: single_floor_of(None), ..State::default() };
        assert_eq!(start(&mut s, "a", short, 0), Verdict::Allow, "alone, over the single floor");
        assert_eq!(s.single, 1);
        let second = start(&mut s, "b", short, 0);
        assert!(second.refuses(), "a second waits for the first: {second:?}");
        let id = s.running[0].id;
        s.finish(id, 0);
        assert_eq!(start(&mut s, "b", short, 0), Verdict::Allow, "and goes once the first is over");
        // Under the single floor (and the least a compile takes) it is put off.
        let mut bare = State { single_floor: single_floor_of(None), ..State::default() };
        assert!(start(&mut bare, "c", figures(8 * GB, GB + 255 * MB), 0).refuses());
        assert!(start(&mut bare, "c", figures(8 * GB, GB + 256 * MB), 0) == Verdict::Allow);
        // Off: a floor at or over the commit floor, or 0, puts it off as before.
        for off in [Some("0"), Some("4096"), Some("9000")] {
            let mut s = State { single_floor: single_floor_of(off), ..State::default() };
            assert!(start(&mut s, "d", short, 0).refuses(), "{off:?}");
            assert_eq!(s.single, 0);
        }
        assert_eq!(single_floor_of(Some(" 512 ")), 512 * MB);
        assert_eq!(single_floor_of(Some("lots")), GB, "what is not a number is the default");
        // Over the commit floor nothing changes: no single admission counted.
        let mut plenty = State { single_floor: single_floor_of(None), ..State::default() };
        assert_eq!(start(&mut plenty, "e", figures(20 * GB, 30 * GB), 0), Verdict::Allow);
        assert_eq!(plenty.single, 0);
    }

    #[test]
    fn the_card_memory_the_title_loads_is_not_counted_to_a_compile() {
        // 20 GB private of which 7.7 GB the card's own and 5.2 GB shared.
        assert_eq!(own_private(20 * GB, [7 * GB, 5 * GB]), 8 * GB);
        assert_eq!(own_private(GB, [7 * GB, 5 * GB]), 0, "never under nothing");
        assert_eq!(own_private(3 * GB, [0, 0]), 3 * GB, "before the card is read: as before");
        // A compile alongside 6 GB of the title's card loading: measured as its own 256 MB.
        let mut s = State::default();
        let f = figures(40 * GB, 40 * GB);
        start(&mut s, "a", f, own_private(10 * GB, [2 * GB, GB]));
        s.sample(own_private(16 * GB + 256 * MB, [6 * GB, 3 * GB]));
        let id = s.running[0].id;
        assert_eq!(s.finish(id, own_private(16 * GB, [6 * GB, 3 * GB])), Some(256 * MB));
    }

    #[test]
    fn a_finished_compile_is_measured_by_its_peak_shared_among_the_overlapping() {
        let mut s = State::default();
        let f = figures(40 * GB, 40 * GB);
        start(&mut s, "a", f, 10 * GB);
        start(&mut s, "b", f, 10 * GB);
        s.sample(14 * GB);
        s.sample(12 * GB);
        // `a` ended with the peak seen: 4 GB over the two that ran together.
        let id = s.running[0].id;
        assert_eq!(s.finish(id, 11 * GB), Some(2 * GB));
        assert_eq!(s.finish(id, 11 * GB), None, "once");
        assert_eq!(s.finished, 1);
        assert_eq!(s.biggest, vec![(2 * GB, "a".to_owned())]);
        // Alone, it is its own.
        let mut alone = State::default();
        start(&mut alone, "c", f, GB);
        let id = alone.running[0].id;
        assert_eq!(alone.finish(id, 2 * GB), Some(GB));
    }

    #[test]
    fn the_biggest_three_are_kept() {
        let mut s = State::default();
        let f = figures(40 * GB, 40 * GB);
        for (i, size) in [1u64, 5, 3, 4, 2].into_iter().enumerate() {
            start(&mut s, &format!("p{i}"), f, 0);
            let id = s.running[0].id;
            s.finish(id, size * GB);
        }
        let sizes: Vec<u64> = s.biggest.iter().map(|b| b.0 / GB).collect();
        assert_eq!(sizes, vec![5, 4, 3]);
    }

    /// A compile that is put off tells its maker (the thread's flag), and a
    /// permit that is dropped leaves the gate free.
    #[test]
    fn begin_lets_one_compile_run_and_frees_the_gate_when_it_ends() {
        crate::memguard::take_deferred();
        // With nothing running it goes ahead wherever the PC has room; where
        // the PC has none it is put off, and says so.
        let permit = begin("a test");
        assert_eq!(permit.is_none(), crate::memguard::take_deferred());
        drop(permit);
        assert!(!crate::memguard::take_deferred());
    }
}