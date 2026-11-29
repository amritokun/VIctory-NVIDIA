//! Address-space memory map shared by release and diagnostics.

use std::collections::HashMap;
use std::sync::Mutex;
use crate::host::vram::{MappedRange, MappingPool};

/// Allocation base, region base, length, committed, type and protection.
type Region = (usize, usize, usize, bool, u32, u32);

/// Asks which of the pages in `asked` (address, answer) are in physical
/// memory and adds the bytes each stands for (kind, allocation, bytes) to its
/// kind, and those of the kinds the sizes below group to their allocation.
fn in_memory(
    asked: &mut Vec<[usize; 2]>,
    stands: &mut Vec<(usize, usize, u64)>,
    present: &mut [u64; 10],
    present_by_base: &mut HashMap<usize, u64>,
) {
    use windows_sys::Win32::System::ProcessStatus::K32QueryWorkingSetEx;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    // SAFETY: our own process; `asked` holds that many entries of two
    // words each, as the call fills them in.
    let ok = unsafe {
        K32QueryWorkingSetEx(GetCurrentProcess(), asked.as_mut_ptr().cast(), (asked.len() * 16) as u32)
    } != 0;
    if ok {
        for (a, &(kind, base, bytes)) in asked.iter().zip(stands.iter()) {
            // Bit 0 of the answer: the page is in the process's memory.
            if a[1] & 1 != 0 {
                present[kind] += bytes;
                // Only the kinds the sizes below group, so their map stays
                // small.
                if kind == 5 || kind == 6 {
                    *present_by_base.entry(base).or_default() += bytes;
                }
            }
        }
    }
    asked.clear();
    stands.clear();
}

