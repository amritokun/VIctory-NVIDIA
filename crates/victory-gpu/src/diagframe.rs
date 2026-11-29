//! Phase-B diagnostics for R50 (copy waits), R51 (descriptor timing) and R52
//! (frame trace). All three are gated on the `diagnostics` feature AND a
//! default-off `VICTORY_DIAG_*` switch (`=1` turns each on). With the switches
//! off, every hook is a single atomic load that returns early — no timing call,
//! no allocation, no lock, no change to submission/fetch behaviour.
//!
//! Clock: `host::now_us()` (a process epoch in microseconds, i.e. QPC-backed
//! `Instant`), the same clock the frame line's microsecond counters use. Values
//! are microseconds unless noted.
#![cfg(all(windows, feature = "diagnostics"))]

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

fn on(var: &str) -> bool {
    static C: [std::sync::OnceLock<bool>; 8] = [const { std::sync::OnceLock::new() }; 8];
    // Pick a stable slot per var by a tiny match (few vars, no hashing).
    let slot = match var {
        "VICTORY_DIAG_COPY_WAITS" => 0,
        "VICTORY_DIAG_DESCRIPTOR" => 1,
        "VICTORY_DIAG_FRAME_TRACE" => 2,
        _ => 7,
    };
    *C[slot].get_or_init(|| std::env::var_os(var).is_some_and(|v| v == "1"))
}

// ───────────────────────── R50 / #2 — copy waits ─────────────────────────
// Per call to card_back we record: total wall, the fetch-loop portion (building
// + Close of the copy list, before ExecuteCommandLists), and the fence-wait
// portion (WaitForSingleObject). Sums are over the run; `last` holds the most
// recent call so a single spike is visible. `[0]=calls, [1]=wall_us,
// [2]=fetch_us, [3]=fence_us, [4]=longest_wall_us, [5]=longest_fence_us,
// [6]=last_wall_us, [7]=last_fence_us`.
pub(crate) static CW: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];
pub(crate) fn copy_waits_on() -> bool {
    on("VICTORY_DIAG_COPY_WAITS")
}

/// Record one card_back: `wall` total, `fetch` the copy-building loop, `fence`
/// the WaitForSingleObject. All microseconds. Call only when `copy_waits_on()`.
pub(crate) fn copy_waits(wall: u64, fetch: u64, fence: u64, fence_value: u64) {
    CW[0].fetch_add(1, Relaxed);
    CW[1].fetch_add(wall, Relaxed);
    CW[2].fetch_add(fetch, Relaxed);
    CW[3].fetch_add(fence, Relaxed);
    CW[4].fetch_max(wall, Relaxed);
    CW[5].fetch_max(fence, Relaxed);
    CW[6].store(wall, Relaxed);
    CW[7].store(fence_value, Relaxed);
}

// ──────────────────────── R51 / #3 — descriptor timing ────────────────────
// The heap-sync round runs on the dedicated `victory-heap-sync` thread (which
// itself fork-joins a few pool helpers), NOT on the submit thread. Two distinct
// walls are recorded per round:
//   * `round_wall` — the round's wall on the sync thread (includes waiting on
//     its pool helpers). HIDDEN behind GPU idle at relay=0 — NOT critical path.
//   * `join_wall`  — what the SUBMIT thread actually blocked for (the Condvar
//     join). THIS is the on-critical-path number.
// `[0]=rounds, [1]=round_wall_sum_us, [2]=round_wall_max_us, [3]=join_wall_sum_us,
// [4]=longest_join_us, [5]=last_entries, [6]=last_helpers`.
pub(crate) static DT: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];
pub(crate) fn descriptor_on() -> bool {
    on("VICTORY_DIAG_DESCRIPTOR")
}

pub(crate) fn descriptor(round_wall: u64, join_wall: u64, helpers: u64, entries: u64) {
    DT[0].fetch_add(1, Relaxed);
    DT[1].fetch_add(round_wall, Relaxed);
    DT[2].fetch_max(round_wall, Relaxed);
    DT[3].fetch_add(join_wall, Relaxed);
    DT[4].fetch_max(join_wall, Relaxed);
    DT[5].store(entries, Relaxed);
    DT[6].store(helpers, Relaxed);
    DT[7].store(entries, Relaxed);
}

// ───────────────────────── R52 / #4 — frame trace ─────────────────────────
// A fixed ring of (frame_id, qpc_us, event) records, appended without a lock via
// a single atomic cursor (a seqlock-free scheme: a torn slot is detectable by a
// changed frame id). Event codes below. Capacity is a power of two.
pub(crate) const TRACE_CAP: usize = 4096;
static TRACE_CUR: AtomicU64 = AtomicU64::new(0);
static TRACE_DROP: AtomicU64 = AtomicU64::new(0);
// Each slot packs (frame_id, qpc_us) in two arrays + an event array. We write
// qpc first, then event, then frame_id last as the "valid" marker; a reader
// that sees frame_id != 0 and a consistent qpc is fine (best-effort trace).
static T_QPC: [AtomicU64; TRACE_CAP] = [const { AtomicU64::new(0) }; TRACE_CAP];
static T_FRAME: [AtomicU64; TRACE_CAP] = [const { AtomicU64::new(0) }; TRACE_CAP];
static T_EVENT: [AtomicU64; TRACE_CAP] = [const { AtomicU64::new(0) }; TRACE_CAP];

