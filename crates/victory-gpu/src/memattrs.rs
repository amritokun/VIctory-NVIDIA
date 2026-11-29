//! What the title's memory is asked to be, and what the CPU does with it
//! after the GPU first saw it (`VICTORY_MEM_ATTRS=1`; off by default).
//!
//! Every title allocation is served as cacheable CPU read-write memory
//! (`victory-hle`'s `xmem.rs`: the memory-type attributes of `XMemAlloc`
//! and the write-combined/uncached bits of `XMemVirtualAlloc` are dropped),
//! so every block is write-watched, refreshed and held as a host copy alike.
//! Run K (docs/test-results-2026-11-29.md) froze on refresh copies on the
//! submitting thread while the PC paged. A block the CPU never writes after
//! its first upload could skip all three; this measures which attribute
//! classes are such blocks, before anything is skipped.
//!
//! Each allocation the runtime serves paints its address range with a class:
//! the `XMemAlloc`/`XMemAllocDefault` attribute fields (alignment, memory
//! type, page size, 32-bit), or `XMemVirtualAlloc`'s protection (host and
//! `PAGE_GRAPHICS_*` bits), page size and commit state. A later allocation
//! over part of a range (a commit into a reservation, a block of the title's
//! allocator inside its pool) repaints that part; a free clears it. Host
//! copies (`crate::shadow::Shadow`) take the class at their first byte, and
//! their refreshes count under it: the first refresh that copies anything is
//! the first upload, every later one is CPU writes since.
//!
//! The table is logged every five seconds with the memory line, and once at
//! exit: `mem attrs (...)` lines, one per class, largest live first.
//!
//! shortcut: a copy is counted under the class at its start, though a window
//! (4 MiB) can cross several; per-page classes if a mixed window matters.
//! shortcut: a copy's first refresh counts whole as the first upload, so a
//! copy made again over memory the CPU wrote in between hides those writes
//! there (compare "first upload" with "live": far more means copies are
//! remade), and a first refresh of only part of a copy counts the rest's
//! later first copy as CPU writes (the safe side for a skip).

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

/// Classes kept: 0 is memory no allocation of ours painted, the last one
/// every class past the others.
const CLASSES: usize = 64;
const OTHERS: u8 = CLASSES as u8 - 1;

/// Set in a key from `XMemVirtualAlloc`.
const VIRTUAL: u64 = 1 << 63;
/// The `XALLOC_ATTRIBUTES` fields kept: page size (2 bits at 14), alignment
/// (log2, 5 bits at 24), memory type (4 bits at 29), 32-bit address (bit 33).
const ALLOC_FIELDS: u64 = 3 << 14 | 0x1f << 24 | 0xf << 29 | 1 << 33;

/// What is counted per class.
#[derive(Clone, Copy)]
pub(crate) enum Stat {
    /// Allocations painted (made since the start).
    Calls,
    /// Bytes of title memory painted now.
    Live,
    /// Bytes of host copies alive.
    Copies,
    /// Bytes copied by copies' first refresh.
    First,
    /// Bytes copied by later refreshes: the CPU wrote them since.
    Later,
    /// Bytes refreshed on the submitting thread (first or later).
    Submit,
}
const STATS: usize = 6;

/// Whether the table is kept (`VICTORY_MEM_ATTRS=1`).
pub fn on() -> bool {
    crate::asked_for!("VICTORY_MEM_ATTRS")
}

/// The key of `XMemAlloc` `attributes`: its fields that say what the memory
/// is, without the allocator id and the rest; for Direct3D's allocations
/// (allocator id 128) its object type and id too, which tell a static
/// resource from a dynamic, staging or tiled one (GDKX "Direct3D 12
/// XMemAlloc object types").
pub fn alloc_key(attributes: u64) -> u64 {
    let d3d = attributes & D3D_ID_MASK == D3D_ID;
    attributes & (ALLOC_FIELDS | if d3d { D3D_ID_MASK | 0x3fff } else { 0 })
}

/// `XALLOC_ATTRIBUTES.AllocatorId` (8 bits at 16) of Direct3D.
const D3D_ID_MASK: u64 = 0xff << 16;
const D3D_ID: u64 = 128 << 16;

