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
//! whole process (`VICTORY_COMMIT_FLOOR_MB`: commit that must remain; `0`
//! turns that check off). Its default is 4096 MB, an eighth of a 32 GB PC,
//! and follows the PC's RAM below 24 GiB ([`default_commit_floor`]): a flat
//! 4096 MB is a quarter of a 16 GB PC's RAM, which the title (some 17 GB
//! committed) leaves unreachable, so every compile was put off for ever (no
//! pipeline, 0 draws, a black picture, with 1,118 MB of commit left). Free
//! physical memory is not: Windows
//! trims working sets and pages to the pagefile, and the title itself commits
//! some 17 GB, so on a 31 GB PC what is free sits near 3 GB in every run. It
//! is a soft throttle (`VICTORY_MEMORY_FLOOR_MB`, default 1024; `0` off):
//! under it nothing is refused for that alone, compiles are let start one at
//! a time. A floor of 3072 refused 4,182 compiles in one run.
//!
//! shortcut: the figures are the system's, read when asked, with no
//! reservation: two threads that ask together can both be let through. The
//! floors are large against any one compile, which covers that.

use std::sync::atomic::{AtomicU64, Ordering};

const PHYSICAL_FLOOR_MB: u64 = 1024;
const COMMIT_FLOOR_MB: u64 = 4096;
/// The least the commit floor falls to on a small PC: the line under which
/// the layer already counts commit as critical
/// (`crate::residency::critical_commit`, 1,536 MiB).
const COMMIT_FLOOR_LEAST_MB: u64 = 1536;
/// PCs with less RAM than this (the layer's own `small_host_ram` line) get a
/// commit floor that follows their RAM.
const SMALL_PC_BYTES: u64 = 24 << 30;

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
    pub(crate) commit: u64,
}

/// The answer for one compile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    Allow,
    /// Free physical memory would fall under its (soft) floor: nothing is
    /// refused for that alone ([`Verdict::refuses`]).
    Throttle,
    /// The commit left would fall under its floor.
    Commit,
}

impl Verdict {
    /// Whether the compile is turned down: only for commit.
    pub(crate) fn refuses(self) -> bool {
        self == Verdict::Commit
    }

    fn text(self) -> &'static str {
        match self {
            Verdict::Allow => "allowed",
            Verdict::Throttle => "free physical memory would fall under its soft floor",
            Verdict::Commit => "the commit left would fall under its floor",
        }
    }
}

/// The floors the switches name; a value that is not a number is the default.
pub(crate) fn floors_of(physical_mb: Option<&str>, commit_mb: Option<&str>) -> Floors {
    let mb = |v: Option<&str>, default: u64| {
        v.and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(default).saturating_mul(1 << 20)
    };
    Floors { physical: mb(physical_mb, PHYSICAL_FLOOR_MB), commit: mb(commit_mb, COMMIT_FLOOR_MB) }
}

/// The commit floor a PC with `total_physical` bytes of RAM gets when no
/// switch names one. From 24 GiB of RAM (or RAM that cannot be read) it is the
/// 4096 MB it always was. Below that it is an eighth of the RAM, the share
/// 4096 MB is of a 32 GB PC, kept between [`COMMIT_FLOOR_LEAST_MB`] and
/// 4096 MB: about 2 GB on a 16 GB PC. A compile's expected cost is learned
/// from what compiles took (`crate::compilemem`, 1 GB at first), and the floor
/// is what must remain for the title beside it.
pub(crate) fn default_commit_floor(total_physical: u64) -> u64 {
    let mb = if total_physical == 0 || total_physical >= SMALL_PC_BYTES {
        COMMIT_FLOOR_MB
    } else {
        (total_physical >> 20) / 8
    };
    mb.clamp(COMMIT_FLOOR_LEAST_MB, COMMIT_FLOOR_MB) << 20
}

/// [`floors_of`] for a PC with `total_physical` bytes of RAM: a commit floor a
/// switch names (a number) is kept as given, else the default follows the
/// RAM ([`default_commit_floor`]).
pub(crate) fn floors_for(physical_mb: Option<&str>, commit_mb: Option<&str>, total_physical: u64) -> Floors {
    let floors = floors_of(physical_mb, commit_mb);
    if commit_mb.is_some_and(|v| v.trim().parse::<u64>().is_ok()) {
        return floors;
    }
    Floors { commit: default_commit_floor(total_physical), ..floors }
}

