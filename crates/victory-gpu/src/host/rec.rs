//! A host list's D3D12 list, with barrier calls joined
//! (`VICTORY_JOIN_BARRIERS=1`; off by default).
//!
//! The state changes the host asks for (`crate::list::ensure_state`, the
//! aliasing before a texture's first upload) and the title's own barriers
//! wait here instead of going to the list at once; they go, in the order
//! they were asked for, in one call, at the next use of the list for
//! anything else. Every method call on [`Rec`] goes through its `Deref`, so
//! nothing is recorded before a barrier asked for earlier. An inner reference
//! must not be retained across a later barriers call.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;

/// Whether barriers are held now (`VICTORY_JOIN_BARRIERS=1`).
pub(crate) fn on() -> bool {
    #[cfg(feature = "diagnostics")]
    if let Some(on) = crate::ab::pick("VICTORY_JOIN_BARRIERS") {
        return on;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_JOIN_BARRIERS").is_some_and(|v| v == "1"))
}

/// Barriers held. Their descriptions contain borrowed pointers, so `alive`
/// retains every named resource through the deferred D3D12 call. Existing
/// host state and retirement rules remain responsible for execution lifetime.
#[derive(Default)]
struct Held {
    barriers: Vec<D3D12_RESOURCE_BARRIER>,
    names: Names,
    /// Keep every named resource alive until the deferred D3D12 call.
    alive: Vec<ID3D12Resource>,
}

/// The resource identities already named by the held calls. Small groups
/// need no heap allocation; large ones avoid repeatedly scanning and
/// decoding every earlier barrier. This is an index only: neither the
/// barrier descriptions nor their order are changed.
#[derive(Default)]
struct Names {
    small: [usize; 8],
    len: usize,
    large: std::collections::HashSet<usize, std::hash::BuildHasherDefault<super::AddressHash>>,
}

impl Names {
    fn contains(&self, name: usize) -> bool {
        if self.len > self.small.len() {
            self.large.contains(&name)
        } else {
            self.small[..self.len].contains(&name)
        }
    }

    fn insert(&mut self, name: usize) {
        if self.len > self.small.len() {
            self.large.insert(name);
        } else if !self.small[..self.len].contains(&name) {
            if self.len == self.small.len() {
                self.large.extend(self.small);
                self.large.insert(name);
            } else {
                self.small[self.len] = name;
            }
            self.len += 1;
        }
    }

    fn clear(&mut self) {
        if self.len > self.small.len() {
            self.large.clear();
        }
        self.len = 0;
    }
}

impl Held {
    fn clear(&mut self) {
        self.barriers.clear();
        self.names.clear();
        self.alive.clear();
    }
}

// SAFETY: borrowed and owned interface pointers of free-threaded objects.
unsafe impl Send for Held {}

/// Since the last frame-rate line: barrier calls asked for while held, and
/// calls made of them.
pub(crate) static STATS: [std::sync::atomic::AtomicU64; 2] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 2];

pub(crate) trait BarrierSink {
    /// # Safety
    /// The caller must provide an open list and live resources, as D3D12 requires.
    unsafe fn record(&self, barriers: &[D3D12_RESOURCE_BARRIER]);
}

impl BarrierSink for ID3D12GraphicsCommandList {
    unsafe fn record(&self, barriers: &[D3D12_RESOURCE_BARRIER]) {
        // SAFETY: forwarded from the caller.
        unsafe { self.ResourceBarrier(barriers) };
    }
}

pub(crate) struct Rec<S: BarrierSink = ID3D12GraphicsCommandList> {
    list: S,
    any: AtomicBool,
    held: Mutex<Held>,
}

impl<S: BarrierSink> Rec<S> {
    pub(crate) fn new(list: S) -> Self {
        Self {
            list,
            any: AtomicBool::new(false),
            held: Mutex::new(Held::default()),
        }
    }

    /// Records one input call, or holds it for the next use of the list.
    /// incoming owns strong references before any pending batch is flushed.
    ///
    /// # Safety
    /// As ResourceBarrier's: an open list and valid barrier descriptions.
    unsafe fn record(
        &self,
        enabled: bool,
        barriers: &[D3D12_RESOURCE_BARRIER],
        incoming: Vec<(usize, Option<ID3D12Resource>)>,
    ) {
        if barriers.is_empty() {
            return;
        }
        if !enabled && !self.any.load(Relaxed) {
            // SAFETY: the caller's; no allocation or retention on the default path.
            unsafe { self.list.record(barriers) };
            return;
        }
        if !enabled {
            // The incoming references were acquired before this flush. They
            // remain in incoming until after the direct D3D12 call.
            self.flush();
            // SAFETY: the caller's, plus incoming if a previous owner dropped.
            unsafe { self.list.record(barriers) };
            return;
        }
        let mut held = self.held.lock().unwrap_or_else(|e| e.into_inner());
        // Batching must not add a later call's change of a resource to a call
        // that already names it. Duplicates in one original input are preserved.
        if incoming.iter().any(|(name, _)| held.names.contains(*name)) {
            // SAFETY: as in flush.
            unsafe { self.list.record(&held.barriers) };
            held.clear();
            STATS[1].fetch_add(1, Relaxed);
        }
        // SAFETY: a plain copy of the descriptions; nothing is released
        // through them (their pointers are borrowed, ManuallyDrop).
        held.barriers
            .extend(barriers.iter().map(|b| unsafe { std::ptr::read(b) }));
        for (name, resource) in incoming {
            held.names.insert(name);
            if let Some(resource) = resource {
                held.alive.push(resource);
            }
        }
        STATS[0].fetch_add(1, Relaxed);
        self.any.store(true, Relaxed);
    }

