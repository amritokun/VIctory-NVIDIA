//! Encapsulated per-slot host resource retention (`HostHeap::kept`).
//!
//! All reads and writes to the per-slot `Mutex<Option<H>>` table go through
//! [`KeptSlots`] so private invariants cannot be bypassed from `descriptor/host.rs`.

use std::collections::HashSet;
use std::sync::Mutex;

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
}

impl<H: KeptHandle> KeptSlots<H> {
    pub(crate) fn new(count: usize) -> Self {
        Self { slots: (0..count).map(|_| Mutex::new(None)).collect() }
    }

    /// Replaces slot `index` with `resource`, returning any displaced resource
    /// so the caller can retire it strictly outside the slot lock.
    /// Returns `None` without modifying the slot if the raw identity is unchanged.
    pub(crate) fn keep(&self, index: u32, resource: Option<H>) -> Option<H> {
        let slot = self.slots.get(index as usize)?;
        let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
        let old_raw = guard.as_ref().map(KeptHandle::raw_id);
        let new_raw = resource.as_ref().map(KeptHandle::raw_id);
        if old_raw == new_raw {
            return None;
        }
        std::mem::replace(&mut *guard, resource)
    }

    /// As [`Self::keep`], borrowing `resource` so an identical identity returns
    /// without cloning (`AddRef`/`Release`).
    pub(crate) fn keep_ref(&self, index: u32, resource: Option<&H>) -> Option<H> {
        let slot = self.slots.get(index as usize)?;
        let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
        let old_raw = guard.as_ref().map(KeptHandle::raw_id);
        let new_raw = resource.map(KeptHandle::raw_id);
        if old_raw == new_raw {
            return None;
        }
        std::mem::replace(&mut *guard, resource.cloned())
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
}
