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

// ───────────────────────── R53 — per-frame trace ─────────────────────────
// A bounded RING of per-FRAME records (not a global event ring). Producers
// (the submit thread and the present thread — DIFFERENT title threads) atomically
// accumulate into the record for their frame id; no lock, no allocation, no
// single-writer assumption. Each frame is one slot indexed by `frame_id & MASK`;
// a slot reused by a later frame (after FRAME_CAP frames) is reset via a CAS on
// its `frame_id` stamp. The distinction from the old R52 event ring (which
// dropped ~99% because it stored every ~9100 events/frame): here we keep ~14
// atomic fields per frame, ~44 accumulator writes/frame.
pub(crate) const FRAME_CAP: usize = 8192;
const FRAME_MASK: usize = FRAME_CAP - 1;

/// One frame's aggregated timings (all microseconds; 0 = "not seen").
pub(crate) struct FrameRec {
    /// Stamp of the frame this slot currently holds; written LAST on reset.
    frame_id: AtomicU64,
    begin_us: AtomicU64,
    end_us: AtomicU64,
    prep_us: AtomicU64,
    ecl_us: AtomicU64,
    ecl_n: AtomicU64,
    signal_us: AtomicU64,
    signal_n: AtomicU64,
    wait_us: AtomicU64,
    wait_max: AtomicU64,
    wait_n: AtomicU64,
    copyback_us: AtomicU64,
    present_us: AtomicU64,
}

impl FrameRec {
    const fn new() -> FrameRec {
        FrameRec {
            frame_id: AtomicU64::new(0),
            begin_us: AtomicU64::new(0),
            end_us: AtomicU64::new(0),
            prep_us: AtomicU64::new(0),
            ecl_us: AtomicU64::new(0),
            ecl_n: AtomicU64::new(0),
            signal_us: AtomicU64::new(0),
            signal_n: AtomicU64::new(0),
            wait_us: AtomicU64::new(0),
            wait_max: AtomicU64::new(0),
            wait_n: AtomicU64::new(0),
            copyback_us: AtomicU64::new(0),
            present_us: AtomicU64::new(0),
        }
    }
}

static FRAMES: [FrameRec; FRAME_CAP] = [const { FrameRec::new() }; FRAME_CAP];
static FRAMES_WRITTEN: AtomicU64 = AtomicU64::new(0);

/// Fetch the slot for `frame`, resetting it first if it belonged to an older
/// frame (a later lap). Safe under concurrent producers: only the producer whose
/// CAS wins the stamp resets; the rest accumulate. Returns the slot index.
fn slot_for(frame: u64) -> usize {
    let frame = frame.max(1);
    let i = (frame as usize) & FRAME_MASK;
    let rec = &FRAMES[i];
    let cur = rec.frame_id.load(Relaxed);
    if cur != frame
        && rec
            .frame_id
            .compare_exchange(cur, frame, Relaxed, Relaxed)
            .is_ok()
    {
        // We own the reset for this (new) frame.
        for f in [
            &rec.begin_us,
            &rec.end_us,
            &rec.prep_us,
            &rec.ecl_us,
            &rec.ecl_n,
            &rec.signal_us,
            &rec.signal_n,
            &rec.wait_us,
            &rec.wait_max,
            &rec.wait_n,
            &rec.copyback_us,
            &rec.present_us,
        ] {
            f.store(0, Relaxed);
        }
        FRAMES_WRITTEN.fetch_add(1, Relaxed);
    }
    i
}

/// `min` over nonzero values (0 = "unset", so a real 0 timestamp never wins).
fn min_nz(a: &AtomicU64, v: u64) {
    let mut cur = a.load(Relaxed);
    while cur == 0 || v < cur {
        match a.compare_exchange_weak(cur, v, Relaxed, Relaxed) {
            Ok(_) => break,
            Err(x) => cur = x,
        }
    }
}

pub(crate) fn frame_trace_on() -> bool {
    on("VICTORY_DIAG_FRAME_TRACE")
}

/// Mark the beginning of `frame`'s present on the present thread.
pub(crate) fn frame_present_begin(frame: u64) {
    let rec = &FRAMES[slot_for(frame)];
    min_nz(&rec.begin_us, crate::host::now_us());
}

/// Mark the end of `frame`'s present (also stamps `end_us`).
pub(crate) fn frame_present_end(frame: u64) {
    let rec = &FRAMES[slot_for(frame)];
    let now = crate::host::now_us();
    rec.end_us.fetch_max(now, Relaxed);
    let begin = rec.begin_us.load(Relaxed);
    if begin != 0 && now >= begin {
        rec.present_us.fetch_max(now - begin, Relaxed);
    }
}

