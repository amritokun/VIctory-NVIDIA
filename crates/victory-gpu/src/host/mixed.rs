//! A card's side made of two kinds of the card's memory under one buffer:
//! the pages shaders may write in the card's own memory, as every card side
//! has them, and the pages they cannot write in card memory the CPU maps, so
//! that the title's bytes are written there once, by the refresh, and need no
//! CPU side, no bytes of the submission's own and no copy on the card.
//!
//! The buffer is a sparse one (`CreateReservedResource`). Its tiles of the
//! first kind lie in a heap of the card's own memory; those of the second in
//! a heap of `D3D12_HEAP_TYPE_GPU_UPLOAD`, where a second buffer is placed
//! over the same bytes and mapped. Shaders and copies name the sparse buffer
//! alone; the placed one is never used on the card, only written through.
//!
//! Direct3D's documents neither allow tiles in such a heap nor forbid them,
//! and say nothing of a buffer that is only mapped beside one that is only
//! used. `host::bus::one_buffer_by_address` asked an RTX 5080 (driver 621.24):
//! shaders read 939 GB/s and store 300 GB/s through the sparse buffer, as
//! through a buffer of its own; the CPU writes at 31.8 GB/s; what either
//! wrote the other read. So nothing here is made before [`Host::mixed_ok`]
//! has done the same in small on the host at hand, once, and where that does
//! not hold the card's side is made as before. A driver that refuses the
//! mapping may remove the device: this is asked for (`crate::shadow`'s
//! `VICTORY_RO_TILES=1`), not a default.

use super::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;

/// The unit a sparse buffer is given memory in.
const TILE: u64 = 64 << 10;

/// A buffer of [`Host::mixed_card_buffer`]: what shaders see, where the CPU
/// writes the mapped part's first byte, and what keeps both alive.
pub(crate) struct Mixed {
    pub(crate) buffer: ID3D12Resource,
    pub(crate) mapped: *mut u8,
    _keep: (Option<ID3D12Heap>, ID3D12Heap, ID3D12Resource),
}

// SAFETY: Direct3D objects are free-threaded; the mapping lives as long as
// the placed buffer in `_keep`.
unsafe impl Send for Mixed {}
// SAFETY: as above; what writes through `mapped` is the copy's own business.
unsafe impl Sync for Mixed {}

fn buffer(width: u64, written: bool) -> D3D12_RESOURCE_DESC {
    D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: width,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: if written { D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS } else { D3D12_RESOURCE_FLAG_NONE },
        ..Default::default()
    }
}

/// The tiles `[from, to)` (bytes of `sparse`) show `heap` from byte `at` on.
///
/// # Safety
/// A live sparse buffer and a live heap that holds the bytes named, on a
/// queue of the same device.
unsafe fn show(queue: &ID3D12CommandQueue, sparse: &ID3D12Resource, from: u64, to: u64, heap: &ID3D12Heap, at: u64) {
    if from >= to {
        return;
    }
    let coordinate = D3D12_TILED_RESOURCE_COORDINATE { X: (from / TILE) as u32, Y: 0, Z: 0, Subresource: 0 };
    let tiles = ((to - from) / TILE) as u32;
    let size = D3D12_TILE_REGION_SIZE { NumTiles: tiles, ..Default::default() };
    let (flag, start) = (D3D12_TILE_RANGE_FLAG_NONE, (at / TILE) as u32);
    // SAFETY: the caller's; one region and one range, whose arrays live
    // through the call.
    unsafe {
        queue.UpdateTileMappings(
            sparse,
            1,
            Some(&raw const coordinate),
            Some(&raw const size),
            heap,
            1,
            Some(&raw const flag),
            Some(&raw const start),
            Some(&raw const tiles),
            D3D12_TILE_MAPPING_FLAG_NONE,
        );
    }
}

impl Host {
    /// A buffer of `size` bytes whose bytes `[from, to)` lie in card memory
    /// the CPU maps and whose others lie in the card's own; all three in
    /// whole tiles of 64 KiB, `from < to`. `None` where the host has no such
    /// memory, where [`Host::mixed_ok`] found that the two do not go together
    /// here, or where the card has no room: the caller makes a card's side as
    /// before.
    pub(crate) fn mixed_card_buffer(&self, size: u64, from: u64, to: u64) -> Option<Mixed> {
        if from >= to || to > size || [size, from, to].iter().any(|n| n % TILE != 0) || !self.mixed_ok() {
            return None;
        }
        match self.mixed_make(size, from, to, true) {
            Ok(mixed) => Some(mixed),
            Err(e) => {
                crate::residency::allocation_error(&e);
                static SAID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                if SAID.fetch_add(1, Ordering::Relaxed) < 8 {
                    tracing::warn!(size, from, to, error = %e, "no buffer of two kinds of card memory: a card's side as before");
                }
                None
            }
        }
    }