/// The key of an `XMemVirtualAlloc`: its `protect` as asked, the page size
/// from its `kind` (2 MiB, 64 KiB, else 4 KiB), whether it commits (else a
/// placeholder with 64 KiB pages, else a reservation), and 32-bit.
pub fn virtual_key(protect: u32, pages_2m: bool, pages_64k: bool, committed: bool, low: bool) -> u64 {
    let pages = if pages_64k { 2 } else { u64::from(pages_2m) };
    let state = if committed { 0 } else if pages_64k { 2 } else { 1 };
    VIRTUAL | u64::from(low) << 44 | state << 42 | pages << 40 | u64::from(protect)
}

/// The title's `VirtualProtect` set `protect` on `[at, at + len)`. Pages mapped
/// by `XMemMapPhysicalPages` take their reservation's protection (GDKX docs),
/// and a test at 77427629 (PR #2334) found 71 % of host copies under a
/// `PAGE_NOACCESS | PAGE_GRAPHICS_NOACCESS` placeholder: what the title asks of
/// such memory shows here.
pub fn protected(at: usize, len: usize, protect: u32) {
    allocated(at, len, VIRTUAL | 3 << 42 | 3 << 40 | u64::from(protect));
}

/// A key as words.
pub(crate) fn describe(key: u64) -> String {
    if key & VIRTUAL == 0 {
        // XALLOC_MEMTYPE 0x0-0xC and XALLOC_PAGESIZE 0-2 (GDKX `xalloc_attributes`).
        const TYPES: [&str; 13] = [
            "heap cacheable",
            "graphics write-combined",
            "graphics write-combined GPU read-only",
            "graphics cacheable",
            "graphics cacheable noncoherent GPU read-only",
            "command buffer write-combined",
            "command buffer cacheable",
            "physical cacheable",
            "physical write-combined",
            "physical uncached",
            "graphics GPU uncached",
            "graphics shader noncoherent",
            "graphics executable write-combined",
        ];
        // Direct3D's GPU object types 0-24 (GDKX "Direct3D 12 XMemAlloc object types").
        const OBJECTS: [&str; 25] = [
            "unspecified",
            "command buffer",
            "writeback",
            "ring temporary",
            "resource",
            "dynamic resource",
            "staging resource",
            "multimedia local",
            "multimedia local pinned",
            "multimedia local CPU access",
            "multimedia local CPU access pinned",
            "multimedia staging",
            "multimedia staging pinned",
            "multimedia invisible",
            "multimedia invisible pinned",
            "shader",
            "page directory entries",
            "page table entries",
            "unmap info",
            "presentable",
            "cached garlic resource",
            "system heap",
            "tiled resource",
            "low 4 GB cached coherent",
            "low 4 GB write-combined",
        ];
        let kind = (key >> 29 & 0xf) as usize;
        let object = (key & 0x3fff) as usize;
        let d3d = if key & D3D_ID_MASK == D3D_ID {
            format!(" D3D object {object} ({})", OBJECTS.get(object).unwrap_or(&"CPU object"))
        } else {
            String::new()
        };
        return format!(
            "XMemAlloc type {kind} ({}) page {} align {}{}{d3d}",
            TYPES.get(kind).unwrap_or(&"?"),
            ["4K", "64K", "2M", "?"][(key >> 14 & 3) as usize],
            1u64 << (key >> 24 & 0x1f),
            if key & 1 << 33 != 0 { " 32-bit" } else { "" }
        );
    }
    let protect = key as u32;
    format!(
        "XMemVirtualAlloc protect {protect:#x} (host {:#x}{}{}{}, graphics {:#x}) pages {} {}{}",
        protect & 0xff,
        if protect & 0x100 != 0 { " guard" } else { "" },
        if protect & 0x200 != 0 { " nocache" } else { "" },
        if protect & 0x400 != 0 { " writecombine" } else { "" },
        protect & !0x7ff,
        ["4K", "2M", "64K", "as before"][(key >> 40 & 3) as usize],
        ["committed", "reserved", "placeholder", "set by VirtualProtect"][(key >> 42 & 3) as usize],
        if key >> 44 & 1 != 0 { " 32-bit" } else { "" }
    )
}

#[derive(Default)]
struct Map {
    /// Painted ranges: start to (end, class); none overlap.
    ranges: BTreeMap<usize, (usize, u8)>,
    /// The key of class `i + 1`.
    keys: Vec<u64>,
}