    #[cfg(test)]
    fn record_for_test(
        &self,
        enabled: bool,
        barriers: &[D3D12_RESOURCE_BARRIER],
        names: &[usize],
    ) {
        let incoming = names.iter().map(|&name| (name, None)).collect();
        // SAFETY: tests use valid null-resource transition descriptions.
        unsafe { self.record(enabled, barriers, incoming) };
    }

    /// What is held goes to the list, in one call.
    fn flush(&self) {
        let mut held = self.held.lock().unwrap_or_else(|e| e.into_inner());
        self.any.store(false, Relaxed);
        if held.barriers.is_empty() {
            return;
        }
        // SAFETY: the barriers were asked for on this open list, in order;
        // their strong references remain in alive through this call.
        unsafe { self.list.record(&held.barriers) };
        held.clear();
        STATS[1].fetch_add(1, Relaxed);
    }
}

impl Rec<ID3D12GraphicsCommandList> {
    /// Records barriers now, or holds them for the next use of the list.
    ///
    /// # Safety
    /// As ResourceBarrier's: an open list, valid descriptions and live resources.
    pub(crate) unsafe fn barriers(&self, barriers: &[D3D12_RESOURCE_BARRIER]) {
        if barriers.is_empty() {
            return;
        }
        let enabled = on();
        if !enabled && !self.any.load(Relaxed) {
            // Preserve the old non-allocating, non-retaining default path.
            // SAFETY: the caller's.
            unsafe { self.list.record(barriers) };
            return;
        }
        // Acquire incoming owners before any internal flush can release the
        // previous batch's references.
        let incoming = barriers
            .iter()
            .flat_map(resources)
            .flatten()
            .map(|r| {
                (
                    windows::core::Interface::as_raw(r) as usize,
                    Some((*r).clone()),
                )
            })
            .collect();
        // SAFETY: the caller's; incoming owns the named resources.
        unsafe { self.record(enabled, barriers, incoming) };
    }
}

#[cfg(test)]
#[test]
fn names_index_preserves_conflict_boundaries() {
    let mut index = Names::default();
    let mut reference = Vec::new();
    let mut seed = 123u64;
    for i in 0..4096usize {
        // Exercise both many distinct resources and repeated resources,
        // including duplicates within a single incoming barrier call.
        let mut incoming = Vec::new();
        for _ in 0..(i % 7 + 1) {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            incoming.push(((seed >> 32) as usize % 128 + 1) * 16);
        }
        let old_conflict = incoming.iter().any(|r| reference.contains(r));
        let new_conflict = incoming.iter().any(|&r| index.contains(r));
        assert_eq!(new_conflict, old_conflict, "call {i}");
        if old_conflict || i % 37 == 0 {
            index.clear();
            reference.clear();
        }
        for r in incoming {
            index.insert(r);
            reference.push(r);
        }
        for r in 1..=128 {
            assert_eq!(index.contains(r * 16), reference.contains(&(r * 16)));
        }
    }
    index.clear();
    for r in 1..=32 {
        index.insert(r);
    }
    assert!(index.len > index.small.len());
    for r in 1..=32 {
        assert!(index.contains(r));
    }
    index.clear();
    assert!((1..=32).all(|r| !index.contains(r)));
    index.insert(32);
    assert!(index.contains(32));
    assert!(!index.contains(1));
}

/// Every resource named by a barrier. Aliasing includes both sides: either
/// one can be named by a later transition. A UAV barrier can name one too.
fn resources(b: &D3D12_RESOURCE_BARRIER) -> [Option<&ID3D12Resource>; 2] {
    // SAFETY: each union member is selected by the barrier's Type; only the
    // borrowed interface pointers are read here.
    unsafe {
        match b.Type {
            D3D12_RESOURCE_BARRIER_TYPE_TRANSITION => {
                [b.Anonymous.Transition.pResource.as_ref(), None]
            }
            D3D12_RESOURCE_BARRIER_TYPE_ALIASING => [
                b.Anonymous.Aliasing.pResourceBefore.as_ref(),
                b.Anonymous.Aliasing.pResourceAfter.as_ref(),
            ],
            D3D12_RESOURCE_BARRIER_TYPE_UAV => [b.Anonymous.UAV.pResource.as_ref(), None],
            _ => [None, None],
        }
    }
}