/// Logs what the process has committed by kind, from a walk of its address
/// space, and how much of each kind is in physical memory (one page in
/// sixteen is asked about). The kinds tell the title's own memory from
/// ours: the title's heaps and page views lie at console addresses (below
/// 1 TiB), everything the host allocates lies far above. Run 30, seen
/// from outside at 18.0 GB private: 4.6 GB the title's heaps, 2.6 GB in
/// 162 segments of the process heap, 2.7 GB in 707 allocations of 4 MiB
/// (windows of title memory), 0.46 GB the pipeline library's file; mapped
/// and so not private: 6.2 GB the title's page pool, 2.0 GB the driver's
/// shader cache file.
/// shortcut: the walk takes about 0.6 s on a thread of its own, and a
/// query of a region of gigabytes holds up other threads' memory calls
/// for its length (89 ms for the 6.2 GB pool), so it runs with every
/// sixth memory line only.
pub(crate) fn log_memory_map(mappings: impl FnOnce() -> Vec<MappedRange>) {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_FREE, MEM_IMAGE, MEM_MAPPED, MEMORY_BASIC_INFORMATION, PAGE_WRITECOMBINE,
        VirtualQuery,
    };
    const KINDS: [&str; 10] = [
        "the title's heaps (private, console addresses)",
        "views of the title's pages (mapped, console addresses)",
        "the title's page pool (mapped, 1 GB and more)",
        "process heap segments (private, 15.8 MB each)",
        "windows of title memory and other 4 MiB allocations",
        "write-combined (buffers shared with the card)",
        "other private allocations of 1 MB and more",
        "other private allocations under 1 MB",
        "files and other mappings at host addresses",
        "programs and libraries",
    ];
    /// Console addresses lie below this.
    const HOST: usize = 1 << 40;
    /// One page asked about stands for this much.
    const STEP: usize = 64 << 10;
    let started = std::time::Instant::now();
    // Allocation, start, bytes, committed, type, protection.
    let mut regions: Vec<Region> = Vec::new();
    let mut at = 0usize;
    loop {
        // SAFETY: plain data filled in by the query.
        let mut m: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: a valid out pointer of the right size.
        if unsafe { VirtualQuery(at as *const _, &mut m, size_of_val(&m)) } == 0 {
            break;
        }
        if m.State != MEM_FREE {
            regions.push((
                m.AllocationBase as usize,
                m.BaseAddress as usize,
                m.RegionSize,
                m.State == MEM_COMMIT,
                m.Type,
                m.Protect,
            ));
        }
        let next = (m.BaseAddress as usize).saturating_add(m.RegionSize);
        if next <= at {
            break;
        }
        at = next;
    }
    let mappings = mappings();
    // Each allocation's whole size, reserved parts included.
    let mut whole: HashMap<usize, usize> = HashMap::new();
    for r in &regions {
        *whole.entry(r.0).or_default() += r.2;
    }
    let kind = |r: &Region| -> usize {
        let size = whole.get(&r.0).copied().unwrap_or(0);
        let console = r.0 < HOST;
        if r.4 == MEM_IMAGE {
            9
        } else if r.4 == MEM_MAPPED {
            match (console, size >= 1 << 30) {
                (false, _) => 8,
                (true, true) => 2,
                (true, false) => 1,
            }
        } else if console {
            0
        } else if size == 0xfd_0000 {
            3
        } else if size == 4 << 20 {
            4
        } else if r.5 & PAGE_WRITECOMBINE != 0 {
            5
        } else if size >= 1 << 20 {
            6
        } else {
            7
        }
    };
    let mut committed = [0u64; 10];
    let mut present = [0u64; 10];
    let mut asked: Vec<[usize; 2]> = Vec::with_capacity(4096);
    let mut stands: Vec<(usize, usize, u64)> = Vec::with_capacity(4096);
    // What lies in the PC's memory, by allocation, for the kinds the sizes
    // below group.
    let mut present_by_base: HashMap<usize, u64> = HashMap::new();
    for r in regions.iter().filter(|r| r.3) {
        let k = kind(r);
        committed[k] += r.2 as u64;
        let mut offset = 0;
        while offset < r.2 {
            asked.push([r.1 + offset, 0]);
            stands.push((k, r.0, STEP.min(r.2 - offset) as u64));
            if asked.len() == 4096 {
                in_memory(&mut asked, &mut stands, &mut present, &mut present_by_base);
            }
            offset += STEP;
        }
    }
    if !asked.is_empty() {
        in_memory(&mut asked, &mut stands, &mut present, &mut present_by_base);
    }
    let text: Vec<String> = (0..KINDS.len())
        .filter(|&k| committed[k] > 0)
        .map(|k| format!("{} {} MB ({} MB in memory)", KINDS[k], committed[k] >> 20, present[k] >> 20))
        .collect();
    tracing::info!(
        "memory map ({} regions, {} ms): {}",
        regions.len(),
        started.elapsed().as_millis(),
        text.join("; ")
    );
    // The private allocations the kinds above leave as "other" (and the
    // write-combined ones), grouped by their size: the sizes name their
    // owners (the pipeline library's file to the byte, a snapshot buffer
    // of a title heap's size, the driver's blocks). Committed bytes by
    // allocation first, then allocations by (kind, whole size), each with
    // what of it is in the PC's memory: the driver's own `DEFAULT` blocks
    // (video memory the card holds, here `PAGE_WRITECOMBINE`) show 0 MB
    // there, the uploads and staging buffers that sit in RAM their own.
    let mut by_allocation: HashMap<usize, (usize, u64)> = HashMap::new();
    for r in regions.iter().filter(|r| r.3) {
        let k = kind(r);
        if k == 5 || k == 6 {
            by_allocation.entry(r.0).or_insert((k, 0)).1 += r.2 as u64;
        }
    }
    let (total, biggest) = format_biggest_groups(&by_allocation, &whole, &present_by_base, 20);
    tracing::info!(
        "memory map, other private allocations by size, the {} biggest groups of {total} \
         (committed, in memory): {}",
        biggest.len(),
        biggest.join("; ")
    );
    log_mapping_owners(&regions, &whole, mappings);
    log_console_private(&regions, &whole);
}

/// A mapped range identifies a backing allocation by intersection with a
/// committed region. One allocation can back many resources and even pools.
fn mapping_owners(regions: &[Region], mut mappings: Vec<MappedRange>) -> HashMap<usize, u8> {
    use windows_sys::Win32::System::Memory::MEM_PRIVATE;
    mappings.sort_unstable_by_key(|range| range.start);
    let mut next = 0;
    let mut active = Vec::<MappedRange>::new();
    let mut owners = HashMap::<usize, u8>::new();
    for &(allocation, start, len, committed, kind, _) in regions {
        if !committed || kind != MEM_PRIVATE {
            continue;
        }
        let end = start.saturating_add(len);
        active.retain(|range| range.end > start);
        while next < mappings.len() && mappings[next].start < end {
            if mappings[next].end > start {
                active.push(mappings[next]);
            }
            next += 1;
        }
        if !active.is_empty() {
            *owners.entry(allocation).or_default() |= active.iter().fold(0, |mask, range| mask | (1 << range.pool as u8));
        }
    }
    owners
}

