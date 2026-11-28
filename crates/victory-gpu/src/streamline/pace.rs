//! The base-frame pace guard: frame generation is a presentation multiplier
//! on a base that already runs, not a substitute for a frame. On a base
//! whose median frame is past 50 ms (under 20 fps) generated frames halve an
//! already-too-slow one, triple input staleness, and spend card memory the
//! run needs -- so the configuration stops asking for them until the base
//! recovers. The design (thresholds, hysteresis, the state matrix and the
//! false-positive controls) is `docs/plan-victory-nvidia-fg-guard.md` in the
//! Marvisak line's working tree; what this module adds to the tree is the
//! decision and nothing else: the caller stamps the time, the caller owns
//! every other switch-off arm (no fresh upscaling, size or format change,
//! focus), and the guard can only ever say no.
//!
//! Two thresholds, deliberately apart: refuse past [`Pace::REFUSE_US`],
//! resume at or under [`Pace::RESUME_US`], and hold the state between them
//! -- a base hovering in the band must not flap frame generation on and off
//! per frame. The decision is the **median** of the ring, never the mean:
//! the same run's own fps average has read 7.76 where its median read 2.44
//! (`docs/findings.md`), and a mean would refuse on a single long loading
//! frame inside a healthy run.
//!
//! `VICTORY_FRAMEGEN_FORCE=1` is the documented escape: it answers yes
//! always and still observes, so releasing it leaves a correct median
//! behind. Tests pin all of it; the mutation probes are recorded beside
//! them.

/// The guard the present path asks, one per process: the ring is per
/// swap-chain in spirit, but there is one present stream.
static PACE: std::sync::Mutex<Pace> = std::sync::Mutex::new(Pace::new());
/// The monotonic clock the stamps are micros of, started once.
static CLOCK: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
/// `VICTORY_FRAMEGEN_FORCE=1`: the documented escape, read once.
static FORCE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

/// Observe this present and answer whether frame generation may run for
/// it. Called from the present path at every present with a live context;
/// stamps itself against [`CLOCK`].
pub(crate) fn frame() -> bool {
    let now = CLOCK
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_micros() as u64;
    let force =
        *FORCE.get_or_init(|| std::env::var_os("VICTORY_FRAMEGEN_FORCE").is_some_and(|v| v == "1"));
    let mut pace = PACE.lock().unwrap_or_else(|e| e.into_inner());
    pace.frame(now, force)
}

/// The base-frame pace of the last presents, as a ring of intervals in µs.
#[derive(Debug)]
pub(crate) struct Pace {    ring: [u64; Self::RING],
    /// How many entries of the ring hold a real interval (the rest are 0
    /// and not counted): the guard stays permissive until the median is
    /// measurable, because refusing on ten noisy samples at startup is the
    /// false positive this module exists to avoid.
    filled: usize,
    head: usize,
    last: Option<u64>,
    refusing: bool,
}

impl Pace {
    /// Presents the median is taken over: 30 base frames is about a second
    /// of a 30 fps run and about six of a 5 fps one -- long enough that one
    /// long loading frame cannot decide it, short enough that a real drop
    /// is answered within seconds.
    const RING: usize = 30;
    /// Refuse past this median (under 20 fps).
    const REFUSE_US: u64 = 50_000;
    /// Resume at or under this median (30 fps). Between the two, the
    /// previous decision holds (hysteresis).
    const RESUME_US: u64 = 33_333;
    /// The median is only read once this many intervals exist.
    const MIN: usize = 10;

    pub(crate) const fn new() -> Self {
        Self {
            ring: [0; Self::RING],
            filled: 0,
            head: 0,
            last: None,
            refusing: false,
        }
    }

    /// One present shown, stamped `now_us` microseconds into a monotonic
    /// clock the caller owns, and whether frame generation may run for it.
    /// `force` is `VICTORY_FRAMEGEN_FORCE=1` -- the documented escape; it
    /// answers yes always and still observes.
    pub(crate) fn frame(&mut self, now_us: u64, force: bool) -> bool {
        if let Some(last) = self.last {
            // A stamp not after the last one (the clock said otherwise):
            // no interval, and the ring is not fed a poison zero.
            if now_us > last {
                self.ring[self.head] = now_us - last;
                self.head = (self.head + 1) % Self::RING;
                self.filled = (self.filled + 1).min(Self::RING);
            }
        }
        self.last = Some(now_us);
        if force {
            return true;
        }
        if self.filled < Self::MIN {
            return true;
        }
        let median = self.median();
        if median > Self::REFUSE_US {
            self.refusing = true;
        } else if median <= Self::RESUME_US {
            self.refusing = false;
        }
        !self.refusing
    }

