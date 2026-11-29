//! The RTX 4070 report (?8) found about 21 GB of uncategorised process
//! memory and local use at 98% of the DXGI budget. Earlier placement runs
//! (shadow.rs) took a pass from 42 ms to 0.19 ms by putting its input on-card.
//! This ledger samples process attribution and placement together off the
//! submission thread, including in release builds.

use std::collections::HashMap;
use std::sync::{Once, OnceLock, mpsc};
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

use crate::{ahead, procmem, resource, shadow, texture, tiles};

pub(crate) fn arbiter() -> bool {
    crate::asked_for!("VICTORY_VRAM_ARBITER")
}

pub(crate) fn line_on() -> bool {
    crate::toggled!("VICTORY_MEMORY_LINE")
}

#[derive(Clone, Copy)]
pub(crate) enum MappingPool {
    Window,
    Staging,
    Upload,
    Send,
}

impl MappingPool {
    pub(crate) const NAMES: [&str; 4] = ["window", "staging", "upload", "send"];
}

#[derive(Clone, Copy)]
pub(crate) struct MappedRange {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) pool: MappingPool,
}

enum MappingEvent {
    Add(u64, MappedRange),
    Remove(u64),
}

static MAP_EVENTS: OnceLock<mpsc::Sender<MappingEvent>> = OnceLock::new();

/// Tracks a CPU mapping for the lifetime of its owner. The worker owns the
/// table, so the address walk never acquires a lock held by resource users.
#[derive(Default)]
pub(crate) struct Mapping(u64);

impl Mapping {
    pub(crate) fn optional(pool: MappingPool, data: *mut u8, bytes: u64) -> Option<Self> {
        let mapping = Self::new(pool, data, bytes);
        (mapping.0 != 0).then_some(mapping)
    }

    pub(crate) fn new(pool: MappingPool, data: *mut u8, bytes: u64) -> Self {
        let Some(events) = MAP_EVENTS.get() else {
            return Self::default();
        };
        let start = data as usize;
        let Some(end) = start.checked_add(bytes as usize).filter(|&end| start != 0 && start < end) else {
            return Self::default();
        };
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = NEXT.fetch_add(1, Relaxed);
        let _ = events.send(MappingEvent::Add(id, MappedRange { start, end, pool }));
        Self(id)
    }
}

impl Drop for Mapping {
    fn drop(&mut self) {
        if self.0 != 0 && let Some(events) = MAP_EVENTS.get() {
            let _ = events.send(MappingEvent::Remove(self.0));
        }
    }
}

fn drain_mappings(
    events: &mpsc::Receiver<MappingEvent>,
    live: &mut HashMap<u64, MappedRange>,
    mut during_walk: Option<&mut HashMap<u64, MappedRange>>,
) {
    for event in events.try_iter() {
        match event {
            MappingEvent::Add(id, range) => {
                live.insert(id, range);
            }
            MappingEvent::Remove(id) => {
                live.remove(&id);
                if let Some(snapshot) = during_walk.as_deref_mut() {
                    snapshot.remove(&id);
                }
            }
        }
    }
}

pub(crate) fn start_map() {
    if !crate::asked_for!("VICTORY_MEMORY_MAP") {
        return;
    }
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        let (sender, receiver) = mpsc::channel();
        let worker = std::thread::Builder::new().name("victory-memory-map".into()).spawn(move || {
            let mut live = HashMap::new();
            let interval = Duration::from_secs(30);
            loop {
                let started = std::time::Instant::now();
                while started.elapsed() < interval {
                    std::thread::sleep(Duration::from_secs(1));
                    drain_mappings(&receiver, &mut live, None);
                }
                let mut snapshot = live.clone();
                crate::memory_map::log_memory_map(|| {
                    drain_mappings(&receiver, &mut live, Some(&mut snapshot));
                    snapshot.into_values().collect()
                });
            }
        });
        if worker.is_ok() {
            let _ = MAP_EVENTS.set(sender);
        }
        if let Err(error) = worker {
            tracing::warn!(%error, "could not start the memory map worker");
        }
    });
}

fn accounted(private: u64, title: u64, pools: &[u64]) -> (u64, u64) {
    let bridge = pools.iter().copied().fold(0u64, u64::saturating_add);
    (bridge, private.saturating_sub(title).saturating_sub(bridge))
}