fn log_mapping_owners(regions: &[Region], whole: &HashMap<usize, usize>, mappings: Vec<MappedRange>) {
    use windows_sys::Win32::System::Memory::{MEM_PRIVATE, PAGE_WRITECOMBINE};
    let mappings_seen = mappings.len();
    let owners = mapping_owners(regions, mappings);
    // Bytes are the whole backing commitment, not the logical resource
    // sizes. A block with multiple pool tags belongs to the mixed bucket.
    let mut committed = [[0u64; 3]; 6];
    for &(allocation, _, len, live, kind, protect) in regions {
        if !live || kind != MEM_PRIVATE || allocation < 1 << 40 {
            continue;
        }
        let mask = owners.get(&allocation).copied().unwrap_or(0);
        let bucket = match mask.count_ones() {
            0 => 5,
            1 => mask.trailing_zeros() as usize,
            _ => 4,
        };
        committed[bucket][0] += len as u64;
        if protect & PAGE_WRITECOMBINE != 0 {
            committed[bucket][1] += len as u64;
        }
        if whole.get(&allocation) == Some(&(6 << 20)) {
            committed[bucket][2] += len as u64;
        }
    }
    let summary = MappingPool::NAMES.into_iter().chain(["mixed", "unlinked"])
        .zip(committed)
        .map(|(name, [all, wc, six])| format!("{name}: {} / {} / {} MiB", all >> 20, wc >> 20, six >> 20))
        .collect::<Vec<_>>().join("; ");
    tracing::info!(
        mappings_seen,
        matched_allocations = owners.len(),
        "memory map, host private backing by mapped pool (commit / write-combined / 6 MiB blocks): {summary}"
    );
}

/// A group of allocations of one kind and one whole size, for the sizes
/// line: how many there are, what they have committed, and how much of it
/// is in the PC's memory.
#[derive(Default)]
struct Group {
    count: u64,
    committed: u64,
    present: u64,
}

/// Groups `by_allocation` by (kind, whole size), sums each group's committed
/// and in-memory bytes, and returns how many groups there are beside the
/// `limit` biggest, as the sizes line prints them: the biggest first, equal
/// sizes by kind and by size, so that the line does not move between runs.
fn format_biggest_groups(
    by_allocation: &HashMap<usize, (usize, u64)>,
    whole: &HashMap<usize, usize>,
    present_by_base: &HashMap<usize, u64>,
    limit: usize,
) -> (usize, Vec<String>) {
    let mut groups: HashMap<(usize, usize), Group> = HashMap::new();
    for (base, &(k, bytes)) in by_allocation {
        let group = groups.entry((k, whole.get(base).copied().unwrap_or(0))).or_default();
        group.count += 1;
        group.committed += bytes;
        group.present += present_by_base.get(base).copied().unwrap_or(0);
    }
    let mut groups: Vec<((usize, usize), Group)> = groups.into_iter().collect();
    groups.sort_by_key(|entry| (std::cmp::Reverse(entry.1.committed), entry.0.0, entry.0.1));
    let total = groups.len();
    let biggest: Vec<String> = groups
        .iter()
        .take(limit)
        .map(|entry| {
            let (k, size) = entry.0;
            let group = &entry.1;
            let n = group.count;
            let mb = group.committed >> 20;
            let present = group.present >> 20;
            let wc = if k == 5 { " write-combined" } else { "" };
            format!(
                "{n} of {:.2} MB{wc}: {mb} MB ({present} MB in memory)",
                size as f64 / (1 << 20) as f64
            )
        })
        .collect();
    (total, biggest)
}