    fn mixed_make(&self, size: u64, from: u64, to: u64, written: bool) -> windows::core::Result<Mixed> {
        let device = &self.device;
        let heap = |kind: D3D12_HEAP_TYPE, bytes: u64| -> windows::core::Result<ID3D12Heap> {
            let desc = D3D12_HEAP_DESC {
                SizeInBytes: bytes,
                Properties: D3D12_HEAP_PROPERTIES { Type: kind, ..Default::default() },
                Alignment: TILE,
                Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
            };
            let mut made: Option<ID3D12Heap> = None;
            // SAFETY: plain heap creation.
            unsafe { device.CreateHeap(&desc, &mut made) }?;
            made.ok_or_else(windows::core::Error::empty)
        };
        let mut sparse: Option<ID3D12Resource> = None;
        // SAFETY: plain creation of a sparse buffer.
        unsafe { device.CreateReservedResource(&buffer(size, written), D3D12_RESOURCE_STATE_COMMON, None, &mut sparse) }?;
        let sparse = sparse.ok_or_else(windows::core::Error::empty)?;
        // What shaders may write: the bytes before the mapped part, then
        // those after it, in one heap of the card's own memory.
        let own = if size > to - from { Some(heap(D3D12_HEAP_TYPE_DEFAULT, size - (to - from))?) } else { None };
        let seen = heap(D3D12_HEAP_TYPE_GPU_UPLOAD, to - from)?;
        let mut placed: Option<ID3D12Resource> = None;
        let mut mapped = std::ptr::null_mut();
        // SAFETY: a buffer over all of a live heap, and its mapping.
        unsafe {
            device.CreatePlacedResource(&seen, 0, &buffer(to - from, false), D3D12_RESOURCE_STATE_COMMON, None, &mut placed)?;
            placed.as_ref().ok_or_else(windows::core::Error::empty)?.Map(0, None, Some(&mut mapped))?;
        }
        let placed = placed.ok_or_else(windows::core::Error::empty)?;
        // (On the queue aside, waited for: every queue sees the tiles after.)
        with_copy_queue_sync(device, |queue| {
            // SAFETY: live buffer and heaps of the sizes named above.
            unsafe {
                if let Some(own) = &own {
                    show(queue, &sparse, 0, from, own, 0);
                    show(queue, &sparse, to, size, own, from);
                }
                show(queue, &sparse, from, to, &seen, 0);
            }
        })?;
        // SAFETY: a plain question of the device.
        unsafe { device.GetDeviceRemovedReason() }?;
        name(&sparse, || format!("a card's side of {size:#x} bytes, {from:#x}..{to:#x} of them in memory the CPU maps"));
        Ok(Mixed { buffer: sparse, mapped: mapped.cast(), _keep: (own, seen, placed) })
    }

    /// Whether, on this host, a sparse buffer shows what the CPU wrote
    /// through a buffer placed over the same heap of card memory the CPU
    /// maps, beside tiles in the card's own memory: asked once, with a buffer
    /// of three tiles and a copy out of each kind.
    pub(crate) fn mixed_ok(&self) -> bool {
        static OK: OnceLock<bool> = OnceLock::new();
        *OK.get_or_init(|| {
            if !self.mapped_card_memory() {
                return false;
            }
            let found = self.mixed_probe();
            match &found {
                Ok(true) => tracing::info!(
                    "a sparse buffer over card memory the CPU maps shows what the CPU wrote, beside tiles in the card's own memory: \
                     copies may have their read-only pages there (VICTORY_RO_TILES)"
                ),
                Ok(false) => tracing::warn!(
                    "a sparse buffer over card memory the CPU maps does not show what the CPU wrote on this host: VICTORY_RO_TILES does nothing"
                ),
                Err(e) => tracing::warn!(error = %e, "a sparse buffer over card memory the CPU maps is refused on this host: VICTORY_RO_TILES does nothing"),
            }
            found.unwrap_or(false)
        })
    }