pub(crate) fn log(census: &procmem::Census) {
    let mb = |bytes: u64| bytes as f64 / (1 << 20) as f64;
    let [working, commit, private] = procmem::process_totals();
    let [copy_cpu, snapshots, copy_card, window_card, twins] = shadow::ledger_bytes();
    let [window_retained, window_requested] = shadow::window_ledger();
    // Pieces and their backing blocks overlap. Report both, but leave
    // driver allocations out of private ownership until they can be matched.
    let [texture_blocks, staging_blocks, upload_blocks, shared_blocks] = crate::pool::retained_bytes();
    let [send_cpu, send_card] = super::send::live_bytes();
    let [ahead_cpu, ahead_card] = ahead::stock_bytes();
    let (arena_card, arena_spilled, _) = shadow::arena_bytes();
    let [_, shader_bytes, _, translated_bytes, ..] = crate::pipeline::kept();
    // shortcut: the address census estimates title ownership. Physical
    // aliases are shown separately and cannot be deducted from private bytes.
    let title_virtual = census.private[0];
    let title_heap = procmem::title_heap_bytes();
    let (bridge, unnamed) = accounted(
        private,
        title_virtual.saturating_add(title_heap),
        &[copy_cpu, snapshots, shader_bytes, translated_bytes],
    );
    let textures = resource::KINDS[1].load(Relaxed);
    let targets = resource::HOST_TEXTURES[1].load(Relaxed).saturating_sub(textures)
        + crate::alias_rt::allocated_bytes();
    let groups = super::made_host().and_then(super::Host::video_memory_groups);
    let [local, nonlocal] = groups.unwrap_or_default();
    tracing::info!(
        commit_mb = mb(commit),
        private_mb = mb(private),
        working_mb = mb(working),
        title_virtual_estimate_mb = mb(title_virtual),
        title_heap_mb = mb(title_heap),
        title_physical_commit_mb = mb(procmem::physical_commit_bytes()),
        title_mapped_views_mb = mb(census.mapped[0]),
        bridge_private_mb = mb(bridge),
        uncategorised_mb = mb(unnamed),
        uncategorised_pct = if private == 0 { 0.0 } else { (100.0 * unnamed as f64) / private as f64 },
        allocator_trims = super::ALLOCATOR_TRIMS[0].load(Relaxed),
        prelude_trims = super::ALLOCATOR_TRIMS[1].load(Relaxed),
        idle_lists = super::LISTS[3].load(Relaxed),
        lists_alive = super::ALIVE[0].load(Relaxed),
        window_retained_mb = mb(window_retained),
        window_requested_mb = mb(window_requested),
        copy_cpu_mb = mb(copy_cpu),
        snapshot_retained_mb = mb(snapshots),
        texture_blocks_mb = mb(texture_blocks),
        staging_blocks_mb = mb(staging_blocks),
        upload_blocks_mb = mb(upload_blocks),
        shared_blocks_mb = mb(shared_blocks),
        staging_live_mb = mb(texture::live_staging_bytes()),
        scratch_mb = mb(super::ALIVE[2].load(Relaxed)),
        upload_mb = mb(super::ALIVE[7].load(Relaxed)),
        send_cpu_mb = mb(send_cpu),
        send_card_mb = mb(send_card),
        ahead_cpu_mb = mb(ahead_cpu),
        arena_spilled_mb = mb(arena_spilled),
        dxgi_available = groups.is_some(),
        local_budget_mb = mb(local[0]),
        local_used_mb = mb(local[1]),
        nonlocal_budget_mb = mb(nonlocal[0]),
        nonlocal_used_mb = mb(nonlocal[1]),
        textures_mb = mb(textures),
        tile_heaps_mb = mb(tiles::STATS[3].load(Relaxed)),
        copy_card_mb = mb(copy_card),
        window_card_mb = mb(window_card),
        targets_mb = mb(targets),
        twins_mb = mb(twins),
        ahead_card_mb = mb(ahead_card),
        arena_card_mb = mb(arena_card),
        "memory ledger"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ledger_attributes_private_bytes_once() {
        assert_eq!(accounted(100, 45, &[10, 15, 20]), (45, 10));
    }

    #[test]
    fn concurrent_samples_cannot_make_the_remainder_negative() {
        assert_eq!(accounted(100, 90, &[20, 5]), (25, 0));
    }
}