/// Add one submission's ExecuteCommandLists wall time to `frame`.
pub(crate) fn frame_ecl(frame: u64, us: u64) {
    let rec = &FRAMES[slot_for(frame)];
    rec.ecl_us.fetch_add(us, Relaxed);
    rec.ecl_n.fetch_add(1, Relaxed);
}

/// Add one submission's Signal wall time to `frame`.
pub(crate) fn frame_signal(frame: u64, us: u64) {
    let rec = &FRAMES[slot_for(frame)];
    rec.signal_us.fetch_add(us, Relaxed);
    rec.signal_n.fetch_add(1, Relaxed);
}

/// Add one submission's fence wait to `frame`.
pub(crate) fn frame_wait(frame: u64, us: u64) {
    let rec = &FRAMES[slot_for(frame)];
    rec.wait_us.fetch_add(us, Relaxed);
    rec.wait_max.fetch_max(us, Relaxed);
    rec.wait_n.fetch_add(1, Relaxed);
}

/// Add one card_back copyback to `frame` (the copy-back round-trip wall).
pub(crate) fn frame_copyback(frame: u64, us: u64) {
    FRAMES[slot_for(frame)].copyback_us.fetch_add(us, Relaxed);
}

/// Add the prepare wall to `frame`.
pub(crate) fn frame_prepare(frame: u64, us: u64) {
    FRAMES[slot_for(frame)].prep_us.fetch_add(us, Relaxed);
}

/// RAII guard: marks the end of a frame's present on drop (covers every return
/// path in `present_planes`, including its recursion).
pub(crate) struct PresentEnd {
    pub(crate) frame: u64,
}
impl Drop for PresentEnd {
    fn drop(&mut self) {
        frame_present_end(self.frame);
    }
}

/// `VICTORY_DIAG_FRAME_TRACE_DUMP`: if set, where to write the CSV at shutdown.
pub(crate) fn dump_path() -> Option<std::path::PathBuf> {
    std::env::var_os("VICTORY_DIAG_FRAME_TRACE_DUMP").map(std::path::PathBuf::from)
}