pub(crate) fn frame_trace_on() -> bool {
    on("VICTORY_DIAG_FRAME_TRACE")
}

/// Event codes for the frame trace.
pub(crate) mod ev {
    pub const FRAME_BEGIN: u64 = 1;
    pub const PREPARE_BEGIN: u64 = 2;
    pub const PREPARE_END: u64 = 3;
    pub const ECL: u64 = 4;
    pub const FENCE_SIGNAL: u64 = 5;
    pub const FENCE_WAIT_BEGIN: u64 = 6;
    pub const FENCE_WAIT_END: u64 = 7;
    pub const COPYBACK_BEGIN: u64 = 8;
    pub const COPYBACK_END: u64 = 9;
    pub const PRESENT_BEGIN: u64 = 10;
    pub const PRESENT_END: u64 = 11;
}

/// Append one trace record. `frame` 0 means "unknown frame" (still recorded).
/// Best-effort, lock-free, no allocation. Call only when `frame_trace_on()`.
pub(crate) fn trace(frame: u64, event: u64) {
    let i = (TRACE_CUR.fetch_add(1, Relaxed) as usize) & (TRACE_CAP - 1);
    // A slot overwritten while its previous frame_id was non-zero is a drop.
    if T_FRAME[i].load(Relaxed) != 0 {
        TRACE_DROP.fetch_add(1, Relaxed);
    }
    T_QPC[i].store(crate::host::now_us(), Relaxed);
    T_EVENT[i].store(event, Relaxed);
    T_FRAME[i].store(frame.max(1), Relaxed);
}

/// Print all three diagnostics (called from the existing periodic line). `frames`
/// is the frames spanned since the last print. Does nothing when all three
/// switches are off.
pub(crate) fn line(frames: f64) {
    let frames = if frames > 0.0 { frames } else { 1.0 };
    if copy_waits_on() && CW[0].load(Relaxed) > 0 {
        let t = |i: usize| CW[i].swap(0, Relaxed) as f64 / 1000.0;
        let calls = CW[0].swap(0, Relaxed).max(1) as f64;
        let wall = t(1);
        let fetch = t(2);
        let fence = t(3);
        tracing::info!(
            "R50 copy waits per frame: {:.1} card_backs, wall {:.2} ms (fetch {:.2} ms, fence {:.2} ms), \
             longest wall {:.2} ms, longest fence {:.2} ms, last fence value {} [VICTORY_DIAG_COPY_WAITS=1]",
            calls / frames, wall / frames, fetch / frames, fence / frames,
            CW[4].load(Relaxed) as f64 / 1000.0, CW[5].load(Relaxed) as f64 / 1000.0, CW[7].load(Relaxed),
        );
    }
    if descriptor_on() && DT[0].load(Relaxed) > 0 {
        let rounds = DT[0].swap(0, Relaxed).max(1) as f64;
        let round = DT[1].swap(0, Relaxed) as f64 / 1000.0;
        let join = DT[3].swap(0, Relaxed) as f64 / 1000.0;
        tracing::info!(
            "R51 descriptor per frame: {:.1} rounds; round-wall {:.2} ms (sync thread, HIDDEN behind GPU idle, NOT critical path); \
             submit join-wall {:.2} ms (THIS is the critical-path block); worst round {:.2} ms, longest join {:.2} ms; \
             ~{} entries/round, {} helpers [VICTORY_DIAG_DESCRIPTOR=1]",
            rounds / frames, round / frames, join / frames,
            DT[2].load(Relaxed) as f64 / 1000.0, DT[4].load(Relaxed) as f64 / 1000.0,
            DT[5].load(Relaxed), DT[6].load(Relaxed),
        );
    }
    if frame_trace_on() {
        let n = TRACE_CUR.load(Relaxed);
        let live = n.min(TRACE_CAP as u64);
        tracing::info!(
            "R52 frame trace: {} records written ({} dropped by wrap), ring {} slots [VICTORY_DIAG_FRAME_TRACE=1]",
            n, TRACE_DROP.load(Relaxed), live,
        );
    }
}

/// Snapshot of the trace ring (for offline analysis / a future dump switch).
/// Returns records in write order (oldest kept .. newest), as (frame, qpc_us, event).
pub(crate) fn trace_dump() -> Vec<(u64, u64, u64)> {
    let n = TRACE_CUR.load(Relaxed);
    let start = n.saturating_sub(TRACE_CAP as u64);
    let mut out = Vec::new();
    for seq in start..n {
        let i = (seq as usize) & (TRACE_CAP - 1);
        let f = T_FRAME[i].load(Relaxed);
        if f == 0 {
            continue;
        }
        out.push((f, T_QPC[i].load(Relaxed), T_EVENT[i].load(Relaxed)));
    }
    out
}
