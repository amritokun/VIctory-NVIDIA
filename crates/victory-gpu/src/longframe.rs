//! `VICTORY_LONG_FRAME=<ms>` (off by default): for every frame whose present
//! came more than `ms` after the one before, a line with where time went
//! between the two presents, stage by stage, on every thread: the sum of
//! each stage's spans that ended in that frame, how many there were and the
//! longest one. The per-second lines average a spike away; this keeps it.
//! Every 10 s a line sums the long frames so far.
//!
//! A stage counts when its span ends, so one that began a frame or two
//! earlier is all in the frame it ended in (its longest says so).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Instant;

/// The stages: where each is timed.
pub mod at {
    /// A title thread at its present, waiting for the frame before to be
    /// sent (`queue::behind::present`).
    pub const TITLE_PRESENT: usize = 0;
    /// A title thread waiting for room in the line of submissions.
    pub const TITLE_ROOM: usize = 1;
    /// A title thread waiting for the line to drain.
    pub const TITLE_DRAIN: usize = 2;
    /// The submitting thread (victory-submit) preparing and sending a job.
    pub const SUBMIT: usize = 3;
    /// Any thread waiting for the relay to land flights (`relay_wait`).
    pub const SETTLE: usize = 4;
    /// The relay landing flights (copy-back, read-backs, telling the title).
    pub const LANDING: usize = 5;
    /// Of that: texture read-backs landed (`texback::land`).
    pub const TEXBACK: usize = 6;
    /// Texture refreshes, all threads.
    pub const REFRESH: usize = 7;
    /// Of those: waiting for title memory to hold still.
    pub const REFRESH_STILL: usize = 8;
    /// A thread changing title memory's mapping waiting for the lock
    /// against reads in place (`watch::title_memory_remapping`).
    pub const REMAP_WAIT: usize = 9;
    /// The lock held for a mapping change.
    pub const REMAP_HELD: usize = 10;
    /// A thread waiting for that lock to read title memory in place
    /// (`watch::title_memory_reading`): a mapping change is under way or
    /// waiting.
    pub const READ_WAIT: usize = 11;
    /// DirectStorage requests read on its workers.
    pub const DSTORAGE: usize = 12;
    /// A title thread in a mapping call of the runtime (XMemMapPhysicalPages
    /// and the like), the lock's wait included.
    pub const MAP_CALL: usize = 13;
    /// The texture read-back writer's thread (`VICTORY_TEXBACK_ASYNC=1`).
    pub const TEXBACK_WRITE: usize = 14;
    pub const COUNT: usize = 15;
}

const NAMES: [&str; at::COUNT] = [
    "title at present",
    "title room",
    "title drain",
    "submit thread",
    "waits for landings",
    "landing",
    "texback land",
    "texture refreshes",
    "refresh hold-still",
    "remap lock wait",
    "remap held",
    "read lock wait",
    "dstorage reads",
    "title map calls",
    "texback writer",
];

static SUM: [AtomicU64; at::COUNT] = [const { AtomicU64::new(0) }; at::COUNT];
static N: [AtomicU64; at::COUNT] = [const { AtomicU64::new(0) }; at::COUNT];
static MOST: [AtomicU64; at::COUNT] = [const { AtomicU64::new(0) }; at::COUNT];

/// The threshold in ms, if asked for.
fn threshold() -> Option<f32> {
    static AT: OnceLock<Option<f32>> = OnceLock::new();
    *AT.get_or_init(|| {
        let ms = std::env::var("VICTORY_LONG_FRAME").ok()?.trim().parse::<f32>().ok().filter(|&ms| ms > 0.0)?;
        tracing::info!(ms, "frames longer than this are broken down by stage (VICTORY_LONG_FRAME)");
        Some(ms)
    })
}

/// Whether long frames are broken down.
#[inline]
pub fn on() -> bool {
    threshold().is_some()
}

/// A span of `stage` of `us` microseconds ended.
#[inline]
pub fn add(stage: usize, us: u64) {
    if on() {
        SUM[stage].fetch_add(us, Relaxed);
        N[stage].fetch_add(1, Relaxed);
        MOST[stage].fetch_max(us, Relaxed);
    }
}

/// A span of `stage` from `from` ended now.
#[inline]
pub fn since(stage: usize, from: Instant) {
    if on() {
        add(stage, from.elapsed().as_micros() as u64);
    }
}

/// When it is on, now (for [`since`]).
#[inline]
pub fn start() -> Option<Instant> {
    on().then(Instant::now)
}

struct Totals {
    frames: u64,
    long: u64,
    long_ms: f64,
    sum: [u64; at::COUNT],
    logged: Instant,
}

static TOTALS: std::sync::Mutex<Option<Totals>> = std::sync::Mutex::new(None);

/// A present came back `interval_ms` after the one before (the frame-rate
/// meter's thread).
pub(crate) fn presented(interval_ms: f32) {
    let Some(limit) = threshold() else { return };
    let take = |a: &[AtomicU64; at::COUNT]| -> [u64; at::COUNT] { std::array::from_fn(|i| a[i].swap(0, Relaxed)) };
    let (sum, n, most) = (take(&SUM), take(&N), take(&MOST));
    let mut totals = TOTALS.lock().unwrap_or_else(|e| e.into_inner());
    let t = totals.get_or_insert_with(|| Totals {
        frames: 0,
        long: 0,
        long_ms: 0.0,
        sum: [0; at::COUNT],
        logged: Instant::now(),
    });
    t.frames += 1;
    if interval_ms > limit {
        t.long += 1;
        t.long_ms += f64::from(interval_ms);
        for i in 0..at::COUNT {
            t.sum[i] += sum[i];
        }
        let mut text = String::new();
        for i in 0..at::COUNT {
            if sum[i] >= 500 {
                use std::fmt::Write as _;
                let _ = write!(text, "; {} {:.1} ms in {} (longest {:.1})", NAMES[i], sum[i] as f64 / 1e3, n[i], most[i] as f64 / 1e3);
            }
        }
        tracing::info!(
            target: "victory_gpu::longframe",
            frame = crate::frame::current(),
            "long frame: {interval_ms:.1} ms{text}"
        );
    }
    if t.logged.elapsed().as_secs() >= 10 && t.long > 0 {
        let mut text = String::new();
        for i in 0..at::COUNT {
            if t.sum[i] > 0 {
                use std::fmt::Write as _;
                let _ = write!(text, "; {} {:.1}", NAMES[i], t.sum[i] as f64 / 1e3 / t.long as f64);
            }
        }
        tracing::info!(
            target: "victory_gpu::longframe",
            "long frames so far: {} of {} frames, {:.1} ms each on average; per long frame, ms{text}",
            t.long,
            t.frames,
            t.long_ms / t.long as f64
        );
        t.logged = Instant::now();
    }
}
