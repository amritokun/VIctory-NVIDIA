//! The floors the driver's shader compiles are held to, and what a refused
//! compile is told to its maker.
//!
//! It sits beside the pressure switch of `crate::residency`, which it does not
//! replace: that switch limits optional work (texture prefetch, idle upload
//! storage) from the same system figures; this is the admission of one thing
//! that cannot be undone half way, a compile inside the driver.
//!
//! Why: the card's shader compiler runs inside our process and takes
//! gigabytes for a big program. Where it finds no memory it ends the process
//! (`ptxas fatal: Memory allocation failure`), and an allocation that fails
//! in a driver library cannot be caught, so it has to be kept from
//! happening: before the driver is asked to compile, the commit the PC can
//! still promise is looked at (`crate::compilemem`).
//!
//! Commit is the hard limit: when it is exhausted allocations fail for the
//! whole process (`VICTORY_COMMIT_FLOOR_MB`, default 4096: commit that must
//! remain; `0` turns that check off). Free physical memory is not: Windows
//! trims working sets and pages to the pagefile, and the title itself commits
//! some 17 GB, so on a 31 GB PC what is free sits near 3 GB in every run. It
//! is a soft throttle (`VICTORY_MEMORY_FLOOR_MB`, default 1024; `0` off):
//! under it nothing is refused for that alone, compiles are let start one at
//! a time. A floor of 3072 refused 4,182 compiles in one run.
//!
//! shortcut: the figures are the system's, read when asked, with no
//! reservation: two threads that ask together can both be let through. The
//! floors are large against any one compile, which covers that.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

const PHYSICAL_FLOOR_MB: u64 = 1024;
const COMMIT_FLOOR_MB: u64 = 4096;
/// Hard commit floor below which compiles are refused to prevent unrecoverable
/// `ptxas` OOM. Between `COMMIT_CRITICAL_MB` and `COMMIT_FLOOR_MB`, compiles
/// serialize one-at-a-time (`Verdict::Throttle`) so loading progresses on
/// 16–24 GB hosts (#2319, #2308).
const COMMIT_CRITICAL_MB: u64 = 1024;
/// Minimum interval between non-blocking reclaim signals sent to `host::sweep`.
const RECLAIM_COOLDOWN_MS: u64 = 1000;
const RECLAIM_NEVER: u64 = u64::MAX;

/// What the system says is free.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Figures {
    /// The PC's physical memory.
    pub(crate) physical: u64,
    /// Physical memory available now.
    pub(crate) free_physical: u64,
    /// Commit that can still be promised (the commit limit less the commit).
    pub(crate) free_commit: u64,
}

/// What must remain free after a compile starts (0: not checked).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Floors {
    pub(crate) physical: u64,
    /// Soft commit floor: below this (and >= `commit_critical`), compiles
    /// serialize one-at-a-time (`Verdict::Throttle`). `0` disables both commit floors.
    pub(crate) commit: u64,
    /// Hard commit floor (clamped `<= commit`): below this, compiles are refused
    /// (`Verdict::Commit`) to avoid unrecoverable driver OOM.
    pub(crate) commit_critical: u64,
}

/// The answer for one compile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    Allow,
    /// Free physical memory or commit would fall under its soft floor: nothing
    /// is refused for that alone ([`Verdict::refuses`]); compiles serialize
    /// one-at-a-time.
    Throttle,
    /// The commit left would fall under its critical floor.
    Commit,
}

impl Verdict {
    /// Whether the compile is turned down: only for critical commit.
    pub(crate) fn refuses(self) -> bool {
        self == Verdict::Commit
    }

    fn text(self) -> &'static str {
        match self {
            Verdict::Allow => "allowed",
            Verdict::Throttle => "free physical memory or commit is under its soft floor (serializing 1-at-a-time)",
            Verdict::Commit => {
                "free commit would fall under the critical floor; increase Windows pagefile or close background apps"
            }
        }
    }
}

fn parse_mb_var(name: &str, value: Option<&str>, default_mb: u64) -> u64 {
    let Some(raw) = value else {
        return default_mb.saturating_mul(1 << 20);
    };
    match raw.trim().parse::<u64>() {
        Ok(n) => n.saturating_mul(1 << 20),
        Err(_) => {
            tracing::warn!(
                var = name,
                value = raw,
                default_mb,
                "memory guard: invalid numeric value; falling back to default"
            );
            default_mb.saturating_mul(1 << 20)
        }
    }
}