    /// The median of the valid ring entries: sorted, the middle one, or the
    /// mean of the two middle ones for an even count.
    fn median(&self) -> u64 {
        let mut sorted: Vec<u64> = self.ring[..self.filled].to_vec();
        sorted.sort_unstable();
        let mid = sorted.len() / 2;
        if sorted.len() % 2 == 1 {
            sorted[mid]
        } else {
            (sorted[mid - 1] + sorted[mid]) / 2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Pace;

    /// The ring is not yet measurable: permissive, whatever the stamps say.
    #[test]
    fn an_unmeasurable_ring_permits() {
        let mut p = Pace::new();
        // Nine intervals of a pathological 100 ms: under the minimum, the
        // median is not read.
        let mut now = 0u64;
        for _ in 0..9 {
            now += 100_000;
            assert!(p.frame(now, false), "refused on an unmeasurable ring");
        }
    }

    /// Thirty intervals at 60 ms: the median is past the refuse line, the
    /// guard says no.
    #[test]
    fn a_slow_median_refuses() {
        let mut p = Pace::new();
        let mut now = 0u64;
        for _ in 0..Pace::RING {
            now += 60_000;
            p.frame(now, false);
        }
        now += 60_000;
        assert!(!p.frame(now, false), "a 60 ms median must refuse");
    }

    /// Thirty intervals at 20 ms: the guard permits, and keeps the ring
    /// full (a wrap must not lose entries).
    #[test]
    fn a_fast_median_permits_through_the_wrap() {
        let mut p = Pace::new();
        let mut now = 0u64;
        for _ in 0..(Pace::RING * 3) {
            now += 20_000;
            assert!(p.frame(now, false), "a 20 ms median must permit");
        }
    }

    /// The hysteresis: refusing holds across the band (40 ms is past the
    /// resume line, under the refuse line), and only a median at or under
    /// 33_333 µs resumes. Mutation probes (2026-11-28, run red and
    /// restored): the resume line changed to the refuse line failed the
    /// holding assertion; the band removed entirely failed it too.
    #[test]
    fn hysteresis_holds_across_the_band() {
        let mut p = Pace::new();
        let mut now = 0u64;
        for _ in 0..Pace::RING {
            now += 60_000;
            p.frame(now, false);
        }
        now += 60_000;
        assert!(!p.frame(now, false), "armed: refusing");
        // Twenty presents at 40 ms -- inside the band, and the refusal holds.
        for _ in 0..20 {
            now += 40_000;
            assert!(!p.frame(now, false), "the band must hold the refusal");
        }
        // The base recovers: 20 ms medians resume frame generation.
        for _ in 0..Pace::RING {
            now += 20_000;
            p.frame(now, false);
        }
        now += 20_000;
        assert!(p.frame(now, false), "recovered: frame generation back");
    }

    /// The escape answers yes in a refusing state and still observes, so
    /// releasing it leaves a correct median behind rather than an empty
    /// ring.
    #[test]
    fn force_overrides_and_still_observes() {
        let mut p = Pace::new();
        let mut now = 0u64;
        for _ in 0..Pace::RING {
            now += 60_000;
            p.frame(now, false);
        }
        now += 60_000;
        assert!(p.frame(now, true), "force overrides the refusal");
        // A forced present still fed the ring: the next unforced present is
        // decided from a full ring, not from a hole.
        now += 60_000;
        assert!(!p.frame(now, false), "the ring kept measuring under force");
    }

    /// The decision is the median, not the mean: ten long loading frames
    /// among twenty fast ones leave the median fast, and frame generation
    /// runs. A mean would refuse -- the same run whose fps average read
    /// 7.76 while its median read 2.44 is why (`docs/findings.md`).
    /// Mutation probe (2026-11-28, run red and restored): the median
    /// replaced by a mean failed this test.
    #[test]
    fn a_median_ignores_a_few_long_frames_a_mean_would_not() {
        let mut p = Pace::new();
        let mut now = 0u64;
        // Ten 100 ms frames first, then twenty 10 ms ones: the ring (30
        // wide) ends holding ten slow and twenty fast, median 10 ms.
        for _ in 0..10 {
            now += 100_000;
            p.frame(now, false);
        }
        for _ in 0..20 {
            now += 10_000;
            p.frame(now, false);
        }
        now += 10_000;
        assert!(p.frame(now, false), "the median is 10 ms; a mean would refuse");
    }

    /// A stamp not after the last one feeds no interval: a poison zero
    /// would drag the median down and forge a permit.
    #[test]
    fn a_non_monotonic_stamp_feeds_nothing() {
        let mut p = Pace::new();
        let mut now = 0u64;
        for _ in 0..Pace::RING {
            now += 20_000;
            p.frame(now, false);
        }
        // The clock said otherwise. Nothing feeds; nothing changes.
        assert!(p.frame(now - 1_000, false));
        assert!(p.frame(now, false), "and the next honest stamp still permits");
    }
}
