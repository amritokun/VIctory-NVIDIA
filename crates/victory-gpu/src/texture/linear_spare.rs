use std::collections::BTreeMap;

pub(super) const LINEAR_POOL_MOST: u64 = 256 << 20;

pub(super) struct LinearSpares<T> {
    buffers: BTreeMap<u64, Vec<T>>,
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
        let item = self.buffers.get_mut(&size)?.pop()?;
        self.bytes -= size;
        Some(item)
    }

    pub(super) fn give(&mut self, size: u64, clone: impl FnOnce() -> T) {
        if !self.over_budget && size <= LINEAR_POOL_MOST - self.bytes {
            self.buffers.entry(size).or_default().push(clone());
            self.bytes += size;
        }
    }

    /// Returns only spare buffers. The caller drops them after unlocking.
    pub(super) fn room(&mut self, budget: u64, used: u64) -> BTreeMap<u64, Vec<T>> {
        if budget != 0 {
            self.over_budget = used >= budget;
        }
        if self.over_budget && self.bytes != 0 {
            self.bytes = 0;
            std::mem::take(&mut self.buffers)
        } else {
            BTreeMap::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_spares_trim_only_returned_buffers_at_the_local_budget() {
        let mut pool = LinearSpares::new();
        pool.give(16, || 1);
        pool.give(16, || 2);
        let checked_out = pool.take(16).unwrap();
        assert!(pool.room(64, 63).is_empty());
        assert_eq!(pool.room(64, 64).remove(&16), Some(vec![1]));
        assert_eq!(checked_out, 2);
        assert!(pool.take(16).is_none());
        assert_eq!(pool.bytes, 0);
    }

    #[test]
    fn linear_spares_stay_empty_until_local_budget_recovers() {
        let mut pool = LinearSpares::<u8>::new();
        assert!(pool.room(0, 0).is_empty());
        pool.give(LINEAR_POOL_MOST, || 1);
        pool.give(16, || panic!("cache limit must still apply"));
        assert_eq!(pool.room(64, 65).remove(&LINEAR_POOL_MOST), Some(vec![1]));
        pool.room(0, 0);
        pool.give(16, || panic!("cache must not refill under pressure"));
        assert!(pool.take(16).is_none());
        pool.room(64, 63);
        pool.give(16, || 2);
        assert_eq!(pool.take(16), Some(2));
        assert_eq!(pool.bytes, 0);
    }
}