/// The floors the switches name (3-tier policy when `tiers_enabled` is true;
/// `VICTORY_MEMGUARD_TIERS=0` restores the legacy binary commit floor).
///
/// Under 3-tier admission, `VICTORY_COMMIT_FLOOR_MB=0` disables only the soft
/// throttle floor; disabling the critical hard floor requires a two-key
/// override (`VICTORY_COMMIT_FLOOR_MB=0` AND `VICTORY_COMMIT_CRITICAL_MB=0`).
pub(crate) fn floors_of_tiered(
    physical_mb: Option<&str>,
    commit_mb: Option<&str>,
    commit_critical_mb: Option<&str>,
    tiers_enabled: bool,
) -> Floors {
    let physical = parse_mb_var("VICTORY_MEMORY_FLOOR_MB", physical_mb, PHYSICAL_FLOOR_MB);
    let commit = parse_mb_var("VICTORY_COMMIT_FLOOR_MB", commit_mb, COMMIT_FLOOR_MB);
    let commit_critical = if !tiers_enabled {
        commit
    } else {
        let parsed_critical =
            parse_mb_var("VICTORY_COMMIT_CRITICAL_MB", commit_critical_mb, COMMIT_CRITICAL_MB);
        if commit == 0 {
            if parsed_critical == 0 {
                tracing::warn!(
                    "memory guard: both VICTORY_COMMIT_FLOOR_MB=0 and VICTORY_COMMIT_CRITICAL_MB=0 set; commit OOM guard is completely disabled"
                );
            }
            parsed_critical
        } else {
            parsed_critical.min(commit)
        }
    };
    Floors { physical, commit, commit_critical }
}

/// Convenience helper using default critical floor with 3-tier admission enabled.
#[cfg(test)]
pub(crate) fn floors_of(physical_mb: Option<&str>, commit_mb: Option<&str>) -> Floors {
    floors_of_tiered(physical_mb, commit_mb, None, true)
}

/// Whether `size` more bytes may be taken. Unknown figures (the call failed)
/// let it through: nothing is known to be wrong.
pub(crate) fn decide(size: u64, figures: Option<Figures>, floors: Floors) -> Verdict {
    let Some(f) = figures else {
        return Verdict::Allow;
    };
    let rem_commit = f.free_commit.saturating_sub(size);
    if floors.commit_critical > 0 && rem_commit < floors.commit_critical {
        return Verdict::Commit;
    }
    if floors.commit > 0 && rem_commit < floors.commit {
        return Verdict::Throttle;
    }
    if floors.physical > 0 && f.free_physical.saturating_sub(size) < floors.physical {
        return Verdict::Throttle;
    }
    Verdict::Allow
}

/// The system's figures now (`crate::residency`'s own query, including
/// Windows managed-pagefile growth headroom via `available_commit` so the
/// guard does not sever the OS pagefile-growth feedback loop, #2319 / #339).
pub(crate) fn figures_now() -> Option<Figures> {
    let m = crate::residency::memory_status()?;
    Some(Figures {
        physical: m.ullTotalPhys,
        free_physical: m.ullAvailPhys,
        free_commit: crate::residency::available_commit(&m),
    })
}