    fn mixed_probe(&self) -> windows::core::Result<bool> {
        let device = &self.device;
        // Three tiles, the middle one mapped.
        let mixed = self.mixed_make(3 * TILE, TILE, 2 * TILE, false)?;
        let words: Vec<u32> = (0..(TILE / 4) as u32).map(|i| i.wrapping_mul(0x9e37_79b9) ^ 0x5bd1_e995).collect();
        // SAFETY: the mapped tile, all of it.
        unsafe { std::ptr::copy_nonoverlapping(words.as_ptr().cast::<u8>(), mixed.mapped, TILE as usize) };
        let mut back: Option<ID3D12Resource> = None;
        let mut data = std::ptr::null_mut();
        // SAFETY: plain creation of a buffer to read back into, a list that
        // copies the mapped tile's first and last 64 bytes and 64 bytes of
        // the tile after it, and that buffer's mapping once the queue is done.
        unsafe {
            device.CreateCommittedResource(
                &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() },
                D3D12_HEAP_FLAG_NONE,
                &buffer(256, false),
                D3D12_RESOURCE_STATE_COPY_DEST,
                None,
                &mut back,
            )?;
            let back = back.ok_or_else(windows::core::Error::empty)?;
            let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_COPY)?;
            let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_COPY, &allocator, None)?;
            list.CopyBufferRegion(&back, 0, &mixed.buffer, TILE, 64);
            list.CopyBufferRegion(&back, 64, &mixed.buffer, 2 * TILE - 64, 64);
            list.CopyBufferRegion(&back, 128, &mixed.buffer, 2 * TILE, 64);
            list.Close()?;
            let list: ID3D12CommandList = list.cast()?;
            with_copy_queue_sync(device, |queue| queue.ExecuteCommandLists(&[Some(list.clone())]))?;
            device.GetDeviceRemovedReason()?;
            back.Map(0, None, Some(&mut data))?;
            let found = std::slice::from_raw_parts(data.cast::<u32>(), 32);
            let n = words.len();
            Ok(found[..16] == words[..16] && found[16..] == words[n - 16..])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On a host that has card memory the CPU maps: the probe's answer, and,
    /// where it is yes, a buffer of both kinds holds what the CPU wrote where
    /// it is mapped, at both ends of that part.
    #[test]
    fn the_cpu_writes_the_mapped_tiles_of_a_buffer_of_two_kinds() {
        let Some(host) = host() else { return };
        if !host.mapped_card_memory() {
            assert!(!host.mixed_ok());
            return;
        }
        if !host.mixed_ok() {
            eprintln!("this host does not show mapped tiles through a sparse buffer");
            return;
        }
        assert!(host.mixed_card_buffer(4 * TILE, TILE, TILE).is_none(), "nothing mapped is no such buffer");
        assert!(host.mixed_card_buffer(4 * TILE, TILE + 4096, 2 * TILE).is_none(), "whole tiles only");
        // All of it mapped, and a part in the middle.
        for (size, from, to) in [(2 * TILE, 0, 2 * TILE), (8 * TILE, 3 * TILE, 6 * TILE)] {
            let mixed = host.mixed_card_buffer(size, from, to).expect("a buffer of two kinds");
            let bytes = (to - from) as usize;
            let wrote: Vec<u8> = (0..bytes).map(|i| (i * 7 + size as usize) as u8).collect();
            // SAFETY: the mapped part, all of it.
            unsafe { std::ptr::copy_nonoverlapping(wrote.as_ptr(), mixed.mapped, bytes) };
            let mut back: Option<ID3D12Resource> = None;
            // SAFETY: as in the probe: a copy of the mapped part's ends out
            // of the sparse buffer, read when the queue is done.
            unsafe {
                host.device
                    .CreateCommittedResource(
                        &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() },
                        D3D12_HEAP_FLAG_NONE,
                        &buffer(256, false),
                        D3D12_RESOURCE_STATE_COPY_DEST,
                        None,
                        &mut back,
                    )
                    .unwrap();
                let back = back.unwrap();
                let allocator: ID3D12CommandAllocator = host.device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_COPY).unwrap();
                let list: ID3D12GraphicsCommandList =
                    host.device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_COPY, &allocator, None).unwrap();
                list.CopyBufferRegion(&back, 0, &mixed.buffer, from, 128);
                list.CopyBufferRegion(&back, 128, &mixed.buffer, to - 128, 128);
                list.Close().unwrap();
                let list: ID3D12CommandList = list.cast().unwrap();
                with_copy_queue_sync(&host.device, |queue| queue.ExecuteCommandLists(&[Some(list.clone())])).unwrap();
                let mut data = std::ptr::null_mut();
                back.Map(0, None, Some(&mut data)).unwrap();
                let found = std::slice::from_raw_parts(data.cast::<u8>(), 256);
                assert_eq!(found[..128], wrote[..128], "the mapped part's first bytes, of {size:#x}");
                assert_eq!(found[128..], wrote[bytes - 128..], "and its last");
            }
        }
    }
}