pub(crate) struct Table {
    map: Mutex<Option<Map>>,
    stats: [[AtomicU64; STATS]; CLASSES],
}

impl Table {
    const fn new() -> Table {
        Table { map: Mutex::new(None), stats: [const { [const { AtomicU64::new(0) }; STATS] }; CLASSES] }
    }

    fn add(&self, class: u8, stat: Stat, n: u64) {
        self.stats[class as usize][stat as usize].fetch_add(n, Relaxed);
    }

    fn sub(&self, class: u8, stat: Stat, n: u64) {
        let _ = self.stats[class as usize][stat as usize].fetch_update(Relaxed, Relaxed, |v| Some(v.saturating_sub(n)));
    }

    #[cfg(test)]
    fn get(&self, class: u8, stat: Stat) -> u64 {
        self.stats[class as usize][stat as usize].load(Relaxed)
    }

    /// Clears `[at, end)` of paint, keeping what lies around it.
    fn erase(&self, map: &mut Map, at: usize, end: usize) {
        let hit: Vec<(usize, usize, u8)> =
            map.ranges.range(..end).rev().take_while(|(_, (e, _))| *e > at).map(|(&s, &(e, c))| (s, e, c)).collect();
        for (s, e, c) in hit {
            map.ranges.remove(&s);
            self.sub(c, Stat::Live, (e.min(end) - s.max(at)) as u64);
            if s < at {
                map.ranges.insert(s, (at, c));
            }
            if e > end {
                map.ranges.insert(end, (e, c));
            }
        }
    }

    /// An allocation of `[at, at + len)` with `key`. The same range painted
    /// again (a hook's block from `XMemAllocDefault`, an `XMemAllocDefault`
    /// block from `XMemVirtualAlloc`) is one allocation, of the last key.
    pub(crate) fn allocated(&self, at: usize, len: usize, key: u64) {
        if len == 0 {
            return;
        }
        let end = at.saturating_add(len);
        let mut map = self.map.lock().unwrap_or_else(|e| e.into_inner());
        let map = map.get_or_insert_with(Map::default);
        let class = match map.keys.iter().position(|&k| k == key) {
            Some(i) => i as u8 + 1,
            None if map.keys.len() + 1 < OTHERS as usize => {
                map.keys.push(key);
                map.keys.len() as u8
            }
            None => OTHERS,
        };
        if let Some(&(e, c)) = map.ranges.get(&at)
            && e == end
        {
            self.sub(c, Stat::Calls, 1);
        }
        self.erase(map, at, end);
        map.ranges.insert(at, (end, class));
        self.add(class, Stat::Live, len as u64);
        self.add(class, Stat::Calls, 1);
    }

    /// A refresh of a copy of `class` copied `n` bytes; `uploaded` is the
    /// copy's own flag of a refresh that copied something before.
    fn refreshed(&self, class: u8, uploaded: &AtomicBool, n: usize) {
        if n != 0 {
            let first = !uploaded.swap(true, Relaxed);
            self.add(class, if first { Stat::First } else { Stat::Later }, n as u64);
        }
    }

    pub(crate) fn freed(&self, at: usize, len: usize) {
        let mut map = self.map.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(map) = map.as_mut() {
            self.erase(map, at, at.saturating_add(len));
        }
    }

    /// The block painted from `at` on, whatever its length, is freed.
    fn freed_block(&self, at: usize) {
        let mut map = self.map.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(map) = map.as_mut()
            && let Some(&(end, _)) = map.ranges.get(&at)
        {
            self.erase(map, at, end);
        }
    }

    pub(crate) fn class_at(&self, at: usize) -> u8 {
        let map = self.map.lock().unwrap_or_else(|e| e.into_inner());
        map.as_ref()
            .and_then(|m| m.ranges.range(..=at).next_back())
            .filter(|(_, (e, _))| *e > at)
            .map_or(0, |(_, &(_, c))| c)
    }