/// The floors of this run.
pub(crate) fn floors() -> Floors {
    static FLOORS: std::sync::OnceLock<Floors> = std::sync::OnceLock::new();
    *FLOORS.get_or_init(|| {
        let tiers_enabled = match std::env::var("VICTORY_MEMGUARD_TIERS") {
            Ok(ref v) if v.trim() == "0" => false,
            Ok(ref v) if v.trim() == "1" => true,
            Ok(ref v) => {
                tracing::warn!(
                    var = "VICTORY_MEMGUARD_TIERS",
                    value = v.as_str(),
                    "memory guard: invalid boolean (expected 0 or 1); keeping 3-tier policy enabled"
                );
                true
            }
            Err(_) => true,
        };
        let floors = floors_of_tiered(
            std::env::var("VICTORY_MEMORY_FLOOR_MB").ok().as_deref(),
            std::env::var("VICTORY_COMMIT_FLOOR_MB").ok().as_deref(),
            std::env::var("VICTORY_COMMIT_CRITICAL_MB").ok().as_deref(),
            tiers_enabled,
        );
        tracing::info!(
            physical_mb = floors.physical >> 20,
            commit_soft_mb = floors.commit >> 20,
            commit_critical_mb = floors.commit_critical >> 20,
            tiers_enabled,
            "memory guard: compiles run one at a time below the soft physical/commit floors, and are put off only below the critical commit floor (VICTORY_MEMORY_FLOOR_MB, VICTORY_COMMIT_FLOOR_MB, VICTORY_COMMIT_CRITICAL_MB, VICTORY_MEMGUARD_TIERS=0)"
        );
        floors
    })
}

/// Non-blocking reclaim signal consumed by `host::sweep` on the sweep owner
/// thread (never invokes sweep synchronously from compile threads, avoiding
/// lock-order inversion with `compilemem` / `pipeline::make`).
static RECLAIM_REQUESTED: AtomicBool = AtomicBool::new(false);
static LAST_RECLAIM_MS: AtomicU64 = AtomicU64::new(RECLAIM_NEVER);