/// Splits the title's heaps of [`log_memory_map`] (private memory at console
/// addresses) by who made them. The title's allocations from
/// `XMemVirtualAlloc` at an address of our choosing are write-watched, as are
/// the arenas of lists' uploads and of memory read by address; what is not
/// was made by someone else (the driver, a library, a call that went round
/// the runtime). With the card's buffers off this kind grew from 3 to 33 GB
/// in 20 minutes of play, about 265 MB a heavy frame, while the title asked
/// for no memory. Then the others by whole size
/// and protection, the biggest of them, and what came, grew and went since
/// the last map.
fn log_console_private(regions: &[(usize, usize, usize, bool, u32, u32)], whole: &HashMap<usize, usize>) {
    use windows_sys::Win32::System::Memory::{GetWriteWatch, MEM_PRIVATE};
    const HOST: usize = 1 << 40;
    let mb = |v: u64| v >> 20;
    // Committed bytes and the first committed region's protection, by allocation.
    let mut allocations: HashMap<usize, (u64, u32, usize)> = HashMap::new();
    for r in regions.iter().filter(|r| r.3 && r.0 < HOST && r.4 == MEM_PRIVATE) {
        allocations.entry(r.0).or_insert((0, r.5, r.1)).0 += r.2 as u64;
    }
    let watched = |at: usize| {
        let mut address = std::ptr::null_mut();
        let mut count = 1usize;
        let mut granularity = 0u32;
        // SAFETY: a read of one committed page's state, without a reset
        // (flags 0); fails on memory that is not write-watched.
        unsafe { GetWriteWatch(0, at as *const _, 4096, &mut address, &mut count, &mut granularity) == 0 }
    };
    let (mut ours, mut ours_bytes) = (0u64, 0u64);
    let mut others: HashMap<usize, (u64, u32, usize)> = HashMap::new();
    for (&base, &(bytes, protect, first)) in &allocations {
        if watched(first) {
            ours += 1;
            ours_bytes += bytes;
        } else {
            others.insert(base, (bytes, protect, whole.get(&base).copied().unwrap_or(0)));
        }
    }
    let group = |list: &mut dyn Iterator<Item = (usize, u32, u64)>, most: usize| -> (usize, usize, String) {
        let mut groups: HashMap<(usize, u32), (u64, u64)> = HashMap::new();
        for (size, protect, bytes) in list {
            let g = groups.entry((size, protect)).or_default();
            g.0 += 1;
            g.1 += bytes;
        }
        let n = groups.len();
        let mut groups: Vec<_> = groups.into_iter().collect();
        groups.sort_by_key(|g| std::cmp::Reverse(g.1.1));
        let text: Vec<String> = groups
            .iter()
            .take(most)
            .map(|&((size, protect), (n, bytes))| {
                format!("{n} of {:.2} MB protection {protect:#x}: {} MB", size as f64 / (1 << 20) as f64, mb(bytes))
            })
            .collect();
        (n, text.len(), text.join("; "))
    };
    let others_bytes: u64 = others.values().map(|o| o.0).sum();
    let (kinds, shown, by_size) = group(&mut others.values().map(|&(bytes, protect, size)| (size, protect, bytes)), 12);
    let mut biggest: Vec<(&usize, &(u64, u32, usize))> = others.iter().collect();
    biggest.sort_by_key(|(_, o)| std::cmp::Reverse(o.0));
    let biggest: Vec<String> = biggest
        .iter()
        .take(8)
        .map(|&(base, &(bytes, protect, size))| {
            format!("{:#x}: {} of {} MB, protection {protect:#x}", *base, mb(bytes), mb(size as u64))
        })
        .collect();
    tracing::info!(
        "memory map, the title's heaps by maker: write-watched (the title's allocations, our arenas) {ours} \
         allocations, {} MB; others {} allocations, {} MB, by size and protection, the {shown} biggest groups of \
         {kinds}: {by_size}; the biggest: {}",
        mb(ours_bytes),
        others.len(),
        mb(others_bytes),
        biggest.join("; ")
    );
    static BEFORE: Mutex<Option<HashMap<usize, (u64, u32, usize)>>> = Mutex::new(None);
    let mut before = BEFORE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(was) = before.as_ref() {
        let came: Vec<(usize, u32, u64)> = others
            .iter()
            .filter(|(base, _)| !was.contains_key(base))
            .map(|(_, &(bytes, protect, size))| (size, protect, bytes))
            .collect();
        let came_bytes: u64 = came.iter().map(|c| c.2).sum();
        let (mut grew, mut grew_bytes) = (0u64, 0u64);
        for (base, o) in &others {
            if let Some(w) = was.get(base)
                && o.0 > w.0
            {
                grew += 1;
                grew_bytes += o.0 - w.0;
            }
        }
        let (mut went, mut went_bytes) = (0u64, 0u64);
        for (base, w) in was {
            if !others.contains_key(base) {
                went += 1;
                went_bytes += w.0;
            }
        }
        let (_, _, came_by_size) = group(&mut came.iter().copied(), 8);
        tracing::info!(
            "memory map, the title's heaps not write-watched since the last map: {} allocations came, {} MB \
             ({came_by_size}); {grew} grew by {} MB; {went} went, {} MB",
            came.len(),
            mb(came_bytes),
            mb(grew_bytes),
            mb(went_bytes)
        );
    }
    *before = Some(others);
}

#[cfg(test)]
mod memory_map_tests {
    use super::format_biggest_groups;
    use std::collections::HashMap;

