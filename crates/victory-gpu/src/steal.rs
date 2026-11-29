//! Job stealing and a scan split for the kept threads of [`crate::shadow::wide_each_scoped`]
//! (`VICTORY_WIDE_STEAL=1`; off by default: the threads then take chunks from one shared
//! counter, as before).
//!
//! Each thread starts with a contiguous share of the chunks and takes from its front; a thread
//! that is out of chunks steals one from the back of another's share, from a victim picked at
//! random. A share is two 32-bit numbers (first, end) in one word, so a take and a steal are
//! each one compare-and-swap, and shares sit on cache lines of their own (no false sharing).
//!
//! The shares are cut by a prefix sum (scan) of what each chunk costs when the caller knows
//! it ([`cost_bounds`], e.g. bytes to refresh): equal cost to a thread, not equal count. Clean
//! pages cluster, so cuts by count leave some threads with nothing and others with a lot.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

/// Tests and benchmarks: 0 off, 1 on, 2 as the environment says.
#[cfg(test)]
static FORCED: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(2);

/// Tests and benchmarks: [`on`] (`None`: as the environment says).
#[cfg(test)]
pub(crate) fn set_on(forced: Option<bool>) {
    FORCED.store(forced.map_or(2, u8::from), Ordering::Relaxed);
}

/// Whether the shares are used (`VICTORY_WIDE_STEAL=1`).
pub(crate) fn on() -> bool {
    #[cfg(test)]
    match FORCED.load(Ordering::Relaxed) {
        0 => return false,
        1 => return true,
        _ => {}
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTORY_WIDE_STEAL").is_ok_and(|v| v.trim() == "1"))
}

/// One thread's share: (first chunk, end) packed. Two cache lines wide: the
/// neighbouring line is prefetched with the first.
#[repr(align(128))]
struct Share(AtomicU64);

fn pack(first: u32, end: u32) -> u64 {
    (u64::from(first) << 32) | u64::from(end)
}

fn unpack(word: u64) -> (u32, u32) {
    ((word >> 32) as u32, word as u32)
}

/// The shares of the active scoped task. Slot 0 is the calling thread's.
pub(crate) struct Shares {
    slots: Vec<Share>,
    /// Slots handed out for the active task.
    joined: AtomicUsize,
}

impl Shares {
    pub(crate) fn new(slots: usize) -> Shares {
        Shares { slots: (0..slots.max(1)).map(|_| Share(AtomicU64::new(0))).collect(), joined: AtomicUsize::new(1) }
    }

    /// Cuts the chunks at `bounds` (part `i` is `bounds[i]..bounds[i + 1]`, at most one part per
    /// slot); slots beyond the parts start empty. Called before any helper is told of the task.
    pub(crate) fn reset(&self, bounds: &[u32]) {
        for (i, share) in self.slots.iter().enumerate() {
            let part = bounds.get(i..i + 2).map_or(pack(0, 0), |b| pack(b[0], b[1]));
            share.0.store(part, Ordering::Relaxed);
        }
        self.joined.store(1, Ordering::Release);
    }

    /// A helper's slot, or `None` when all are taken (that helper only steals).
    pub(crate) fn join(&self) -> Option<usize> {
        let slot = self.joined.fetch_add(1, Ordering::AcqRel);
        (slot < self.slots.len()).then_some(slot)
    }

    /// The next chunk for the holder of slot `own`: its own first, then a stolen one.
    pub(crate) fn take(&self, own: Option<usize>, seed: &mut u64) -> Option<usize> {
        own.and_then(|slot| self.take_front(slot)).or_else(|| self.steal(own, seed))
    }

    fn take_front(&self, slot: usize) -> Option<usize> {
        update(&self.slots[slot].0, |first, end| (first < end).then(|| (pack(first + 1, end), first)))
    }

    fn steal(&self, own: Option<usize>, seed: &mut u64) -> Option<usize> {
        *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let (n, start) = (self.slots.len(), (*seed >> 33) as usize);
        let mut victims = (0..n).map(|k| (start + k) % n).filter(|&v| Some(v) != own);
        victims.find_map(|v| update(&self.slots[v].0, |first, end| (first < end).then(|| (pack(first, end - 1), end - 1))))
    }
}

/// Changes a share by `change(first, end) -> (new word, chunk)`; `None` when `change` has none.
fn update(share: &AtomicU64, change: impl Fn(u32, u32) -> Option<(u64, u32)>) -> Option<usize> {
    let mut chunk = None;
    let done = share.fetch_update(Ordering::AcqRel, Ordering::Acquire, |word| {
        let (first, end) = unpack(word);
        change(first, end).map(|(new, c)| {
            chunk = Some(c as usize);
            new
        })
    });
    done.ok().and(chunk)
}

/// Equal count: part `i` of `parts` is `chunks * i / parts` to `chunks * (i + 1) / parts`.
pub(crate) fn even_bounds(chunks: usize, parts: usize) -> Vec<u32> {
    (0..=parts).map(|i| (chunks * i / parts) as u32).collect()
}

/// Equal cost: the prefix sum (scan) of `costs`, cut where it passes `total * i / parts`.
/// Without any cost it is [`even_bounds`].
pub(crate) fn cost_bounds(costs: &[u64], parts: usize) -> Vec<u32> {
    let total: u128 = costs.iter().map(|&c| u128::from(c)).sum();
    if total == 0 {
        return even_bounds(costs.len(), parts);
    }
    let scan: Vec<u128> = costs
        .iter()
        .scan(0u128, |sum, &c| {
            *sum += u128::from(c);
            Some(*sum)
        })
        .collect();
    let cut = |i: usize| scan.partition_point(|&s| s * (parts as u128) < total * (i as u128)) as u32;
    let mut bounds: Vec<u32> = (0..=parts).map(cut).collect();
    bounds[0] = 0;
    bounds[parts] = costs.len() as u32;
    bounds
}
