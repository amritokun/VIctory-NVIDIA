//! A host list's D3D12 list, with barrier calls joined
//! (`VICTORY_JOIN_BARRIERS=1`; off by default).
//!
//! The state changes the host asks for (`crate::list::ensure_state`, the
//! aliasing before a texture's first upload) and the title's own barriers
//! wait here instead of going to the list at once; they go, in the order
//! they were asked for, in one call, at the next use of the list for
//! anything else. Every use goes through [`Rec`]'s `Deref`, so nothing is
//! recorded before a barrier asked for earlier.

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

pub(crate) struct Rec {
    list: ID3D12GraphicsCommandList,
    any: AtomicBool,
    held: Mutex<Held>,
}

impl Rec {
    pub(crate) fn new(list: ID3D12GraphicsCommandList) -> Self {
        Self {
            list,
            any: AtomicBool::new(false),
            held: Mutex::new(Held::default()),
        }
    }

    /// Records `barriers` now, or holds them for the next use of the list.
    ///
    /// # Safety
    /// As `ResourceBarrier`'s: an open list, live resources.
    pub(crate) unsafe fn barriers(&self, barriers: &[D3D12_RESOURCE_BARRIER]) {
        if barriers.is_empty() {
            return;
        }
        if !on() {
            // An A/B phase may have changed after barriers were held.
            if self.any.load(Relaxed) {
                self.flush();
            }
            // SAFETY: the caller's.
            unsafe { self.list.ResourceBarrier(barriers) };
            return;
        }
        let mut held = self.held.lock().unwrap_or_else(|e| e.into_inner());
        // A resource whose state changes again: what is held goes first, so
        // that no call holds two changes of one resource.
        if barriers
            .iter()
            .flat_map(resources)
            .flatten()
            .any(|r| held.names.contains(windows::core::Interface::as_raw(r) as usize))
        {
            // SAFETY: as in `flush`.
            unsafe { self.list.ResourceBarrier(&held.barriers) };
            held.clear();
            STATS[1].fetch_add(1, Relaxed);
        }
        // SAFETY: a plain copy of the descriptions; nothing is released
        // through them (their pointers are borrowed, `ManuallyDrop`).
        held.barriers
            .extend(barriers.iter().map(|b| unsafe { std::ptr::read(b) }));
        for resource in barriers.iter().flat_map(resources).flatten() {
            held
                .names
                .insert(windows::core::Interface::as_raw(resource) as usize);
            held.alive.push((*resource).clone());
        }
        STATS[0].fetch_add(1, Relaxed);
        self.any.store(true, Relaxed);
    }

    /// What is held goes to the list, in one call.
    fn flush(&self) {
        let mut held = self.held.lock().unwrap_or_else(|e| e.into_inner());
        self.any.store(false, Relaxed);
        if held.barriers.is_empty() {
            return;
        }
        // SAFETY: the barriers were asked for on this open list, in order;
        // their resources are alive (`Held`).
        unsafe { self.list.ResourceBarrier(&held.barriers) };
        held.clear();
        STATS[1].fetch_add(1, Relaxed);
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

    fn fake_resource(marker: usize) -> std::mem::ManuallyDrop<Option<ID3D12Resource>> {
        // No method is called on this pointer and ManuallyDrop prevents a
        // fake Release. It only gives resource identity a non-null value.
        std::mem::ManuallyDrop::new(Some(unsafe {
            windows::core::Interface::from_raw(marker as *mut std::ffi::c_void)
        }))
    }

    fn ids(b: &D3D12_RESOURCE_BARRIER) -> [Option<usize>; 2] {
        resources(b).map(|r| r.map(|r| windows::core::Interface::as_raw(r) as usize))
    }

    #[test]
    fn conflict_identity_covers_transition_aliasing_and_uav() {
        let transition = D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
            Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                    pResource: fake_resource(0x1111),
                    Subresource: 0,
                    StateBefore: D3D12_RESOURCE_STATE_COMMON,
                    StateAfter: D3D12_RESOURCE_STATE_COPY_DEST,
                }),
            },
        };
        assert_eq!(ids(&transition), [Some(0x1111), None]);

        let aliasing = D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_ALIASING,
            Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                Aliasing: std::mem::ManuallyDrop::new(D3D12_RESOURCE_ALIASING_BARRIER {
                    pResourceBefore: fake_resource(0x2222),
                    pResourceAfter: fake_resource(0x3333),
                }),
            },
        };
        assert_eq!(ids(&aliasing), [Some(0x2222), Some(0x3333)]);

        let uav = D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
            Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER {
                    pResource: fake_resource(0x4444),
                }),
            },
        };
        assert_eq!(ids(&uav), [Some(0x4444), None]);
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
        assert_eq!(ids(&barrier), [None, None]);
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

impl std::ops::Deref for Rec {
    type Target = ID3D12GraphicsCommandList;

    /// The list, with what is held recorded first.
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