    /// The table's rows: class, its words, its counts; largest live first,
    /// classes that never counted anything left out.
    pub(crate) fn rows(&self) -> Vec<(u8, String, [u64; STATS])> {
        let keys = self.map.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|m| m.keys.clone()).unwrap_or_default();
        let mut rows: Vec<_> = (0..CLASSES as u8)
            .map(|c| {
                let stats = self.stats[c as usize].each_ref().map(|s| s.load(Relaxed));
                let words = match c {
                    0 => "not allocated through XMem (no class)".to_owned(),
                    OTHERS => "every class past the 62nd".to_owned(),
                    c => keys.get(c as usize - 1).map_or_else(String::new, |&k| describe(k)),
                };
                (c, words, stats)
            })
            .filter(|(_, _, s)| s.iter().any(|&n| n != 0))
            .collect();
        rows.sort_by_key(|r| std::cmp::Reverse(r.2[Stat::Live as usize]));
        rows
    }
}

static TABLE: Table = Table::new();

/// The runtime gave the title `[at, at + len)` as `key` says.
pub fn allocated(at: usize, len: usize, key: u64) {
    if on() {
        TABLE.allocated(at, len, key);
    }
}

/// `[at, at + len)` is the title's no more.
pub fn freed(at: usize, len: usize) {
    if on() {
        TABLE.freed(at, len);
    }
}

/// A block of the title's allocator (`XMemFree`, which gives no length) is
/// freed: the range painted from `at` is cleared.
///
/// shortcut: a block the title's own allocator cut from its pool leaves a
/// hole of no class in the pool once freed; repaint the pool's class if
/// such holes count.
pub fn freed_block(at: usize) {
    if on() {
        TABLE.freed_block(at);
    }
}

/// A host copy of `len` bytes from `start` was made: its class (0 when off).
pub(crate) fn copy_made(start: usize, len: u64) -> u8 {
    if !on() {
        return 0;
    }
    let class = TABLE.class_at(start);
    TABLE.add(class, Stat::Copies, len);
    class
}

/// A host copy [`copy_made`] counted is gone.
pub(crate) fn copy_gone(class: u8, len: u64) {
    if on() {
        TABLE.sub(class, Stat::Copies, len);
    }
}

/// See [`Table::refreshed`].
pub(crate) fn refreshed(class: u8, uploaded: &AtomicBool, n: usize) {
    if on() {
        TABLE.refreshed(class, uploaded, n);
    }
}

/// The submitting thread refreshed `n` bytes of a copy of `class`.
pub(crate) fn submitted(class: u8, n: usize) {
    if n != 0 && on() {
        TABLE.add(class, Stat::Submit, n as u64);
    }
}

fn log(when: &str) {
    let mb = |b: u64| b as f64 / (1 << 20) as f64;
    for (class, words, s) in TABLE.rows() {
        tracing::info!(
            "mem attrs ({when}): class {class} {words}: calls {}, live {:.1} MB, host copies {:.1} MB, first upload {:.1} MB, \
             CPU-written after upload {:.1} MB, refreshed on the submitting thread {:.1} MB",
            s[Stat::Calls as usize],
            mb(s[Stat::Live as usize]),
            mb(s[Stat::Copies as usize]),
            mb(s[Stat::First as usize]),
            mb(s[Stat::Later as usize]),
            mb(s[Stat::Submit as usize]),
        );
    }
}

/// With the five-second memory line.
pub(crate) fn line() {
    if on() {
        log("5s");
    }
}

