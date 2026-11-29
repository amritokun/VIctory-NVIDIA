//! Encapsulated per-slot host resource retention (`HostHeap::kept`) with an
//! atomic sparse candidate index for `HostHeap::slots_showing` (#1644).
//!
//! `slots[i]` (`Mutex<Option<H>>`) is the sole source of truth. `raw` and `bits`
//! form an advisory candidate filter updated strictly under `slots[i].lock()`
//! with Release ordering so `for_each_matching` skips empty and non-matching
//! slots without acquiring any mutex, and re-verifies every candidate under
//! `slots[i].lock()` to eliminate TOCTOU and ABA races.

use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

/// A reference-counted host resource handle stored in a descriptor slot,
/// identified by a non-zero raw pointer/handle value (identity only — never
/// dereferenced).
pub(crate) trait KeptHandle: Clone {
    fn raw_id(&self) -> usize;
}

#[cfg(windows)]
impl KeptHandle for windows::Win32::Graphics::Direct3D12::ID3D12Resource {
    #[inline]
    fn raw_id(&self) -> usize {
        windows::core::Interface::as_raw(self) as usize
    }
}

/// Per-slot host resource table with private fields so every mutation flows
/// through [`Self::keep`] or [`Self::keep_ref`].
pub(crate) struct KeptSlots<H: KeptHandle> {
    slots: Box<[Mutex<Option<H>>]>,
    /// Advisory raw identity per slot (`0` = empty; never dereferenced).
    raw: Box<[AtomicUsize]>,
    /// Advisory occupancy bitmap (`ceil(len / 64)` words, 1 bit per slot).
    /// Updated with `fetch_or` / `fetch_and` RMW because 64 independently-locked
    /// slots share each `AtomicU64` word.
    bits: Box<[AtomicU64]>,
}

impl<H: KeptHandle> KeptSlots<H> {
    pub(crate) fn new(count: usize) -> Self {
        Self {
            slots: (0..count).map(|_| Mutex::new(None)).collect(),
            raw: (0..count).map(|_| AtomicUsize::new(0)).collect(),
            bits: (0..count.div_ceil(64)).map(|_| AtomicU64::new(0)).collect(),
        }
    }

    #[inline]
    fn publish_present(&self, idx: usize, new_raw: usize) {
        // Publish payload before visibility bit so an Acquire reader that sees
        // the bit set observes a non-zero raw identity.
        self.raw[idx].store(new_raw, Ordering::Release);
        self.bits[idx >> 6].fetch_or(1u64 << (idx & 63), Ordering::Release);
    }

    #[inline]
    fn publish_empty(&self, idx: usize) {
        // Clear visibility bit before zeroing raw identity.
        self.bits[idx >> 6].fetch_and(!(1u64 << (idx & 63)), Ordering::Release);
        self.raw[idx].store(0, Ordering::Release);
    }

    /// Replaces slot `index` with `resource`, returning any displaced resource
    /// so the caller can retire it strictly outside the slot lock.
    /// Returns `None` without modifying the slot if the raw identity is unchanged.
    pub(crate) fn keep(&self, index: u32, resource: Option<H>) -> Option<H> {
        let idx = index as usize;
        let slot = self.slots.get(idx)?;
        let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
        let old_raw = guard.as_ref().map(KeptHandle::raw_id);
        let new_raw = resource.as_ref().map(KeptHandle::raw_id);
        if old_raw == new_raw {
            return None;
        }
        let old = std::mem::replace(&mut *guard, resource);
        match new_raw {
            Some(r) => self.publish_present(idx, r),
            None => self.publish_empty(idx),
        }
        old
    }

    /// As [`Self::keep`], borrowing `resource` so an identical identity returns
    /// without cloning (`AddRef`/`Release`).
    pub(crate) fn keep_ref(&self, index: u32, resource: Option<&H>) -> Option<H> {
        let idx = index as usize;
        let slot = self.slots.get(idx)?;
        let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
        let old_raw = guard.as_ref().map(KeptHandle::raw_id);
        let new_raw = resource.map(KeptHandle::raw_id);
        if old_raw == new_raw {
            return None;
        }
        let old = std::mem::replace(&mut *guard, resource.cloned());
        match new_raw {
            Some(r) => self.publish_present(idx, r),
            None => self.publish_empty(idx),
        }
        old
    }