/// Requests an asynchronous idle-memory trim on the next `host::sweep()` tick,
/// rate-limited to at most once per second. Returns `true` if a new request
/// was posted.
pub(crate) fn request_reclaim(now_ms: u64) -> bool {
    loop {
        let prev = LAST_RECLAIM_MS.load(Ordering::Relaxed);
        if prev != RECLAIM_NEVER && now_ms.saturating_sub(prev) < RECLAIM_COOLDOWN_MS {
            return false;
        }
        if LAST_RECLAIM_MS
            .compare_exchange_weak(prev, now_ms, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok()
        {
            RECLAIM_REQUESTED.store(true, Ordering::Release);
            return true;
        }
    }
}

/// Consumes any pending reclaim request on the sweep owner thread.
pub(crate) fn take_reclaim_requested() -> bool {
    RECLAIM_REQUESTED.swap(false, Ordering::AcqRel)
}

/// Compiles refused (put off), since the start.
static REFUSED: AtomicU64 = AtomicU64::new(0);

thread_local! {
    /// Set when a compile on this thread was refused for the PC's memory
    /// ([`take_deferred`]).
    static DEFERRED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A compile the gate (`crate::compilemem`) did not let start: counted, said
/// in the log (the first, and every power of two after), and told to the
/// pipeline's maker, which makes the pipeline again later.
pub(crate) fn refuse_compile(what: &str, verdict: Verdict, figures: Option<Figures>) {
    let n = REFUSED.fetch_add(1, Ordering::Relaxed) + 1;
    if n == 1 || n.is_power_of_two() {
        tracing::warn!(
            what,
            so_far = n,
            free_physical_mb = figures.map_or(0, |f| f.free_physical >> 20),
            free_commit_mb = figures.map_or(0, |f| f.free_commit >> 20),
            reason = verdict.text(),
            "memory guard: a compile is put off (it is made again later; the process goes on)"
        );
    }
    DEFERRED.set(true);
}

/// Compiles put off since the start (the F2 explainer tells the draws they
/// leave out from those whose shaders do not translate).
pub(crate) fn put_off() -> u64 {
    REFUSED.load(Ordering::Relaxed)
}

/// Whether a compile on this thread was refused by the guard since the last
/// call. A pipeline whose compile was refused so is not refused for good: it
/// is made again later (`pipeline::make`).
pub(crate) fn take_deferred() -> bool {
    DEFERRED.replace(false)
}

/// Whether a compile on this thread was refused since [`take_deferred`]
/// (looked at, not taken).
pub(crate) fn deferred() -> bool {
    DEFERRED.get()
}

/// The error a refused compile gives: what the driver itself gives when it
/// finds no memory.
pub(crate) fn refusal() -> windows::core::Error {
    windows::core::Error::from(windows::Win32::Foundation::E_OUTOFMEMORY)
}

// Mutation probes (2026-11-29):
//   (a) Reverting soft commit band (`rem_commit < floors.commit`) from `Verdict::Throttle`
//       back to `Verdict::Commit` fails `issue_2319_soft_commit_band_throttles_instead_of_hard_refusing`
//       (`left: Commit, right: Throttle`).
#[cfg(test)]
mod tests {
    use super::{Figures, Floors, Verdict, decide, floors_of};

    const MB: u64 = 1 << 20;
    const GB: u64 = 1 << 30;

    fn figures(free_physical: u64, free_commit: u64) -> Option<Figures> {
        Some(Figures { physical: 31 * GB, free_physical, free_commit })
    }

    fn floors() -> Floors {
        floors_of(None, None)
    }

    #[test]
    fn the_defaults_are_one_gb_of_memory_four_gb_soft_and_one_gb_critical_commit() {
        assert_eq!(floors(), Floors { physical: GB, commit: 4 * GB, commit_critical: GB });
        // Single-key VICTORY_COMMIT_FLOOR_MB=0 disables soft floor only; critical floor stays active.
        assert_eq!(
            floors_of(Some(" 1024 "), Some("0")),
            Floors { physical: GB, commit: 0, commit_critical: GB }
        );
        // Two-key override (both = 0) disables both soft and critical commit floors.
        assert_eq!(
            super::floors_of_tiered(Some("1024"), Some("0"), Some("0"), true),
            Floors { physical: GB, commit: 0, commit_critical: 0 }
        );
        assert_eq!(floors_of(Some("many"), Some("")), floors(), "what is not a number is the default");
        // Kill switch VICTORY_MEMGUARD_TIERS=0 restores legacy binary 4 GiB hard refuse.
        assert_eq!(
            super::floors_of_tiered(None, None, None, false),
            Floors { physical: GB, commit: 4 * GB, commit_critical: 4 * GB }
        );
        // Critical floor is clamped <= soft floor when soft > 0.
        assert_eq!(
            super::floors_of_tiered(None, Some("2048"), Some("4096"), true),
            Floors { physical: GB, commit: 2 * GB, commit_critical: 2 * GB }
        );
    }

    #[test]
    fn plenty_of_room_lets_a_compile_through() {
        assert_eq!(decide(GB, figures(20 * GB, 40 * GB), floors()), Verdict::Allow);
        // Just on the floors: what remains is the floor, which is allowed.
        assert_eq!(decide(GB, figures(2 * GB, 5 * GB), floors()), Verdict::Allow);
    }

    #[test]
    fn free_memory_under_its_floor_throttles_and_refuses_nothing() {
        assert_eq!(decide(0, figures(GB - 1, 40 * GB), floors()), Verdict::Throttle);
        assert_eq!(decide(64 * MB, figures(GB + 63 * MB, 40 * GB), floors()), Verdict::Throttle);
        assert_eq!(decide(64 * MB, figures(GB + 64 * MB, 40 * GB), floors()), Verdict::Allow);
        // More than is free: throttled, not wrapped around, and not refused.
        let v = decide(40 * GB, figures(2 * GB, 400 * GB), floors());
        assert_eq!(v, Verdict::Throttle);
        assert!(!v.refuses());
        // Commit comes first: with both short the answer is the hard one.
        assert_eq!(decide(0, figures(0, 0), floors()), Verdict::Commit);
        assert!(Verdict::Commit.refuses() && !Verdict::Allow.refuses());
    }

    #[test]
    fn commit_under_its_floor_throttles_in_soft_band_and_refuses_below_critical() {
        // Exact boundary bytes around soft (4 GiB) and critical (1 GiB).
        assert_eq!(decide(0, figures(20 * GB, 4 * GB), floors()), Verdict::Allow);
        assert_eq!(decide(0, figures(20 * GB, 4 * GB - 1), floors()), Verdict::Throttle);
        assert_eq!(decide(GB, figures(20 * GB, 5 * GB), floors()), Verdict::Allow);
        assert_eq!(decide(GB, figures(20 * GB, 5 * GB - 1), floors()), Verdict::Throttle);
        assert_eq!(decide(0, figures(20 * GB, GB), floors()), Verdict::Throttle);
        assert_eq!(decide(0, figures(20 * GB, GB - 1), floors()), Verdict::Commit);
        assert_eq!(decide(GB, figures(20 * GB, 2 * GB - 1), floors()), Verdict::Commit);
        // Saturating subtraction when size > free_commit must never underflow.
        assert_eq!(decide(10 * GB, figures(20 * GB, 2 * GB), floors()), Verdict::Commit);
    }

    #[test]
    fn decide_is_monotonic_as_free_commit_decreases() {
        let rank = |v: Verdict| match v {
            Verdict::Allow => 0u8,
            Verdict::Throttle => 1,
            Verdict::Commit => 2,
        };
        let fl = floors();
        let mut prev = 0u8;
        for step in (0..=24u64).rev() {
            let mb = step * 256;
            let cur = rank(decide(0, figures(20 * GB, mb * MB), fl));
            assert!(cur >= prev, "non-monotonic verdict at {mb} MiB");
            prev = cur;
        }
    }

    #[test]
    fn legacy_kill_switch_restores_binary_4gb_hard_refuse() {
        let legacy = super::floors_of_tiered(None, None, None, false);
        assert_eq!(decide(0, figures(20 * GB, 2100 * MB), legacy), Verdict::Commit);
    }

    #[test]
    fn request_reclaim_is_rate_limited_and_consumed_once() {
        super::LAST_RECLAIM_MS.store(super::RECLAIM_NEVER, std::sync::atomic::Ordering::SeqCst);
        super::take_reclaim_requested();
        assert!(super::request_reclaim(1000));
        assert!(!super::request_reclaim(1500), "within 1s cooldown");
        assert!(super::take_reclaim_requested());
        assert!(!super::take_reclaim_requested(), "consumed once");
        assert!(super::request_reclaim(2000), "after 1s cooldown");
        assert!(super::take_reclaim_requested());
    }

    #[test]
    fn a_floor_of_zero_is_not_checked_and_unknown_figures_let_it_through() {
        let off = super::floors_of_tiered(Some("0"), Some("0"), Some("0"), true);
        assert_eq!(decide(40 * GB, figures(0, 0), off), Verdict::Allow);
        assert_eq!(decide(40 * GB, None, floors()), Verdict::Allow);
        // Single-key VICTORY_COMMIT_FLOOR_MB=0 turns off soft throttle but keeps critical floor.
        let soft_off = floors_of(Some("0"), Some("0"));
        assert_eq!(decide(0, figures(0, 2 * GB), soft_off), Verdict::Allow);
        assert_eq!(decide(0, figures(0, 800 * MB), soft_off), Verdict::Commit);
        let commit_only = floors_of(Some("0"), None);
        assert_eq!(decide(0, figures(0, 40 * GB), commit_only), Verdict::Allow);
        assert_eq!(decide(0, figures(40 * GB, 0), commit_only), Verdict::Commit);
    }

    #[test]
    fn a_compile_refused_for_memory_is_told_to_its_maker_once() {
        super::take_deferred();
        assert!(!super::deferred());
        super::refuse_compile("a test", Verdict::Commit, figures(GB, 2 * GB));
        assert!(super::deferred(), "looking does not take it");
        assert!(super::take_deferred(), "refused: told");
        assert!(!super::take_deferred(), "and taken");
    }

    #[test]
    fn issue_2319_soft_commit_band_throttles_instead_of_hard_refusing() {
        // #2319 exact state: 24 GB PC, 32.8 GB commit limit, 30.7 GB committed -> ~2.1 GiB free commit.
        // With 0 compiles running (size = 0) and with 1 compile running (size = 1 GiB):
        // old binary 4 GiB hard floor returned Verdict::Commit forever (0.1 FPS stall);
        // 3-tier policy returns Verdict::Throttle in [1 GiB, 4 GiB) so compiles serialize 1-at-a-time.
        let f_2319 = figures(3 * GB, 2100 * MB);
        assert_eq!(decide(0, f_2319, floors()), Verdict::Throttle);
        assert_eq!(decide(GB, f_2319, floors()), Verdict::Throttle);
        // Below critical floor (1 GiB): still hard-refuses to prevent unrecoverable ptxas OOM.
        assert_eq!(decide(0, figures(20 * GB, 800 * MB), floors()), Verdict::Commit);
    }
}