/// Once, as the process ends.
pub fn log_at_exit() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    if on() {
        ONCE.call_once(|| log("exit"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_keep_the_attribute_fields_and_say_them() {
        // Alignment 2^16, memory type 3, 2 MiB pages, 32-bit, and an allocator id in the low bits.
        let attributes = 16 << 24 | 3 << 29 | 2 << 14 | 1 << 33 | 0x7f;
        let key = alloc_key(attributes);
        assert_eq!(key, attributes & !0x7f);
        assert_eq!(describe(key), "XMemAlloc type 3 (graphics cacheable) page 2M align 65536 32-bit");
        assert_eq!(describe(alloc_key(0)), "XMemAlloc type 0 (heap cacheable) page 4K align 1");
        assert_eq!(
            describe(alloc_key(2 << 29 | 1 << 14)),
            "XMemAlloc type 2 (graphics write-combined GPU read-only) page 64K align 1"
        );

        let wc_gpu_ro = 0x04 | 0x400 | 0x1000;
        let v = virtual_key(wc_gpu_ro, false, true, false, false);
        assert_ne!(v, alloc_key(u64::MAX), "the two kinds never share a key");
        assert_eq!(
            describe(v),
            "XMemVirtualAlloc protect 0x1404 (host 0x4 writecombine, graphics 0x1000) pages 64K placeholder"
        );
        assert_eq!(
            describe(virtual_key(0x204, true, false, true, true)),
            "XMemVirtualAlloc protect 0x204 (host 0x4 nocache, graphics 0x0) pages 2M committed 32-bit"
        );
        assert_ne!(virtual_key(4, false, false, true, false), virtual_key(4, false, false, false, false));
    }

    /// Direct3D's allocations keep their object type, others do not.
    #[test]
    fn d3d_allocations_keep_their_object_type() {
        let dynamic = 128 << 16 | 5 | 1 << 29;
        assert_eq!(alloc_key(dynamic), dynamic);
        assert_eq!(describe(alloc_key(dynamic)), "XMemAlloc type 1 (graphics write-combined) page 4K align 1 D3D object 5 (dynamic resource)");
        assert_ne!(alloc_key(dynamic), alloc_key(128 << 16 | 4 | 1 << 29), "static and dynamic resources apart");
        assert_eq!(alloc_key(7 << 16 | 5 | 1 << 29), 1 << 29, "another allocator: no object type");
    }

    /// `VirtualProtect` over part of a placeholder moves those bytes to a
    /// class of their own, said as such.
    #[test]
    fn a_protection_set_later_repaints_its_range() {
        let t = Table::new();
        t.allocated(0x100000, 0x40000, virtual_key(0x801, false, true, false, false));
        let placeholder = t.class_at(0x100000);
        let key = VIRTUAL | 3 << 42 | 3 << 40 | 0x2004;
        t.allocated(0x110000, 0x10000, key);
        let set = t.class_at(0x110000);
        assert_ne!(set, placeholder);
        assert_eq!((t.get(placeholder, Stat::Live), t.get(set, Stat::Live)), (0x30000, 0x10000));
        assert_eq!(describe(key), "XMemVirtualAlloc protect 0x2004 (host 0x4, graphics 0x2000) pages as before set by VirtualProtect");
    }

    #[test]
    fn paint_accumulates_by_class() {
        let t = Table::new();
        let (reserve, commit, block) = (virtual_key(1, false, false, false, false), virtual_key(4, false, false, true, false), alloc_key(2 << 29));
        t.allocated(0x10000, 0x10000, reserve);
        t.allocated(0x14000, 0x4000, commit);
        let (r, c) = (t.class_at(0x10000), t.class_at(0x14000));
        assert_ne!(r, c);
        assert_eq!(t.class_at(0x18000), r, "the reservation goes on past the commit");
        assert_eq!(t.class_at(0x20000), 0, "past the end");
        assert_eq!((t.get(r, Stat::Live), t.get(c, Stat::Live)), (0xc000, 0x4000));

        // The same range again with another key: one allocation, re-keyed.
        t.allocated(0x14000, 0x4000, block);
        let b = t.class_at(0x14000);
        assert_eq!((t.get(c, Stat::Calls), t.get(c, Stat::Live)), (0, 0));
        assert_eq!((t.get(b, Stat::Calls), t.get(b, Stat::Live)), (1, 0x4000));

        // Refreshes: the first is the upload, the rest CPU writes.
        let uploaded = AtomicBool::new(false);
        for n in [0, 0x4000, 0x1000] {
            t.refreshed(b, &uploaded, n);
        }
        assert_eq!((t.get(b, Stat::First), t.get(b, Stat::Later)), (0x4000, 0x1000));

        // A free of part of the reservation, then of all of it.
        t.freed(0x10000, 0x2000);
        assert_eq!(t.get(r, Stat::Live), 0xa000);
        assert_eq!(t.class_at(0x11000), 0);
        t.freed_block(0x14000);
        assert_eq!(t.get(b, Stat::Live), 0);
        t.freed(0x10000, 0x10000);
        assert_eq!((t.get(r, Stat::Live), t.get(b, Stat::Live)), (0, 0));
        let rows = t.rows();
        assert!(rows.iter().any(|row| row.0 == b && row.2[Stat::Later as usize] == 0x1000), "counts outlive the memory");
    }
}
