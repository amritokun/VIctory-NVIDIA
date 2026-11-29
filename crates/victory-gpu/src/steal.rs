//! How the kept threads of [`crate::shadow::wide_each_scoped_by`] share a task's chunks
//! (`VICTORY_WIDE_STEAL`; off by default: the threads take chunks from one shared counter, in
//! order, as before).
//!
//! - `1`, **cost shares**: each thread starts with a contiguous share of equal cost, cut by a
//!   prefix sum (scan) of what the chunks cost, takes from its front, and steals one chunk from
//!   the back of a random victim's share when it runs dry. A share is two 32-bit numbers in one
//!   word, so a take and a steal are each one compare-and-swap, on cache lines of their own.
//! - `lpt`, **heaviest first**: the chunks are handed out from the shared counter, the most
//!   costly first ("schedule the longer activities at the start, then the small ones"). This is
//!   the longest-processing-time rule: a pass is at most 4/3 of the best split.
//!
//! A benchmark of the first version (`experiments/steal`) found cost shares a wash overall: up
//! to 58 % slower on passes of some 45 us, where the three vectors the split allocated on each
//! call cost more than the pass, and equal-count shares up to 18 % slower where the heavy chunks
//! come first, which one thread then owns. Here the split allocates nothing (bounds on the
//! stack, the heaviest-first order in a buffer each thread keeps), and equal-count shares are
//! gone: without a cost there is nothing to balance, and the counter is used.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

/// Threads that can hold a share: the helpers (at most 32) and the calling thread.
pub(crate) const MOST_PARTS: usize = 33;

/// How a task's chunks go to the threads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Mode {
    /// One shared counter, chunks in order (as before).
    Counter,
    /// Shares of equal cost, with stealing.
    CostShares,
    /// The shared counter over the chunks ordered by cost, highest first.
    HeaviestFirst,
    /// Heaviest first, then shares of equal cost over that order, with stealing. Only the
    /// benchmark asks for it (`experiments/steal`), so no switch value names it.
    #[cfg_attr(not(test), allow(dead_code))]
    HeaviestFirstShares,
    /// Heaviest first where it paid in the benchmark, the counter elsewhere ([`auto`]).
    Auto,
}

/// [`Mode::Auto`] orders the chunks heaviest first only with at least this many chunks per
/// thread taking part...
const AUTO_CHUNKS_PER_THREAD: usize = 4;
/// ...and a largest chunk at least this many times the mean one. In the benchmark's second
/// sweep (`experiments/steal/v2`) heaviest first lost only on even costs with few chunks, up to
/// 23 %, where the sort is all overhead; under this rule no configuration was slower by more
/// than 3 %. The sweep had costs either even or skewed 8.5 times or more, so this second
/// threshold is a middle value it could not pin down.
const AUTO_SKEW: u64 = 4;

/// What [`plan`] decided for one task.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Plan {
    /// The chunks are visited in order of cost, highest first.
    pub(crate) heaviest_first: bool,
    /// The threads take from shares and steal; else they take from the shared counter.
    pub(crate) shares: bool,
}

const COUNTER: Plan = Plan { heaviest_first: false, shares: false };

/// Tests and benchmarks: a mode in place of the environment's (`None`: as it says).
#[cfg(test)]
static FORCED: std::sync::Mutex<Option<Mode>> = std::sync::Mutex::new(None);

#[cfg(test)]
pub(crate) fn set_mode(mode: Option<Mode>) {
    *FORCED.lock().unwrap() = mode;
}

/// The mode `VICTORY_WIDE_STEAL` asks for: `1` cost shares, `lpt` heaviest first.
pub(crate) fn mode() -> Mode {
    #[cfg(test)]
    if let Some(forced) = *FORCED.lock().unwrap() {
        return forced;
    }
    static MODE: std::sync::OnceLock<Mode> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| parse(std::env::var("VICTORY_WIDE_STEAL").unwrap_or_default().trim()))
}

fn parse(asked: &str) -> Mode {
    match asked {
        "1" => Mode::CostShares,
        "lpt" => Mode::HeaviestFirst,
        "auto" => Mode::Auto,
        _ => Mode::Counter,
    }
}

const HEAVIEST_FIRST: Plan = Plan { heaviest_first: true, shares: false };

/// The plan for a task of `chunks` chunks over `parts` threads: nothing to balance without a
/// cost, so the counter.
pub(crate) fn plan(mode: Mode, chunks: usize, parts: usize, cost: Option<&dyn Fn(usize) -> u64>) -> Plan {
    match (mode, cost) {
        (_, None) | (Mode::Counter, _) => COUNTER,
        (Mode::CostShares, _) => Plan { heaviest_first: false, shares: true },
        (Mode::HeaviestFirst, _) => HEAVIEST_FIRST,
        (Mode::HeaviestFirstShares, _) => Plan { heaviest_first: true, shares: true },
        (Mode::Auto, Some(cost)) => auto(chunks, parts, cost),
    }
}

