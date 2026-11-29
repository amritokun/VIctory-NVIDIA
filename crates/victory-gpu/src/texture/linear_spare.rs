use std::collections::{BTreeMap, VecDeque};

pub(super) const LINEAR_POOL_MOST: u64 = 256 << 20;
/// Minimum idle time for a returned buffer before eviction under pressure.
pub(super) const LINEAR_IDLE_MS: u64 = 2_000;

pub(super) struct LinearSpares<T> {
    buffers: BTreeMap<u64, VecDeque<(u64, T)>>,
    bytes: u64,
    over_budget: bool,
}

impl<T> LinearSpares<T> {
    pub(super) const fn new() -> Self {
        Self {
            buffers: BTreeMap::new(),
            bytes: 0,
            over_budget: false,
        }
    }

    pub(super) fn take(&mut self, size: u64) -> Option<T> {
        let (_, item) = self.buffers.get_mut(&size)?.pop_back()?;
        self.bytes -= size;
        Some(item)
    }

    /// `now` is sampled under the pool lock, so entries are ordered by return.
    pub(super) fn give(&mut self, size: u64, now: u64, clone: impl FnOnce() -> T) {
        if size <= LINEAR_POOL_MOST - self.bytes {
            self.buffers
                .entry(size)
                .or_default()
                .push_back((now, clone()));
            self.bytes += size;
        }
    }

    /// Returns expired spares; the caller drops them after unlocking.
    pub(super) fn room(&mut self, budget: u64, used: u64, now: u64) -> Vec<T> {
        if budget != 0 {
            self.over_budget = used >= budget;
        }
        let mut retired = Vec::new();
        if self.over_budget {
            self.buffers.retain(|size, bucket| {
                while bucket
                    .front()
                    .is_some_and(|(returned, _)| now.saturating_sub(*returned) >= LINEAR_IDLE_MS)
                {
                    let (_, item) = bucket.pop_front().unwrap();
                    self.bytes -= size;
                    retired.push(item);
                }
                !bucket.is_empty()
            });
        }
        retired
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_spares_expire_only_cold_returned_buffers_at_the_local_budget() {
        let mut pool = LinearSpares::new();
        pool.give(16, 0, || 1);
        pool.give(16, 1, || 2);
        let checked_out = pool.take(16).unwrap();
        pool.give(16, LINEAR_IDLE_MS - 1, || 3);
        assert!(pool.room(64, 64, LINEAR_IDLE_MS - 1).is_empty());
        assert!(pool.room(64, 63, LINEAR_IDLE_MS).is_empty());
        assert_eq!(pool.room(64, 64, LINEAR_IDLE_MS), vec![1]);
        assert_eq!(pool.take(16), Some(3));
        assert_eq!(checked_out, 2);
        assert_eq!(pool.bytes, 0);
    }

    #[test]
    fn linear_spares_reuse_hot_buffers_under_persistent_pressure() {
        let mut pool = LinearSpares::new();
        pool.give(LINEAR_POOL_MOST, 0, || 1);
        pool.give(16, 0, || panic!("cache limit must still apply"));
        assert!(pool.room(64, 65, 0).is_empty());
        for now in (1_000..=4_000).step_by(1_000) {
            assert!(pool.room(0, 0, now).is_empty());
            let item = pool.take(LINEAR_POOL_MOST).expect("recently used spare");
            pool.give(LINEAR_POOL_MOST, now, || item);
        }
        assert_eq!(pool.room(0, 0, 4_000 + LINEAR_IDLE_MS), vec![1]);
        assert_eq!(pool.bytes, 0);
    }
}