/// Whether `size` more bytes may be taken. Unknown figures (the call failed)
/// let it through: nothing is known to be wrong.
pub(crate) fn decide(size: u64, figures: Option<Figures>, floors: Floors) -> Verdict {
    let Some(f) = figures else {
        return Verdict::Allow;
    };
    if floors.commit > 0 && f.free_commit.saturating_sub(size) < floors.commit {
        return Verdict::Commit;
    }
    if floors.physical > 0 && f.free_physical.saturating_sub(size) < floors.physical {
        return Verdict::Throttle;
    }
    Verdict::Allow
}

/// The system's figures now (`crate::residency`'s own query).
///
/// On a PC with under 24 GiB of RAM the commit counts what a pagefile may
/// still grow by, as the layer's pressure state does
/// (`crate::residency::available_commit`, `VICTORY_COMMIT_GROWTH=0` leaves it
/// out): Windows grows a system-managed pagefile when commit reaches the
/// limit, and a 16 GB PC's limit of the moment is far under what it will
/// give. Larger PCs are read as before.
pub(crate) fn figures_now() -> Option<Figures> {
    let m = crate::residency::memory_status()?;
    let free_commit = if crate::residency::small_host_ram() { crate::residency::available_commit(&m) } else { m.ullAvailPageFile };
    Some(Figures { physical: m.ullTotalPhys, free_physical: m.ullAvailPhys, free_commit })
}

/// The floors of this run.
pub(crate) fn floors() -> Floors {
    static FLOORS: std::sync::OnceLock<Floors> = std::sync::OnceLock::new();
    *FLOORS.get_or_init(|| {
        let floors = floors_for(
            std::env::var("VICTORY_MEMORY_FLOOR_MB").ok().as_deref(),
            std::env::var("VICTORY_COMMIT_FLOOR_MB").ok().as_deref(),
            crate::residency::total_physical(),
        );
        tracing::info!(
            physical_mb = floors.physical >> 20,
            commit_mb = floors.commit >> 20,
            ram_mb = crate::residency::total_physical() >> 20,
            "memory guard: a driver compile starts one at a time while free physical memory is under the first floor, and is put off while it would leave commit under the second (VICTORY_MEMORY_FLOOR_MB, VICTORY_COMMIT_FLOOR_MB; 0 turns a check off)"
        );
        floors
    })
}

/// Compiles refused (put off), since the start.
static REFUSED: AtomicU64 = AtomicU64::new(0);

/// How long after a compile put off for commit the texture staging is held
/// from growing ([`compile_starved`]). Each put-off compile is tried again a
/// second later (`pipeline::make`, `RETRY_AFTER_MS`) and renews it while commit
/// stays short, so it lapses a few seconds after the last one.
const STARVED_HOLD_MS: u64 = 3_000;

/// `crate::host::coarse_ms` until which a compile put off for commit holds
/// back the texture staging.
static STARVED_UNTIL: AtomicU64 = AtomicU64::new(0);

/// Whether a compile was put off for commit a moment ago. The texture queue
/// only asked for 512 MiB to 1 GiB of commit to go on and grow its staging
/// ([`crate::residency::allow_staging_growth`]) while a compile asks for the
/// floor, so on a PC short of commit the textures took what the pipelines
/// needed and none was ever made. While this holds, staging does not grow
/// (the blocks it has are still reused, uploads go on).
pub(crate) fn compile_starved() -> bool {
    starved_at(STARVED_UNTIL.load(Ordering::Relaxed), crate::host::coarse_ms())
}

fn starved_at(until: u64, now: u64) -> bool {
    now < until
}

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
            commit_floor_mb = floors().commit >> 20,
            "memory guard: a compile is put off (it is made again later; the process goes on; a pagefile that Windows manages itself, or a larger one, raises the commit limit: docs/windows-memory.md)"
        );
    }
    if verdict == Verdict::Commit {
        STARVED_UNTIL.store(crate::host::coarse_ms().saturating_add(STARVED_HOLD_MS), Ordering::Relaxed);
    }
    DEFERRED.set(true);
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

#[cfg(test)]
mod tests {
    use super::{Figures, Floors, Verdict, decide, default_commit_floor, floors_for, floors_of, starved_at};

    const MB: u64 = 1 << 20;
    const GB: u64 = 1 << 30;