    #[test]
    fn overlapping_pieces_identify_the_backing_allocation_once() {
        use super::{MappedRange, MappingPool, mapping_owners};
        use windows_sys::Win32::System::Memory::{MEM_MAPPED, MEM_PRIVATE};

        let regions = [
            (100, 100, 20, true, MEM_PRIVATE, 0),
            (100, 120, 20, false, MEM_PRIVATE, 0),
            (100, 140, 20, true, MEM_PRIVATE, 0),
            (160, 160, 20, true, MEM_PRIVATE, 0),
            (180, 180, 20, true, MEM_MAPPED, 0),
        ];
        let range = |start, end, pool| MappedRange { start, end, pool };
        let owners = mapping_owners(&regions, vec![
            range(102, 110, MappingPool::Window),
            range(106, 120, MappingPool::Window),
            range(120, 140, MappingPool::Send),
            range(145, 160, MappingPool::Staging),
            range(177, 195, MappingPool::Upload),
        ]);
        assert_eq!(owners.len(), 2);
        assert_eq!(owners[&100], (1 << MappingPool::Window as u8) | (1 << MappingPool::Staging as u8));
        assert_eq!(owners[&160], 1 << MappingPool::Upload as u8);
    }

    /// One allocation of `kind`, `whole` bytes wide, holding `committed`
    /// bytes of which `in_memory` are in the PC's memory: `by_allocation`,
    /// `whole` and `present_by_base` as `log_memory_map` builds them.
    type World = (
        HashMap<usize, (usize, u64)>,
        HashMap<usize, usize>,
        HashMap<usize, u64>,
    );

    fn add(
        world: &mut World,
        base: usize,
        (kind, whole, committed, in_memory): (usize, usize, u64, u64),
    ) {
        world.0.insert(base, (kind, committed));
        world.1.insert(base, whole);
        world.2.insert(base, in_memory);
    }

    /// The card's own blocks: `DEFAULT`, 64 MB whole and committed, and
    /// nothing of them in the PC's memory.
    #[test]
    fn vram_blocks_show_nothing_in_memory() {
        let mut world = World::default();
        add(&mut world, 0x1000, (5, 64 << 20, 64 << 20, 0));
        let (total, biggest) = format_biggest_groups(&world.0, &world.1, &world.2, 20);
        assert_eq!(total, 1);
        assert_eq!(biggest.join("; "), "1 of 64.00 MB write-combined: 64 MB (0 MB in memory)");
    }

    /// A group made of card memory and of a staging buffer in RAM says how
    /// much of it is really here.
    #[test]
    fn a_group_says_what_of_it_is_in_memory() {
        let mut world = World::default();
        add(&mut world, 0x1000, (5, 64 << 20, 64 << 20, 0));
        add(&mut world, 0x2000, (5, 64 << 20, 64 << 20, 64 << 20));
        let (total, biggest) = format_biggest_groups(&world.0, &world.1, &world.2, 20);
        assert_eq!(total, 1);
        assert_eq!(biggest.join("; "), "2 of 64.00 MB write-combined: 128 MB (64 MB in memory)");
    }

    /// A 32 MB arena with holes, groups of the other private kind, and the
    /// order and the limit the line prints them in.
    #[test]
    fn biggest_are_first_and_equal_sizes_keep_the_same_order() {
        let mut world = World::default();
        // An arena the driver keeps with 4 MB of it uncommitted.
        add(&mut world, 0x3000, (5, 32 << 20, 28 << 20, 28 << 20));
        // Other private allocations: the same 32 MB, and a bigger one.
        add(&mut world, 0x4000, (6, 32 << 20, 20 << 20, 20 << 20));
        add(&mut world, 0x5000, (6, 1 << 30, 40 << 20, 40 << 20));
        // A staging block made and not written yet.
        add(&mut world, 0x6000, (5, 64 << 20, 20 << 20, 0));
        let (total, biggest) = format_biggest_groups(&world.0, &world.1, &world.2, 2);
        assert_eq!(total, 4);
        assert_eq!(
            biggest.join("; "),
            "1 of 1024.00 MB: 40 MB (40 MB in memory); \
             1 of 32.00 MB write-combined: 28 MB (28 MB in memory)"
        );
        // Equal committed bytes: the write-combined kind comes first, then
        // the sizes, so the same walk prints the same line.
        let (_, all) = format_biggest_groups(&world.0, &world.1, &world.2, 20);
        assert_eq!(
            all.join("; "),
            "1 of 1024.00 MB: 40 MB (40 MB in memory); \
             1 of 32.00 MB write-combined: 28 MB (28 MB in memory); \
             1 of 64.00 MB write-combined: 20 MB (0 MB in memory); \
             1 of 32.00 MB: 20 MB (20 MB in memory)"
        );
    }
}