    /// Clones the resource currently held in slot `index`, if any.
    pub(crate) fn get(&self, index: u32) -> Option<H> {
        self.slots.get(index as usize)?.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Raw identity of the resource currently held in slot `index`, if any,
    /// without cloning the handle.
    pub(crate) fn raw_at(&self, index: u32) -> Option<usize> {
        self.slots
            .get(index as usize)?
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(KeptHandle::raw_id)
    }

    /// Sparse candidate scan in ascending slot order: skips empty 64-slot words
    /// in one load and non-matching occupied slots without acquiring any mutex.
    /// Every candidate hit is re-verified under `slots[i].lock()`.
    pub(crate) fn for_each_matching(&self, raws: &HashSet<usize>, mut f: impl FnMut(u32, usize)) {
        if raws.is_empty() {
            return;
        }
        let slot_limit = self.slots.len();
        for (word_idx, atomic_word) in self.bits.iter().enumerate() {
            let mut word = atomic_word.load(Ordering::Acquire);
            while word != 0 {
                let bit = word.trailing_zeros() as usize;
                word &= word - 1;
                let idx = (word_idx << 6) + bit;
                if idx >= slot_limit {
                    break;
                }
                let cand = self.raw[idx].load(Ordering::Acquire);
                if cand == 0 || !raws.contains(&cand) {
                    continue;
                }
                // Re-verify under the authoritative slot lock (eliminates TOCTOU/ABA).
                let locked_raw = {
                    let guard = self.slots[idx].lock().unwrap_or_else(|e| e.into_inner());
                    guard.as_ref().map(KeptHandle::raw_id)
                };
                if let Some(raw) = locked_raw
                    && raws.contains(&raw)
                {
                    f(idx as u32, raw);
                }
            }
        }
    }

    /// Full locked scan over every slot in ascending order.
    /// Serves as the reference oracle and `VICTORY_SLOT_EVICT_BITMAP=0` fallback.
    pub(crate) fn for_each_matching_locked(&self, raws: &HashSet<usize>, mut f: impl FnMut(u32, usize)) {
        if raws.is_empty() {
            return;
        }
        for (i, slot) in self.slots.iter().enumerate() {
            let raw = {
                let guard = slot.lock().unwrap_or_else(|e| e.into_inner());
                let Some(res) = guard.as_ref() else {
                    continue;
                };
                res.raw_id()
            };
            if raws.contains(&raw) {
                f(i as u32, raw);
            }
        }
    }

    /// Verifies that the advisory `raw` and `bits` arrays agree with `slots`
    /// under each slot's lock. Returns the number of discrepancies (0 = clean).
    #[cfg(any(test, feature = "diagnostics"))]
    pub(crate) fn audit_consistency(&self) -> usize {
        let mut mismatches = 0;
        for (idx, slot) in self.slots.iter().enumerate() {
            let guard = slot.lock().unwrap_or_else(|e| e.into_inner());
            let truth = guard.as_ref().map(KeptHandle::raw_id).unwrap_or(0);
            let mirrored_raw = self.raw[idx].load(Ordering::Acquire);
            let mirrored_bit = (self.bits[idx >> 6].load(Ordering::Acquire) & (1u64 << (idx & 63))) != 0;
            let expected_bit = truth != 0;
            if mirrored_raw != truth || mirrored_bit != expected_bit {
                mismatches += 1;
            }
        }
        mismatches
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Barrier};

    // Mutation probes (run 2026-11-29):
    //   (a) Skipping `bits` update in `publish_present` or `publish_empty` fails
    //       `differential_oracle_random_ops_and_non_64_aligned_lengths`.
    //   (b) Skipping locked re-verification in `for_each_matching` fails
    //       `stale_candidate_reverified_under_lock_rejects_toctou`.
    //   (c) Replacing `fetch_or` / `fetch_and` with non-atomic load+store fails
    //       `concurrent_same_word_writers_and_scanner_preserve_bitmap`.

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct TestHandle(usize);

    impl KeptHandle for TestHandle {
        fn raw_id(&self) -> usize {
            self.0
        }
    }

    struct CountingHandle {
        id: usize,
        clones: Arc<AtomicUsize>,
    }

    impl Clone for CountingHandle {
        fn clone(&self) -> Self {
            self.clones.fetch_add(1, Ordering::Relaxed);
            Self { id: self.id, clones: Arc::clone(&self.clones) }
        }
    }

    impl KeptHandle for CountingHandle {
        fn raw_id(&self) -> usize {
            self.id
        }
    }

    fn collect_fast<H: KeptHandle>(kept: &KeptSlots<H>, raws: &HashSet<usize>) -> Vec<(u32, usize)> {
        let mut out = Vec::new();
        kept.for_each_matching(raws, |i, r| out.push((i, r)));
        out
    }

    fn collect_oracle<H: KeptHandle>(kept: &KeptSlots<H>, raws: &HashSet<usize>) -> Vec<(u32, usize)> {
        let mut out = Vec::new();
        kept.for_each_matching_locked(raws, |i, r| out.push((i, r)));
        out
    }

    #[test]
    fn empty_raws_returns_empty_immediately() {
        let kept = KeptSlots::new(128);
        kept.keep(0, Some(TestHandle(0x1000)));
        kept.keep(63, Some(TestHandle(0x2000)));
        kept.keep(64, Some(TestHandle(0x3000)));
        let empty = HashSet::new();
        assert!(collect_fast(&kept, &empty).is_empty());
        assert!(collect_oracle(&kept, &empty).is_empty());
    }

    #[test]
    fn keep_ref_zero_clone_on_identity_and_returns_displaced() {
        let clones = Arc::new(AtomicUsize::new(0));
        let a = CountingHandle { id: 0x1000, clones: Arc::clone(&clones) };
        let b = CountingHandle { id: 0x2000, clones: Arc::clone(&clones) };
        let kept = KeptSlots::new(16);

        // First insert clones once and displaces nothing.
        assert!(kept.keep_ref(5, Some(&a)).is_none());
        assert_eq!(clones.load(Ordering::Relaxed), 1);

        // Repeated identical keep_ref does zero clones and returns None.
        for _ in 0..32 {
            assert!(kept.keep_ref(5, Some(&a)).is_none());
        }
        assert_eq!(clones.load(Ordering::Relaxed), 1);

        // Replacing with `b` clones once and returns displaced `a`.
        let displaced = kept.keep_ref(5, Some(&b)).expect("displaced a");
        assert_eq!(displaced.id, 0x1000);
        assert_eq!(clones.load(Ordering::Relaxed), 2);

        // Clearing returns `b`; clearing again is a no-op.
        let displaced_b = kept.keep_ref(5, None).expect("displaced b");
        assert_eq!(displaced_b.id, 0x2000);
        assert!(kept.keep_ref(5, None).is_none());
        assert_eq!(kept.audit_consistency(), 0);
    }

    #[test]
    fn differential_oracle_random_ops_and_non_64_aligned_lengths() {
        let mut seed: u64 = 0x5EED_1644_CAFE_BABE;
        let mut next_u64 = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            seed
        };

        for &len in &[0usize, 1, 2, 63, 64, 65, 127, 128, 129, 1027, 4099] {
            let kept = KeptSlots::<TestHandle>::new(len);
            if len > 0 {
                // Explicitly hit boundary slots: 0, 63, 64, len - 1.
                for &idx in &[0usize, 63, 64, len - 1] {
                    if idx < len {
                        let id = 0x1000 + (idx % 7) * 0x100;
                        kept.keep(idx as u32, Some(TestHandle(id)));
                    }
                }
                // Out-of-bounds indices must be safe no-ops.
                assert!(kept.keep(len as u32, Some(TestHandle(0x9999))).is_none());
                assert!(kept.keep_ref(len as u32 + 7, Some(&TestHandle(0x9999))).is_none());

                let ops = (len * 3).min(4000);
                for _ in 0..ops {
                    let idx = (next_u64() as usize % len) as u32;
                    let kind = next_u64() % 5;
                    let handle = match kind {
                        0 => None,
                        _ => Some(TestHandle(0x1000 + ((next_u64() as usize % 32) * 0x100))),
                    };
                    if next_u64() & 1 == 0 {
                        let _ = kept.keep(idx, handle);
                    } else {
                        let _ = kept.keep_ref(idx, handle.as_ref());
                    }
                }
            }

            let mut target = HashSet::new();
            for k in [0usize, 3, 7, 15, 31] {
                target.insert(0x1000 + k * 0x100);
            }

            let fast = collect_fast(&kept, &target);
            let oracle = collect_oracle(&kept, &target);
            assert_eq!(fast, oracle, "mismatch for len={len}");
            assert!(fast.windows(2).all(|w| w[0].0 < w[1].0), "not strictly ascending for len={len}");
            assert_eq!(kept.audit_consistency(), 0, "mirror drift for len={len}");
        }
    }