    fn figures(free_physical: u64, free_commit: u64) -> Option<Figures> {
        Some(Figures { physical: 31 * GB, free_physical, free_commit })
    }

    fn floors() -> Floors {
        floors_of(None, None)
    }

    #[test]
    fn the_defaults_are_one_gb_of_memory_and_four_of_commit() {
        assert_eq!(floors(), Floors { physical: GB, commit: 4 * GB });
        assert_eq!(floors_of(Some(" 1024 "), Some("0")), Floors { physical: GB, commit: 0 });
        assert_eq!(floors_of(Some("many"), Some("")), floors(), "what is not a number is the default");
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
    fn commit_under_its_floor_refuses_even_with_free_memory() {
        assert_eq!(decide(0, figures(20 * GB, 4 * GB - 1), floors()), Verdict::Commit);
        assert_eq!(decide(GB, figures(20 * GB, 4 * GB + GB - 1), floors()), Verdict::Commit);
        assert_eq!(decide(GB, figures(20 * GB, 5 * GB), floors()), Verdict::Allow);
    }

    #[test]
    fn a_floor_of_zero_is_not_checked_and_unknown_figures_let_it_through() {
        let off = floors_of(Some("0"), Some("0"));
        assert_eq!(decide(40 * GB, figures(0, 0), off), Verdict::Allow);
        assert_eq!(decide(40 * GB, None, floors()), Verdict::Allow);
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
    fn a_16_gb_pc_gets_a_commit_floor_it_can_reach_and_a_large_pc_the_old_one() {
        // 16 GB: an eighth of the RAM (Windows reports a little under 16 GiB: 2,037 MB at 16,300 MiB).
        assert_eq!(default_commit_floor(16 * GB) >> 20, 2048);
        assert_eq!(default_commit_floor(16_300 * MB) >> 20, 2037);
        // Under 24 GiB it keeps between 1,536 MB and 4,096 MB.
        assert_eq!(default_commit_floor(8 * GB) >> 20, 1536);
        assert_eq!(default_commit_floor(23 * GB) >> 20, 2944);
        // From 24 GiB, RAM that cannot be read, and the 32 GB PC: as always.
        for total in [24 * GB, 31 * GB, 32 * GB, 64 * GB, 0] {
            assert_eq!(default_commit_floor(total), 4 * GB, "{total}");
        }
    }

    #[test]
    fn a_commit_floor_the_switch_names_is_kept_on_any_pc() {
        assert_eq!(floors_for(None, Some("4096"), 16 * GB).commit, 4 * GB);
        assert_eq!(floors_for(None, Some(" 0 "), 16 * GB).commit, 0, "off stays off");
        assert_eq!(floors_for(None, Some("1024"), 64 * GB).commit, GB);
        // Not a number: the default of the PC, not a fixed one.
        assert_eq!(floors_for(None, Some("many"), 16 * GB).commit, 2 * GB);
        // The soft physical floor does not follow the RAM.
        assert_eq!(floors_for(None, None, 16 * GB).physical, GB);
        // On a large PC the answer is `floors_of`'s.
        assert_eq!(floors_for(Some("512"), None, 32 * GB), floors_of(Some("512"), None));
    }

    #[test]
    fn the_failing_16_gb_pc_is_let_compile_where_it_has_the_room() {
        let f = floors_for(None, None, 16 * GB);
        // 1,118 MB of commit: still refused (a compile may take more than that).
        assert_eq!(decide(0, figures(687 * MB, 1118 * MB), f), Verdict::Commit);
        // With what the pagefile may still grow by counted, there is room; the soft floor only throttles.
        assert_eq!(decide(0, figures(687 * MB, 9 * GB), f), Verdict::Throttle);
        assert_eq!(decide(0, figures(3 * GB, 9 * GB), f), Verdict::Allow);
        // At the old flat floor the same 3 GB of commit was refused outright.
        assert_eq!(decide(0, figures(3 * GB, 3 * GB), floors_of(None, None)), Verdict::Commit);
        assert_eq!(decide(0, figures(3 * GB, 3 * GB), f), Verdict::Allow);
    }

    #[test]
    fn staging_is_held_only_until_the_hold_lapses() {
        assert!(starved_at(5_000, 4_999));
        assert!(!starved_at(5_000, 5_000));
        assert!(!starved_at(0, 0), "never refused: never held");
    }
}
