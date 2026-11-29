//! The defect ledger: what the host did not do as the title asked, counted
//! by reason in every build, so a run's log says by itself what went wrong
//! and how often (`tools/trazabilidad.py` reads its lines).
//!
//! Before it, release builds said "dropped N without a host pipeline" with
//! no reason, and warnings logged once had no count: a session of thirteen
//! diagnostics runs showed that count to be, almost whole, stages of the
//! ray-tracing structure builder left off on purpose, which the release
//! line could not tell from lost geometry.
//!
//! Two kinds of entries, both reported with the frame report and only when
//! they counted something since the last one:
//!
//! - drops ([`drop`]): a draw or dispatch recorded and not run, by pipeline
//!   and by how it was dropped. The pipeline's shaders and the state of its
//!   host pipeline are read once, when the entry is made (the pipeline is
//!   bound then, so alive);
//! - sites ([`Site`]): a warning logged once (`once!`), counted at every
//!   pass over it.
//!
//! Cost: one uncontended lock and one hash of two words a drop (some
//! 2,500 a frame at most seen), one relaxed add a site.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

struct Entry {
    /// What the pipeline is, read when the entry was made.
    what: String,
    since: u64,
    total: u64,
}

static DROPS: Mutex<Option<HashMap<(usize, &'static str), Entry>>> = Mutex::new(None);

/// Counts a draw or dispatch of the title pipeline `this` that was recorded
/// and not run on the host, dropped as `how` says.
pub(crate) fn drop(this: usize, how: &'static str) {
    let mut drops = DROPS.lock().unwrap_or_else(|e| e.into_inner());
    // (Key 0 with a tally's `how` never meets a drop's: the reasons differ.)
    let entry = drops
        .get_or_insert_with(HashMap::new)
        .entry((this, how))
        .or_insert_with(|| Entry {
            what: crate::pipeline::describe(this as crate::object::This),
            since: 0,
            total: 0,
        });
    entry.since += 1;
    entry.total += 1;
}

/// Counts a draw or dispatch not run for a reason that is no one
/// pipeline's (a pass switched off whole).
pub(crate) fn tally(how: &'static str) {
    let mut drops = DROPS.lock().unwrap_or_else(|e| e.into_inner());
    let entry = drops
        .get_or_insert_with(HashMap::new)
        .entry((0, how))
        .or_insert_with(|| Entry {
            what: "on purpose".to_owned(),
            since: 0,
            total: 0,
        });
    entry.since += 1;
    entry.total += 1;
}

/// A warning logged once and counted at every pass.
pub(crate) struct Site {
    pub(crate) at: &'static str,
    pub(crate) count: AtomicU64,
    reported: AtomicU64,
}

impl Site {
    pub(crate) const fn new(at: &'static str) -> Self {
        Self {
            at,
            count: AtomicU64::new(0),
            reported: AtomicU64::new(0),
        }
    }
}

static SITES: Mutex<Vec<&'static Site>> = Mutex::new(Vec::new());

/// Lists `site` among those reported (called once a site, at its first pass).
pub(crate) fn enlist(site: &'static Site) {
    SITES.lock().unwrap_or_else(|e| e.into_inner()).push(site);
}

/// The most entries of a kind one report prints; the rest are summed in a
/// last line.
const MOST: usize = 24;

/// Logs what was counted over the last `frames` frames.
pub(crate) fn report(frames: f64) {
    let mut lines: Vec<(u64, u64, &'static str, String)> = Vec::new();
    {
        let mut drops = DROPS.lock().unwrap_or_else(|e| e.into_inner());
        for ((_, how), entry) in drops.iter_mut().flat_map(|m| m.iter_mut()) {
            if entry.since > 0 {
                lines.push((std::mem::take(&mut entry.since), entry.total, how, entry.what.clone()));
            }
        }
    }
    // The same pipeline description under several objects is one line.
    let mut joined: HashMap<(&'static str, String), (u64, u64, u32)> = HashMap::new();
    for (since, total, how, what) in lines {
        let e = joined.entry((how, what)).or_default();
        e.0 += since;
        e.1 += total;
        e.2 += 1;
    }
    let mut joined: Vec<_> = joined.into_iter().collect();
    joined.sort_unstable_by(|a, b| b.1.0.cmp(&a.1.0).then_with(|| a.0.cmp(&b.0)));
    let rest: u64 = joined.iter().skip(MOST).map(|(_, n)| n.0).sum();
    for ((how, what), (since, total, objects)) in joined.iter().take(MOST) {
        tracing::info!(
            per_frame = format_args!("{:.2}", *since as f64 / frames),
            total,
            objects,
            how,
            what = %what,
            "ledger drop"
        );
    }
    if rest > 0 {
        tracing::info!(
            per_frame = format_args!("{:.2}", rest as f64 / frames),
            reasons = joined.len() - MOST,
            "ledger drop: the reasons not listed"
        );
    }
    let sites = SITES.lock().unwrap_or_else(|e| e.into_inner());
    for site in sites.iter() {
        let count = site.count.load(Ordering::Relaxed);
        let before = site.reported.swap(count, Ordering::Relaxed);
        if count > before {
            tracing::info!(site = site.at, count, new = count - before, "ledger site");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_site_reports_only_what_is_new() {
        static SITE: Site = Site::new("here");
        SITE.count.fetch_add(3, Ordering::Relaxed);
        assert_eq!(SITE.reported.swap(3, Ordering::Relaxed), 0);
        assert_eq!(SITE.count.load(Ordering::Relaxed), 3);
    }
}