/// Heaviest first when there are enough chunks per thread and the costs are skewed enough:
/// largest / mean >= AUTO_SKEW, written as largest * chunks >= AUTO_SKEW * total (no division).
/// One pass over the costs, no allocation.
fn auto(chunks: usize, parts: usize, cost: &dyn Fn(usize) -> u64) -> Plan {
    if chunks < AUTO_CHUNKS_PER_THREAD * parts {
        return COUNTER;
    }
    let (total, largest) = (0..chunks).map(cost).fold((0u128, 0u64), |(t, l), c| (t + u128::from(c), l.max(c)));
    let skewed = total > 0 && u128::from(largest) * chunks as u128 >= u128::from(AUTO_SKEW) * total;
    if skewed { HEAVIEST_FIRST } else { COUNTER }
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
        let slots = slots.clamp(1, MOST_PARTS);
        Shares { slots: (0..slots).map(|_| Share(AtomicU64::new(0))).collect(), joined: AtomicUsize::new(1) }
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

/// Bounds of `parts` shares of equal cost over `chunks` chunks, into `bounds` (`parts + 1`
/// numbers), with no allocation: one pass for the total, one for the prefix sum (scan), cut
/// where it passes `total * i / parts`. Without any cost the shares are of equal count.
pub(crate) fn cost_bounds_into(chunks: usize, parts: usize, cost: &dyn Fn(usize) -> u64, bounds: &mut [u32]) {
    let total: u128 = (0..chunks).map(|c| u128::from(cost(c))).sum();
    bounds[0] = 0;
    bounds[parts] = chunks as u32;
    if total == 0 {
        (1..parts).for_each(|i| bounds[i] = (chunks * i / parts) as u32);
        return;
    }
    let (mut sum, mut next) = (0u128, 1usize);
    for c in 0..chunks {
        // Part `next` begins at the first chunk whose prefix sum reaches its share.
        while next < parts && sum * (parts as u128) >= total * (next as u128) {
            bounds[next] = c as u32;
            next += 1;
        }
        sum += u128::from(cost(c));
    }
    (next..parts).for_each(|i| bounds[i] = chunks as u32);
}

thread_local! {
    /// The heaviest-first order of this thread's last task, kept so later tasks allocate nothing
    /// (each thread its own: no lock, as an arena is).
    static ORDER: std::cell::Cell<Vec<(u64, u32)>> = const { std::cell::Cell::new(Vec::new()) };
}

/// Runs `with` on the chunks' (cost, chunk) pairs ordered by cost, highest first, in this
/// thread's kept buffer. A nested call finds the buffer taken and makes its own.
pub(crate) fn heaviest_first<R>(chunks: usize, cost: &dyn Fn(usize) -> u64, with: impl FnOnce(&[(u64, u32)]) -> R) -> R {
    let mut order = ORDER.take();
    order.clear();
    order.extend((0..chunks).map(|c| (cost(c), c as u32)));
    order.sort_unstable_by_key(|pair| std::cmp::Reverse(pair.0));
    let result = with(&order);
    ORDER.set(order);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(costs: &[u64], parts: usize) -> Vec<u32> {
        let mut out = vec![0u32; parts + 1];
        cost_bounds_into(costs.len(), parts, &|c| costs[c], &mut out);
        out
    }

    #[test]
    fn cost_bounds_cover_every_chunk_in_order() {
        for costs in [vec![1u64; 10], vec![50, 1, 1, 1, 50, 1, 1, 1], vec![0, 0, 0, 0], vec![7], vec![1, 1, 1, 100]] {
            let b = bounds(&costs, 4.min(costs.len()));
            assert_eq!((b[0], *b.last().unwrap()), (0, costs.len() as u32));
            assert!(b.windows(2).all(|w| w[0] <= w[1]));
        }
    }

    #[test]
    fn cost_bounds_give_equal_cost() {
        assert_eq!(bounds(&[1; 8], 4), vec![0, 2, 4, 6, 8]);
        assert_eq!(bounds(&[4, 1, 1, 1, 1], 2), vec![0, 1, 5]);
    }

    #[test]
    fn auto_orders_only_many_skewed_chunks() {
        let even = |_: usize| 1u64;
        let skewed = |c: usize| if c == 0 { 100 } else { 1 };
        assert_eq!(plan(Mode::Auto, 64, 4, Some(&even)), COUNTER);
        assert_eq!(plan(Mode::Auto, 64, 4, Some(&skewed)), HEAVIEST_FIRST);
        assert_eq!(plan(Mode::Auto, 15, 4, Some(&skewed)), COUNTER);
        assert_eq!(plan(Mode::Auto, 64, 4, None), COUNTER);
    }

    #[test]
    fn heaviest_first_orders_by_cost() {
        let costs = [3u64, 9, 1, 9, 5];
        let order = heaviest_first(5, &|c| costs[c], |o| o.iter().map(|p| p.0).collect::<Vec<_>>());
        assert_eq!(order, vec![9, 9, 5, 3, 1]);
    }
}