    #[test]
    fn stale_candidate_reverified_under_lock_rejects_toctou() {
        let kept = KeptSlots::<TestHandle>::new(128);
        let target_a = 0xA000usize;
        let other_b = 0xB000usize;
        let target_c = 0xC000usize;

        // Slot 10 actually holds `other_b`, but simulate a stale advisory mirror
        // claiming `target_a` (as if overwritten between raw.load and slots.lock).
        kept.keep(10, Some(TestHandle(other_b)));
        kept.raw[10].store(target_a, Ordering::Release);

        // Slot 20 is actually empty (`None`), but simulate a stale advisory mirror
        // claiming `target_a` (as if cleared between raw.load and slots.lock).
        kept.raw[20].store(target_a, Ordering::Release);
        kept.bits[0].fetch_or(1u64 << 20, Ordering::Release);

        // Slot 70 legitimately holds `target_c`.
        kept.keep(70, Some(TestHandle(target_c)));

        let raws: HashSet<usize> = [target_a, target_c].into_iter().collect();
        let fast = collect_fast(&kept, &raws);
        let oracle = collect_oracle(&kept, &raws);
        assert_eq!(fast, vec![(70, target_c)]);
        assert_eq!(fast, oracle);
    }

    #[test]
    fn concurrent_same_word_writers_and_scanner_preserve_bitmap() {
        // 4 writer threads each own a disjoint slice of slots within the SAME
        // 64-bit bitmap word (slots 0..64), hammering `fetch_or` / `fetch_and`
        // concurrently while 2 scanner threads continuously scan.
        let kept = Arc::new(KeptSlots::<TestHandle>::new(64));
        let barrier = Arc::new(Barrier::new(6));
        let target: Arc<HashSet<usize>> = Arc::new([0x1000, 0x2000, 0x3000].into_iter().collect());

        let mut handles = Vec::new();
        for tid in 0..4usize {
            let kept = Arc::clone(&kept);
            let barrier = Arc::clone(&barrier);
            handles.push(std::thread::spawn(move || {
                barrier.wait();
                let base = tid * 16;
                for iter in 0..5000usize {
                    let slot = (base + (iter % 16)) as u32;
                    let val = match iter % 4 {
                        0 => Some(TestHandle(0x1000)),
                        1 => Some(TestHandle(0x2000)),
                        2 => Some(TestHandle(0x4000)),
                        _ => None,
                    };
                    if iter & 1 == 0 {
                        let _ = kept.keep(slot, val);
                    } else {
                        let _ = kept.keep_ref(slot, val.as_ref());
                    }
                }
            }));
        }

        for _ in 0..2 {
            let kept = Arc::clone(&kept);
            let barrier = Arc::clone(&barrier);
            let target = Arc::clone(&target);
            handles.push(std::thread::spawn(move || {
                barrier.wait();
                for _ in 0..2000 {
                    let out = collect_fast(&kept, &target);
                    assert!(out.windows(2).all(|w| w[0].0 < w[1].0));
                    for &(_, raw) in &out {
                        assert!(target.contains(&raw));
                    }
                }
            }));
        }

        for h in handles {
            h.join().expect("worker thread panicked");
        }

        // After quiescence, bitmap + raw mirror must match authoritative slots 100%.
        assert_eq!(kept.audit_consistency(), 0);
        assert_eq!(collect_fast(&kept, &target), collect_oracle(&kept, &target));
    }
}