#[cfg(test)]
mod barrier_tests {
    use super::*;

    #[derive(Default)]
    struct Mock {
        calls: Mutex<Vec<Vec<u32>>>,
    }

    impl BarrierSink for Mock {
        unsafe fn record(&self, barriers: &[D3D12_RESOURCE_BARRIER]) {
            let tokens = barriers
                .iter()
                .map(|b| {
                    assert_eq!(b.Type, D3D12_RESOURCE_BARRIER_TYPE_TRANSITION);
                    // SAFETY: every mock input is a transition.
                    unsafe { b.Anonymous.Transition.Subresource }
                })
                .collect();
            self.calls.lock().unwrap().push(tokens);
        }
    }

    fn barrier(token: u32) -> D3D12_RESOURCE_BARRIER {
        D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
            Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                    pResource: std::mem::ManuallyDrop::new(None),
                    Subresource: token,
                    StateBefore: D3D12_RESOURCE_STATE_COMMON,
                    StateAfter: D3D12_RESOURCE_STATE_COPY_DEST,
                }),
            },
        }
    }

    fn push(rec: &Rec<Mock>, enabled: bool, token: u32, name: usize) {
        rec.record_for_test(enabled, &[barrier(token)], &[name]);
    }

    fn calls(rec: &Rec<Mock>) -> Vec<Vec<u32>> {
        rec.list.calls.lock().unwrap().clone()
    }

    #[test]
    fn adjacent_calls_join_and_flush_before_later_work() {
        let rec = Rec::new(Mock::default());
        push(&rec, true, 1, 10);
        push(&rec, true, 2, 20);
        assert!(calls(&rec).is_empty());
        rec.flush(); // what Deref does before the next command
        assert_eq!(calls(&rec), vec![vec![1, 2]]);
    }

    #[test]
    fn a_repeated_resource_flushes_before_its_next_change() {
        let rec = Rec::new(Mock::default());
        push(&rec, true, 1, 10);
        push(&rec, true, 2, 10);
        assert_eq!(calls(&rec), vec![vec![1]]);
        rec.flush();
        assert_eq!(calls(&rec), vec![vec![1], vec![2]]);
    }

    #[test]
    fn off_is_immediate_and_ab_switch_flushes_the_old_batch() {
        let direct = Rec::new(Mock::default());
        push(&direct, false, 1, 10);
        assert_eq!(calls(&direct), vec![vec![1]]);
        assert!(!direct.any.load(Relaxed));

        let switched = Rec::new(Mock::default());
        push(&switched, true, 2, 20);
        push(&switched, false, 3, 30);
        assert_eq!(calls(&switched), vec![vec![2], vec![3]]);
        assert!(!switched.any.load(Relaxed));
    }

    #[test]
    fn a_barrier_without_a_resource_names_none() {
        let barrier = D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
            Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER {
                    pResource: std::mem::ManuallyDrop::new(None),
                }),
            },
        };
        assert!(resources(&barrier).into_iter().all(|r| r.is_none()));
    }

    #[test]
    fn the_switch_is_off_unless_asked() {
        if std::env::var_os("VICTORY_JOIN_BARRIERS").is_none()
            && std::env::var_os("VICTORY_AB").is_none()
        {
            assert!(!on());
        }
    }

    /// Exercise the unchanged default recording and Close path when a host
    /// device is available; headless test runs can still run the pure tests.
    #[test]
    fn a_list_records_and_closes() {
        let Some(host) = crate::host::host() else {
            return;
        };
        // SAFETY: plain object creation; an open list of our own.
        unsafe {
            let Ok(allocator) = host.device.CreateCommandAllocator::<ID3D12CommandAllocator>(
                D3D12_COMMAND_LIST_TYPE_DIRECT,
            ) else {
                return;
            };
            let list: ID3D12GraphicsCommandList = host
                .device
                .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)
                .unwrap();
            let rec = Rec::new(list);
            rec.barriers(&[]);
            rec.SetGraphicsRootSignature(None);
            assert!(!rec.any.load(Relaxed));
            rec.Close().unwrap();
        }
    }
}

impl std::ops::Deref for Rec<ID3D12GraphicsCommandList> {
    type Target = ID3D12GraphicsCommandList;

    /// The list, with what is held recorded first. Callers must not retain a
    /// coerced inner reference across a later barriers call.
    fn deref(&self) -> &ID3D12GraphicsCommandList {
        if self.any.load(Relaxed) {
            self.flush();
        }
        &self.list
    }
}

/// For the frame-rate line.
pub(crate) fn line(frames: f64) {
    let [asked, made] = [0, 1].map(|i| STATS[i].swap(0, Relaxed) as f64 / frames);
    if asked > 0.0 {
        tracing::info!(
            "barrier calls per frame (VICTORY_JOIN_BARRIERS): {asked:.0} asked for, {made:.0} made of them"
        );
    }
}