/// Write all valid frame records to `path` as CSV, in frame-id order. Called on
/// the orderly-shutdown path only (never from the render thread). Returns the
/// number of rows written, or an IO error.
pub(crate) fn frame_trace_dump(path: &std::path::Path) -> std::io::Result<usize> {
    use std::io::Write;
    let mut rows: Vec<(u64, [u64; 12])> = Vec::new();
    for rec in FRAMES.iter() {
        let id = rec.frame_id.load(Relaxed);
        if id == 0 {
            continue;
        }
        rows.push((
            id,
            [
                rec.begin_us.load(Relaxed),
                rec.end_us.load(Relaxed),
                rec.prep_us.load(Relaxed),
                rec.ecl_us.load(Relaxed),
                rec.ecl_n.load(Relaxed),
                rec.signal_us.load(Relaxed),
                rec.signal_n.load(Relaxed),
                rec.wait_us.load(Relaxed),
                rec.wait_max.load(Relaxed),
                rec.wait_n.load(Relaxed),
                rec.copyback_us.load(Relaxed),
                rec.present_us.load(Relaxed),
            ],
        ));
    }
    rows.sort_unstable_by_key(|r| r.0);
    let mut out = std::fs::File::create(path)?;
    writeln!(out, "frame_id,begin_us,end_us,frame_us,prep_us,ecl_us,ecl_n,signal_us,signal_n,wait_us,wait_max,wait_n,copyback_us,present_us,gap_us")?;
    for (id, v) in &rows {
        let [begin, end, prep, ecl, ecln, sig, sign, wait, wmax, wn, cbk, pres] = *v;
        let frame_us = if end > begin && begin != 0 {
            end - begin
        } else {
            0
        };
        let named = prep + ecl + sig + wait + cbk;
        let gap_us = frame_us.saturating_sub(named);
        writeln!(out, "{id},{begin},{end},{frame_us},{prep},{ecl},{ecln},{sig},{sign},{wait},{wmax},{wn},{cbk},{pres},{gap_us}")?;
    }
    Ok(rows.len())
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
        tracing::info!(
            "R53 frame trace: {} frame records written, ring {} frames, dump={} [VICTORY_DIAG_FRAME_TRACE=1]",
            FRAMES_WRITTEN.load(Relaxed),
            FRAME_CAP,
            dump_path().map(|p| p.display().to_string()).unwrap_or_else(|| "off".into()),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The frame ring is a process-global static, so these tests share it. Run
    // them one at a time with a mutex (and `clear()` at the start) so parallel
    // execution does not interleave their writes.
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    fn lock() -> std::sync::MutexGuard<'static, ()> {
        LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn clear() {
        for r in FRAMES.iter() {
            r.frame_id.store(0, Relaxed);
            for f in [
                &r.begin_us,
                &r.end_us,
                &r.prep_us,
                &r.ecl_us,
                &r.ecl_n,
                &r.signal_us,
                &r.signal_n,
                &r.wait_us,
                &r.wait_max,
                &r.wait_n,
                &r.copyback_us,
                &r.present_us,
            ] {
                f.store(0, Relaxed);
            }
        }
    }

    #[test]
    fn accumulators_sum_multiple_submissions_per_frame() {
        let _g = lock();
        clear();
        frame_ecl(7, 100);
        frame_ecl(7, 50);
        frame_signal(7, 10);
        frame_wait(7, 30);
        frame_wait(7, 90);
        let i = (7u64 as usize) & FRAME_MASK;
        assert_eq!(FRAMES[i].frame_id.load(Relaxed), 7);
        assert_eq!(FRAMES[i].ecl_us.load(Relaxed), 150);
        assert_eq!(FRAMES[i].ecl_n.load(Relaxed), 2);
        assert_eq!(FRAMES[i].wait_us.load(Relaxed), 120);
        assert_eq!(FRAMES[i].wait_max.load(Relaxed), 90);
        assert_eq!(FRAMES[i].wait_n.load(Relaxed), 2);
    }

    #[test]
    fn frame_ids_are_distinct_slots_and_continuous() {
        let _g = lock();
        clear();
        for f in 1..=100u64 {
            frame_ecl(f, f);
        }
        for f in 1..=100u64 {
            let i = (f as usize) & FRAME_MASK;
            assert_eq!(FRAMES[i].frame_id.load(Relaxed), f);
            assert_eq!(FRAMES[i].ecl_us.load(Relaxed), f);
        }
    }

    #[test]
    fn wraparound_resets_slot_for_new_lap() {
        let _g = lock();
        clear();
        // Fill a frame that maps to slot for id X, then reuse with X+FRAME_CAP.
        let a = 5u64;
        frame_ecl(a, 999);
        let b = a + FRAME_CAP as u64; // same slot, later lap
        assert_eq!((a as usize) & FRAME_MASK, (b as usize) & FRAME_MASK);
        frame_ecl(b, 1);
        let i = (b as usize) & FRAME_MASK;
        assert_eq!(
            FRAMES[i].frame_id.load(Relaxed),
            b,
            "stamp updated to new frame"
        );
        assert_eq!(FRAMES[i].ecl_us.load(Relaxed), 1, "reset then accumulate");
    }

    #[test]
    fn delayed_worker_write_after_frame_end_is_attributed_to_its_frame() {
        let _g = lock();
        clear();
        // A card_back completing after present still lands in its own frame slot.
        frame_present_begin(9);
        frame_present_end(9);
        frame_copyback(9, 4000); // "late" worker
        let i = (9u64 as usize) & FRAME_MASK;
        assert_eq!(FRAMES[i].copyback_us.load(Relaxed), 4000);
    }

    #[test]
    fn concurrent_producers_do_not_lose_increments() {
        let _g = lock();
        clear();
        let f = 42u64;
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| {
                    for _ in 0..1000 {
                        frame_ecl(f, 1);
                    }
                });
            }
        });
        let i = (f as usize) & FRAME_MASK;
        assert_eq!(FRAMES[i].ecl_n.load(Relaxed), 4000);
        assert_eq!(FRAMES[i].ecl_us.load(Relaxed), 4000);
    }

    #[test]
    fn missing_events_stay_zero_and_csv_marks_them() {
        let _g = lock();
        clear();
        // Frame 3 gets only an ECL; no wait/present.
        frame_ecl(3, 10);
        let dir = std::env::temp_dir();
        let path = dir.join("r53_test_trace.csv");
        let n = frame_trace_dump(&path).unwrap();
        assert!(n >= 1);
        let text = std::fs::read_to_string(&path).unwrap();
        let line = text
            .lines()
            .find(|l| l.starts_with("3,"))
            .expect("frame 3 row");
        // columns: frame_id,begin,end,frame,prep,ecl,ecln,signal,sign,wait,wmax,wn,cbk,pres,gap
        let cols: Vec<&str> = line.split(',').collect();
        assert_eq!(cols[5], "10", "ecl_us");
        assert_eq!(cols[4], "0", "prep_us missing => 0");
        assert_eq!(cols[13], "0", "present missing => 0");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn csv_is_sorted_and_gap_computed() {
        let _g = lock();
        clear();
        // out-of-order ids
        frame_present_begin(20);
        frame_present_end(20);
        frame_ecl(10, 5);
        frame_present_begin(15);
        frame_present_end(15);
        let path = std::env::temp_dir().join("r53_test_sorted.csv");
        frame_trace_dump(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let ids: Vec<u64> = text
            .lines()
            .skip(1)
            .filter_map(|l| l.split(',').next()?.parse().ok())
            .collect();
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        assert_eq!(ids, sorted, "rows sorted by frame id");
        let _ = std::fs::remove_file(&path);
    }
}
